//! What the loader says about the binary's jobs. A job's `Guard` starts
//! an activity and its drop ends it, so return, panic, a thread that does
//! not start, a cancelled request and a dead server all end it alike.

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use glyph_editor::{ActivityId, DocumentId, Editor, GitRequest, Origin, Request};

use crate::app::{agent, file, git, lsp, remote, search, session, shell, syntax, ui};

/// What happened to an activity, for the editor on the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActivityEvent {
    Started {
        id: ActivityId,
        label: String,
        origin: Origin,
        at: Instant,
    },
    Progress {
        id: ActivityId,
        label: String,
    },
    /// The new labels of several activities.
    Progresses(Vec<(ActivityId, String)>),
    Ended(ActivityId),
}

impl ActivityEvent {
    pub(crate) fn apply(self, editor: &mut Editor) {
        let activities = editor.activities_mut();
        match self {
            Self::Started {
                id,
                label,
                origin,
                at,
            } => activities.start_from(id, label, origin, at),
            Self::Progress { id, label } => activities.progress(id, label),
            Self::Progresses(labels) => {
                for (id, label) in labels {
                    activities.progress(id, label);
                }
            }
            Self::Ended(id) => activities.end(id),
        }
    }
}

type Sink = Arc<dyn Fn(ActivityEvent) + Send + Sync>;

/// Starts activities from any thread; the default one tells nobody.
#[derive(Clone, Default)]
pub(crate) struct Loader {
    sink: Option<Sink>,
    next: Arc<AtomicU64>,
}

impl fmt::Debug for Loader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loader").finish_non_exhaustive()
    }
}

impl Loader {
    pub(crate) fn new(sink: Sink) -> Self {
        Self {
            sink: Some(sink),
            next: Arc::default(),
        }
    }

    fn send(&self, event: ActivityEvent) {
        if let Some(sink) = &self.sink {
            sink(event);
        }
    }

    pub(crate) fn start(&self, label: impl Into<String>) -> Guard {
        self.start_from(label, Origin::Glyph)
    }

    pub(crate) fn start_from(&self, label: impl Into<String>, origin: Origin) -> Guard {
        let id = ActivityId(self.next.fetch_add(1, Ordering::Relaxed));
        self.send(ActivityEvent::Started {
            id,
            label: label.into(),
            origin,
            at: Instant::now(),
        });
        Guard {
            id,
            loader: self.clone(),
        }
    }

    /// New labels of several activities, in one event.
    pub(crate) fn progresses<'a>(&self, labels: impl IntoIterator<Item = (&'a Guard, String)>) {
        self.send(ActivityEvent::Progresses(
            labels
                .into_iter()
                .map(|(guard, label)| (guard.id, label))
                .collect(),
        ));
    }

    /// The activity of a git request whose label the table gives; none for
    /// the others.
    pub(crate) fn of(&self, request: &GitRequest) -> Option<Guard> {
        match git::shown(request) {
            Shown::Label(label) => Some(self.start(label)),
            _ => None,
        }
    }

    /// One activity of several parts, its label made by `join` of the
    /// texts of those still running and the number of all.
    pub(crate) fn group(
        &self,
        join: impl Fn(&[&str], usize) -> String + Send + Sync + 'static,
    ) -> Group {
        self.group_from(join, Origin::Glyph)
    }

    pub(crate) fn group_from(
        &self,
        join: impl Fn(&[&str], usize) -> String + Send + Sync + 'static,
        origin: Origin,
    ) -> Group {
        Group {
            shared: Arc::new(Shared {
                loader: self.clone(),
                origin,
                join: Box::new(join),
                state: Mutex::default(),
            }),
        }
    }
}

/// An activity: it ends when this is dropped. It belongs in the job or
/// where its answer is waited for, never in a queue.
#[derive(Debug)]
pub(crate) struct Guard {
    id: ActivityId,
    loader: Loader,
}

impl Guard {
    /// Says something else from now on.
    pub(crate) fn progress(&self, label: impl Into<String>) {
        self.handle().progress(label);
    }

