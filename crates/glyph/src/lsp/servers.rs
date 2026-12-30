use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glyph_config::{LanguageServer, ServerFeature};
use glyph_core::position::Encoding;
use glyph_editor::{
    DocumentId, Editor, MessageLevel, ServerFeatures, ServerId, ServerState, ServerStatus, cleaned,
    first_line,
};
use glyph_lsp::{Event, Features, Level, Sync};
use log::{debug, info, log, warn};
use rustix::process::{Pid, Signal, kill_process_group};
use smol::channel::{self, Sender};

use super::answer::Answer;
use super::convert::{core_encoding, log_level};
use super::documents::Follow;
use super::fault::{Fault, Why, with_lines};
use super::gather::{Forward, Route};
use super::requests::{Command, Sent};
use super::roots::find_servers;
use super::task::Task;
use super::{Lsp, LspDone};
use crate::activity::{self, Group};
use crate::workers::Workers;

/// Restart delays after the first, second, … crash.
pub(super) const BACKOFF: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
];

/// Crashes counted for the limit are those within this window.
const CRASH_WINDOW: Duration = Duration::from_secs(180);

/// The process groups of the running servers and agents, for killing
/// them on quit and from the panic hook.
#[derive(Debug, Clone, Default)]
pub(crate) struct Groups(Arc<Mutex<BTreeMap<i32, Reach>>>);

/// What goes with a process that is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Group,
    /// Also what it started in groups of their own.
    Tree,
}

impl Groups {
    pub(crate) fn add(&self, pid: i32) {
        self.insert(pid, Reach::Group);
    }

    /// As `add` for a process that starts others in groups of their own.
    pub(crate) fn add_tree(&self, pid: i32) {
        self.insert(pid, Reach::Tree);
    }

    fn insert(&self, pid: i32, reach: Reach) {
        if let Ok(mut groups) = self.0.lock() {
            groups.insert(pid, reach);
        }
    }

    pub(crate) fn remove(&self, pid: i32) {
        if let Ok(mut groups) = self.0.lock() {
            groups.remove(&pid);
        }
    }

    /// `SIGKILL` to every group.
    pub(crate) fn kill_all(&self) {
        if let Ok(groups) = self.0.lock() {
            kill_each(&groups);
        }
    }

    /// As `kill_all`, but nothing when another thread holds the list, as
    /// a panic hook must not block.
    pub(crate) fn try_kill_all(&self) {
        if let Ok(groups) = self.0.try_lock() {
            kill_each(&groups);
        }
    }

    #[cfg(test)]
    pub(crate) fn pids(&self) -> Vec<i32> {
        self.0
            .lock()
            .map_or_default(|groups| groups.keys().copied().collect())
    }
}

/// What is below a process goes first: it cannot be found any more once
/// the process is gone.
fn kill_each(groups: &BTreeMap<i32, Reach>) {
    for (&pid, &reach) in groups {
        if reach == Reach::Tree {
            crate::agent::processes::kill_below(pid);
        }
        kill_group(pid);
    }
}

pub(crate) fn kill_group(pid: i32) {
    if let Some(pid) = Pid::from_raw(pid)
        && let Err(err) = kill_process_group(pid, Signal::KILL)
        && err.kind() != io::ErrorKind::NotFound
    {
        debug!("cannot kill process group {pid}: {err}");
    }
}

/// A server process: its settings and project root. Languages whose
/// settings are equal share it in one root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ServerKey {
    pub(super) command: String,
    pub(super) args: Vec<String>,
    /// The variables set in its environment, sorted by name.
    pub(super) env: Vec<(String, String)>,
    /// `initializationOptions` as JSON with object keys sorted.
    pub(super) options: Option<String>,
    pub(super) root: PathBuf,
    /// Whether the server is told completion items may be snippets.
    pub(super) snippets: bool,
}

impl ServerKey {
    pub(super) fn new(config: &LanguageServer, root: PathBuf, snippets: bool) -> Self {
        Self {
            snippets,
            command: config.command.clone(),
            args: config.args.clone(),
            env: config
                .env
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            options: config
                .initialization_options
                .as_ref()
                .map(|options| sorted_keys(options).to_string()),
            root,
        }
    }
}

