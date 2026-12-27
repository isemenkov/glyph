use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Instant, SystemTime};
use std::{env, fs, io};

use glyph_editor::{
    DocumentId, Editor, FileRequest, PickerId, Place, PreviewFile, ProjectAt, UndoSnapshot, hex,
};
use log::{debug, info, warn};

use super::ssh::Route;
use super::{App, Ctx, Then};
use crate::activity::{self, Group, Guard, Handle, Loader, Shown, opening};
use crate::files::disk::{self, Checked, Checking, Disk, SaveDone, SaveJob, Scope};
use crate::files::file::{self as file_io, Loaded, ReadAs, SaveError};
use crate::files::file_op::{self, FileOpDone, FileOpJob};
use crate::files::follow::{FileKey, Followed};
use crate::files::list_dir::{self, DirListed, ListDir};
use crate::files::preview::{PreviewAnswer, PreviewDone, PreviewJob, PreviewWork};
use crate::files::watch::{Changed, Sink, Watcher};
use crate::find::Latest;
use crate::git::Runner;
use crate::lsp::Groups;
use crate::outcome::{FileOutcome, Outcome, RereadDone};
use crate::profile::JobKind;
use crate::undo::UndoFiles;
use crate::{paths, project, workers};

/// What waits for the saves running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SaveWait {
    #[default]
    Nothing,
    Quit,
    Switch,
}

impl SaveWait {
    fn label(self, name: &str) -> String {
        match self {
            Self::Nothing => format!("saving {name}"),
            Self::Quit => format!("quitting once {name} is saved"),
            Self::Switch => format!("switching once {name} is saved"),
        }
    }
}

/// The saves running by document, with the file's name and what says so.
#[derive(Debug, Default)]
struct Saves {
    wait: SaveWait,
    running: BTreeMap<DocumentId, (String, Handle)>,
}

/// The files open on disk, their saves, previews and file operations.
#[derive(Debug)]
pub(super) struct FileDomain {
    pub(super) disk: Disk,
    checking: Checking,
    followed: Followed,
    saves: Saves,
    previewer: Latest<PreviewJob>,
    /// The picker of the newest preview asked for, and its generation,
    /// 0 once that picker is gone; a running parse for another one stops.
    preview_stop: (Option<PickerId>, Arc<AtomicU64>),
    /// Runs git for the previews of changes and commits.
    runner: Runner,
    /// The files of a restored session, shown as one activity.
    restoring: Group,
    /// The batch of file operations the editor waits for, and what shows
    /// meanwhile.
    batch: Option<(u64, Guard)>,
    /// The undo histories kept between runs; `None` without a state dir.
    pub(super) undo: Option<Arc<UndoFiles>>,
    /// A failed write of them was told.
    undo_told: bool,
}

impl FileDomain {
    /// With the `host` of a remote Glyph.
    pub(super) fn new(
        groups: &Groups,
        loader: &Loader,
        host: Option<String>,
        undo: Option<Arc<UndoFiles>>,
    ) -> Self {
        Self {
            disk: Disk::default(),
            checking: Checking::default(),
            followed: Followed::default(),
            saves: Saves::default(),
            previewer: Latest::default(),
            preview_stop: (None, Arc::new(AtomicU64::new(0))),
            runner: Runner::new(groups.clone()),
            restoring: loader.group(activity::restored(host)),
            batch: None,
            undo,
            undo_told: false,
        }
    }

    /// Removes undo histories no longer kept, on a worker.
    pub(super) fn sweep_undo(&self) {
        let Some(undo) = self.undo.clone() else {
            return;
        };
        if let Err(message) = workers::detached(move || undo.sweep(SystemTime::now())) {
            warn!("{message}");
        }
    }

    /// Keeps a document's undo history on a worker.
    fn keep_undo(&mut self, ctx: &mut Ctx<'_>, snapshot: UndoSnapshot) {
        let Some(undo) = self.undo.clone() else {
            return;
        };
        undo.keep(snapshot);
        let started = ctx.workers.blocking(
            move || Outcome::File(FileOutcome::UndoKept(undo.write())),
            |message| Outcome::File(FileOutcome::UndoKept(Err(io::Error::other(message)))),
        );
        if let Err(message) = started {
            self.undo_kept(ctx, Err(io::Error::other(message)));
        }
    }

