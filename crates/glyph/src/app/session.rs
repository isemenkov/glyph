use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glyph_config::Languages;
use glyph_editor::{DockSide, ProjectAt, ProjectOpen, SessionRequest, SettingChange};
use log::{LevelFilter, info, warn};

use super::ssh::Route;
use super::window::TokenId;
use super::{App, ConfigFiles, Ctx, apply_settings, measure, options, text_settings, theme};
use crate::activity::{Guard, Shown, label};
use crate::config_files::{self, Changes, Loaded as ConfigLoaded, Read, Settings, Snippets};
use crate::config_watch::{self, ConfigKey, Reloads};
use crate::files::file as file_io;
use crate::files::walk;
use crate::files::watch::{self, Changed, Watcher};
use crate::instance::Arrival;
use crate::outcome::{Outcome, SessionOutcome, UiOutcome};
use crate::profile::JobKind;
use crate::recovery::{self, OpenDoc, Recovered, Recovery, Restored, Shared};
use crate::session::{self, Saver, SessionWrite};
use crate::switch::{Claimed, Next, Switch};
use crate::undo::UndoFiles;
use crate::workers::Workers;
use crate::{instance, laravel, log_file, project, workers};

/// The settings in use and what reloads them.
#[derive(Debug)]
pub(super) struct ConfigState {
    pub(super) settings: Settings,
    /// The languages as the files give them, which a reload reads over;
    /// the editor has them with what experiments add.
    languages: Languages,
    snippets: Snippets,
    dir: Option<PathBuf>,
    env_level: Option<LevelFilter>,
    reloads: Reloads,
    watcher: Option<Watcher<ConfigKey>>,
    /// Raised by each `:theme` and config reload; an older theme read is
    /// dropped.
    pub(super) theme_seq: u64,
}

impl ConfigState {
    pub(super) fn new(files: ConfigFiles) -> Self {
        Self {
            settings: files.settings,
            languages: files.languages,
            snippets: files.snippets,
            dir: files.dir,
            env_level: files.env_level,
            reloads: Reloads::default(),
            watcher: None,
            theme_seq: 0,
        }
    }
}

/// A project waiting for the activation token asked for it, until
/// `deadline`, to open `how` it was picked.
#[derive(Debug)]
pub(super) struct Launch {
    pub(super) root: PathBuf,
    pub(super) how: ProjectOpen,
    pub(super) token: TokenId,
    pub(super) deadline: Instant,
    pub(super) shown: Guard,
}

/// Crash recovery, the session file, the config and the project this
/// Glyph is in.
#[derive(Debug)]
pub(super) struct SessionDomain {
    pub(super) recovery: Recovery,
    /// What the last scan found, for the answer to the offer.
    found: Vec<Recovered>,
    /// A scan result waiting for the start-up file's open result.
    held_offer: Option<Vec<Recovered>>,
    /// The file named on the command line is still being read.
    pub(super) opening: bool,
    pub(super) saver: Saver,
    /// The session write taken at quit, run once the event loop is gone.
    pub(super) quit_write: Option<SessionWrite>,
    /// Answers the starts that join this Glyph; dropped, its socket goes.
    #[allow(dead_code)]
    pub(super) instance: Option<instance::Listening>,
    /// A Glyph to start, or a switch to claim, once the compositor's
    /// token arrives.
    pub(super) launch: Option<Launch>,
    /// A switch to another project waiting to happen.
    pub(super) switch: Switch,
    pub(super) config: ConfigState,
}

impl SessionDomain {
    pub(super) fn new(
        config: ConfigState,
        recovery: Option<Arc<Shared>>,
        files: Option<session::Files>,
        instance: Option<instance::Listening>,
        opening: bool,
    ) -> Self {
        Self {
            recovery: Recovery::new(recovery),
            found: Vec::new(),
            held_offer: None,
            opening,
            saver: Saver::new(files),
            quit_write: None,
            instance,
            launch: None,
            switch: Switch::default(),
            config,
        }
    }

