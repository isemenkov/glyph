use std::path::PathBuf;

use glyph_editor::OperationOutcome;

use super::Outcome;
use crate::files::watch::Changed;
use crate::git::GitDone;
use crate::git::branch::BranchDone;
use crate::git::commit::CommitDone;
use crate::git::log::LogDone;
use crate::git::reword::RewordDone;
use crate::git::stash::StashDone;
use crate::git::status::StatusDone;
use crate::git::sync::SyncDone;

/// What the git jobs read, wrote or ran, and the git dirs that changed.
#[derive(Debug)]
pub(crate) enum GitOutcome {
    Base(GitDone),
    Log(LogDone),
    Status(StatusDone),
    Commit(CommitDone),
    Reword(RewordDone),
    Sync(SyncDone),
    Branch(BranchDone),
    Stash(StashDone),
    Operation(OperationOutcome),
    Watched(Changed<PathBuf>),
}

impl From<LogDone> for Outcome {
    fn from(done: LogDone) -> Self {
        Self::Git(GitOutcome::Log(done))
    }
}

impl From<SyncDone> for Outcome {
    fn from(done: SyncDone) -> Self {
        Self::Git(GitOutcome::Sync(done))
    }
}

impl From<OperationOutcome> for Outcome {
    fn from(outcome: OperationOutcome) -> Self {
        Self::Git(GitOutcome::Operation(outcome))
    }
}

impl From<BranchDone> for Outcome {
    fn from(done: BranchDone) -> Self {
        Self::Git(GitOutcome::Branch(done))
    }
}

impl From<StashDone> for Outcome {
    fn from(done: StashDone) -> Self {
        Self::Git(GitOutcome::Stash(done))
    }
}

impl From<RewordDone> for Outcome {
    fn from(done: RewordDone) -> Self {
        Self::Git(GitOutcome::Reword(done))
    }
}

impl From<CommitDone> for Outcome {
    fn from(done: CommitDone) -> Self {
        Self::Git(GitOutcome::Commit(done))
    }
}

impl From<StatusDone> for Outcome {
    fn from(done: StatusDone) -> Self {
        Self::Git(GitOutcome::Status(done))
    }
}

impl From<GitDone> for Outcome {
    fn from(done: GitDone) -> Self {
        Self::Git(GitOutcome::Base(done))
    }
}

impl From<Changed<PathBuf>> for Outcome {
    fn from(changed: Changed<PathBuf>) -> Self {
        Self::Git(GitOutcome::Watched(changed))
    }
}