    /// Tells the first failure to keep an undo history.
    fn undo_kept(&mut self, ctx: &mut Ctx<'_>, result: io::Result<()>) {
        let Err(err) = result else {
            return;
        };
        let message = format!("cannot keep the undo history: {err}");
        warn!("{message}");
        if !std::mem::replace(&mut self.undo_told, true) {
            ctx.editor.set_message(message);
            ctx.then(Then::Redraw);
        }
    }

    /// What waits for the saves running says so in their place.
    pub(super) fn say_saves(&mut self, wait: SaveWait) {
        if std::mem::replace(&mut self.saves.wait, wait) != wait {
            for (name, says) in self.saves.running.values() {
                says.progress(wait.label(name));
            }
        }
    }

    /// Starts and ends what shows while the editor waits for a batch of
    /// file operations.
    pub(super) fn follow(&mut self, ctx: &mut Ctx<'_>) {
        let batch = ctx.editor.file_ops_label();
        self.batch
            .take_if(|(op, _)| batch.as_ref().is_none_or(|(now, _)| now != op));
        if self.batch.is_none() {
            self.batch = batch.map(|(op, label)| (op, ctx.loader.start(label)));
        }
    }

    /// Stops the preview parse once its picker is gone.
    pub(super) fn stop_closed(&mut self, editor: &Editor) {
        let open = editor.overlay_ids();
        if self
            .preview_stop
            .0
            .is_some_and(|picker| !open.contains(&picker))
        {
            self.preview_stop.0 = None;
            self.preview_stop.1.store(0, Ordering::Relaxed);
        }
    }

    /// Hands a closed file's preview to the picker and, after the job's
    /// last answer, starts the waiting one.
    fn previewed(&mut self, ctx: &mut Ctx<'_>, done: PreviewDone) {
        let taken = match done.answer {
            PreviewAnswer::File(file) => {
                ctx.editor
                    .preview_result(done.picker, done.generation, done.path, file)
            }
            PreviewAnswer::Colors(syntax) => {
                ctx.editor
                    .preview_colors(done.picker, done.generation, &done.path, syntax)
            }
        };
        if taken {
            ctx.then(Then::Redraw);
        }
        if done.last
            && let Some(next) = self.previewer.finished()
        {
            self.start_preview(ctx, next);
        }
    }

    /// Asks for a preview, stopping the parse of an older one.
    fn request_preview(
        &mut self,
        ctx: &mut Ctx<'_>,
        picker: PickerId,
        generation: u64,
        path: PathBuf,
        work: PreviewWork,
    ) {
        let root = ctx.editor.project_root().to_path_buf();
        let mut job =
            PreviewJob::new(picker, generation, path, work).within(ctx.backend.clone(), root);
        job.names = ctx.editor.language_names().clone();
        self.preview_stop.0 = Some(job.picker);
        self.preview_stop.1.store(job.generation, Ordering::Relaxed);
        if let Some(job) = self.previewer.request(job) {
            self.start_preview(ctx, job);
        }
    }

    /// As `request_preview`, for the previews git reads; others are
    /// ignored.
    fn request_git_preview(&mut self, ctx: &mut Ctx<'_>, request: FileRequest) {
        let runner = self.runner.clone();
        let (picker, generation, path, work) = match request {
            FileRequest::PreviewDiff {
                picker,
                generation,
                root,
                path,
                old,
                staged,
            } => {
                let work = PreviewWork::Diff {
                    runner,
                    root,
                    old,
                    staged,
                };
                (picker, generation, path, work)
            }
            FileRequest::PreviewCommit {
                picker,
                generation,
                root,
                path,
                blob,
                grammar,
            } => {
                let work = PreviewWork::Commit {
                    runner,
                    root,
                    blob,
                    grammar,
                };
                (picker, generation, path, work)
            }
            FileRequest::PreviewStash {
                picker,
                generation,
                root,
                id,
            } => (picker, generation, root, PreviewWork::Stash { runner, id }),
            _ => return,
        };
        self.request_preview(ctx, picker, generation, path, work);
    }