    /// Looks for crashed sessions' documents on a worker.
    pub(super) fn scan_recovery(&mut self, ctx: &mut Ctx<'_>, manual: bool) {
        let Some(shared) = self.recovery.shared() else {
            if manual {
                ctx.editor.offer_recovery(&[]);
            }
            return;
        };
        let root = shared.root().to_path_buf();
        let own = shared.name().to_owned();
        let target = shared.target().map(str::to_owned);
        let started = ctx.workers.blocking(
            move || {
                Outcome::Session(SessionOutcome::Scanned {
                    manual,
                    found: recovery::scan_on(&root, &own, target.as_deref()),
                })
            },
            move |_| {
                Outcome::Session(SessionOutcome::Scanned {
                    manual,
                    found: Vec::new(),
                })
            },
        );
        if let Err(message) = started {
            warn!("{message}");
        }
    }

    fn offer(&mut self, ctx: &mut Ctx<'_>, found: Vec<Recovered>) {
        let names: Vec<String> = found.iter().map(Recovered::name).collect();
        if !found.is_empty() {
            info!("{} unsaved documents from a crash", found.len());
        }
        self.found = found;
        ctx.editor.offer_recovery(&names);
    }

    /// The answer to the offer: restore on a worker, or remove the files.
    fn recover(&mut self, ctx: &mut Ctx<'_>, restore: bool, undo: Option<Arc<UndoFiles>>) {
        let found = std::mem::take(&mut self.found);
        if found.is_empty() {
            return;
        }
        if !restore {
            info!("discarding {} recovered documents", found.len());
            let files: Vec<PathBuf> = found.into_iter().map(|r| r.file).collect();
            let started = workers::detached(move || {
                if let Err(err) = recovery::retire(&files) {
                    warn!("cannot remove recovery files: {err}");
                }
            });
            if let Err(message) = started {
                warn!("{message}");
            }
            return;
        }
        let open: BTreeMap<PathBuf, OpenDoc> = found
            .iter()
            .filter_map(|recovered| {
                let path = recovered.header.path.clone()?;
                let id = ctx.editor.document_at(&path)?;
                let doc = ctx.editor.document(id).ok()?;
                let open = OpenDoc {
                    id,
                    version: doc.version(),
                    text: doc.text().clone(),
                };
                Some((path, open))
            })
            .collect();
        let backend = ctx.backend.clone();
        let started = ctx.workers.blocking_held(
            ctx.loader.start("restoring documents"),
            move || {
                Outcome::Session(SessionOutcome::Restored(recovery::restore_in(
                    &backend,
                    undo.as_deref(),
                    found,
                    &open,
                )))
            },
            |message| {
                Outcome::Session(SessionOutcome::Restored(Restored {
                    failures: vec![format!("cannot restore: {message}")],
                    ..Restored::default()
                }))
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            ctx.editor.set_message(message);
        }
    }

    /// Writes the session on a worker when its time has come.
    pub(super) fn write_session(&mut self, ctx: &mut Ctx<'_>, now: Instant) {
        let Some(job) = self.saver.start(ctx.editor, now) else {
            return;
        };
        let started = ctx.workers.blocking(
            move || {
                Outcome::Session(SessionOutcome::SessionWritten(
                    job.run().map_err(|err| err.to_string()),
                ))
            },
            |message| Outcome::Session(SessionOutcome::SessionWritten(Err(message))),
        );
        if let Err(message) = started
            && let Some(message) = self.saver.finish(Err(message))
        {
            ctx.editor.set_message(message);
        }
    }

    /// Starts the writer when its time has come.
    pub(super) fn write_recovery(&mut self, ctx: &mut Ctx<'_>, now: Instant) {
        if self.recovery.deadline().is_none_or(|at| at > now) {
            return;
        }
        let Some(job) = self.recovery.start() else {
            return;
        };
        let unstarted = job.clone();
        let panicked = job.clone();
        let started = ctx.workers.blocking(
            move || Outcome::Session(SessionOutcome::RecoveryWritten(job.run())),
            move |message| {
                Outcome::Session(SessionOutcome::RecoveryWritten(panicked.failed(&message)))
            },
        );
        if let Err(message) = started
            && let Some(message) = self.recovery.finish(unstarted.failed(&message))
        {
            ctx.editor.set_message(message);
        }
    }

    /// Watches the config dir, unless there is none.
    pub(super) fn watch_config(&mut self, ctx: &mut Ctx<'_>) {
        let Some(dir) = self.config.dir.clone() else {
            return;
        };
        let spawner = ctx.workers.spawner();
        let sink: watch::Sink<ConfigKey> = Arc::new(move |changed| {
            spawner.deliver(Outcome::Session(SessionOutcome::ConfigWatched(changed)));
        });
        match Watcher::start(sink) {
            Ok((watcher, task)) => {
                ctx.workers.spawn(
                    async move {
                        task.await;
                        Outcome::Session(SessionOutcome::ConfigWatched(Changed::Stopped))
                    },
                    |_| Outcome::Session(SessionOutcome::ConfigWatched(Changed::Stopped)),
                );
                watcher.watch(ConfigKey(dir.clone()), config_watch::spec(&dir));
                self.config.watcher = Some(watcher);
            }
            Err(err) => warn!("cannot watch the config dir, use :config-reload: {err}"),
        }
    }

    /// A config file changed; a new `themes` or `snippets` dir is watched
    /// too.
    fn config_watched(&mut self, ctx: &mut Ctx<'_>, changed: Changed<ConfigKey>) {
        match changed {
            Changed::Paths(key, paths) => {
                let inner = config_watch::WATCHED_DIRS.map(|name| key.0.join(name));
                if inner.iter().any(|dir| paths.contains(dir))
                    && let Some(watcher) = &self.config.watcher
                {
                    let spec = config_watch::spec(&key.0);
                    watcher.watch(key, spec);
                }
                self.reload_config(ctx, false);
            }
            Changed::Overflow => self.reload_config(ctx, false),
            Changed::Stopped => {
                if self.config.watcher.take().is_some() {
                    warn!("config files are no longer watched, use :config-reload");
                }
            }
        }
    }

    /// Reads the config files again on a worker; `asked` by a command.
    fn reload_config(&mut self, ctx: &mut Ctx<'_>, asked: bool) {
        if self.config.dir.is_none() {
            if asked {
                ctx.editor.set_message("no config dir, nothing to reload");
            }
            return;
        }
        if let Some(asked) = self.config.reloads.request(asked) {
            self.start_reload(ctx, asked);
        }
    }

    fn start_reload(&mut self, ctx: &mut Ctx<'_>, asked: bool) {
        let mut next = Some(asked);
        while let Some(asked) = next.take() {
            self.config.theme_seq += 1;
            let dir = self.config.dir.clone();
            let previous = self.config.settings.clone();
            let languages = self.config.languages.clone();
            let snippets = self.config.snippets.clone();
            let started = ctx.workers.blocking(
                move || {
                    let read =
                        config_files::read_all(dir.as_deref(), &previous, &languages, &snippets);
                    Outcome::Session(SessionOutcome::ConfigRead {
                        asked,
                        read: Ok(Box::new(read)),
                    })
                },
                move |message| {
                    Outcome::Session(SessionOutcome::ConfigRead {
                        asked,
                        read: Err(message),
                    })
                },
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.config.reloads.finished();
                }
            }
        }
    }

