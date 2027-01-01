//! The git log's jobs: a load reading `git log` in batches, laid out
//! into the load's graph and sent as asked for, a file's history read
//! whole first; the refs; one commit's details, its changed files and the text of one of them.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};

use glyph_editor::{
    CommitFile, CommitText, Editor, GitRequest, LOG_BATCH, LogBatch, LogRow, LogStart, ObjectId,
    RefsFor, RefsState, Repo, SharedGraph,
};
use glyph_git::{
    ChangedFile, Commit, Details, FileCommit, HEAD_ARGS, HEAD_CHAIN_ARGS, IdReader, LogReader,
    Order, Patch, REFS_ARGS, Row, Scope, history_args, history_parents_args, link_history,
    log_args, parse_head, parse_history, parse_patch, parse_ref_list, parse_show, patch_args,
    show_args,
};
use log::{debug, warn};

use crate::activity::{Guard, Loader};
use crate::git::commit_files::{read_commit_file, read_commit_files};
use crate::git::{GitError, RunError, Runner, discover, discover_in, kill, message, relative};
use crate::workers::{Spawner, Workers};

/// Refs and commit details past this are not read.
const MAX_ANSWER: usize = 16 * 1024 * 1024;
const READ_CHUNK: usize = 64 * 1024;
const NOT_REPO: &str = "not a git repository";

/// A finished git log job.
#[derive(Debug)]
pub(crate) enum LogDone {
    Batch {
        load: u64,
        batch: LogBatch,
    },
    Failed {
        load: u64,
        message: String,
    },
    /// A load stopped or read to its end.
    Ended,
    Refs {
        load: u64,
        purpose: RefsFor,
        result: Result<RefsState, String>,
    },
    Details {
        load: u64,
        id: ObjectId,
        result: Result<(Details, Option<Patch>), String>,
    },
    CommitFiles {
        seq: u64,
        result: Result<Vec<ChangedFile>, String>,
    },
    CommitFile {
        seq: u64,
        file: Box<CommitFile>,
        result: Result<CommitText, String>,
    },
}

/// The running load: where to ask for its next batch and how to stop it.
#[derive(Debug)]
struct Running {
    load: u64,
    more: SyncSender<()>,
    stop: Arc<AtomicBool>,
    /// The process group of its `git log`, 0 before it starts.
    pid: Arc<AtomicI32>,
}

impl Running {
    fn stop(self) {
        self.stop.store(true, Ordering::Release);
        let pid = self.pid.load(Ordering::Acquire);
        if pid > 0 {
            kill(pid);
        }
    }
}

/// The git log's side of the binary: at most one load runs.
#[derive(Debug)]
pub(crate) struct GitLogJobs {
    runner: Runner,
    running: Option<Running>,
    batch: usize,
    loader: Loader,
}

impl GitLogJobs {
    pub(crate) fn new(runner: Runner) -> Self {
        Self {
            runner,
            running: None,
            batch: LOG_BATCH,
            loader: Loader::default(),
        }
    }

    /// Shows what runs in `loader`.
    pub(crate) fn set_loader(&mut self, loader: Loader) {
        self.loader = loader;
    }