    /// Reads and parses a preview on a worker; one that cannot start lets
    /// the waiting one try. A panic after the text was sent leaves it
    /// plain.
    fn start_preview(&mut self, ctx: &mut Ctx<'_>, job: PreviewJob) {
        let mut next = Some(job);
        while let Some(job) = next.take() {
            let failed = job.clone();
            let sent = Arc::new(AtomicBool::new(!job.reads()));
            let was_sent = Arc::clone(&sent);
            let stop = Arc::clone(&self.preview_stop.1);
            let spawner = ctx.workers.spawner();
            let started = ctx.workers.blocking(
                move || {
                    let generation = job.generation;
                    let done = job.run(
                        |text| {
                            sent.store(true, Ordering::Relaxed);
                            spawner.deliver(Outcome::File(FileOutcome::Previewed(text)));
                        },
                        || stop.load(Ordering::Relaxed) != generation,
                    );
                    Outcome::File(FileOutcome::Previewed(done))
                },
                move |message| {
                    let answer = if was_sent.load(Ordering::Relaxed) {
                        PreviewAnswer::Colors(None)
                    } else {
                        PreviewAnswer::File(PreviewFile::Message(format!(
                            "cannot read the file: {message}"
                        )))
                    };
                    Outcome::File(FileOutcome::Previewed(failed.answer(answer, true)))
                },
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.previewer.finished();
                }
            }
        }
    }

    /// Carries out a batch on a worker, unless a save of a document under
    /// one of its sources runs; its end when it did not start.
    fn start_file_ops(
        &mut self,
        ctx: &mut Ctx<'_>,
        op: u64,
        ops: Vec<glyph_editor::FileOp>,
    ) -> Option<FileOpDone> {
        let docs: Vec<(glyph_editor::DocumentId, PathBuf)> = ctx
            .editor
            .documents()
            .filter_map(|(id, doc)| Some((id, doc.path()?.to_path_buf())))
            .collect();
        let saving = docs
            .iter()
            .find(|(id, path)| {
                self.disk.saving(*id)
                    && ops
                        .iter()
                        .filter_map(glyph_editor::FileOp::source)
                        .any(|source| path.starts_with(source))
            })
            .map(|(_, path)| path.clone());
        let job = FileOpJob { op, ops, docs };
        if let Some(path) = saving {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            return Some(job.failed(format!("{name} is being saved")));
        }
        info!("file operations: {:?}", job.ops);
        let failed = job.clone();
        let refused = job.clone();
        self.follow(ctx);
        let says = self.batch.as_ref().map(|(_, shown)| shown.handle());
        let started = ctx.workers.blocking(
            move || {
                Outcome::File(FileOutcome::FileOps(job.run(|ops, done| {
                    if let Some(says) = &says {
                        says.progress(glyph_editor::file_ops::progress(ops, done));
                    }
                })))
            },
            move |message| Outcome::File(FileOutcome::FileOps(failed.failed(message))),
        );
        if let Err(message) = started {
            warn!("{message}");
            return Some(refused.failed(message));
        }
        None
    }

    /// Starts a save, unless one of the document runs or it is refused.
    fn save(&mut self, ctx: &mut Ctx<'_>, request: FileRequest) {
        let home = env::var_os("HOME");
        if let Some(job) = self.disk.save(ctx.editor, request, home.as_deref()) {
            self.start_save(ctx, job);
        }
    }

    fn start_save(&mut self, ctx: &mut Ctx<'_>, job: SaveJob) {
        let unstarted = job.clone();
        let panicked = job.clone();
        let backend = ctx.backend.clone();
        let name = activity::name(&job.path);
        let shown = ctx.loader.start(self.saves.wait.label(&name));
        self.saves
            .running
            .insert(job.document, (name, shown.handle()));
        let started = ctx.workers.blocking_held(
            shown,
            move || Outcome::File(FileOutcome::Saved(job.run_in(&backend))),
            move |message| Outcome::File(FileOutcome::Saved(panicked.done(failure(message)))),
        );
        if let Err(message) = started {
            let done = unstarted.done(failure(message));
            self.saves.running.remove(&done.document);
            if let Some(next) = self.disk.saved(ctx.editor, done) {
                self.start_save(ctx, next);
            }
        }
    }

    /// Compares the open files with the disk on a worker.
    pub(super) fn check_files(&mut self, ctx: &mut Ctx<'_>) {
        self.check(ctx, Scope::All);
    }

    /// As `check_files`, those of `scope`, now or once the check running
    /// finishes.
    fn check(&mut self, ctx: &mut Ctx<'_>, scope: Scope) {
        if let Some(scope) = self.checking.request(scope) {
            self.start_check(ctx, scope);
        }
    }

    fn start_check(&mut self, ctx: &mut Ctx<'_>, scope: Scope) {
        let mut next = Some(scope);
        while let Some(scope) = next.take() {
            let checks = self.disk.checks_of(ctx.editor, &scope);
            if checks.is_empty() {
                next = self.checking.finished();
                continue;
            }
            let backend = ctx.backend.clone();
            let started = ctx.workers.blocking_held(
                ctx.loader.start("checking open files"),
                move || Outcome::File(FileOutcome::Checked(disk::check_in(&backend, checks))),
                |_| Outcome::File(FileOutcome::Checked(Vec::new())),
            );
            match started {
                Ok(()) => return,
                Err(message) => {
                    warn!("{message}");
                    next = self.checking.finished();
                }
            }
        }
    }

    /// Reloads what changed on disk, then starts the check waiting, with
    /// the files whose document was edited meanwhile.
    fn checked(&mut self, ctx: &mut Ctx<'_>, results: Vec<Checked>) {
        let again: BTreeSet<PathBuf> = self.disk.checked(ctx.editor, results).into_iter().collect();
        if !again.is_empty() {
            self.checking.request(Scope::Paths(again));
        }
        if let Some(next) = self.checking.finished() {
            self.start_check(ctx, next);
        }
        ctx.then(Then::Redraw);
    }

    /// Watches the files opened since and no longer those closed; over ssh
    /// nothing can be watched.
    pub(super) fn watch(&mut self, ctx: &mut Ctx<'_>) {
        if ctx.backend.is_remote() {
            return;
        }
        let workers = ctx.workers;
        self.followed.sync(ctx.editor, || {
            let spawner = workers.spawner();
            let sink: Sink<FileKey> = Arc::new(move |changed| {
                spawner.deliver(Outcome::File(FileOutcome::Watched(changed)));
            });
            match Watcher::start(sink) {
                Ok((watcher, task)) => {
                    workers.spawn(
                        async move {
                            task.await;
                            Outcome::File(FileOutcome::Watched(Changed::Stopped))
                        },
                        |_| Outcome::File(FileOutcome::Watched(Changed::Stopped)),
                    );
                    Some(watcher)
                }
                Err(err) => {
                    warn!("cannot watch open files, changes on disk show on focus: {err}");
                    None
                }
            }
        });
    }

    fn watched(&mut self, ctx: &mut Ctx<'_>, changed: Changed<FileKey>) {
        if let Some(scope) = self.followed.changed(changed) {
            self.check(ctx, scope);
        }
    }
}