    /// Reads the theme `name` on a worker for `:theme`.
    pub(super) fn switch_theme(&mut self, ctx: &mut Ctx<'_>, name: String) {
        self.config.theme_seq += 1;
        let seq = self.config.theme_seq;
        let dir = self.config.dir.clone();
        let job_name = name.clone();
        let started = ctx.workers.blocking(
            move || {
                let result = config_files::switch_theme(dir.as_deref(), &job_name).map(Box::new);
                Outcome::Ui(UiOutcome::ThemeRead {
                    seq,
                    name: job_name,
                    result,
                })
            },
            move |message| {
                Outcome::Ui(UiOutcome::ThemeRead {
                    seq,
                    name,
                    result: Err(vec![message]),
                })
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            ctx.editor.set_message(message);
        }
    }
}

impl App {
    pub(super) fn session_request(&mut self, request: SessionRequest) {
        match request {
            SessionRequest::OpenProject { project, how } => {
                let how = if self.backend.is_remote() && !project.is_remote() {
                    ProjectOpen::NewWindow
                } else {
                    how
                };
                self.open_project(project, how);
            }
            SessionRequest::ScanRecovery => domain!(self.session.scan_recovery(true)),
            SessionRequest::ReloadConfig => domain!(self.session.reload_config(true)),
            SessionRequest::Setting { key, change } => self.setting(&key, change),
            SessionRequest::Recover { restore } => {
                let undo = self.undo_files();
                domain!(self.session.recover(restore, undo));
            }
        }
    }