impl ServerKey {
    /// No server's.
    pub(super) const fn unknown() -> Self {
        Self {
            command: String::new(),
            args: Vec::new(),
            env: Vec::new(),
            options: None,
            root: PathBuf::new(),
            snippets: false,
        }
    }

    /// The command's file name, as the loader and messages name the
    /// server.
    pub(super) fn name(&self) -> String {
        activity::name(Path::new(&self.command))
    }
}

/// The value with every object's keys in sorted order, so equal options
/// written in another order give one key.
fn sorted_keys(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            serde_json::Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), sorted_keys(&map[key])))
                    .collect(),
            )
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sorted_keys).collect())
        }
        other => other.clone(),
    }
}

/// How a server's task ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ended {
    /// After `shutdown` and `exit`.
    Clean,
    Crashed {
        reason: String,
        /// The last lines of its stderr.
        stderr: Vec<String>,
    },
    Missing,
    NotStarted(String),
}

#[derive(Debug)]
pub(super) enum State {
    Running {
        commands: Sender<Sent>,
        ready: Option<(Encoding, Sync)>,
    },
    Waiting {
        until: Instant,
    },
    Stopped,
}

#[derive(Debug)]
pub(super) struct Server {
    pub(super) id: ServerId,
    config: LanguageServer,
    /// What the running server answers, from its handshake.
    pub(super) features: ServerFeatures,
    /// The commands `workspace/executeCommand` runs there.
    pub(super) commands: Vec<String>,
    generation: u64,
    pub(super) state: State,
    /// What a stopped one is shown as.
    halt: ServerState,
    /// Counts positions so, also after it ended.
    pub(super) encoding: Option<Encoding>,
    pub(super) crashes: VecDeque<Instant>,
    pub(super) told_missing: bool,
    /// What was said of its TypeScript server since it started.
    bridge: Bridge,
}

/// What was said of the TypeScript server of a Volar that runs.
#[derive(Debug, Clone, Copy, Default)]
struct Bridge {
    none: bool,
    failed: bool,
}

/// The root of each marker list the language's servers name, `None` for
/// a list no directory matches.
/// Why a server ended unasked: its exit, after the write that failed
/// unless the write broke only because the server had already exited.
pub(super) fn crash_reason(
    write: Option<&io::Error>,
    status: Option<io::Result<ExitStatus>>,
) -> String {
    let exited = matches!(status, Some(Ok(_)));
    let status = match status {
        Some(Ok(status)) => status.to_string(),
        Some(Err(err)) => err.to_string(),
        None => "did not exit".to_owned(),
    };
    match write {
        Some(err) if !(exited && err.kind() == io::ErrorKind::BrokenPipe) => {
            format!("cannot write to the server: {err}; {status}")
        }
        _ => status,
    }
}

fn server_features(features: &Features, command: &str) -> ServerFeatures {
    ServerFeatures {
        server: command.to_owned(),
        hover: features.hover,
        definition: features.definition,
        declaration: features.declaration,
        type_definition: features.type_definition,
        implementation: features.implementation,
        references: features.references,
        rename: features.rename.map(|rename| rename.prepare),
        code_action: features.code_action.is_some(),
        formatting: features.formatting,
        range_formatting: features.range_formatting,
        document_symbols: features.document_symbols,
        workspace_symbols: features.workspace_symbols,
        document_colors: features.document_colors,
        semantic_tokens: features.semantic_tokens.is_some(),
        inlay_hints: features.inlay_hints,
        code_lens: features.code_lens.is_some(),
        call_hierarchy: features.call_hierarchy,
        type_hierarchy: features.type_hierarchy,
        completion: features
            .completion
            .as_ref()
            .map(|completion| completion.triggers.clone()),
        resolve: features
            .completion
            .as_ref()
            .is_some_and(|completion| completion.resolve),
        signature: features
            .signature
            .as_ref()
            .map(|signature| (signature.triggers.clone(), signature.retriggers.clone())),
    }
}

