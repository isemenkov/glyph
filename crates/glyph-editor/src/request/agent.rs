use std::path::PathBuf;

use glyph_git::ObjectId;

use crate::agent::comments::SavedComment;
use crate::agent::review::{ReviewAsk, ReviewFile};

/// The coding agent of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentRequest {
    /// Whether the user trusts the folder `root`; the answer goes to
    /// `Editor::agent_trust`.
    Trusted { root: PathBuf },
    /// Remember that the user trusts the folder `root`.
    Trust { root: PathBuf },
    /// Start the agent in `root`; what it says goes to
    /// `Editor::agent_events` with `conversation`, its end to
    /// `Editor::agent_ended`.
    Start { conversation: u64, root: PathBuf },
    /// Give the agent this message.
    Send { conversation: u64, message: Vec<u8> },
    /// End the agent and what it runs; it answers nothing any more.
    End { conversation: u64 },
    /// Save the state of the project at `root`; the answer goes to
    /// `Editor::agent_snapshot` with `step`.
    Snapshot { step: u64, root: PathBuf },
    /// Compare two states; the answer goes to `Editor::agent_review`.
    Review(Box<ReviewAsk>),
    /// Read what a file held at both ends of a review; the answer goes to
    /// `Editor::agent_review_file`.
    ReviewFile { seq: u64, file: Box<ReviewFile> },
    /// Save the state `tree` with the files named as the states beside
    /// them hold them; the answer goes to `Editor::agent_reviewed`.
    Reviewed {
        seq: u64,
        root: PathBuf,
        tree: ObjectId,
        files: Vec<(ObjectId, Vec<PathBuf>)>,
    },
    /// Delete the saved states.
    ForgetSnapshots,
    /// Say what the disk holds at `paths`, added in a conversation in
    /// `root`; the answer goes to `Editor::agent_files` with `ask`.
    LookAt {
        ask: u64,
        root: PathBuf,
        paths: Vec<PathBuf>,
    },
    /// Read the comments not sent yet of the project at `root`; the answer
    /// goes to `Editor::agent_comments`.
    ReadComments { root: PathBuf },
    /// Keep these comments of the project at `root` in place of those kept
    /// before.
    KeepComments {
        root: PathBuf,
        comments: Vec<SavedComment>,
    },
}