    pub(super) fn session_finished(&mut self, outcome: SessionOutcome) {
        match outcome {
            SessionOutcome::RecoveryWritten(done) => {
                if let Some(message) = self.session.recovery.finish(done) {
                    self.editor.set_message(message);
                    self.redraw_soon();
                }
            }
            SessionOutcome::Scanned { manual, found } => {
                if !manual && self.waiting_opens() {
                    self.session.held_offer = Some(found).filter(|found| !found.is_empty());
                } else if manual || !found.is_empty() {
                    domain!(self.session.offer(found));
                }
                self.redraw_soon();
            }
            SessionOutcome::Restored(restored) => {
                self.restored(restored);
                self.redraw_soon();
            }
            SessionOutcome::SessionWritten(result) => {
                if let Some(message) = self.session.saver.finish(result) {
                    self.editor.set_message(message);
                    self.redraw_soon();
                }
            }
            SessionOutcome::ConfigRead { asked, read } => self.config_read(asked, read),
            SessionOutcome::ConfigWatched(changed) => domain!(self.session.config_watched(changed)),
            SessionOutcome::Joined(joined) => self.joined(joined),
            SessionOutcome::Show(show) => self.show_asked(show),
            SessionOutcome::Stop(stop) => self.stop_asked(stop),
            SessionOutcome::Watch(stream) => domain!(self.agent.watched(stream)),
            SessionOutcome::Claimed { root, claim } => self.claimed(&root, claim),
        }
    }

    /// Makes the recovery offer held for the start-up opens once they are
    /// answered.
    pub(super) fn release_offer(&mut self) {
        if !self.waiting_opens()
            && let Some(found) = self.session.held_offer.take()
        {
            domain!(self.session.offer(found));
        }
    }

    /// Whether the start-up file or restored files are still being read.
    fn waiting_opens(&self) -> bool {
        self.session.opening || self.editor.is_restoring()
    }

    /// Opens the restored documents; their files go once this session
    /// wrote them.
    fn restored(&mut self, restored: Restored) {
        let mut notes = restored.failures;
        let mut retire = restored.saved_files;
        let mut count = 0;
        for item in restored.items {
            let name = item.path.as_deref().map_or_else(
                || "[scratch]".to_owned(),
                |path| {
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                },
            );
            let mut document = None;
            let mut failed = None;
            for (n, step) in item.steps.iter().enumerate() {
                let rebased = match item.open {
                    Some((id, version)) if n == 0 && !self.editor.is_current(id, version) => self
                        .editor
                        .document(id)
                        .ok()
                        .map(|doc| file_io::diff(doc.text(), &step.text)),
                    _ => None,
                };
                let changes = rebased.as_ref().unwrap_or(&step.changes);
                match self.editor.restore(
                    item.path.clone(),
                    item.base.clone(),
                    changes,
                    item.encoding,
                ) {
                    Ok(id) => document = Some(id),
                    Err(err) => {
                        failed = Some(err);
                        break;
                    }
                }
            }
            if let Some(err) = failed {
                warn!("cannot restore {name}: {err}");
                notes.push(format!("cannot restore {name}: {err}"));
                continue;
            }
            if let Some(id) = document {
                self.file.disk.restored(id, item.stamp);
                count += 1;
            }
            notes.extend(item.notes);
            retire.extend(item.files);
        }
        info!(
            "restored {count} documents, {} already saved",
            restored.saved
        );
        let mut parts = Vec::new();
        match count {
            0 => {}
            1 => parts.push("restored 1 document".to_owned()),
            n => parts.push(format!("restored {n} documents")),
        }
        if restored.saved > 0 {
            parts.push(format!("{} were already saved", restored.saved));
        }
        parts.extend(notes);
        if parts.is_empty() {
            parts.push("nothing to recover".to_owned());
        }
        self.editor.set_message(parts.join("; "));
        self.session.recovery.restored(retire, Instant::now());
        self.session
            .recovery
            .sync(&self.editor, Instant::now(), false);
    }

    /// Applies a config read, then starts the one waiting, which reads
    /// over what this one applied.
    fn config_read(&mut self, asked: bool, read: Result<Box<Read>, String>) {
        match read {
            Ok(read) => self.apply_read(*read, asked),
            Err(message) => {
                warn!("cannot read the config files: {message}");
                self.editor
                    .set_message(format!("cannot read the config files: {message}"));
            }
        }
        if let Some(next) = self.session.config.reloads.finished() {
            domain!(self.session.start_reload(next));
        }
        self.requests();
        self.redraw_soon();
    }

