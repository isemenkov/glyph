use std::path::PathBuf;

use glyph_editor::{
    BranchChange, DocumentId, GitRequest, OperationOutcome, OperationStep, StashStep,
};
use log::warn;

use super::host::Host;
use super::ssh::Route;
use super::{Ctx, Then, follow};
use crate::activity::{Guard, Loader, Shown, label, name};
use crate::files::watch::Changed;
use crate::git::branch::{BranchDone, BranchJobs};
use crate::git::commit::{CommitDone, CommitJobs};
use crate::git::conflict::OperationJobs;
use crate::git::log::{GitLogJobs, LogDone};
use crate::git::reword::{RewordDone, RewordJobs};
use crate::git::stash::{StashDone, StashJobs};
use crate::git::status::{StatusDone, StatusJobs};
use crate::git::sync::{SyncDone, SyncJobs};
use crate::git::{Git, GitDone, Runner};
use crate::lsp::Groups;
use crate::outcome::GitOutcome;
use crate::profile::JobKind;

/// The git jobs, and what shows while the log loads up to a commit.
#[derive(Debug)]
pub(super) struct GitDomain {
    base: Git,
    log: GitLogJobs,
    status: StatusJobs,
    commit: CommitJobs,
    reword: RewordJobs,
    sync: SyncJobs,
    branch: BranchJobs,
    stash: StashJobs,
    conflict: OperationJobs,
    jump: Option<Guard>,
}