impl Lsp {
    pub(super) fn current(&self, key: &ServerKey, generation: u64) -> bool {
        self.servers
            .get(key)
            .is_some_and(|server| server.generation == generation)
    }

    /// Starts the key's server if there is none, or opens the documents
    /// waiting for it when it is ready.
    pub(super) fn serve<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        config: LanguageServer,
        starting: &Group,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        match self.servers.get(key).map(|server| &server.state) {
            None => {
                self.next_server += 1;
                self.servers.insert(
                    key.clone(),
                    Server {
                        id: ServerId(self.next_server),
                        config,
                        features: ServerFeatures::default(),
                        commands: Vec::new(),
                        generation: 0,
                        state: State::Stopped,
                        halt: ServerState::Stopped { crashes: 0 },
                        encoding: None,
                        crashes: VecDeque::new(),
                        told_missing: false,
                        bridge: Bridge::default(),
                    },
                );
                self.start(editor, workers, key, starting);
            }
            Some(State::Running {
                ready: Some(ready), ..
            }) => {
                let ready = *ready;
                self.open_waiting(editor, key, ready);
            }
            Some(_) => {}
        }
    }

    pub(super) fn start<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        starting: &Group,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        self.forget_documents(editor, key);
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        self.next_generation += 1;
        server.generation = self.next_generation;
        server.halt = ServerState::Stopped { crashes: 0 };
        server.bridge = Bridge::default();
        self.stale = true;
        let (commands, received) = channel::unbounded();
        server.state = State::Running {
            commands,
            ready: None,
        };
        let task = Task {
            key: key.clone(),
            generation: server.generation,
            config: server.config.clone(),
            commands: received,
            events: workers.spawner(),
            groups: self.groups.clone(),
            loader: self.loader.clone(),
            server: server.id,
            starting: Some(starting.part(key.name())),
        };
        let (key, generation) = (key.clone(), server.generation);
        info!(
            "starting {} for {}",
            server.config.command,
            key.root.display()
        );
        workers.spawn(task.run(), move |message| {
            T::from(LspDone::Ended {
                key,
                generation,
                ended: Ended::Crashed {
                    reason: format!("panicked: {message}"),
                    stderr: Vec::new(),
                },
            })
        });
    }

    /// Starts the servers of `keys` again; their commands.
    pub(super) fn restarted<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        keys: &[ServerKey],
    ) -> Vec<String>
    where
        T: From<LspDone> + Send + 'static,
    {
        let starting = self.loader.group(activity::starting);
        let _together = starting.hold();
        keys.iter()
            .filter_map(|key| self.start_again(editor, workers, key, &starting))
            .collect()
    }

    /// Stops the servers of `keys`, which take options from their roots,
    /// and finds the servers of their documents again with the options
    /// asked anew; their commands.
    pub(super) fn find_options_again<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        keys: &[ServerKey],
    ) -> Vec<String>
    where
        T: From<LspDone> + Send + 'static,
    {
        if keys.is_empty() {
            return Vec::new();
        }
        if let Some(hook) = &self.root_options.0 {
            for key in keys {
                hook.forget(&key.root);
            }
        }
        let ids: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| keys.iter().any(|key| doc.attached(key).is_some()))
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            let language = self
                .documents
                .get(&id)
                .and_then(|doc| editor.languages().iter().find(|l| l.name == doc.language))
                .cloned();
            self.close_everywhere(editor, id);
            let Some(doc) = self.documents.remove(&id) else {
                continue;
            };
            if let Some(language) = language {
                find_servers(workers, id, doc.path, language, self.root_options.clone());
            }
        }
        let mut commands = Vec::new();
        for key in keys {
            if let Some(server) = self.servers.get(key) {
                commands.push(server.config.command.clone());
            }
            self.stop(editor, key);
        }
        self.stale = true;
        commands
    }

    /// Stops the server if it runs and starts it with its crash count
    /// reset; its command, `None` for an unknown server.
    fn start_again<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        starting: &Group,
    ) -> Option<String>
    where
        T: From<LspDone> + Send + 'static,
    {
        let server = self.servers.get_mut(key)?;
        if let State::Running { commands, .. } = &server.state {
            commands.try_send(Command::Shutdown.into()).ok();
        }
        server.crashes.clear();
        server.told_missing = false;
        let command = server.config.command.clone();
        self.start(editor, workers, key, starting);
        Some(command)
    }

    /// Shuts the server down for good and forgets its documents.
    pub(super) fn stop(&mut self, editor: &mut Editor, key: &ServerKey) {
        let Some(server) = self.servers.remove(key) else {
            return;
        };
        if let State::Running { commands, .. } = &server.state {
            commands.try_send(Command::Shutdown.into()).ok();
        }
        info!(
            "stopping {} for {}, no document uses it any more",
            server.config.command,
            key.root.display()
        );
        self.forget_documents(editor, key);
    }

    pub(super) fn event(&mut self, editor: &mut Editor, key: &ServerKey, event: Event) {
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        let command = server.config.command.clone();
        match event {
            Event::Ready {
                encoding,
                sync,
                server: name,
                features,
            } => {
                server.features = server_features(&features, &command);
                server.commands.clone_from(&features.commands);
                let ready = (core_encoding(encoding), sync);
                server.encoding = Some(ready.0);
                self.stale = true;
                if let State::Running { ready: slot, .. } = &mut server.state {
                    *slot = Some(ready);
                }
                info!(
                    "{} ready for {}, positions in {}",
                    name.as_deref().unwrap_or(&command),
                    key.root.display(),
                    encoding.name()
                );
                if !self.quitting {
                    self.open_waiting(editor, key, ready);
                    self.dispatch_forwards(editor);
                }
            }
            Event::TsserverRequest { id, command, args } => {
                self.forwards.push(Forward {
                    volar: key.clone(),
                    id,
                    request: Some((command, args)),
                    ts: None,
                });
                self.dispatch_forwards(editor);
            }
            Event::Diagnostics {
                uri,
                version,
                items,
                ..
            } => self.diagnostics(editor, key, &uri, version, &items),
            Event::SemanticTokensRefresh => {
                self.refresh(key, ServerFeature::SemanticTokens, |id| {
                    editor.refresh_semantic_tokens(id);
                });
            }
            Event::InlayHintsRefresh => {
                self.refresh(key, ServerFeature::InlayHints, |id| {
                    editor.refresh_inlay_hints(id);
                });
            }
            Event::CodeLensesRefresh => {
                self.refresh(key, ServerFeature::CodeLens, |id| {
                    editor.refresh_code_lenses(id);
                });
            }
            Event::Log { level, text } => {
                log!(target: "glyph::lsp", log_level(level), "{command}: {text}");
                Self::said(editor, key, level, &text, false);
            }
            Event::Message { level, text } => {
                log!(target: "glyph::lsp", log_level(level), "{command}: {text}");
                Self::said(editor, key, level, &text, true);
            }
            Event::ApplyEdit { id, edit } => {
                let generation = server.generation;
                match self.editor_edit(editor, key, edit) {
                    Ok(mut edit) => {
                        edit.token = Some(self.follow(Follow {
                            key: key.clone(),
                            generation,
                            apply: Some(id),
                            command: None,
                        }));
                        editor.apply_edit(edit);
                    }
                    Err(message) => {
                        editor.set_message(message.clone());
                        self.send(
                            key,
                            Command::AnswerApplyEdit {
                                id,
                                result: Err(message),
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// After a server ended: the requests waiting for it go on without
    /// it, and Volar's requests sent to it are answered with nothing.
    pub(super) fn drop_server<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let routes: Vec<Route> = self.gathers.keys().copied().collect();
        for route in routes {
            let Some(gather) = self.gathers.get_mut(&route) else {
                continue;
            };
            let (seq, document) = (gather.seq, gather.document);
            let mut changed = false;
            for (server, answer) in gather.servers.iter().zip(&mut gather.answers) {
                if server == key && answer.is_none() {
                    let kind = route.kind();
                    let fault = Fault::new(kind.what(), Why::Ended);
                    *answer = Some((0, Answer::failed(kind, document, seq, fault)));
                    changed = true;
                }
            }
            if changed {
                self.settle(editor, workers, route);
            }
        }
        let forwards = std::mem::take(&mut self.forwards);
        for forward in forwards {
            if forward.volar == *key {
                continue;
            }
            if forward.ts.as_ref() == Some(key) {
                self.bridge_ended(key, &forward.volar);
                self.send(
                    &forward.volar,
                    Command::TsserverResponse {
                        id: forward.id,
                        body: None,
                    },
                );
                continue;
            }
            self.forwards.push(forward);
        }
        self.dispatch_forwards(editor);
    }

    pub(super) fn ended(&mut self, editor: &mut Editor, key: &ServerKey, ended: &Ended) {
        if let Some(op) = self.renames.as_ref().map(|wait| wait.op) {
            self.renamed(editor, key, op, Ok(None));
        }
        self.forget_documents(editor, key);
        let quitting = self.quitting;
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        let command = server.config.command.clone();
        let name = key.name();
        let was_running = matches!(server.state, State::Running { .. });
        server.state = State::Stopped;
        self.stale = true;
        if quitting || !was_running {
            return;
        }
        match ended {
            Ended::Clean => info!("{command} exited"),
            Ended::Missing => {
                if !server.told_missing {
                    server.told_missing = true;
                    warn!("{command} not found");
                }
                server.halt = ServerState::Missing;
                editor.note_server_message(&name, &key.root, MessageLevel::Error, "not found");
                editor.say_of_server(format!("{command} not found"));
            }
            Ended::Crashed { .. } | Ended::NotStarted(_) => {
                let (what, stderr) = match ended {
                    Ended::Crashed { reason, stderr } => {
                        (format!("crashed ({reason})"), stderr.as_slice())
                    }
                    Ended::NotStarted(reason) => (format!("failed to start: {reason}"), &[][..]),
                    Ended::Clean | Ended::Missing => return,
                };
                let now = Instant::now();
                server.crashes.push_back(now);
                while server
                    .crashes
                    .front()
                    .is_some_and(|&at| now.duration_since(at) > CRASH_WINDOW)
                {
                    server.crashes.pop_front();
                }
                let (text, said) = if let Some(&delay) = BACKOFF.get(server.crashes.len() - 1) {
                    server.state = State::Waiting { until: now + delay };
                    let text = format!("{what}, starting again in {} s", delay.as_secs());
                    (text.clone(), text)
                } else {
                    let crashes = BACKOFF.len();
                    server.halt = ServerState::Stopped { crashes };
                    let said = format!("stopped after {crashes} crashes");
                    (format!("{what}, {said}"), said)
                };
                warn!("{name} {text}");
                let text = with_lines(&text, stderr);
                editor.note_server_message(&name, &key.root, MessageLevel::Error, &text);
                editor.say_of_server(format!("{name} {said}"));
            }
        }
    }

    /// A server as the editor shows it.
    pub(super) fn status(&self, key: &ServerKey) -> Option<ServerStatus> {
        let server = self.servers.get(key)?;
        Some(ServerStatus {
            command: key.command.clone(),
            name: key.name(),
            root: key.root.clone(),
            state: match &server.state {
                State::Running { ready: Some(_), .. } => ServerState::Running,
                State::Running { ready: None, .. } => ServerState::Starting {
                    again: !server.crashes.is_empty(),
                },
                State::Waiting { until } => ServerState::Crashed { until: *until },
                State::Stopped => server.halt.clone(),
            },
        })
    }

    /// Tells the editor the servers' states when one changed.
    pub(super) fn tell(&mut self, editor: &mut Editor) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        for (&id, doc) in &self.documents {
            let states = doc
                .servers
                .iter()
                .filter_map(|attached| self.status(&attached.key))
                .collect();
            editor.set_server_states(id, states);
        }
        let all = self
            .servers
            .keys()
            .filter_map(|key| self.status(key))
            .collect();
        editor.set_servers(all);
    }

    /// The server refused `initialize`.
    pub(super) fn refused(
        &mut self,
        editor: &mut Editor,
        key: &ServerKey,
        reason: String,
        stderr: &[String],
    ) {
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        let name = key.name();
        warn!("{name} failed to start: {reason}");
        if let State::Running { commands, .. } = &server.state {
            commands.try_send(Command::Shutdown.into()).ok();
        }
        let text = with_lines(&format!("failed to start: {reason}"), stderr);
        editor.note_server_message(&name, &key.root, MessageLevel::Error, &text);
        server.state = State::Stopped;
        server.halt = ServerState::Failed(reason);
        self.stale = true;
        if let Some(why) = self.status(key).and_then(|s| s.why_not(Instant::now())) {
            editor.say_of_server(why);
        }
        self.forget_documents(editor, key);
    }

    /// What a server said with `showMessage`, or told the log.
    fn said(editor: &mut Editor, key: &ServerKey, level: Level, text: &str, shown: bool) {
        let name = key.name();
        let level = match level {
            Level::Error => MessageLevel::Error,
            Level::Warn => MessageLevel::Warning,
            Level::Info => MessageLevel::Info,
            Level::Debug if shown => MessageLevel::Log,
            Level::Debug => return,
        };
        let id = editor.note_server_message(&name, &key.root, level, text);
        if !shown || level == MessageLevel::Log {
            return;
        }
        if level == MessageLevel::Error {
            editor.mark_server_message(id);
        }
        let text = cleaned(text);
        let line = first_line(&text);
        if !line.is_empty() {
            editor.say_of_server(format!("{name}: {line}"));
        }
    }

    /// Volar asked for a TypeScript server and has none, said once per
    /// its start.
    pub(super) fn no_bridge(&mut self, editor: &mut Editor, volar: &ServerKey) {
        if self.quitting {
            return;
        }
        let name = volar.name();
        let text = "no TypeScript server, script features are off";
        self.unhelped(volar, &format!("{name} has {text}"));
        let Some(server) = self.servers.get_mut(volar) else {
            return;
        };
        if std::mem::replace(&mut server.bridge.none, true) {
            return;
        }
        warn!("{name} has {text}");
        let id = editor.note_server_message(&name, &volar.root, MessageLevel::Error, text);
        editor.mark_server_message(id);
        editor.say_of_server(format!("{name} has {text}"));
    }

    /// The TypeScript server could not answer Volar; kept each time, said
    /// once per Volar's start.
    pub(super) fn bridge_failed(
        &mut self,
        editor: &mut Editor,
        ts: &ServerKey,
        volar: &ServerKey,
        why: &str,
    ) {
        let (name, asker) = (ts.name(), volar.name());
        warn!(target: "glyph::lsp", "{name} cannot answer {asker}: {why}");
        let text = format!("cannot answer {asker}: {why}");
        let id = editor.note_server_message(&name, &ts.root, MessageLevel::Error, &text);
        let text = cleaned(&text);
        let said = format!("{name} {}", first_line(&text));
        self.unhelped(volar, &said);
        let Some(server) = self.servers.get_mut(volar) else {
            return;
        };
        if std::mem::replace(&mut server.bridge.failed, true) {
            return;
        }
        editor.mark_server_message(id);
        editor.say_of_server(said);
    }

    /// The TypeScript server ended before answering Volar.
    pub(super) fn bridge_ended(&mut self, ts: &ServerKey, volar: &ServerKey) {
        self.unhelped(volar, &format!("{} ended before answering", ts.name()));
    }

    /// Volar got no help with what it is asked now: `why` is said in
    /// place of nothing found.
    fn unhelped(&mut self, volar: &ServerKey, why: &str) {
        for gather in self.gathers.values_mut() {
            let waits = gather
                .servers
                .iter()
                .zip(&gather.answers)
                .any(|(server, answer)| server == volar && answer.is_none());
            if waits {
                gather.unhelped.get_or_insert_with(|| why.to_owned());
            }
        }
    }
}