    fn apply_read(&mut self, read: Read, asked: bool) {
        let mut loaded = config_files::resolve(read, self.editor.registry(), self.editor.keymap());
        let overrides = self.session.config.settings.overrides();
        if loaded.settings.overrides() != overrides {
            loaded.settings = loaded.settings.with_overrides(overrides.clone());
            if loaded.settings.wanted_theme() != loaded.settings.config.theme {
                self.session.config.reloads.request(false);
            }
        }
        for problem in &loaded.problems {
            warn!("{problem}");
        }
        let changes = Changes::between(
            &loaded,
            &self.session.config.settings,
            self.editor.keymap(),
            &self.session.config.languages,
            &self.session.config.snippets,
        );
        let ConfigLoaded {
            settings,
            keymap,
            languages,
            snippets,
            theme_names,
            problems,
            ..
        } = loaded;
        let theme = settings.config.theme.clone();
        self.apply_config(settings);
        if changes.keymap {
            self.editor.set_keymap(keymap);
        }
        let restarted = self.apply_languages(languages);
        if changes.snippets {
            self.editor
                .set_snippets(snippets.values().flatten().cloned().collect());
            self.session.config.snippets = snippets;
        }
        self.editor.set_theme_names(theme_names);
        let mut message = config_files::reload_message(&problems, changes, &theme, asked);
        if changes != Changes::default()
            && let Some(message) = &message
        {
            info!("{message}");
        }
        if !restarted.is_empty() {
            let restarting = format!("restarting {}", restarted.join(", "));
            message = Some(match message {
                Some(message) => format!("{message}; {restarting}"),
                None => restarting,
            });
        }
        if let Some(message) = message {
            self.editor.set_message(message);
        }
    }

    /// Takes `languages` with what experiments add; the servers that
    /// restart.
    fn apply_languages(&mut self, languages: Languages) -> Vec<String> {
        let experiments = self.session.config.settings.config.experimental.clone();
        let effective = laravel::languages(&languages, &experiments);
        self.session.config.languages = languages;
        let changed = effective != *self.editor.languages();
        let restarted = domain!(self.lsp.configure(&experiments, &effective, changed));
        if changed {
            self.editor.set_languages(effective);
        }
        restarted
    }

    /// `:set`: shows or changes the setting `key` for this run.
    fn setting(&mut self, key: &str, change: SettingChange) {
        let config = &mut self.session.config.settings.config;
        config.soft_wrap = self.editor.soft_wrap();
        config.code_blocks = self.editor.code_blocks_on();
        config.picker_preview = self.editor.picker_preview_on();
        let typed = match change {
            SettingChange::Show => {
                let message = self.shown_setting(key);
                self.editor.set_message(message);
                self.redraw_soon();
                return;
            }
            SettingChange::Set(typed) => Some(typed),
            SettingChange::Reset => None,
        };
        let settings = &self.session.config.settings;
        match settings.set(key, typed.as_deref(), self.editor.theme_names()) {
            Ok(settings) if key == "theme" => {
                let name = settings.wanted_theme().to_owned();
                self.session.config.settings = settings;
                domain!(self.session.switch_theme(name));
            }
            Ok(settings) => {
                self.apply_config(settings);
                if key == "lsp.inlay-hints" {
                    self.editor.set_inlay_hints_toggled(None);
                }
                self.resize_docks(key);
                let restarted = self.apply_languages(self.session.config.languages.clone());
                let mut message = self.shown_setting(key);
                info!("setting {message}");
                if !restarted.is_empty() {
                    message = format!("{message}; restarting {}", restarted.join(", "));
                }
                self.editor.set_message(message);
            }
            Err(message) => self.editor.set_message(message),
        }
        self.redraw_soon();
    }

    fn shown_setting(&self, key: &str) -> String {
        let config = &self.session.config;
        let value = config.settings.config.value(key).unwrap_or_default();
        if key == "log-level" && config.env_level.is_some() {
            return format!("{key} {value}, but GLYPH_LOG decides");
        }
        if key == "lsp.inlay-hints" {
            return format!("{key} {}", self.editor.inlay_hints());
        }
        format!("{key} {value}")
    }