impl App {
    pub(super) fn file_request(&mut self, request: FileRequest) {
        match request {
            FileRequest::Open { path, place } => self.open_file(&path, place),
            FileRequest::Reread {
                document,
                version,
                path,
                hex,
            } => {
                let undo = self.undo_files();
                domain!(self, reread(document, version, path, hex, undo));
            }
            FileRequest::KeepUndo(undo) => domain!(self.file.keep_undo(*undo)),
            request @ FileRequest::Save { .. } => domain!(self.file.save(request)),
            FileRequest::ResolveFileOps { op, ops } => domain!(self, resolve_file_ops(op, ops)),
            FileRequest::FileOp { op, ops } => {
                if let Some(done) = domain!(self.file.start_file_ops(op, ops)) {
                    self.file_ops_done(done);
                }
            }
            FileRequest::ListDir {
                explorer,
                generation,
                dir,
                hidden,
            } => {
                let job = ListDir::new(explorer, generation, dir, hidden);
                domain!(self, start_list_dir(job));
            }
            FileRequest::ListPathDir { seq, dir } => domain!(self, start_path_dir(seq, dir)),
            FileRequest::PreviewDir {
                picker,
                generation,
                path,
                hidden,
            } => domain!(self.file.request_preview(
                picker,
                generation,
                path,
                PreviewWork::List { hidden }
            )),
            FileRequest::Preview {
                picker,
                generation,
                path,
                grammar,
            } => domain!(self.file.request_preview(
                picker,
                generation,
                path,
                PreviewWork::Read(grammar)
            )),
            request @ (FileRequest::PreviewDiff { .. }
            | FileRequest::PreviewCommit { .. }
            | FileRequest::PreviewStash { .. }) => {
                domain!(self.file.request_git_preview(request));
            }
            FileRequest::PreviewColors {
                picker,
                generation,
                path,
                grammar,
                text,
            } => domain!(self.file.request_preview(
                picker,
                generation,
                path,
                PreviewWork::Colors(grammar, text)
            )),
        }
    }

