pub mod blame;
pub(crate) mod branch;
pub(crate) mod commit;
pub(crate) mod commit_files;
pub(crate) mod conflict;
pub(crate) mod diff;
pub(crate) mod diff_split;
pub mod explorer;
pub mod log;
pub(crate) mod reword;
pub(crate) mod stash;
pub(crate) mod status;
pub(crate) mod sync;
pub(crate) mod tree;

use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_core::Rope;
pub use glyph_git::{ObjectId, Repo};

use crate::document::{Document, DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::git::diff::{Changes, ChangesBase, OldSide};
use crate::request::{GitRequest, Request};

/// The state of each git feature, owned by its module under `git`.
#[derive(Debug, Default)]
pub(crate) struct GitStates {
    status: status::StatusState,
    commit_files: commit_files::CommitFilesState,
    commit: commit::CommitState,
    reword: reword::RewordState,
    sync: sync::SyncState,
    branch: branch::BranchState,
    stash: stash::StashState,
    conflict: conflict::ConflictState,
    pub(crate) blame: blame::BlameState,
    splits: diff_split::DiffSplits,
    /// Loads of the git log asked for so far.
    log_loads: u64,
}

impl GitStates {
    /// Drops what each feature waits for, as when leaving the project;
    /// the log loads count on.
    pub(crate) fn leave(&mut self) {
        self.status.leave();
        self.commit_files.leave();
        self.commit.leave();
        self.reword.leave();
        self.sync.leave();
        self.branch.leave();
        self.stash.leave();
        self.conflict = conflict::ConflictState::default();
        self.blame.leave();
        self.splits.leave();
    }
}

/// One version of a file: its blob, and its text in work tree form
/// unless the blob is binary, not UTF-8, too large or a Git LFS pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub oid: ObjectId,
    pub text: Option<Rope>,
}

/// What a document is compared with: its file at `HEAD` and in the
/// index, each absent when the file is not there (a new file, no commit
/// yet, a conflict for the index).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Base {
    pub head: Option<Side>,
    pub index: Option<Side>,
}

impl Base {
    #[must_use]
    pub fn head_text(&self) -> Option<&Rope> {
        self.head.as_ref()?.text.as_ref()
    }

    /// The staged text and its blob, which tells whether the index moved
    /// since.
    #[must_use]
    pub fn index_text(&self) -> Option<(&Rope, &ObjectId)> {
        let side = self.index.as_ref()?;
        Some((side.text.as_ref()?, &side.oid))
    }
}

/// What staging or unstaging writes as a file's index entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexWrite {
    /// The file's bytes as on disk: byte order mark and line breaks as
    /// the document has them.
    Blob(Vec<u8>),
    /// No entry: a file not at `HEAD` with nothing staged.
    Remove,
}

/// Texts a document is compared with, and how it differs from them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Compared {
    pub(crate) base: Option<Base>,
    /// Raised whenever `base` changes.
    pub(crate) generation: u64,
    pub(crate) changes: Option<Changes>,
    /// Raised whenever `changes` is replaced.
    pub(crate) changes_serial: u64,
    /// The base generation `changes` was computed against.
    pub(crate) changes_generation: u64,
    /// The document version and base generation the last diff was
    /// asked for at.
    pub(crate) diff_asked: Option<(u64, u64)>,
    /// When the diff of an edited version is asked for.
    pub(crate) diff_due: Option<(u64, Instant)>,
}

impl Compared {
    fn clear(&mut self) {
        if self.base.take().is_some() {
            self.generation += 1;
        }
        self.set_changes(None);
        self.diff_due = None;
    }

    pub(crate) fn set_changes(&mut self, changes: Option<Changes>) {
        if self.changes.is_some() || changes.is_some() {
            self.changes = changes;
            self.changes_serial += 1;
        }
    }
}

/// A document's place in git.
#[derive(Debug, Clone, Default)]
pub(crate) struct GitState {
    asked: bool,
    repo: Option<Repo>,
    /// Against `HEAD` and the index.
    pub(crate) compared: Compared,
    /// Against the state a review of an agent's changes starts from, which
    /// is the `HEAD` side here; no refresh replaces it.
    pub(crate) review: Compared,
    /// What the state of `review` is called.
    pub(crate) review_name: &'static str,
    /// The newest refresh applied.
    refresh: u64,
    /// The old lines of the inline changes against `HEAD`, the index, then
    /// the review's state.
    pub(crate) old: [OldSide; 3],
    pub(crate) head: Option<glyph_git::Head>,
    /// The newest refresh whose `head` was applied.
    pub(crate) head_refresh: u64,
    pub(crate) operation: Option<glyph_git::Operation>,
    /// The path git knows the file by, while git reports it unmerged.
    pub(crate) unmerged: Option<std::path::PathBuf>,
    /// The newest refresh whose `operation` and `unmerged` were applied.
    pub(crate) merge_refresh: u64,
    pub(crate) conflicts: Vec<crate::git::conflict::Conflict>,
    /// The document version `conflicts` were parsed at.
    pub(crate) conflicts_version: Option<u64>,
    /// Raised whenever `conflicts` changes.
    pub(crate) conflicts_serial: u64,
    pub(crate) blame: blame::DocBlame,
}