    /// Gives the dock whose size is `key` that size, also when only a
    /// drag or a command had changed it.
    fn resize_docks(&mut self, key: &str) {
        let panels = self.session.config.settings.config.panels;
        let (side, cells) = match key {
            "panels.left-size" => (DockSide::Left, panels.left_size),
            "panels.right-size" => (DockSide::Right, panels.right_size),
            "panels.bottom-size" => (DockSide::Bottom, panels.bottom_size),
            _ => return,
        };
        self.editor.resize_dock(side, cells);
    }

    /// Takes `settings` in place of the ones in use, handing on what
    /// changed.
    pub(super) fn apply_config(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.session.config.settings, settings);
        let config = self.session.config.settings.config.clone();
        if old.config != config {
            apply_settings(&mut self.editor, &config, &self.host);
            log::set_max_level(log_file::effective_level(
                self.session.config.env_level,
                config.log_level,
            ));
            self.pointer_on = config.mouse;
            self.scroll_lines = config.scroll_lines;
            self.session.saver.set_restore(config.restore_session);
            if let Some(text) = &mut self.text
                && text_settings(&old.config) != text_settings(&config)
            {
                text.set_settings(text_settings(&config));
                self.editor.set_measure(measure(text));
            }
            let ui_options = options(&config);
            if ui_options != self.ui_options {
                self.ui_options = ui_options;
                for compositor in self.compositors_mut() {
                    compositor.set_options(ui_options);
                }
            }
        }
        if old.config.colors != config.colors || old.syntax != self.session.config.settings.syntax {
            let theme = theme(&config.colors, &self.session.config.settings.syntax);
            for compositor in self.compositors_mut() {
                compositor.set_theme(theme.clone());
            }
        }
        self.editor.set_theme_name(config.theme);
    }

    /// Goes to the project `at`: this Glyph switches to it, or it opens
    /// in a new window. Its own project only closes the dashboard on a
    /// switch, and opens a linked window otherwise. A project on another
    /// ssh target, or any in a remote Glyph, starts a new Glyph there.
    fn open_project(&mut self, at: ProjectAt, how: ProjectOpen) {
        if at.is_remote() {
            match project::remote_opening(&at, &self.editor.current_project_at()) {
                project::RemoteOpening::Own => self.stay_in_own_project(how),
                project::RemoteOpening::Launch(target) => self.ssh_connect(target),
                project::RemoteOpening::Bad(err) => {
                    let label = self.editor.project_label(&at);
                    self.editor.set_message(format!("{label}: {err}"));
                }
            }
            return;
        }
        let root = at.root;
        if !root.is_dir() {
            info!("{} no longer exists", root.display());
            self.editor.project_gone(&ProjectAt::local(root));
            return;
        }
        let own = !self.backend.is_remote() && project::is_own(&root, self.editor.project_root());
        match how {
            _ if own => self.stay_in_own_project(how),
            ProjectOpen::Switch => {
                info!("switching to {} once saves are done", root.display());
                self.session.switch.pick(root);
            }
            ProjectOpen::NewWindow => {
                if self.session.launch.is_none() {
                    let label = self.editor.root_label(&root);
                    let shown = self.loader.start(format!("starting Glyph in {label}"));
                    self.ask_launch_token(root, how, shown);
                }
            }
        }
    }

    /// This Glyph's own project picked: a switch only closes the
    /// dashboard, a new window is a linked one.
    fn stay_in_own_project(&mut self, how: ProjectOpen) {
        match how {
            ProjectOpen::Switch => {
                self.session.switch.stay();
                self.session
                    .launch
                    .take_if(|launch| launch.how == ProjectOpen::Switch);
                self.editor.close_dashboard();
            }
            ProjectOpen::NewWindow => {
                self.editor.new_window();
                self.requests();
            }
        }
        self.redraw_soon();
    }

    /// Asks the shown window for a token the project's window takes the
    /// focus with, or goes on at once without a window or token support.
    pub(super) fn ask_launch_token(&mut self, root: PathBuf, how: ProjectOpen, shown: Guard) {
        match self.ask_token() {
            Some(token) => {
                self.session.launch = Some(Launch {
                    root,
                    how,
                    token,
                    deadline: Instant::now() + project::TOKEN_WAIT,
                    shown,
                });
            }
            None => self.launched(&root, how, None, shown),
        }
    }