    pub(super) fn file_finished(&mut self, outcome: FileOutcome) {
        match outcome {
            FileOutcome::Opened {
                window,
                epoch,
                path,
                place,
                result,
                project,
            } => {
                if epoch == self.session.switch.epoch() {
                    self.opened(window, path, place, result, project);
                } else {
                    debug!("dropped {}, opened for a project left", path.display());
                }
            }
            FileOutcome::Reread(done) => self.reread_done(done),
            FileOutcome::Saved(done) => self.saved(done),
            FileOutcome::Checked(results) => domain!(self.file.checked(results)),
            FileOutcome::Watched(changed) => domain!(self.file.watched(changed)),
            FileOutcome::UndoKept(result) => domain!(self.file.undo_kept(result)),
            FileOutcome::DirListed(listed) => domain!(self, dir_listed(listed)),
            FileOutcome::PathListed { seq, entries } => {
                domain!(self, path_listed(seq, entries));
            }
            FileOutcome::Previewed(done) => domain!(self.file.previewed(done)),
            FileOutcome::FileOpsResolved { op, ops } => {
                self.editor.file_ops_resolved(op, ops);
                self.requests();
                self.redraw_soon();
            }
            FileOutcome::FileOps(done) => self.file_ops_done(done),
        }
    }

    /// The kept undo histories, unless `undo-history` is off.
    pub(super) fn undo_files(&self) -> Option<Arc<UndoFiles>> {
        self.file
            .undo
            .clone()
            .filter(|_| self.editor.undo_history())
    }

    /// Queues the undo history of every document, for the write at quit.
    pub(super) fn queue_undo(&mut self) {
        let Some(undo) = &self.file.undo else {
            return;
        };
        let documents: Vec<DocumentId> = self.editor.documents().map(|(id, _)| id).collect();
        for snapshot in documents
            .into_iter()
            .filter_map(|id| self.editor.take_undo(id))
        {
            undo.keep(snapshot);
        }
    }