    /// What changes the label without keeping the activity running.
    pub(crate) fn handle(&self) -> Handle {
        Handle {
            id: self.id,
            loader: self.loader.clone(),
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.loader.send(ActivityEvent::Ended(self.id));
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Handle {
    id: ActivityId,
    loader: Loader,
}

impl Handle {
    pub(crate) fn progress(&self, label: impl Into<String>) {
        self.loader.send(ActivityEvent::Progress {
            id: self.id,
            label: label.into(),
        });
    }
}

/// Makes a group's label.
type Join = Box<dyn Fn(&[&str], usize) -> String + Send + Sync>;

/// Parts that show as one activity, started with the first and ended
/// with the last of them.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    shared: Arc<Shared>,
}

struct Shared {
    loader: Loader,
    origin: Origin,
    join: Join,
    state: Mutex<Parts>,
}

impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct Parts {
    /// The text of each part in order, `None` once it ended.
    texts: Vec<Option<String>>,
    guard: Option<Guard>,
    /// Ended as a whole: later parts show nothing.
    over: bool,
    /// How many holds are alive.
    held: usize,
    /// The parts that ended while held, still shown until the last hold
    /// goes.
    ended: Vec<usize>,
}

impl Parts {
    /// The group's label; none without a part running.
    fn label(&self, join: &Join) -> Option<String> {
        let running: Vec<&str> = self.texts.iter().flatten().map(String::as_str).collect();
        (!running.is_empty()).then(|| join(&running, self.texts.len()))
    }

    /// Shows the parts still running, or ends the activity without one.
    fn relabel(&mut self, join: &Join) {
        match self.label(join) {
            None => {
                self.texts.clear();
                self.guard = None;
            }
            Some(label) => {
                if let Some(guard) = &self.guard {
                    guard.progress(label);
                }
            }
        }
    }
}

impl Group {
    pub(crate) fn part(&self, text: impl Into<String>) -> Part {
        let shared = &self.shared;
        let mut state = shared.lock();
        let index = state.texts.len();
        state.texts.push(Some(text.into()));
        if !state.over
            && let Some(label) = state.label(&shared.join)
        {
            if let Some(guard) = &state.guard {
                guard.progress(label);
            } else {
                let origin = shared.origin.clone();
                state.guard = Some(shared.loader.start_from(label, origin));
            }
        }
        drop(state);
        Part {
            shared: Arc::clone(shared),
            index,
        }
    }

    /// Ends the activity, whatever parts still run.
    pub(crate) fn end(&self) {
        let mut state = self.shared.lock();
        state.over = true;
        state.guard = None;
    }

    /// Keeps the parts added while it lives showing together: one that
    /// ends meanwhile, on another thread, stays in the label until the
    /// hold goes.
    #[must_use]
    pub(crate) fn hold(&self) -> Hold {
        self.shared.lock().held += 1;
        Hold {
            shared: Arc::clone(&self.shared),
        }
    }
}

/// Holds a `Group`'s ended parts in its label, until dropped.
#[derive(Debug)]
pub(crate) struct Hold {
    shared: Arc<Shared>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.held -= 1;
        if state.held == 0 && !state.ended.is_empty() {
            for index in std::mem::take(&mut state.ended) {
                state.texts[index] = None;
            }
            state.relabel(&self.shared.join);
        }
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Parts> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One part of a `Group`, over when dropped.
#[derive(Debug)]
pub(crate) struct Part {
    shared: Arc<Shared>,
    index: usize,
}

impl Drop for Part {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        if state.held > 0 {
            state.ended.push(self.index);
            return;
        }
        state.texts[self.index] = None;
        state.relabel(&self.shared.join);
    }
}

/// The text of the first part still running.
pub(crate) fn first(running: &[&str], _: usize) -> String {
    running.first().map_or_default(|&text| text.to_owned())
}

/// `starting` the servers still starting.
pub(crate) fn starting(running: &[&str], _: usize) -> String {
    format!("starting {}", running.join(", "))
}

/// The files of a restored session: how far their opening is, or the one
/// file's own text.
pub(crate) fn restored(
    host: Option<String>,
) -> impl Fn(&[&str], usize) -> String + Send + Sync + 'static {
    move |running, total| {
        let on = host.as_ref().map_or_default(|host| format!(" on {host}"));
        match running {
            [only] if total == 1 => (*only).to_owned(),
            _ => format!("opening {}/{total} files{on}", total - running.len() + 1),
        }
    }
}

/// Where a request's work shows while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// In the loader.
    Label(String),
    /// In the loader, `formatting` the document.
    Formatting(DocumentId),
    /// In the loader, after the name of the server asked.
    Asked(&'static str),
    /// In the loader, by the project it is for.
    Project,
    /// In the loader while the editor waits for it, over several jobs.
    Followed,
    /// Where its rows or its text will be.
    Rows,
    Nothing,
}

/// The last name of `path`, the whole of it without one.
pub(crate) fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// `opening <name>`, with the `host` of a remote Glyph.
pub(crate) fn opening(path: &Path, host: Option<&str>) -> String {
    let name = name(path);
    match host {
        Some(host) => format!("opening {name} on {host}"),
        None => format!("opening {name}"),
    }
}

/// Where the work of every request shows, `host` being a remote Glyph's.
/// No wildcard: a new request needs a decision here. `Nothing` is work
/// nobody waits for, that starts by itself while typing or that ends at
/// once.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the jobs ask for their own domain; the whole table is for the tests"
    )
)]
pub(crate) fn shown(request: &Request, host: Option<&str>) -> Shown {
    match request {
        Request::Git(request) => git::shown(request),
        Request::Lsp(request) => lsp::shown(request),
        Request::File(request) => file::shown(request, host),
        Request::Search(request) => search::shown(request),
        Request::Syntax(request) => syntax::shown(request),
        Request::Remote(request) => remote::shown(request, host),
        Request::Session(request) => session::shown(request),
        Request::Shell(request) => shell::shown(request),
        Request::Agent(request) => agent::shown(request),
        Request::Ui(request) => ui::shown(request),
    }
}