    pub(super) fn launched(
        &mut self,
        root: &Path,
        how: ProjectOpen,
        token: Option<String>,
        shown: Guard,
    ) {
        if let Some(target) = self.remote.launch.take() {
            self.launch_ssh(root, &target, token.as_deref());
            return;
        }
        match how {
            ProjectOpen::NewWindow => self.launch(root, token.as_deref()),
            ProjectOpen::Switch => self.claim(root.to_path_buf(), token, shown),
        }
    }

    /// Starts a Glyph in `root`, or hands a window to the one running
    /// there; this one stays.
    fn launch(&mut self, root: &Path, token: Option<&str>) {
        let started = self
            .host
            .exe()
            .and_then(|exe| project::start(project::command(&exe, root, token)));
        let label = self.editor.root_label(root);
        match started {
            Ok(()) => {
                info!("started Glyph in {}", root.display());
                self.editor.set_message(format!("started Glyph in {label}"));
            }
            Err(err) => {
                warn!("cannot start Glyph in {}: {err}", root.display());
                self.editor
                    .set_message(format!("cannot start Glyph in {label}: {err}"));
            }
        }
        self.redraw_soon();
    }

    /// Goes on with a waiting switch once no save, commit or other start
    /// runs: modified documents cancel it, else the token is asked for.
    /// A quit asked meanwhile drops it.
    pub(super) fn settle_switch(&mut self) {
        if self.quitting.is_some() {
            self.session.switch.stay();
            return;
        }
        let busy = self.session.launch.is_some() || self.git.committing();
        match self
            .session
            .switch
            .settle(self.file.disk.quit_step(&self.editor, false), busy)
        {
            Next::Wait => {}
            Next::Claim(root) => {
                let label = self.editor.root_label(&root);
                let shown = self.loader.start(format!("switching to {label}"));
                self.ask_launch_token(root, ProjectOpen::Switch, shown);
            }
            Next::Cancel(message) => {
                info!("{message}");
                self.editor.set_message(message);
                self.redraw_soon();
            }
        }
    }