impl GitState {
    fn clear(&mut self) {
        self.repo = None;
        self.head = None;
        self.operation = None;
        self.unmerged = None;
        self.conflicts_version = None;
        if !self.conflicts.is_empty() {
            self.conflicts.clear();
            self.conflicts_serial += 1;
        }
        self.compared.clear();
        self.blame = blame::DocBlame::default();
    }

    pub(crate) const fn against(&self, base: ChangesBase) -> &Compared {
        match base {
            ChangesBase::Head | ChangesBase::Index => &self.compared,
            ChangesBase::Review => &self.review,
        }
    }

    pub(crate) const fn against_mut(&mut self, base: ChangesBase) -> &mut Compared {
        match base {
            ChangesBase::Head | ChangesBase::Index => &mut self.compared,
            ChangesBase::Review => &mut self.review,
        }
    }

    /// Compares the document with `base` for a review, `name` what that
    /// state is called; `None` ends it.
    pub(crate) fn set_review(&mut self, base: Option<Base>, name: &'static str) {
        self.review_name = name;
        if self.review.base == base {
            return;
        }
        self.review.set_changes(None);
        self.review.diff_due = None;
        self.review.base = base;
        self.review.generation += 1;
    }
}

impl Document {
    /// The repository holding the file, once found.
    #[must_use]
    pub const fn git_repo(&self) -> Option<&Repo> {
        self.git.repo.as_ref()
    }

    /// The texts the document is compared with; `None` outside a
    /// repository, before the first read and for an untracked file.
    #[must_use]
    pub const fn git_base(&self) -> Option<&Base> {
        self.git.compared.base.as_ref()
    }

    /// Raised whenever `git_base` changes.
    #[must_use]
    pub const fn git_base_generation(&self) -> u64 {
        self.git.compared.generation
    }
}

impl Editor {
    /// The focused document's repository and path; without them the
    /// status bar says so.
    fn focused_repo_file(&mut self) -> Option<(Repo, PathBuf)> {
        let doc = self.focused_document();
        if let (Some(repo), Some(path)) = (doc.git_repo(), doc.path()) {
            return Some((repo.clone(), path.to_path_buf()));
        }
        let name = doc.name();
        self.set_message(if doc.path().is_some() {
            format!("{name} is not in a git repository")
        } else {
            format!("{name} is not a file in a git repository")
        });
        None
    }

    /// Asks for the repository of the document's path, forgetting what the old path had. Documents
    /// without a path or whole-file features have none, nor have hex dumps.
    pub(crate) fn ask_git(&mut self, id: DocumentId) {
        let Some(doc) = self.documents.get_mut(&id) else {
            return;
        };
        doc.git.clear();
        let path = doc
            .path
            .clone()
            .filter(|_| doc.whole_file_features() && doc.read_only != Some(ReadOnly::Hex));
        let asked = std::mem::replace(&mut doc.git.asked, path.is_some());
        match path {
            Some(path) => self
                .requests
                .push(Request::Git(GitRequest::Repo { document: id, path })),
            None if asked => self
                .requests
                .push(Request::Git(GitRequest::Forget { document: id })),
            None => {}
        }
    }

    /// Tells the git side a document is going.
    pub(crate) fn forget_git(&mut self, id: DocumentId) {
        if self.documents.get(&id).is_some_and(|doc| doc.git.asked) {
            self.requests
                .push(Request::Git(GitRequest::Forget { document: id }));
        }
    }

    /// The repository found for `path`; false and nothing changes when
    /// the document closed or has another path now. A different
    /// repository drops the base.
    pub fn set_git_repo(&mut self, document: DocumentId, path: &Path, repo: Option<Repo>) -> bool {
        let Some(doc) = self.documents.get_mut(&document) else {
            return false;
        };
        if !doc.git.asked || doc.path() != Some(path) {
            return false;
        }
        if doc.git.repo != repo {
            doc.git.clear();
            doc.git.repo = repo;
        }
        true
    }

    /// The base read by refresh number `refresh`; false and nothing
    /// changes when the document closed, has no repository, or a newer
    /// refresh was applied.
    pub fn set_git_base(&mut self, document: DocumentId, refresh: u64, base: Option<Base>) -> bool {
        let Some(doc) = self.documents.get_mut(&document) else {
            return false;
        };
        if doc.git.repo.is_none() || refresh <= doc.git.refresh {
            return false;
        }
        doc.git.refresh = refresh;
        let compared = &mut doc.git.compared;
        if compared.base != base {
            if base.is_none() {
                compared.set_changes(None);
            }
            compared.base = base;
            compared.generation += 1;
            compared.diff_due = None;
        }
        true
    }
}