    #[cfg(test)]
    pub(crate) const fn with_batch(mut self, batch: usize) -> Self {
        self.batch = batch;
        self
    }

    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop();
        }
    }

    /// The `Log…`, `CommitFiles` and `CommitFile` requests; others are
    /// ignored.
    pub(crate) fn request<T>(&mut self, workers: &Workers<T>, request: GitRequest)
    where
        T: From<LogDone> + Send + 'static,
    {
        let shown = matches!(
            request,
            GitRequest::LogRefs { .. }
                | GitRequest::LogShow { .. }
                | GitRequest::CommitFiles { .. }
                | GitRequest::CommitFile { .. }
        )
        .then(|| self.loader.of(&request))
        .flatten();
        match request {
            GitRequest::LogLoad {
                load,
                start,
                order,
                scope,
                file,
                graph,
            } => {
                let query = Query { order, scope, file };
                self.load(workers, load, start, query, graph);
            }
            GitRequest::LogMore { load } => {
                if let Some(running) = self.running.as_ref().filter(|r| r.load == load) {
                    running.more.try_send(()).ok();
                }
            }
            GitRequest::LogStop { load } => {
                if self.running.as_ref().is_some_and(|r| r.load == load) {
                    self.stop();
                }
            }
            GitRequest::LogRefs {
                load,
                repo,
                purpose,
            } => {
                let runner = self.runner.clone();
                let started = workers.blocking_held(
                    shown,
                    move || {
                        T::from(LogDone::Refs {
                            load,
                            purpose,
                            result: read_refs(&runner, &repo).map_err(|err| message(&err)),
                        })
                    },
                    move |message| {
                        T::from(LogDone::Refs {
                            load,
                            purpose,
                            result: Err(message),
                        })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                }
            }
            GitRequest::LogShow {
                load,
                repo,
                id,
                file,
            } => {
                let runner = self.runner.clone();
                let panicked = id.clone();
                let started = workers.blocking_held(
                    shown,
                    move || {
                        let result = read_details(&runner, &repo, &id, file.as_deref());
                        T::from(LogDone::Details { load, id, result })
                    },
                    move |message| {
                        T::from(LogDone::Details {
                            load,
                            id: panicked,
                            result: Err(message),
                        })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                }
            }
            request @ (GitRequest::CommitFiles { .. } | GitRequest::CommitFile { .. }) => {
                self.read_commit(workers, shown, request);
            }
            _ => {}
        }
    }

    /// Reads the files of a commit, or the text of one, for the editor.
    fn read_commit<T>(&self, workers: &Workers<T>, shown: Option<Guard>, request: GitRequest)
    where
        T: From<LogDone> + Send + 'static,
    {
        match request {
            GitRequest::CommitFiles {
                seq,
                root,
                id,
                parent,
            } => {
                let runner = self.runner.clone();
                let started = workers.blocking_held(
                    shown,
                    move || {
                        let result = read_commit_files(&runner, &root, &id, parent.as_ref());
                        T::from(LogDone::CommitFiles { seq, result })
                    },
                    move |message| {
                        T::from(LogDone::CommitFiles {
                            seq,
                            result: Err(message),
                        })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                }
            }
            GitRequest::CommitFile { seq, file } => {
                let runner = self.runner.clone();
                let panicked = file.clone();
                let started = workers.blocking_held(
                    shown,
                    move || {
                        let result = read_commit_file(&runner, &file);
                        T::from(LogDone::CommitFile { seq, file, result })
                    },
                    move |message| {
                        T::from(LogDone::CommitFile {
                            seq,
                            file: panicked,
                            result: Err(message),
                        })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                }
            }
            _ => {}
        }
    }

    /// Starts load `load`, stopping the one running.
    fn load<T>(
        &mut self,
        workers: &Workers<T>,
        load: u64,
        start: LogStart,
        query: Query,
        graph: SharedGraph,
    ) where
        T: From<LogDone> + Send + 'static,
    {
        self.stop();
        let (more, asked) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let pid = Arc::new(AtomicI32::new(0));
        let job = LoadJob {
            load,
            start,
            query,
            graph,
            batch: self.batch,
            asked,
            stop: Arc::clone(&stop),
            pid: Arc::clone(&pid),
        };
        let runner = self.runner.clone();
        let spawner = workers.spawner();
        let shown = self.loader.start("loading the log");
        let started = workers.blocking(
            move || T::from(job.run(&runner, &spawner, Some(shown))),
            move |message| {
                T::from(LogDone::Failed {
                    load,
                    message: format!("git log failed: {message}"),
                })
            },
        );
        match started {
            Ok(()) => {
                self.running = Some(Running {
                    load,
                    more,
                    stop,
                    pid,
                });
            }
            Err(message) => warn!("{message}"),
        }
    }

    /// Hands a finished job to the editor.
    pub(crate) fn finished(&mut self, editor: &mut Editor, done: LogDone) {
        match done {
            LogDone::Batch { load, batch } => {
                let done = batch.done;
                editor.git_log_batch(load, batch);
                if done && self.running.as_ref().is_some_and(|r| r.load == load) {
                    self.running = None;
                }
            }
            LogDone::Failed { load, message } => {
                if self.running.as_ref().is_some_and(|r| r.load == load) {
                    self.running = None;
                }
                editor.git_log_failed(load, &message);
            }
            LogDone::Ended => {}
            LogDone::Refs {
                load,
                purpose,
                result,
            } => {
                editor.git_log_refs(load, purpose, result);
            }
            LogDone::Details { load, id, result } => {
                editor.git_log_details(load, &id, result);
            }
            LogDone::CommitFiles { seq, result } => {
                editor.git_commit_files(seq, result);
            }
            LogDone::CommitFile { seq, file, result } => {
                editor.git_commit_file(seq, &file, result);
            }
        }
    }
}

/// The refs and `HEAD` of `repo`.
fn read_refs(runner: &Runner, repo: &Repo) -> Result<RefsState, GitError> {
    let out = runner.run(&repo.root, REFS_ARGS, None, MAX_ANSWER)?;
    let refs = parse_ref_list(&out);
    let head = match runner.run(&repo.root, HEAD_ARGS, None, MAX_ANSWER) {
        Ok(out) => parse_head(&out),
        Err(RunError::Failed(_)) => None,
        Err(err) => return Err(err.into()),
    };
    Ok(RefsState { refs, head })
}

/// Commit `id`, and with `file` its diff in the commit.
fn read_details(
    runner: &Runner,
    repo: &Repo,
    id: &ObjectId,
    file: Option<&ChangedFile>,
) -> Result<(Details, Option<Patch>), String> {
    let failed = |err: RunError| format!("git show failed: {}", message(&err.into()));
    let out = runner
        .run(&repo.root, &show_args(id), None, MAX_ANSWER)
        .map_err(failed)?;
    let details = parse_show(&out).ok_or_else(|| "git show gave unreadable output".to_owned())?;
    let patch = match file {
        Some(file) => {
            let out = runner
                .run(&repo.root, &patch_args(id, file), None, MAX_ANSWER)
                .map_err(failed)?;
            Some(parse_patch(&out))
        }
        None => None,
    };
    Ok((details, patch))
}

fn failure(err: &GitError) -> String {
    match err {
        GitError::Missing | GitError::Dubious(_) => message(err),
        GitError::Failed(line) => format!("git log failed: {line}"),
    }
}

/// What a load shows.
struct Query {
    order: Order,
    scope: Option<String>,
    file: Option<PathBuf>,
}

struct LoadJob {
    load: u64,
    start: LogStart,
    query: Query,
    graph: SharedGraph,
    batch: usize,
    asked: Receiver<()>,
    stop: Arc<AtomicBool>,
    pid: Arc<AtomicI32>,
}

impl LoadJob {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn failed(&self, message: String) -> LogDone {
        LogDone::Failed {
            load: self.load,
            message,
        }
    }

    fn repo(&self, runner: &Runner) -> Result<Repo, String> {
        match &self.start {
            LogStart::Repo(repo) => Ok(repo.clone()),
            LogStart::Discover { path, dir } => {
                let found = match path {
                    Some(path) => discover(runner, path).map_err(|err| failure(&err))?,
                    None => None,
                };
                match found {
                    Some(repo) => Ok(repo),
                    None => discover_in(runner, dir)
                        .map_err(|err| failure(&err))?
                        .ok_or_else(|| NOT_REPO.to_owned()),
                }
            }
        }
    }

    /// The first-parent chain the layout keeps in lane 0: `HEAD` alone
    /// for every ref, which the log shows before its parents; the whole
    /// chain for one ref or file, whose log may not show `HEAD`.
    fn chain(
        &self,
        runner: &Runner,
        root: &Path,
        head: Option<&ObjectId>,
    ) -> Result<Vec<ObjectId>, String> {
        let Some(head) = head else {
            return Ok(Vec::new());
        };
        if self.query.scope.is_none() && self.query.file.is_none() {
            return Ok(vec![head.clone()]);
        }
        let mut reader = IdReader::new();
        let mut ids = Vec::new();
        self.read(runner, root, HEAD_CHAIN_ARGS, |chunk| {
            ids.extend(reader.feed(chunk));
        })?;
        ids.extend(reader.finish());
        Ok(ids)
    }

    /// Hands the output of `git <args>` to `take` until it ends or the
    /// load stops.
    fn read<A: AsRef<OsStr>>(
        &self,
        runner: &Runner,
        root: &Path,
        args: &[A],
        mut take: impl FnMut(&[u8]),
    ) -> Result<(), String> {
        let mut stream = runner
            .stream(root, args)
            .map_err(|err| failure(&err.into()))?;
        self.pid.store(stream.pid(), Ordering::Release);
        let mut buf = vec![0; READ_CHUNK];
        let read = loop {
            if self.stopped() {
                break Ok(());
            }
            match stream.read(&mut buf) {
                Ok(0) => break stream.finish().map_err(|err| failure(&err.into())),
                Ok(n) => take(&buf[..n]),
                Err(err) => break Err(format!("git log failed: {err}")),
            }
        };
        self.pid.store(0, Ordering::Release);
        if self.stopped() { Ok(()) } else { read }
    }

    /// The history of the file at `path`, newest first, and its commits
    /// linked for the graph; empty when stopped.
    fn history(
        &self,
        runner: &Runner,
        repo: &Repo,
        path: &Path,
        head: Option<&ObjectId>,
    ) -> Result<(Vec<FileCommit>, Vec<Commit>), String> {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let inside =
            relative(repo, path).ok_or_else(|| format!("{name} is not in a git repository"))?;
        let tip = match (&self.query.scope, head) {
            (Some(scope), _) => scope.as_str(),
            (None, Some(_)) => "HEAD",
            (None, None) => return Err("no commits yet".to_owned()),
        };
        let mut out = Vec::new();
        let args = history_args(self.query.order, tip, &inside);
        self.read(runner, &repo.root, &args, |chunk| {
            out.extend_from_slice(chunk);
        })?;
        if self.stopped() {
            return Ok((Vec::new(), Vec::new()));
        }
        let (commits, skipped) = parse_history(&out);
        if skipped > 0 {
            warn!("git log: {skipped} records could not be read");
        }
        if commits.is_empty() {
            return Err(match &self.query.scope {
                Some(scope) => format!("{name} has no commits in {scope}"),
                None => format!("{name} has no commits"),
            });
        }
        out.clear();
        let args = history_parents_args(tip, &commits);
        self.read(runner, &repo.root, &args, |chunk| {
            out.extend_from_slice(chunk);
        })?;
        let linked = link_history(&commits, &out);
        Ok((commits, linked))
    }

    /// Reads a file's history whole, since its graph links commits past
    /// those not in it, and sends it in batches as asked for.
    fn run_history<T>(
        &self,
        runner: &Runner,
        spawner: &Spawner<T>,
        mut shown: Option<Guard>,
        (repo, refs): (Repo, RefsState),
        path: &Path,
    ) -> LogDone
    where
        T: From<LogDone> + Send + 'static,
    {
        let (commits, linked) = match self.history(runner, &repo, path, refs.head.as_ref()) {
            Ok(read) => read,
            Err(message) => return self.failed(message),
        };
        if self.stopped() {
            return LogDone::Ended;
        }
        let mut waiting = commits.into_iter();
        let mut first = Some((repo, refs));
        let mut left = linked.as_slice();
        loop {
            let (now, later) = left.split_at(self.batch.min(left.len()));
            left = later;
            let done = left.is_empty();
            let rows = self
                .graph_rows(now, done)
                .into_iter()
                .zip(waiting.by_ref())
                .map(|(graph, FileCommit { commit, file })| LogRow {
                    commit,
                    file: Some(Box::new(file)),
                    graph,
                })
                .collect();
            let (repo, refs) = first.take().unzip();
            let batch = LogDone::Batch {
                load: self.load,
                batch: LogBatch {
                    repo,
                    refs,
                    rows,
                    done,
                },
            };
            if done {
                return batch;
            }
            spawner.deliver(T::from(batch));
            drop(shown.take());
            if self.asked.recv().is_err() || self.stopped() {
                return LogDone::Ended;
            }
        }
    }

    /// Reads and sends the log; `shown` ends with the first batch.
    fn run<T>(self, runner: &Runner, spawner: &Spawner<T>, mut shown: Option<Guard>) -> LogDone
    where
        T: From<LogDone> + Send + 'static,
    {
        let repo = match self.repo(runner) {
            Ok(repo) => repo,
            Err(message) => return self.failed(message),
        };
        let refs = match read_refs(runner, &repo) {
            Ok(refs) => refs,
            Err(err) => return self.failed(failure(&err)),
        };
        let chain = match self.chain(runner, &repo.root, refs.head.as_ref()) {
            Ok(chain) => chain,
            Err(message) => return self.failed(message),
        };
        self.graph.lock().extend_head_chain(chain);
        if let Some(path) = &self.query.file {
            return self.run_history(runner, spawner, shown, (repo, refs), path);
        }
        let scope = match &self.query.scope {
            Some(name) => Scope::Ref(name),
            None => Scope::All,
        };
        let mut stream = match runner.stream(&repo.root, &log_args(self.query.order, scope)) {
            Ok(stream) => stream,
            Err(err) => return self.failed(failure(&err.into())),
        };
        self.pid.store(stream.pid(), Ordering::Release);
        if self.stopped() {
            return LogDone::Ended;
        }
        let mut first = Some((repo, refs));
        let mut reader = LogReader::new();
        let mut read: Vec<Commit> = Vec::new();
        let mut waiting: VecDeque<Commit> = VecDeque::new();
        let mut buf = vec![0; READ_CHUNK];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => read.extend(reader.feed(&buf[..n])),
                Err(err) => {
                    debug!("git log stopped: {err}");
                    break;
                }
            }
            if self.stopped() {
                return LogDone::Ended;
            }
            while read.len() >= self.batch {
                let rest = read.split_off(self.batch);
                let commits = std::mem::replace(&mut read, rest);
                let rows = self.lay(&commits, &mut waiting, false);
                let (repo, refs) = first.take().unzip();
                spawner.deliver(T::from(LogDone::Batch {
                    load: self.load,
                    batch: LogBatch {
                        repo,
                        refs,
                        rows,
                        done: false,
                    },
                }));
                drop(shown.take());
                if self.asked.recv().is_err() || self.stopped() {
                    return LogDone::Ended;
                }
            }
        }
        if self.stopped() {
            return LogDone::Ended;
        }
        read.extend(reader.finish());
        if reader.skipped() > 0 {
            warn!("git log: {} records could not be read", reader.skipped());
        }
        if let Err(err) = stream.finish() {
            let err: GitError = err.into();
            if first.is_some() {
                return self.failed(failure(&err));
            }
            warn!("{}", failure(&err));
        }
        let rows = self.lay(&read, &mut waiting, true);
        let (repo, refs) = first.take().unzip();
        LogDone::Batch {
            load: self.load,
            batch: LogBatch {
                repo,
                refs,
                rows,
                done: true,
            },
        }
    }

    /// Lays `commits` out; the rows the layout gives final go out with
    /// the commits waiting for them, all of them with `last`.
    fn lay(&self, commits: &[Commit], waiting: &mut VecDeque<Commit>, last: bool) -> Vec<LogRow> {
        waiting.extend(commits.iter().cloned());
        self.graph_rows(commits, last)
            .into_iter()
            .filter_map(|graph| {
                let commit = waiting.pop_front()?;
                Some(LogRow {
                    commit,
                    file: None,
                    graph,
                })
            })
            .collect()
    }

    /// The graph rows final after `commits`, all of them with `last`.
    fn graph_rows(&self, commits: &[Commit], last: bool) -> Vec<Row> {
        let mut graph = self.graph.lock();
        let mut rows = graph.push(commits);
        if last {
            rows.extend(graph.finish());
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use glyph_editor::{Invocation, LOG_NAME, PickerKind, Request};

    use super::*;
    use crate::activity::tests::Recorder;
    use crate::lsp::Groups;
    use crate::test_dir::TestDir;
    use crate::workers::WakeFn;

    fn git(dir: &Path, args: &[&str]) -> String {
        #[expect(
            clippy::disallowed_methods,
            reason = "git from PATH in a test's repository, with arguments the tests write"
        )]
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap_or_else(|err| panic!("git {args:?}: {err}"));
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A repository at `<dir>/r` with `commits` commits on `main` and a
    /// branch `side` off the first.
    fn repo_dir(name: &str, commits: usize) -> (TestDir, PathBuf) {
        let dir = TestDir::new(name);
        let root = fs::canonicalize(dir.path())
            .unwrap_or_else(|err| panic!("{err}"))
            .join("r");
        fs::create_dir_all(&root).unwrap_or_else(|err| panic!("{err}"));
        git(&root, &["init", "-q"]);
        for n in 0..commits {
            git(
                &root,
                &["commit", "-q", "--allow-empty", "-m", &format!("c{n}")],
            );
            if n == 0 {
                git(&root, &["branch", "side"]);
            }
        }
        (dir, root)
    }

    struct Harness {
        jobs: GitLogJobs,
        editor: Editor,
        workers: Workers<LogDone>,
    }

    impl Harness {
        fn new(root: &Path, batch: usize) -> Self {
            let mut editor = Editor::with_builtin_commands();
            editor.set_directories(root.to_path_buf(), root.to_path_buf());
            let wake: WakeFn = Arc::new(|| {});
            Self {
                jobs: GitLogJobs::new(Runner::new(Groups::default())).with_batch(batch),
                editor,
                workers: Workers::new(1, wake).unwrap_or_else(|err| panic!("{err}")),
            }
        }

        fn run(&mut self, command: &str) {
            self.editor
                .run(command, Invocation::new(Instant::now()))
                .unwrap_or_else(|err| panic!("{command}: {err}"));
        }

        fn until(&mut self, done: impl Fn(&Editor) -> bool) -> bool {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                for request in self.editor.take_requests() {
                    if let Request::Git(request) = request {
                        self.jobs.request(&self.workers, request);
                    }
                }
                if done(&self.editor) {
                    return true;
                }
                if Instant::now() > deadline {
                    return false;
                }
                for out in self.workers.take() {
                    self.jobs.finished(&mut self.editor, out);
                }
                thread::sleep(Duration::from_millis(10));
            }
        }

        fn lines(&self) -> usize {
            self.editor
                .git_log_document()
                .and_then(|doc| self.editor.document(doc).ok())
                .map_or(0, |doc| doc.text().len_lines())
        }
    }

    #[test]
    fn a_commit_is_read_file_by_file_and_a_missing_one_told() {
        let (_dir, root) = repo_dir("git-log-commit", 1);
        fs::write(root.join("new.txt"), "new\n").unwrap_or_else(|err| panic!("{err}"));
        git(&root, &["add", "new.txt"]);
        git(&root, &["commit", "-qm", "new"]);
        let id = |rev: &str| {
            glyph_git::ObjectId::parse(git(&root, &["rev-parse", rev]).trim())
                .unwrap_or_else(|| panic!("{rev}"))
        };
        let jobs = GitLogJobs::new(Runner::new(Groups::default()));
        let wake: WakeFn = Arc::new(|| {});
        let workers: Workers<LogDone> = Workers::new(1, wake).unwrap_or_else(|err| panic!("{err}"));
        let files = |commit: glyph_git::ObjectId, parent| {
            jobs.read_commit(
                &workers,
                None,
                GitRequest::CommitFiles {
                    seq: 4,
                    root: root.clone(),
                    id: commit,
                    parent,
                },
            );
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(LogDone::CommitFiles { seq: 4, result }) = workers.take().pop() {
                    return result;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }
        };
        let read = files(id("HEAD"), Some(id("HEAD~1"))).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(read.len(), 1);
        let missing = glyph_git::ObjectId::parse(&"a".repeat(40)).unwrap_or_else(|| panic!());
        assert!(files(missing, None).is_err());
    }

    #[test]
    fn the_log_loads_in_batches_as_the_view_nears_the_end() {
        let (_dir, root) = repo_dir("git-log-batches", 7);
        let mut harness = Harness::new(&root, 2);
        harness.run("git_log");
        assert!(harness.until(|editor| editor.git_log_document().is_some()));
        let doc = harness
            .editor
            .git_log_document()
            .unwrap_or_else(|| panic!());
        assert_eq!(harness.editor.focused_view().document(), doc);
        let document = harness
            .editor
            .document(doc)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(document.name(), LOG_NAME);
        assert!(document.read_only().is_some());
        assert!(
            harness.until(|editor| { editor.git_log_view(doc).is_some_and(|log| log.len() == 7) })
        );
        assert_eq!(harness.lines(), 7);
        let first = harness
            .editor
            .git_log_view(doc)
            .and_then(|log| log.commit(0).cloned());
        assert_eq!(first.map(|c| c.subject), Some("c6".to_owned()));
    }

    #[test]
    fn a_new_commit_reloads_on_refresh_and_a_filter_shows_one_branch() {
        let (_dir, root) = repo_dir("git-log-refresh", 3);
        let mut harness = Harness::new(&root, 2_000);
        harness.run("git_log");
        assert!(harness.until(|editor| editor.git_log_document().is_some()));
        assert!(harness.until(|editor| {
            editor
                .git_log_document()
                .and_then(|doc| editor.git_log_view(doc))
                .is_some_and(|log| log.len() == 3)
        }));
        git(&root, &["commit", "-q", "--allow-empty", "-m", "new"]);
        harness.run("git_log_refresh");
        let wait = |editor: &Editor| {
            editor
                .git_log_document()
                .and_then(|doc| editor.git_log_view(doc))
                .is_some_and(|log| log.len() == 4)
        };
        assert!(harness.until(wait));
        harness.run("git_log_filter");
        assert!(harness.until(|editor| {
            editor
                .picker()
                .is_some_and(|picker| !picker.walking() && picker.len() == 3)
        }));
        assert_eq!(
            harness.editor.picker().map(|p| p.kind().clone()),
            Some(PickerKind::Refs {
                mode: glyph_editor::RefsMode::Filter
            })
        );
        for key in ["down", "down", "ret"] {
            let key = glyph_config::Key::parse(key).unwrap_or_else(|err| panic!("{err}"));
            let press = glyph_editor::KeyPress::new(key);
            harness
                .editor
                .key(&press, Instant::now())
                .unwrap_or_else(|err| panic!("{err}"));
        }
        assert!(harness.until(|editor| {
            editor
                .git_log_document()
                .and_then(|doc| editor.git_log_view(doc))
                .is_some_and(|log| log.len() == 1)
        }));
        let doc = harness
            .editor
            .git_log_document()
            .unwrap_or_else(|| panic!());
        assert_eq!(
            harness
                .editor
                .document(doc)
                .map(glyph_editor::Document::name)
                .ok(),
            Some(format!("{LOG_NAME}: side"))
        );
    }

    #[test]
    fn outside_a_repository_the_log_says_so() {
        let dir = TestDir::new("git-log-none");
        let root = fs::canonicalize(dir.path()).unwrap_or_else(|err| panic!("{err}"));
        let mut harness = Harness::new(&root, 2);
        harness.run("git_log");
        assert!(harness.until(|editor| editor.message() == Some(NOT_REPO)));
        assert_eq!(harness.editor.git_log_document(), None);
    }

    #[test]
    fn a_load_shows_until_its_first_batch_not_while_held() {
        let (_dir, root) = repo_dir("git-log-shown", 5);
        let (loader, recorder) = Recorder::new();
        let mut harness = Harness::new(&root, 2);
        harness.jobs.set_loader(loader);
        harness.run("git_log");
        for request in harness.editor.take_requests() {
            if let Request::Git(request) = request {
                harness.jobs.request(&harness.workers, request);
            }
        }
        assert_eq!(recorder.said(), ["loading the log"]);
        let ended = recorder.clone();
        assert!(harness.until(move |_| ended.running().is_empty()));
        assert!(
            harness.jobs.running.is_some(),
            "the load waits to be asked for more"
        );
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }

    fn commit_all(root: &Path, message: &str) {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", message]);
    }

    impl Harness {
        /// `name` of the repository at `root` focused as a file of it.
        fn focus_file(&mut self, root: &Path, name: &str) {
            let path = root.join(name);
            let text = fs::read_to_string(&path).unwrap_or_else(|err| panic!("{err}"));
            let document = self
                .editor
                .open_document(glyph_core::Rope::from_str(&text), Some(path.clone()));
            self.editor
                .show_document(document)
                .unwrap_or_else(|err| panic!("{err}"));
            let runner = Runner::new(Groups::default());
            let repo = discover(&runner, &path).unwrap_or_else(|err| panic!("{err:?}"));
            assert!(self.editor.set_git_repo(document, &path, repo));
        }

        fn subjects(&self) -> Vec<String> {
            self.editor
                .git_log_document()
                .and_then(|doc| self.editor.git_log_view(doc))
                .map_or_default(|log| {
                    (0..log.len())
                        .filter_map(|n| Some(log.commit(n)?.subject.clone()))
                        .collect()
                })
        }

        fn popup(&self) -> Option<String> {
            let rows = self.editor.popups().hover()?.markup().rows(80);
            let rows: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
            Some(rows.join("\n"))
        }

        fn name(&self) -> String {
            self.editor.focused_document().name()
        }
    }

    #[test]
    fn a_files_history_follows_its_rename_and_opens_old_versions() {
        let (_dir, root) = repo_dir("git-log-file", 1);
        let numbers = |last: &str| {
            let lines: Vec<String> = (0..20).map(|n| n.to_string()).collect();
            format!("{}\n{last}\n", lines.join("\n"))
        };
        write(&root.join("a.txt"), &numbers("first"));
        commit_all(&root, "add");
        write(&root.join("other.txt"), "other\n");
        commit_all(&root, "unrelated");
        write(&root.join("a.txt"), &numbers("second"));
        write(&root.join("other.txt"), "changed\n");
        commit_all(&root, "edit");
        git(&root, &["mv", "a.txt", "b.txt"]);
        write(&root.join("b.txt"), &numbers("third"));
        commit_all(&root, "rename");
        write(&root.join("b.txt"), &numbers("fourth"));
        commit_all(&root, "again");
        let mut harness = Harness::new(&root, 3);
        harness.editor.set_popup_size(80, 100);
        harness.focus_file(&root, "b.txt");
        harness.run("git_log_file");
        assert!(harness.until(|editor| {
            editor
                .git_log_document()
                .and_then(|doc| editor.git_log_view(doc))
                .is_some_and(|log| log.len() == 4)
        }));
        assert_eq!(harness.subjects(), ["again", "rename", "edit", "add"]);
        assert_eq!(harness.name(), format!("{LOG_NAME}: b.txt"));
        let doc = harness
            .editor
            .git_log_document()
            .unwrap_or_else(|| panic!());
        let log = harness.editor.git_log_view(doc).unwrap_or_else(|| panic!());
        for n in 0..4 {
            let row = log.graph_row(n).unwrap_or_else(|| panic!("{n}"));
            assert_eq!((row.lane, row.cuts.len()), (0, 0), "{n}");
        }

        harness.run("move_line_down");
        harness.run("git_log_details");
        assert!(harness.until(|editor| editor.popups().hover().is_some()));
        let popup = harness.popup().unwrap_or_default();
        assert!(popup.contains("+1 −1 a.txt => b.txt"), "{popup}");
        assert!(popup.contains("-second\n+third"), "{popup}");

        harness.run("move_line_down");
        harness.editor.close_popups();
        harness.run("git_log_details");
        assert!(harness.until(|editor| editor.popups().hover().is_some()));
        let popup = harness.popup().unwrap_or_default();
        assert!(popup.contains("-first\n+second"), "{popup}");
        assert!(!popup.contains("other.txt"), "{popup}");

        let ret = glyph_config::Key::parse("ret").unwrap_or_else(|err| panic!("{err}"));
        harness
            .editor
            .key(&glyph_editor::KeyPress::new(ret), Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(harness.until(|editor| editor.focused_view().document() != doc));
        let hash = git(&root, &["rev-parse", "--short=7", "HEAD~2"]);
        assert_eq!(harness.name(), format!("a.txt @ {}", hash.trim()));
        let shown = harness.editor.focused_document();
        assert_eq!(shown.text().to_string(), numbers("second"));
        assert!(shown.read_only().is_some());
    }

    #[test]
    fn a_files_history_joins_the_branches_that_changed_it() {
        let (_dir, root) = repo_dir("git-log-file-merge", 1);
        let text = |first: &str, last: &str| format!("{first}\n{}{last}\n", "x\n".repeat(20));
        write(&root.join("a.txt"), &text("a", "z"));
        commit_all(&root, "add");
        git(&root, &["checkout", "-q", "-b", "topic"]);
        write(&root.join("a.txt"), &text("a", "topic"));
        commit_all(&root, "on topic");
        git(&root, &["checkout", "-q", "main"]);
        write(&root.join("a.txt"), &text("main", "z"));
        commit_all(&root, "on main");
        git(&root, &["merge", "-q", "--no-edit", "topic"]);
        write(&root.join("a.txt"), &text("last", "topic"));
        commit_all(&root, "last");
        let mut harness = Harness::new(&root, 2_000);
        harness.focus_file(&root, "a.txt");
        harness.run("git_log_file");
        assert!(harness.until(|editor| editor.git_log_document().is_some()));
        let subjects = harness.subjects();
        assert_eq!(subjects.len(), 4);
        assert_eq!((&*subjects[0], &*subjects[3]), ("last", "add"));
        let doc = harness
            .editor
            .git_log_document()
            .unwrap_or_else(|| panic!());
        let log = harness.editor.git_log_view(doc).unwrap_or_else(|| panic!());
        let main = subjects.iter().position(|s| s == "on main");
        let lane = |n: Option<usize>| n.and_then(|n| log.graph_row(n)).map(|row| row.lane);
        assert_eq!(lane(main), Some(0));
        assert_eq!(lane(Some(0)), Some(0));
        assert_eq!(lane(Some(3)), Some(0));
        assert_eq!(log.lanes(), 2);
        assert!((0..4).all(|n| log.graph_row(n).is_some_and(|row| row.cuts.is_empty())));
    }

    #[test]
    fn a_file_without_commits_has_no_history() {
        let (_dir, root) = repo_dir("git-log-file-new", 1);
        write(&root.join("new.txt"), "new\n");
        let mut harness = Harness::new(&root, 2);
        harness.focus_file(&root, "new.txt");
        harness.run("git_log_file");
        assert!(harness.until(|editor| editor.message() == Some("new.txt has no commits")));
        assert_eq!(harness.editor.git_log_document(), None);
        assert_eq!(harness.name(), "new.txt");
    }
}
