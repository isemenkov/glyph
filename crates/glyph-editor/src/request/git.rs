use std::path::PathBuf;

use glyph_core::Rope;
use glyph_git::{ChangedFile, ObjectId, Order, Repo, StashStep, SyncCommand};

use crate::document::DocumentId;
use crate::git::branch::{BranchChange, SwitchRef};
use crate::git::commit_files::CommitFile;
use crate::git::conflict::OperationStep;
use crate::git::log::{LogStart, RefsFor, SharedGraph};
use crate::git::reword::Reword;
use crate::git::status::{StageFile, StatusAt};
use crate::git::sync::Answer;
use crate::git::{Base, IndexWrite};
use crate::picker::PickerId;

/// What the git commands, the base diffs, the log and the syncs ask of
/// a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitRequest {
    /// The document has `path`, new or changed; find
    /// its repository and read its base.
    Repo { document: DocumentId, path: PathBuf },
    /// The document closed or lost its path; forget it.
    Forget { document: DocumentId },
    /// As `Diff`, against the state a review starts from; the answer goes
    /// to `Editor::set_review_changes`.
    ReviewDiff {
        document: DocumentId,
        version: u64,
        generation: u64,
        base: Base,
        text: Rope,
    },
    /// Compute the changes of `text`, the document at `version`, against
    /// `base` of `generation`; the answer goes to
    /// `Editor::set_git_changes`.
    Diff {
        document: DocumentId,
        version: u64,
        generation: u64,
        base: Base,
        text: Rope,
    },
    /// Write `write` as the index entry of the document's file at
    /// `path` if the entry is still the blob of `base`'s index side
    /// (none without one), then read the base again; `unstage` and
    /// `count` name what is done in the message.
    WriteIndex {
        document: DocumentId,
        path: PathBuf,
        base: Base,
        write: IndexWrite,
        unstage: bool,
        count: usize,
    },
    /// `git status` of the repository `at` names; with
    /// `glob`, only the files git's `:(glob)` pathspec matches from the
    /// root. The answer goes to `Editor::git_status_result` with `seq`.
    Status {
        seq: u64,
        at: StatusAt,
        glob: Option<String>,
    },
    /// `HEAD` of the repository holding the project root `root`, for the
    /// dashboard; the answer goes to `Editor::set_project_head` with
    /// `seq`.
    ProjectHead { seq: u64, root: PathBuf },
    /// `git status` of the repository holding `dir` for the explorer
    /// `explorer`; the answer goes to `Editor::explorer_git_status` with
    /// `explorer` and `generation`.
    ExplorerStatus {
        explorer: PickerId,
        generation: u64,
        dir: PathBuf,
    },
    /// Stage, or unstage, `files` of `repo`, one call for those without
    /// a text; `head` is whether `HEAD` names a commit. The open bases are
    /// read again and the outcome goes to `Editor::git_files_staged`.
    StageFiles {
        repo: Repo,
        head: bool,
        unstage: bool,
        files: Vec<StageFile>,
        /// The name of the conflicted file staged as resolved, said so in
        /// the message.
        resolve: Option<String>,
    },
    /// Continue or abort the merge, rebase, cherry-pick
    /// or revert stopped in the repository `at` names; continuing a
    /// rebase and aborting are refused when `modified`, the paths of the
    /// modified documents, has one in the repository. The outcome goes to
    /// `Editor::git_operation_done`.
    Operation {
        step: OperationStep,
        at: StatusAt,
        modified: Vec<PathBuf>,
    },
    /// Write the commit message document of the
    /// repository `at` names, for a new commit or, with `amend`, for
    /// amending `HEAD`; left as it is when `open` holds its path, the
    /// paths of the open message files. The answer goes to
    /// `Editor::git_commit_message` with `seq`.
    CommitMessage {
        seq: u64,
        at: StatusAt,
        amend: bool,
        open: Vec<PathBuf>,
    },
    /// Read the heading and staged files of the open commit message of
    /// `repo` again, for a new commit or, with `amend`, for amending
    /// `HEAD`, as comment lines starting with `comment`. The answer goes
    /// to `Editor::git_commit_comments` with `seq`.
    CommitComments {
        seq: u64,
        repo: Repo,
        comment: String,
        amend: bool,
    },
    /// `git commit` in `repo` with the message in `file`, lines starting
    /// with `comment` dropped, amending `HEAD` with `amend`; the outcome
    /// goes to `Editor::git_committed`. A second one waiting while one
    /// runs is dropped when that one commits.
    Commit {
        repo: Repo,
        file: PathBuf,
        comment: String,
        amend: bool,
    },
    /// Write the message document of commit `id` of `repo` for a reword,
    /// unless it is refused; with `confirmed` also for a commit a remote
    /// branch contains. The answer goes to `Editor::git_reword_message`
    /// with `seq`.
    RewordMessage {
        seq: u64,
        repo: Repo,
        id: ObjectId,
        confirmed: bool,
    },
    /// Give a commit the message in its file, rewriting the commits after
    /// it; the outcome goes to `Editor::git_reworded`. A second one
    /// waiting while one of its repository runs is dropped when that one
    /// rewords.
    Reword(Box<Reword>),
    /// The refs of the repository `at` names for the
    /// switch picker, refused when `modified`, the paths of the modified
    /// documents, has one in it, or a sync runs there; the outcome goes
    /// to `Editor::git_switch_refs` with `seq`.
    SwitchRefs {
        seq: u64,
        at: StatusAt,
        modified: Vec<PathBuf>,
    },
    /// `git switch` to `to` in the repository at `root`,
    /// refused as `SwitchRefs` is; the outcome goes to
    /// `Editor::git_branch_done`.
    Switch {
        root: PathBuf,
        to: SwitchRef,
        modified: Vec<PathBuf>,
    },
    /// A new branch `name` at `HEAD` of the repository
    /// `at` names, switched to; the outcome goes to
    /// `Editor::git_branch_done`.
    BranchCreate { at: StatusAt, name: String },
    /// Delete or rename a local branch of the repository at `root`,
    /// refused while a sync runs there; the outcome goes to
    /// `Editor::git_branch_changed` with `seq`.
    BranchChange {
        seq: u64,
        root: PathBuf,
        change: BranchChange,
    },
    /// `git stash push` in the repository `at` names, with untracked files
    /// too when `untracked`, refused when `modified`, the paths of the
    /// modified documents, has one in it, or a sync runs there; an empty
    /// `message` leaves git's own. The outcome goes to
    /// `Editor::git_stash_done`.
    Stash {
        at: StatusAt,
        message: String,
        untracked: bool,
        modified: Vec<PathBuf>,
    },
    /// The stashes of the repository `at` names; the answer goes to
    /// `Editor::git_stashes` with `seq`.
    Stashes { seq: u64, at: StatusAt },
    /// Apply, pop or drop the stash of commit `id` in the repository at
    /// `root`, the first two refused as `Stash` is; the outcome goes to
    /// `Editor::git_stash_done`.
    StashStep {
        root: PathBuf,
        id: ObjectId,
        step: StashStep,
        modified: Vec<PathBuf>,
    },
    /// `git fetch`, `pull` or `push` in the repository
    /// `at` names, a push with `remote` pushing there and setting the
    /// upstream; a pull is refused when `modified`, the paths of the
    /// modified documents, has one in the repository. Questions and
    /// the outcome go to `Editor::git_sync_ask` and `git_sync_done` with
    /// `job`, progress to the loader.
    Sync {
        job: u64,
        command: SyncCommand,
        at: StatusAt,
        remote: Option<String>,
        modified: Vec<PathBuf>,
    },
    /// The answer to question `ask` of a sync; `None` refuses it.
    SyncAnswer { ask: u64, answer: Option<Answer> },
    /// Stop the syncs `jobs`: their process groups are killed.
    SyncCancel { jobs: Vec<u64> },
    /// Load the git log from its top, in batches of `LOG_BATCH`
    /// commits laid out into `graph`; a load running stops.
    LogLoad {
        load: u64,
        start: LogStart,
        order: Order,
        /// One ref's history, else every ref's, or `HEAD`'s with `file`.
        scope: Option<String>,
        /// Only the commits that changed the file at this path.
        file: Option<PathBuf>,
        graph: SharedGraph,
    },
    /// The next batch of load `load`.
    LogMore { load: u64 },
    /// Stop load `load`: the log closed.
    LogStop { load: u64 },
    /// Read the refs and `HEAD` of the log's repository.
    LogRefs {
        load: u64,
        repo: Repo,
        purpose: RefsFor,
    },
    /// Read one commit's details for the details popup, with the diff of
    /// `file` in it.
    LogShow {
        load: u64,
        repo: Repo,
        id: ObjectId,
        file: Option<Box<ChangedFile>>,
    },
    /// Read the files commit `id` of the repository at `root` changed
    /// against `parent`, or against the empty tree for a root commit;
    /// the answer goes to `Editor::git_commit_files` with `seq`.
    CommitFiles {
        seq: u64,
        root: PathBuf,
        id: ObjectId,
        parent: Option<ObjectId>,
    },
    /// Read the text of a file of a commit and of its parent's version;
    /// the answer goes to `Editor::git_commit_file` with `seq`.
    CommitFile { seq: u64, file: Box<CommitFile> },
    /// `git blame` of the document's file at `path` in `repo` with `text`,
    /// the document as it is, after a byte order mark with `bom`, in
    /// place of the file; the answer goes to `Editor::git_blame` with
    /// `seq`. `commanded` shows the loader.
    Blame {
        seq: u64,
        document: DocumentId,
        repo: Repo,
        path: PathBuf,
        text: Rope,
        bom: bool,
        commanded: bool,
    },
}