impl GitDomain {
    pub(super) fn new(groups: &Groups, loader: &Loader, host: &Host) -> Self {
        let runner = || Runner::new(groups.clone());
        let (sync, branch, conflict, reword) = sync_jobs(groups, host);
        let stash = StashJobs::new(runner().untimed(), sync.busy());
        let mut domain = Self {
            base: Git::new(groups.clone()),
            log: GitLogJobs::new(runner()),
            status: StatusJobs::new(runner()),
            commit: CommitJobs::new(runner()),
            reword,
            sync,
            branch,
            stash,
            conflict,
            jump: None,
        };
        domain.base.set_loader(loader.clone());
        domain.log.set_loader(loader.clone());
        domain.status.set_loader(loader.clone());
        domain.commit.set_loader(loader.clone());
        domain.reword.set_loader(loader.clone());
        domain.sync.set_loader(loader.clone());
        domain.branch.set_loader(loader.clone());
        domain.stash.set_loader(loader.clone());
        domain.conflict.set_loader(loader.clone());
        domain
    }

    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: GitRequest) {
        match request {
            request @ (GitRequest::Repo { .. }
            | GitRequest::Forget { .. }
            | GitRequest::Diff { .. }
            | GitRequest::ReviewDiff { .. }
            | GitRequest::WriteIndex { .. }
            | GitRequest::ProjectHead { .. }
            | GitRequest::Blame { .. }) => {
                self.base.request(ctx.workers, request);
            }
            request @ (GitRequest::Status { .. }
            | GitRequest::ExplorerStatus { .. }
            | GitRequest::StageFiles { .. }) => {
                self.status.request(ctx.workers, request);
            }
            request @ (GitRequest::CommitMessage { .. }
            | GitRequest::CommitComments { .. }
            | GitRequest::Commit { .. }) => {
                self.commit.request(ctx.workers, request);
            }
            request @ (GitRequest::RewordMessage { .. } | GitRequest::Reword(_)) => {
                self.reword.request(ctx.workers, request);
            }
            request @ (GitRequest::SwitchRefs { .. }
            | GitRequest::Switch { .. }
            | GitRequest::BranchCreate { .. }
            | GitRequest::BranchChange { .. }) => {
                self.branch.request(ctx.workers, request);
            }
            request @ (GitRequest::Stash { .. }
            | GitRequest::Stashes { .. }
            | GitRequest::StashStep { .. }) => {
                self.stash.request(ctx.workers, request);
            }
            request @ GitRequest::Operation { .. } => {
                self.conflict.request(ctx.workers, request);
            }
            request @ (GitRequest::Sync { .. }
            | GitRequest::SyncAnswer { .. }
            | GitRequest::SyncCancel { .. }) => {
                self.sync.request(ctx.workers, request);
            }
            request @ (GitRequest::LogLoad { .. }
            | GitRequest::LogMore { .. }
            | GitRequest::LogStop { .. }
            | GitRequest::LogRefs { .. }
            | GitRequest::LogShow { .. }
            | GitRequest::CommitFiles { .. }
            | GitRequest::CommitFile { .. }) => {
                if matches!(request, GitRequest::LogStop { .. }) {
                    self.base.watch_log(ctx.workers, None);
                }
                self.log.request(ctx.workers, request);
            }
        }
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, outcome: GitOutcome) {
        match outcome {
            GitOutcome::Base(done) => self.base_done(ctx, done),
            GitOutcome::Log(done) => self.log_done(ctx, done),
            GitOutcome::Status(done) => self.status_done(ctx, done),
            GitOutcome::Commit(done) => self.commit_done(ctx, done),
            GitOutcome::Reword(done) => self.reword_done(ctx, done),
            GitOutcome::Sync(done) => self.sync_done(ctx, done),
            GitOutcome::Branch(done) => self.branch_done(ctx, done),
            GitOutcome::Stash(done) => self.stash_done(ctx, done),
            GitOutcome::Operation(outcome) => self.operation_done(ctx, outcome),
            GitOutcome::Watched(changed) => self.watched(ctx, changed),
        }
    }

    /// A status read or a write finished; a write moved the index the
    /// open documents' bases are read from.
    fn status_done(&mut self, ctx: &mut Ctx<'_>, done: StatusDone) {
        if self.status.finished(ctx.editor, ctx.workers, done) {
            self.base.refresh_all(ctx.editor, ctx.workers);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A commit message was written or a commit ran; a commit moves
    /// `HEAD` and the index, and git rewrites the message file. A commit
    /// that failed cancels a pending quit, so its message is seen.
    fn commit_done(&mut self, ctx: &mut Ctx<'_>, done: CommitDone) {
        if let Some(committed) = self.commit.finished(ctx.editor, ctx.workers, done) {
            if !committed {
                ctx.then(Then::CancelQuit("the commit failed"));
            }
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A reword's message was written or a reword ran; it moves `HEAD`,
    /// and hooks may change files. One that failed cancels a pending
    /// quit, so its message is seen.
    fn reword_done(&mut self, ctx: &mut Ctx<'_>, done: RewordDone) {
        if let Some(reworded) = self.reword.finished(ctx.editor, ctx.workers, done) {
            if !reworded {
                ctx.then(Then::CancelQuit("the reword failed"));
            }
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    fn base_done(&mut self, ctx: &mut Ctx<'_>, done: GitDone) {
        self.base.finished(ctx.editor, ctx.workers, done);
        ctx.then(Then::Redraw);
    }

    /// A sync told its progress, asked or ended; a push, pull or fetch
    /// that ended may have moved refs, `HEAD` and the files.
    fn sync_done(&mut self, ctx: &mut Ctx<'_>, done: SyncDone) {
        if self.sync.finished(ctx.editor, done) {
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A branch job answered; a switch or create moved `HEAD` and may
    /// have changed the files, a delete or rename the refs.
    fn branch_done(&mut self, ctx: &mut Ctx<'_>, done: BranchDone) {
        if BranchJobs::finished(ctx.editor, done) {
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A stash job answered; a stash, apply or pop changed the index and
    /// the files.
    fn stash_done(&mut self, ctx: &mut Ctx<'_>, done: StashDone) {
        if StashJobs::finished(ctx.editor, done) {
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A continue or abort finished; git may have moved `HEAD`, the
    /// index and files.
    fn operation_done(&mut self, ctx: &mut Ctx<'_>, outcome: OperationOutcome) {
        if OperationJobs::finished(ctx.editor, outcome) {
            self.base.refresh_all(ctx.editor, ctx.workers);
            ctx.editor.refresh_git_log();
            ctx.then(Then::CheckFiles);
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    fn log_done(&mut self, ctx: &mut Ctx<'_>, done: LogDone) {
        self.log.finished(ctx.editor, done);
        self.base.watch_log(ctx.workers, ctx.editor.git_log_repo());
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// A git dir changed; the git log reads its refs again when it is its
    /// repository's, the explorer its marks and the dashboard the branch.
    fn watched(&mut self, ctx: &mut Ctx<'_>, changed: Changed<PathBuf>) {
        let touched = self.base.watched(ctx.editor, ctx.workers, changed);
        if touched.log {
            ctx.editor.refresh_git_log();
        }
        if touched.explorer {
            ctx.editor.refresh_explorer_git();
        }
        if touched.project {
            ctx.editor.refresh_project_head();
        }
        if touched.log || touched.explorer || touched.project || touched.commit {
            ctx.then(Then::Requests);
        }
    }

    /// Watches the repositories the explorer, the dashboard and a commit
    /// message show.
    pub(super) fn watch(&mut self, ctx: &mut Ctx<'_>) {
        self.base
            .watch_explorer(ctx.workers, ctx.editor.explorer_repo());
        self.base
            .watch_project(ctx.workers, ctx.editor.project_repo());
        self.base
            .watch_commit(ctx.workers, ctx.editor.commit_repo());
    }

    /// Reads the bases of the open documents again.
    pub(super) fn refresh(&mut self, ctx: &mut Ctx<'_>) {
        self.base.refresh_all(ctx.editor, ctx.workers);
    }

    /// `document` was saved.
    pub(super) fn saved(&mut self, ctx: &mut Ctx<'_>, document: DocumentId) {
        self.base.saved(ctx.editor, ctx.workers, document);
    }

    /// Starts and ends what shows while the log loads up to a commit.
    pub(super) fn follow(&mut self, ctx: &mut Ctx<'_>) {
        let jumping = ctx.editor.git_log_jumping();
        follow(&mut self.jump, jumping, ctx.loader, "loading history");
    }

    /// Whether a commit or a reword runs.
    pub(super) const fn committing(&self) -> bool {
        self.commit.busy() || self.reword.busy()
    }
}

pub(super) const fn job_kind(outcome: &GitOutcome) -> Option<JobKind> {
    Some(match outcome {
        GitOutcome::Base(_) => JobKind::Git,
        GitOutcome::Status(_) => JobKind::GitStatus,
        GitOutcome::Log(_) => JobKind::GitLog,
        GitOutcome::Commit(_) => JobKind::GitCommit,
        GitOutcome::Reword(_) => JobKind::GitReword,
        GitOutcome::Branch(_) => JobKind::GitBranch,
        GitOutcome::Stash(_) => JobKind::GitStash,
        GitOutcome::Sync(_) => JobKind::GitSync,
        GitOutcome::Operation(_) => JobKind::GitOperation,
        GitOutcome::Watched(_) => return None,
    })
}

/// The push, pull and fetch jobs, with this program as their askpass
/// and its sockets in the runtime dir; when that cannot be made, nothing
/// can be asked. Then the branch jobs and the continue and abort jobs,
/// refused while a sync runs.
fn sync_jobs(groups: &Groups, host: &Host) -> (SyncJobs, BranchJobs, OperationJobs, RewordJobs) {
    let runtime = host.variable("XDG_RUNTIME_DIR");
    let sockets = match crate::askpass::socket_dir(runtime.as_deref(), rustix::process::getuid()) {
        Ok(dir) => Some(dir),
        Err(err) => {
            warn!("no directory for askpass sockets: {err}");
            None
        }
    };
    let sync = SyncJobs::new(
        Runner::new(groups.clone()).untimed(),
        host.exe().ok(),
        sockets,
    );
    let branch = BranchJobs::new(Runner::new(groups.clone()).untimed(), sync.busy());
    let operation = OperationJobs::new(Runner::new(groups.clone()).untimed(), sync.busy());
    let reword = RewordJobs::new(Runner::new(groups.clone()).untimed(), sync.busy());
    (sync, branch, operation, reword)
}

pub(crate) fn shown(request: &GitRequest) -> Shown {
    match request {
        GitRequest::LogMore { .. } => Shown::Followed,
        GitRequest::Sync { command, .. } => Shown::Label(format!("git {}", command.name())),
        GitRequest::CommitMessage { .. } | GitRequest::RewordMessage { .. } => {
            label("opening the commit message")
        }
        GitRequest::Commit { .. } => label("committing"),
        GitRequest::Reword(_) => label("rewording"),
        GitRequest::SwitchRefs { .. } => label("reading branches"),
        GitRequest::Switch { to, .. } => Shown::Label(format!("switching to {}", to.label())),
        GitRequest::BranchCreate { name, .. } => Shown::Label(format!("creating {name}")),
        GitRequest::BranchChange { change, .. } => Shown::Label(match change {
            BranchChange::Delete { name, .. } => format!("deleting {name}"),
            BranchChange::Rename { from, .. } => format!("renaming {from}"),
        }),
        GitRequest::Stash { .. } => label("stashing"),
        GitRequest::Stashes { .. } => label("reading stashes"),
        GitRequest::StashStep { step, .. } => label(match step {
            StashStep::Apply => "applying the stash",
            StashStep::Pop => "popping the stash",
            StashStep::Drop => "dropping the stash",
        }),
        GitRequest::Operation { step, .. } => label(match step {
            OperationStep::Continue => "continuing",
            OperationStep::CheckAbort | OperationStep::Abort => "aborting",
        }),
        GitRequest::StageFiles { unstage, .. } | GitRequest::WriteIndex { unstage, .. } => {
            label(if *unstage { "unstaging" } else { "staging" })
        }
        GitRequest::LogLoad { .. } => label("loading the log"),
        GitRequest::LogRefs { .. } => label("reading refs"),
        GitRequest::LogShow { .. } => label("reading the commit"),
        GitRequest::CommitFiles { .. } => label("reading the commit's files"),
        GitRequest::CommitFile { file, .. } => {
            Shown::Label(format!("reading {}", name(file.shown_path())))
        }
        GitRequest::Blame {
            commanded: true,
            path,
            ..
        } => Shown::Label(format!("reading the blame of {}", name(path))),
        GitRequest::Status { .. } => Shown::Rows,
        GitRequest::Repo { .. }
        | GitRequest::Forget { .. }
        | GitRequest::Diff { .. }
        | GitRequest::ReviewDiff { .. }
        | GitRequest::ProjectHead { .. }
        | GitRequest::Blame { .. }
        | GitRequest::ExplorerStatus { .. }
        | GitRequest::SyncAnswer { .. }
        | GitRequest::SyncCancel { .. }
        | GitRequest::LogStop { .. }
        | GitRequest::CommitComments { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &GitRequest) -> Route {
    match request {
        GitRequest::Repo { .. }
        | GitRequest::Forget { .. }
        | GitRequest::Diff { .. }
        | GitRequest::ReviewDiff { .. }
        | GitRequest::WriteIndex { .. }
        | GitRequest::Status { .. }
        | GitRequest::ProjectHead { .. }
        | GitRequest::ExplorerStatus { .. }
        | GitRequest::StageFiles { .. }
        | GitRequest::Operation { .. }
        | GitRequest::CommitMessage { .. }
        | GitRequest::CommitComments { .. }
        | GitRequest::Commit { .. }
        | GitRequest::RewordMessage { .. }
        | GitRequest::Reword(_)
        | GitRequest::SwitchRefs { .. }
        | GitRequest::Switch { .. }
        | GitRequest::BranchCreate { .. }
        | GitRequest::BranchChange { .. }
        | GitRequest::Stash { .. }
        | GitRequest::Stashes { .. }
        | GitRequest::StashStep { .. }
        | GitRequest::Sync { .. }
        | GitRequest::SyncAnswer { .. }
        | GitRequest::SyncCancel { .. }
        | GitRequest::LogLoad { .. }
        | GitRequest::LogMore { .. }
        | GitRequest::LogStop { .. }
        | GitRequest::LogRefs { .. }
        | GitRequest::LogShow { .. }
        | GitRequest::CommitFiles { .. }
        | GitRequest::CommitFile { .. }
        | GitRequest::Blame { .. } => Route::Idle,
    }
}