    /// Shows the document open at the resolved path at `place`, or reads
    /// the file on a worker.
    pub(super) fn open_file(&mut self, typed: &Path, place: Place) {
        let resolved = if self.backend.is_remote() {
            self.remote_typed(typed)
        } else {
            paths::typed(typed, env::var_os("HOME").as_deref())
        };
        let path = match resolved {
            Ok(path) => path,
            Err(err) => {
                warn!("cannot open {}: {err}", typed.display());
                if place == Place::Restored {
                    self.editor.restore_failed(typed);
                    self.release_offer();
                } else if place == Place::Hidden {
                    self.editor.hidden_open_failed(typed, &err.to_string());
                } else {
                    self.editor
                        .set_message(format!("cannot open {}: {err}", typed.display()));
                }
                return;
            }
        };
        if let Some(document) = self.editor.document_at(&path) {
            if let Err(err) = self.editor.show_document_at(document, place) {
                self.editor.set_message(err.to_string());
            }
            return;
        }
        let failed = path.clone();
        let restored = path.clone();
        let session_root = self.editor.project_root().to_path_buf();
        let home = if self.backend.is_remote() {
            self.remote.home.clone()
        } else {
            env::var_os("HOME").map(PathBuf::from)
        };
        let window = self.editor.active_window();
        let epoch = self.session.switch.epoch();
        let backend = self.backend.clone();
        let undo = self.undo_files();
        let label = opening(&path, self.backend.host());
        let shown = if place == Place::Restored {
            (None, Some(self.file.restoring.part(label)))
        } else {
            (Some(self.loader.start(label)), None)
        };
        let started = self.workers.blocking_held(
            shown,
            move || {
                let mut result = backend.read(&path, ReadAs::BinaryAsHex);
                if let (Ok(loaded), Some(undo)) = (&mut result, undo) {
                    undo.load(&path, &mut loaded.file);
                }
                let project = (place != Place::Hidden)
                    .then(|| {
                        if backend.is_remote() {
                            project::under_root(&path, &session_root, home.as_deref())
                        } else {
                            project::recorded_root(&path, &session_root, home.as_deref())
                        }
                    })
                    .flatten();
                Outcome::File(FileOutcome::Opened {
                    window,
                    epoch,
                    path,
                    place,
                    result,
                    project,
                })
            },
            move |message| {
                Outcome::File(FileOutcome::Opened {
                    window,
                    epoch,
                    path: failed,
                    place,
                    result: Err(io::Error::other(message)),
                    project: None,
                })
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            if place == Place::Restored {
                self.editor.restore_failed(&restored);
                self.release_offer();
            } else if place == Place::Hidden {
                self.editor.hidden_open_failed(&restored, &message);
            } else {
                self.editor.set_message(message);
            }
        }
    }

    fn opened(
        &mut self,
        window: glyph_editor::WindowId,
        path: PathBuf,
        place: Place,
        result: io::Result<Loaded>,
        project: Option<PathBuf>,
    ) {
        let window = Some(window)
            .filter(|&id| self.editor.window_number(id).is_some())
            .unwrap_or(self.focused);
        self.in_window(window, false, |app| {
            if app.file.disk.opened(&mut app.editor, path, place, result)
                && let Some(root) = project
            {
                let at = ProjectAt {
                    target: app.editor.current_project_at().target,
                    root,
                };
                app.editor.touch_project(at, project::now());
            }
            app.requests();
        });
        self.session.opening = false;
        self.release_offer();
        self.redraw_soon();
    }

    fn reread_done(&mut self, done: RereadDone) {
        let RereadDone {
            window,
            document,
            version,
            path,
            result,
        } = done;
        let window = Some(window)
            .filter(|&id| self.editor.window_number(id).is_some())
            .unwrap_or(self.focused);
        self.in_window(window, false, |app| {
            app.file
                .disk
                .reread(&mut app.editor, document, version, &path, result);
            app.requests();
        });
        self.redraw_soon();
    }

    /// A save finished; git hooks may have moved the index or `HEAD`.
    fn saved(&mut self, done: SaveDone) {
        self.file.saves.running.remove(&done.document);
        let committed = done.result.is_ok().then_some(done.document);
        if committed.is_some() {
            domain!(self.git.saved(done.document));
        }
        if let Some(next) = self.file.disk.saved(&mut self.editor, done) {
            domain!(self.file.start_save(next));
        }
        if let Some(document) = committed {
            if let Some(undo) = self.editor.take_undo(document) {
                domain!(self.file.keep_undo(undo));
            }
            self.editor.commit_saved(document);
            self.editor.conflict_saved(document);
            self.requests();
        }
        self.redraw_soon();
    }

    /// The documents follow a finished batch, with their stamps and
    /// recovery files, and the language servers hear of it.
    fn file_ops_done(&mut self, done: FileOpDone) {
        if let Some(failure) = &done.outcome.failed {
            warn!("file operation failed: {}", failure.message);
        }
        let followed = self.editor.file_ops_done(done.op, done.outcome.clone());
        for (id, path, stamp) in done.stamps {
            let there = self
                .editor
                .document(id)
                .is_ok_and(|doc| doc.path() == Some(path.as_path()));
            if there {
                self.file.disk.set_stamp(id, Some(stamp));
            }
        }
        for &id in &followed.removed {
            self.file.disk.set_stamp(id, None);
        }
        self.session
            .recovery
            .moved(followed.moved.iter().map(|(id, _)| *id));
        self.session
            .recovery
            .sync(&self.editor, Instant::now(), false);
        self.lsp.servers.did_file_ops(&done.outcome.done);
        self.requests();
        self.redraw_soon();
    }
}

/// Reads a document's file again on a worker, as its hex dump with
/// `hex`; a file over the dump's limit is not read.
fn reread(
    ctx: &mut Ctx<'_>,
    document: DocumentId,
    version: u64,
    path: PathBuf,
    hex: bool,
    undo: Option<Arc<UndoFiles>>,
) {
    let window = ctx.editor.active_window();
    let failed = path.clone();
    let backend = ctx.backend.clone();
    let shown = ctx.loader.start(opening(&path, ctx.backend.host()));
    let started = ctx.workers.blocking_held(
        shown,
        move || {
            let over = hex
                && !backend.is_remote()
                && fs::metadata(&path).is_ok_and(|meta| meta.len() > hex::HEX_LIMIT);
            let read_as = if hex { ReadAs::Hex } else { ReadAs::Text };
            let result = if over {
                Ok(None)
            } else {
                backend.read(&path, read_as).map(|mut loaded| {
                    if let Some(undo) = undo {
                        undo.load(&path, &mut loaded.file);
                    }
                    Some(loaded)
                })
            };
            Outcome::File(FileOutcome::Reread(RereadDone {
                window,
                document,
                version,
                path,
                result,
            }))
        },
        move |message| {
            Outcome::File(FileOutcome::Reread(RereadDone {
                window,
                document,
                version,
                path: failed,
                result: Err(io::Error::other(message)),
            }))
        },
    );
    if let Err(message) = started {
        warn!("{message}");
        ctx.editor.set_message(message);
    }
}

/// Hands a directory's entries to the explorer.
fn dir_listed(ctx: &mut Ctx<'_>, listed: DirListed) {
    let taken = match listed {
        DirListed::Chunk {
            explorer,
            generation,
            entries,
            done,
        } => ctx
            .editor
            .explorer_listed(explorer, generation, entries, done),
        DirListed::Failed {
            explorer,
            generation,
            message,
        } => ctx
            .editor
            .explorer_list_failed(explorer, generation, &message),
    };
    if taken {
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }
}

/// Lists a directory for the explorer on a worker.
fn start_list_dir(ctx: &mut Ctx<'_>, job: ListDir) {
    let root = ctx.editor.project_root().to_path_buf();
    let job = job.within(ctx.backend.clone(), root);
    let failed = job.clone();
    let refused = job.clone();
    let spawner = ctx.workers.spawner();
    let started = ctx.workers.blocking(
        move || {
            let last =
                job.run(|chunk| spawner.deliver(Outcome::File(FileOutcome::DirListed(chunk))));
            Outcome::File(FileOutcome::DirListed(last))
        },
        move |message| Outcome::File(FileOutcome::DirListed(failed.failed(message))),
    );
    if let Err(message) = started {
        warn!("{message}");
        dir_listed(ctx, refused.failed(message));
    }
}

/// Reads a directory path completion lists on a worker; one that
/// cannot start or fails answers with no entries.
fn start_path_dir(ctx: &mut Ctx<'_>, seq: u64, dir: PathBuf) {
    let backend = ctx.backend.clone();
    let started = ctx.workers.blocking(
        move || {
            Outcome::File(FileOutcome::PathListed {
                seq,
                entries: list_dir::path_entries(&backend, &dir),
            })
        },
        move |message| {
            debug!("path completion: {message}");
            Outcome::File(FileOutcome::PathListed {
                seq,
                entries: Vec::new(),
            })
        },
    );
    if let Err(message) = started {
        warn!("{message}");
        path_listed(ctx, seq, Vec::new());
    }
}

fn path_listed(ctx: &mut Ctx<'_>, seq: u64, entries: Vec<glyph_editor::DirEntry>) {
    if ctx.editor.path_dir_result(seq, entries, Instant::now()) {
        ctx.then(Then::Redraw);
    }
}

/// Looks up the directory targets of a batch on a worker.
fn resolve_file_ops(ctx: &mut Ctx<'_>, op: u64, ops: Vec<glyph_editor::FileOp>) {
    let unresolved = ops.clone();
    let started = ctx.workers.blocking(
        move || {
            Outcome::File(FileOutcome::FileOpsResolved {
                op,
                ops: file_op::resolve(ops),
            })
        },
        move |_| {
            Outcome::File(FileOutcome::FileOpsResolved {
                op,
                ops: unresolved,
            })
        },
    );
    if let Err(message) = started {
        warn!("{message}");
        let failed = glyph_editor::FileOpsOutcome {
            failed: Some(glyph_editor::FileOpFailure::new(message)),
            ..glyph_editor::FileOpsOutcome::default()
        };
        ctx.editor.file_ops_done(op, failed);
    }
}

pub(super) const fn job_kind(outcome: &FileOutcome) -> Option<JobKind> {
    Some(match outcome {
        FileOutcome::Opened { .. } | FileOutcome::Reread(_) => JobKind::Open,
        FileOutcome::Saved(_) => JobKind::Save,
        FileOutcome::Checked(_) => JobKind::Check,
        FileOutcome::UndoKept(_) => JobKind::UndoWrite,
        FileOutcome::DirListed(_) | FileOutcome::PathListed { .. } => JobKind::ListDir,
        FileOutcome::Previewed(_) => JobKind::Preview,
        FileOutcome::FileOpsResolved { .. } | FileOutcome::FileOps(_) => JobKind::FileOps,
        FileOutcome::Watched(_) => return None,
    })
}

fn failure(message: String) -> Result<file_io::Stamp, SaveError> {
    Err(SaveError::Io(io::Error::other(message)))
}

pub(crate) fn shown(request: &FileRequest, host: Option<&str>) -> Shown {
    match request {
        FileRequest::Open { path, .. } | FileRequest::Reread { path, .. } => {
            Shown::Label(opening(path, host))
        }
        FileRequest::Save { path, .. } => Shown::Label(format!("saving {}", activity::name(path))),
        FileRequest::ResolveFileOps { .. } | FileRequest::FileOp { .. } => Shown::Followed,
        FileRequest::ListDir { .. }
        | FileRequest::Preview { .. }
        | FileRequest::PreviewDir { .. }
        | FileRequest::PreviewDiff { .. }
        | FileRequest::PreviewCommit { .. }
        | FileRequest::PreviewStash { .. } => Shown::Rows,
        FileRequest::ListPathDir { .. }
        | FileRequest::PreviewColors { .. }
        | FileRequest::KeepUndo(_) => Shown::Nothing,
    }
}

pub(super) const fn route(request: &FileRequest) -> Route {
    match request {
        FileRequest::Open { .. }
        | FileRequest::Reread { .. }
        | FileRequest::Save { .. }
        | FileRequest::KeepUndo(_)
        | FileRequest::Preview { .. }
        | FileRequest::PreviewColors { .. } => Route::Here,
        FileRequest::ListDir { .. }
        | FileRequest::PreviewDir { .. }
        | FileRequest::ListPathDir { .. } => Route::Placed,
        FileRequest::ResolveFileOps { .. } | FileRequest::FileOp { .. } => {
            Route::Refused("file operations are not available over ssh")
        }
        FileRequest::PreviewDiff { .. }
        | FileRequest::PreviewCommit { .. }
        | FileRequest::PreviewStash { .. } => Route::Idle,
    }
}