    /// Asks the socket of `root`'s project on a worker whether a Glyph
    /// runs there, handing it `token` if so.
    fn claim(&mut self, root: PathBuf, token: Option<String>, shown: Guard) {
        let runtime = self.host.runtime();
        let project = walk::project_root(&root);
        let wanted = root.clone();
        let failed = root.clone();
        self.session.switch.claiming(root.clone());
        let started = self.workers.blocking_held(
            shown,
            move || {
                let claim = instance::claim(runtime.as_deref(), &project, &[], token.as_deref());
                Outcome::Session(SessionOutcome::Claimed {
                    root,
                    claim: Some(claim),
                })
            },
            move |message| {
                warn!("cannot claim {}: {message}", failed.display());
                Outcome::Session(SessionOutcome::Claimed {
                    root: failed,
                    claim: None,
                })
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            self.session.switch.failed(&wanted);
            self.editor.set_message(message);
            self.redraw_soon();
        }
    }

    /// The claim for a switch answered: a Glyph running there took the
    /// window, so this one quits; else this one switches, unless another
    /// project was picked meanwhile or documents were modified.
    fn claimed(&mut self, root: &Path, claim: Option<instance::Claim>) {
        let (joined, listening) = match claim {
            None => {
                if self.session.switch.failed(root) {
                    let label = self.editor.root_label(root);
                    self.editor.set_message(format!("cannot switch to {label}"));
                    self.redraw_soon();
                }
                return;
            }
            Some(instance::Claim::Joined) => (true, None),
            Some(instance::Claim::Own(listening)) => (false, Some(listening)),
            Some(instance::Claim::Alone) => (false, None),
        };
        let step = self.file.disk.quit_step(&self.editor, false);
        let busy = self.git.committing() || self.quitting.is_some();
        match self.session.switch.claimed(root, joined, step, busy) {
            Claimed::Drop => {}
            Claimed::Quit => {
                info!("{} runs in another Glyph, quitting", root.display());
                self.quitting = Some(false);
            }
            Claimed::Switch => self.switch_to(root, listening),
            Claimed::Cancel(message) => {
                info!("{message}");
                self.editor.set_message(message);
                self.redraw_soon();
            }
        }
    }

    /// Answers on this socket from now on; who followed the project left is
    /// let go.
    pub(super) fn listen_on(&mut self, listening: Option<instance::Listening>) {
        if let Some(listening) = &listening {
            deliver(listening, &self.workers);
        }
        self.agent.is_now(listening.as_ref());
        self.session.instance = listening;
    }

    /// Makes this Glyph the one of `root`, in the focused window: the
    /// session left is written, the language servers stop, everything of
    /// it closes, and the new project's session is restored, or the
    /// dashboard shown.
    fn switch_to(&mut self, root: &Path, listening: Option<instance::Listening>) {
        info!("switching to {}", root.display());
        self.editor.show_window(self.focused).ok();
        self.sync_window();
        let project = walk::project_root(root);
        let restore = self.session.config.settings.config.restore_session;
        let files = self.session.saver.files_for(&project, restore);
        if let Some(job) = self.session.saver.switch(&self.editor, files.clone())
            && let Err(err) = job.run()
        {
            warn!("cannot save the session: {err}");
        }
        self.editor.leave_project();
        self.session.switch.switched();
        self.session.opening = false;
        self.requests();
        self.lsp.servers.stop_all(&mut self.editor);
        self.listen_on(listening);
        if let Err(err) = env::set_current_dir(root) {
            warn!("cannot change to {}: {err}", root.display());
        }
        self.editor.set_directories(root.to_path_buf(), project);
        self.retitle();
        self.editor
            .touch_project(ProjectAt::local(root.to_path_buf()), project::now());
        let (workspace, problem) = match files.as_ref().map(session::load_workspace) {
            Some(Ok(workspace)) => (workspace, None),
            Some(Err(problem)) => (None, Some(problem)),
            None => (None, None),
        };
        let restoring = workspace.is_some_and(|workspace| {
            self.editor.restore_session(workspace.active_first());
            self.editor.is_restoring()
        });
        if !restoring {
            self.editor.show_dashboard();
        }
        let label = self.editor.root_label(root);
        let message = match problem {
            Some(problem) => format!("switched to {label}; {problem}"),
            None => format!("switched to {label}"),
        };
        self.editor.set_message(message);
        self.requests();
        self.check_walk();
        self.session
            .recovery
            .sync(&self.editor, Instant::now(), false);
        self.redraw_soon();
    }
}

/// Has what comes over the socket go to the event loop.
pub(super) fn deliver(listening: &instance::Listening, workers: &Workers<Outcome>) {
    let spawner = workers.spawner();
    listening.deliver(move |arrival| {
        spawner.deliver(Outcome::Session(match arrival {
            Arrival::Joined(joined) => SessionOutcome::Joined(joined),
            Arrival::Show(show) => SessionOutcome::Show(show),
            Arrival::Stop(stop) => SessionOutcome::Stop(stop),
            Arrival::Watch(stream) => SessionOutcome::Watch(stream),
        }));
    });
}

pub(super) const fn job_kind(outcome: &SessionOutcome) -> Option<JobKind> {
    Some(match outcome {
        SessionOutcome::RecoveryWritten(_) => JobKind::RecoveryWrite,
        SessionOutcome::Scanned { .. } => JobKind::RecoveryScan,
        SessionOutcome::Restored(_) => JobKind::RecoveryRestore,
        SessionOutcome::SessionWritten(_) => JobKind::SessionWrite,
        SessionOutcome::ConfigRead { .. } => JobKind::Config,
        SessionOutcome::ConfigWatched(_)
        | SessionOutcome::Joined(_)
        | SessionOutcome::Show(_)
        | SessionOutcome::Stop(_)
        | SessionOutcome::Watch(_)
        | SessionOutcome::Claimed { .. } => return None,
    })
}

pub(crate) fn shown(request: &SessionRequest) -> Shown {
    match request {
        SessionRequest::Recover { restore: true } => label("restoring documents"),
        SessionRequest::OpenProject { .. } => Shown::Project,
        SessionRequest::Recover { restore: false }
        | SessionRequest::ScanRecovery
        | SessionRequest::ReloadConfig
        | SessionRequest::Setting { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &SessionRequest) -> Route {
    match request {
        SessionRequest::Recover { .. }
        | SessionRequest::ScanRecovery
        | SessionRequest::OpenProject { .. }
        | SessionRequest::ReloadConfig
        | SessionRequest::Setting { .. } => Route::Here,
    }
}