pub(crate) fn label(label: &str) -> Shown {
    Shown::Label(label.to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use glyph_editor::{
        BranchChange, FileOp, FileRequest, GotoKind, LspRequest, ObjectId, OperationStep, PickerId,
        Place, ProjectAt, ProjectOpen, RefKind, RefsFor, RemoteRequest, Repo, Reword, RewordHead,
        SearchRequest, SessionRequest, ShellRequest, StatusAt, SwitchRef, SyncCommand, UiRequest,
    };

    use super::*;
    use crate::workers::{Spawner, Workers};

    const LIMIT: Duration = Duration::from_secs(10);

    /// What happened to the activities of its loader.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct Recorder(Arc<Mutex<Vec<ActivityEvent>>>);

    impl Recorder {
        pub(crate) fn new() -> (Loader, Self) {
            let recorder = Self::default();
            let kept = recorder.clone();
            let loader = Loader::new(Arc::new(move |event| {
                kept.0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(event);
            }));
            (loader, recorder)
        }

        fn events(&self) -> Vec<ActivityEvent> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        /// The events to bring an editor's loader up to.
        pub(crate) fn apply(&self, editor: &mut Editor) {
            for event in self.events() {
                event.apply(editor);
            }
        }

        /// The labels of the activities running, oldest first.
        pub(crate) fn running(&self) -> Vec<String> {
            fn progress(running: &mut [(ActivityId, String)], id: ActivityId, label: String) {
                if let Some((_, old)) = running.iter_mut().find(|(other, _)| *other == id) {
                    *old = label;
                }
            }
            let mut running: Vec<(ActivityId, String)> = Vec::new();
            for event in self.events() {
                match event {
                    ActivityEvent::Started { id, label, .. } => running.push((id, label)),
                    ActivityEvent::Progress { id, label } => progress(&mut running, id, label),
                    ActivityEvent::Progresses(labels) => {
                        for (id, label) in labels {
                            progress(&mut running, id, label);
                        }
                    }
                    ActivityEvent::Ended(id) => running.retain(|(other, _)| *other != id),
                }
            }
            running.into_iter().map(|(_, label)| label).collect()
        }

        /// Every label said, in order.
        pub(crate) fn said(&self) -> Vec<String> {
            self.events()
                .into_iter()
                .flat_map(|event| match event {
                    ActivityEvent::Started { label, .. }
                    | ActivityEvent::Progress { label, .. } => vec![label],
                    ActivityEvent::Progresses(labels) => {
                        labels.into_iter().map(|(_, label)| label).collect()
                    }
                    ActivityEvent::Ended(_) => Vec::new(),
                })
                .collect()
        }

        /// How many events told new labels.
        pub(crate) fn updates(&self) -> usize {
            self.events()
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        ActivityEvent::Progress { .. } | ActivityEvent::Progresses(_)
                    )
                })
                .count()
        }

        pub(crate) fn started(&self) -> usize {
            self.events()
                .iter()
                .filter(|event| matches!(event, ActivityEvent::Started { .. }))
                .count()
        }

        fn until_ended(&self) {
            let deadline = Instant::now() + LIMIT;
            while !self.running().is_empty() {
                assert!(Instant::now() < deadline, "still running");
                std::thread::yield_now();
            }
        }
    }

    fn workers() -> Workers<Result<u32, String>> {
        Workers::new(1, Arc::new(|| {})).unwrap_or_else(|err| panic!("{err}"))
    }

    fn result(workers: &Workers<Result<u32, String>>) -> Result<u32, String> {
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Some(result) = workers.take().pop() {
                return result;
            }
            assert!(Instant::now() < deadline, "no result");
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_guard_ends_when_its_job_returns_after_its_result() {
        let (loader, recorder) = Recorder::new();
        let workers = workers();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        workers
            .blocking_held(
                loader.start("opening a"),
                move || {
                    wait.recv().ok();
                    Ok(1)
                },
                Err,
            )
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(recorder.running(), ["opening a"]);
        go.send(()).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(result(&workers), Ok(1));
        recorder.until_ended();
    }

    #[test]
    fn the_result_is_there_before_the_end() {
        #[derive(Debug)]
        enum Told {
            Result,
            Ended,
        }
        let workers: Workers<Told> =
            Workers::new(1, Arc::new(|| {})).unwrap_or_else(|err| panic!("{err}"));
        let spawner: Spawner<Told> = workers.spawner();
        let loader = Loader::new(Arc::new(move |event| {
            if matches!(event, ActivityEvent::Ended(_)) {
                spawner.deliver(Told::Ended);
            }
        }));
        workers
            .blocking_held(loader.start("a"), || Told::Result, |_| Told::Result)
            .unwrap_or_else(|err| panic!("{err}"));
        let deadline = Instant::now() + LIMIT;
        let mut told = Vec::new();
        while told.len() < 2 {
            assert!(Instant::now() < deadline, "{told:?}");
            told.extend(workers.take());
        }
        assert!(matches!(told[..], [Told::Result, Told::Ended]), "{told:?}");
    }

    #[test]
    fn a_guard_ends_when_its_job_panics_or_never_starts() {
        let (loader, recorder) = Recorder::new();
        let workers = workers();
        workers
            .blocking_held(loader.start("a"), || panic!("boom"), Err)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(result(&workers), Err("boom".to_owned()));
        recorder.until_ended();
        let job = {
            let shown = loader.start("b");
            move || drop(shown)
        };
        assert_eq!(recorder.running(), ["b"]);
        drop(job);
        assert_eq!(recorder.running(), Vec::<String>::new());
    }

    #[test]
    fn a_handle_changes_the_label_and_keeps_nothing_running() {
        let (loader, recorder) = Recorder::new();
        let guard = loader.start("git pull");
        let handle = guard.handle();
        handle.progress("git pull: receiving objects 45%");
        assert_eq!(recorder.running(), ["git pull: receiving objects 45%"]);
        drop(guard);
        assert_eq!(recorder.running(), Vec::<String>::new());
        handle.progress("late");
        assert_eq!(recorder.running(), Vec::<String>::new());
    }

    #[test]
    fn a_group_is_one_activity_named_by_the_parts_still_running() {
        let (loader, recorder) = Recorder::new();
        let group = loader.group(first);
        let one = group.part("a: hover");
        let two = group.part("b: hover");
        assert_eq!(recorder.running(), ["a: hover"]);
        drop(one);
        assert_eq!(recorder.running(), ["b: hover"]);
        drop(two);
        assert_eq!(recorder.running(), Vec::<String>::new());
        assert_eq!(recorder.started(), 1);

        let group = loader.group(starting);
        let one = group.part("a");
        let two = group.part("b");
        assert_eq!(recorder.running(), ["starting a, b"]);
        drop((one, two));
        assert_eq!(recorder.running(), Vec::<String>::new());

        let group = loader.group(first);
        let part = group.part("a: hover");
        group.end();
        assert_eq!(recorder.running(), Vec::<String>::new());
        drop((part, group.part("late")));
        assert_eq!(recorder.running(), Vec::<String>::new());
    }

    #[test]
    fn parts_added_under_a_hold_show_together_though_one_ended() {
        let (loader, recorder) = Recorder::new();
        let group = loader.group(starting);
        let hold = group.hold();
        drop(group.part("a"));
        assert_eq!(recorder.running(), ["starting a"]);
        let two = group.part("b");
        assert_eq!(recorder.running(), ["starting a, b"]);
        drop(hold);
        assert_eq!(recorder.running(), ["starting b"]);
        drop(two);
        assert_eq!(recorder.running(), Vec::<String>::new());
        assert_eq!(recorder.started(), 1);

        let hold = group.hold();
        drop(group.part("c"));
        assert_eq!(recorder.running(), ["starting c"]);
        drop(hold);
        assert_eq!(recorder.running(), Vec::<String>::new());
    }

    #[test]
    fn restored_files_count_up_and_one_is_named() {
        let (loader, recorder) = Recorder::new();
        let group = loader.group(restored(Some("box".to_owned())));
        let one = group.part(opening(Path::new("/w/a"), Some("box")));
        assert_eq!(recorder.running(), ["opening a on box"]);
        let two = group.part(opening(Path::new("/w/b"), Some("box")));
        let three = group.part(opening(Path::new("/w/c"), Some("box")));
        assert_eq!(recorder.running(), ["opening 1/3 files on box"]);
        drop(two);
        assert_eq!(recorder.running(), ["opening 2/3 files on box"]);
        drop((one, three));
        assert_eq!(recorder.running(), Vec::<String>::new());
        let again = group.part(opening(Path::new("/w/d"), Some("box")));
        assert_eq!(recorder.running(), ["opening d on box"], "a new batch");
        drop(again);
    }

    fn at() -> StatusAt {
        StatusAt {
            path: None,
            dir: PathBuf::from("/w"),
        }
    }

    fn commit() -> ObjectId {
        ObjectId::parse(&"1".repeat(40)).unwrap_or_else(|| panic!("no id"))
    }

    fn repo() -> Repo {
        Repo {
            root: PathBuf::from("/w"),
            git_dir: PathBuf::from("/w/.git"),
            common_dir: PathBuf::from("/w/.git"),
        }
    }

    fn open(place: Place) -> Request {
        Request::File(FileRequest::Open {
            path: PathBuf::from("/w/src/main.rs"),
            place,
        })
    }

    fn picker() -> PickerId {
        let mut editor = Editor::with_builtin_commands();
        let invocation = glyph_editor::Invocation::new(Instant::now());
        editor
            .run("file_picker", invocation)
            .unwrap_or_else(|err| panic!("{err}"));
        editor
            .picker()
            .map_or_else(|| panic!("no picker"), glyph_editor::Picker::id)
    }

    fn document() -> DocumentId {
        let editor = Editor::new();
        editor.focused_view().document()
    }

    #[test]
    fn files_are_named_with_the_host_of_a_remote_glyph() {
        let label = |request: &Request, host| match shown(request, host) {
            Shown::Label(label) => label,
            other => panic!("{other:?}"),
        };
        assert_eq!(label(&open(Place::Focused), None), "opening main.rs");
        assert_eq!(
            label(&open(Place::Hidden), Some("box")),
            "opening main.rs on box"
        );
        let reread = Request::File(FileRequest::Reread {
            document: document(),
            version: 1,
            path: PathBuf::from("/w/a.bin"),
            hex: true,
        });
        assert_eq!(label(&reread, None), "opening a.bin");
        assert_eq!(
            label(
                &Request::Session(SessionRequest::Recover { restore: true }),
                None
            ),
            "restoring documents"
        );
        assert_eq!(
            label(
                &Request::Remote(RemoteRequest::SshConnect {
                    target: "ssh://box/x".to_owned()
                }),
                None
            ),
            "starting Glyph on ssh://box/x"
        );
        assert_eq!(
            label(&Request::Remote(RemoteRequest::SshReconnect), Some("box")),
            "connecting to box"
        );
        let shell = Request::Shell(ShellRequest::Run {
            job: 1,
            line: "sort -u".to_owned(),
            dir: PathBuf::from("/w"),
            inputs: vec![None],
            output: true,
        });
        assert_eq!(label(&shell, None), "running sort -u");
    }

    #[test]
    fn git_work_is_named() {
        let sync = Request::Git(GitRequest::Sync {
            job: 1,
            command: SyncCommand::Pull,
            at: at(),
            remote: None,
            modified: Vec::new(),
        });
        let switch = Request::Git(GitRequest::Switch {
            root: PathBuf::from("/w"),
            to: SwitchRef::Ref {
                kind: RefKind::Local,
                name: "dev".to_owned(),
            },
            modified: Vec::new(),
        });
        let operation = |step| {
            Request::Git(GitRequest::Operation {
                step,
                at: at(),
                modified: Vec::new(),
            })
        };
        let stage = |unstage| {
            Request::Git(GitRequest::StageFiles {
                repo: repo(),
                head: true,
                unstage,
                files: Vec::new(),
                resolve: None,
            })
        };
        let cases = [
            (sync, "git pull"),
            (switch, "switching to dev"),
            (
                Request::Git(GitRequest::BranchCreate {
                    at: at(),
                    name: "dev".to_owned(),
                }),
                "creating dev",
            ),
            (
                Request::Git(GitRequest::BranchChange {
                    seq: 1,
                    root: PathBuf::from("/r"),
                    change: BranchChange::Rename {
                        from: "dev".to_owned(),
                        to: "topic".to_owned(),
                    },
                }),
                "renaming dev",
            ),
            (
                Request::Git(GitRequest::SwitchRefs {
                    seq: 1,
                    at: at(),
                    modified: Vec::new(),
                }),
                "reading branches",
            ),
            (
                Request::Git(GitRequest::CommitMessage {
                    seq: 1,
                    at: at(),
                    amend: false,
                    open: Vec::new(),
                }),
                "opening the commit message",
            ),
            (
                Request::Git(GitRequest::Commit {
                    repo: repo(),
                    file: PathBuf::new(),
                    comment: "#".to_owned(),
                    amend: false,
                }),
                "committing",
            ),
            (operation(OperationStep::Continue), "continuing"),
            (operation(OperationStep::Abort), "aborting"),
            (stage(false), "staging"),
            (stage(true), "unstaging"),
            (
                Request::Git(GitRequest::LogRefs {
                    load: 1,
                    repo: repo(),
                    purpose: RefsFor::Refresh,
                }),
                "reading refs",
            ),
        ];
        for (request, label) in cases {
            assert_eq!(shown(&request, None), Shown::Label(label.to_owned()));
        }
    }

    #[test]
    fn rewording_is_named() {
        let cases = [
            (
                Request::Git(GitRequest::RewordMessage {
                    seq: 1,
                    repo: repo(),
                    id: commit(),
                    confirmed: false,
                }),
                "opening the commit message",
            ),
            (
                Request::Git(GitRequest::Reword(Box::new(Reword {
                    repo: repo(),
                    id: commit(),
                    file: PathBuf::new(),
                    comment: "#".to_owned(),
                    head: RewordHead {
                        id: commit(),
                        branch: None,
                    },
                }))),
                "rewording",
            ),
        ];
        for (request, label) in cases {
            assert_eq!(shown(&request, None), Shown::Label(label.to_owned()));
        }
    }

    #[test]
    fn server_requests_listings_and_followed_work_show_elsewhere() {
        let doc = document();
        let position = glyph_core::position::LineCol { line: 0, col: 0 };
        let goto = Request::Lsp(LspRequest::Goto {
            document: doc,
            version: 1,
            seq: 1,
            kind: GotoKind::TypeDefinition,
            position,
        });
        assert_eq!(shown(&goto, None), Shown::Asked("type definition"));
        let rename = Request::Lsp(LspRequest::Rename {
            document: doc,
            version: 1,
            seq: 1,
            position,
            new_name: String::new(),
        });
        assert_eq!(shown(&rename, None), Shown::Asked("rename"));
        let project = Request::Session(SessionRequest::OpenProject {
            project: ProjectAt::local(PathBuf::from("/w")),
            how: ProjectOpen::Switch,
        });
        assert_eq!(shown(&project, None), Shown::Project);
        for request in [
            Request::File(FileRequest::ResolveFileOps {
                op: 1,
                ops: Vec::<FileOp>::new(),
            }),
            Request::Lsp(LspRequest::WillRenameFiles {
                op: 1,
                files: Vec::new(),
            }),
            Request::File(FileRequest::FileOp {
                op: 1,
                ops: Vec::new(),
            }),
            Request::Git(GitRequest::LogMore { load: 1 }),
        ] {
            assert_eq!(shown(&request, None), Shown::Followed, "{request:?}");
        }
        for request in [
            Request::Search(SearchRequest::ListFiles {
                picker: picker(),
                root: PathBuf::new(),
            }),
            Request::Git(GitRequest::Status {
                seq: 1,
                at: at(),
                glob: None,
            }),
            Request::File(FileRequest::ListDir {
                explorer: picker(),
                generation: 1,
                dir: PathBuf::new(),
                hidden: false,
            }),
        ] {
            assert_eq!(shown(&request, None), Shown::Rows, "{request:?}");
        }
    }

    #[test]
    fn background_work_shows_nothing() {
        let doc = document();
        for request in [
            Request::Ui(UiRequest::Quit { force: false }),
            Request::Session(SessionRequest::ScanRecovery),
            Request::Session(SessionRequest::Recover { restore: false }),
            Request::Session(SessionRequest::ReloadConfig),
            Request::Session(SessionRequest::Setting {
                key: "tab-width".to_owned(),
                change: glyph_editor::SettingChange::Show,
            }),
            Request::Remote(RemoteRequest::SshHosts { seq: 1 }),
            Request::File(FileRequest::ListPathDir {
                seq: 1,
                dir: PathBuf::new(),
            }),
            Request::Search(SearchRequest::IndexWords {
                document: doc,
                version: 1,
                text: glyph_core::Rope::new(),
            }),
            Request::Lsp(LspRequest::DidSave { document: doc }),
            Request::Git(GitRequest::Forget { document: doc }),
            Request::Git(GitRequest::ProjectHead {
                seq: 1,
                root: PathBuf::new(),
            }),
            Request::Git(GitRequest::ExplorerStatus {
                explorer: picker(),
                generation: 1,
                dir: PathBuf::new(),
            }),
            Request::Git(GitRequest::SyncCancel { jobs: Vec::new() }),
            Request::Search(SearchRequest::CancelGrep { picker: picker() }),
            Request::Shell(ShellRequest::Stop { jobs: vec![1] }),
        ] {
            assert_eq!(shown(&request, None), Shown::Nothing, "{request:?}");
        }
    }
}
