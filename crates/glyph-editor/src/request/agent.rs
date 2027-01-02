use std::path::PathBuf;

use glyph_agent::Rule;
use glyph_git::ObjectId;

use crate::agent::comments::SavedComment;
use crate::agent::review::saved::SavedConversation;
use crate::agent::review::{ReviewAsk, ReviewFile};

/// The coding agent of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentRequest {
    /// Whether the user trusts the folder `root`; the answer goes to
    /// `Editor::agent_trust`.
    Trusted { root: PathBuf },
    /// Remember that the user trusts the folder `root`.
    Trust { root: PathBuf },
    /// Say which account was last chosen in the project at `root`; the answer
    /// goes to `Editor::agent_account`.
    Account { root: PathBuf },
    /// Look for `folder`, the account chosen in the project at `root`, and
    /// remember it if it is there; the answer goes to
    /// `Editor::agent_account_found`.
    UseAccount { root: PathBuf, folder: PathBuf },
    /// Start the agent in `root` with the account in the folder `account`,
    /// or the one it takes by itself, to go on with `session` if given, and
    /// with what `rules` allow without a question; what it says goes to `Editor::agent_events` with `conversation`, its end to
    /// `Editor::agent_ended`.
    Start {
        conversation: u64,
        root: PathBuf,
        session: Option<String>,
        account: Option<PathBuf>,
        rules: Vec<Rule>,
    },
    /// Give the agent this message.
    Send { conversation: u64, message: Vec<u8> },
    /// Give the agent this message, which starts no turn; without a process
    /// it is dropped.
    Ask { conversation: u64, message: Vec<u8> },
    /// Start an agent that is only asked, with the account in the folder
    /// `account` or the one it takes by itself: the messages `first`, whose
    /// answers come soon, and `last`, which may take minutes, unless that is
    /// not wanted. What it says
    /// goes to `Editor::agent_usage_events` with `ask`, its end to
    /// `Editor::agent_usage_over`.
    AskUsage {
        ask: u64,
        account: Option<PathBuf>,
        first: Vec<Vec<u8>>,
        last: Option<Vec<u8>>,
    },
    /// End the agent that is only asked; it answers nothing any more.
    EndUsage { ask: u64 },
    /// End the agent and what it runs; it answers nothing any more.
    End { conversation: u64 },
    /// List the earlier conversations in `root` of the accounts in these
    /// folders, or without any of the one the agent takes by itself; the
    /// answer goes to `Editor::agent_conversations` with `ask`.
    List {
        ask: u64,
        root: PathBuf,
        accounts: Vec<PathBuf>,
    },
    /// Read what there is of the earlier conversation `session` in `root`,
    /// `kept` naming what Glyph kept of it; the answer goes to
    /// `Editor::agent_resumed`.
    Resume {
        conversation: u64,
        root: PathBuf,
        session: String,
        kept: Option<String>,
        account: Option<PathBuf>,
    },
    /// Keep this of the conversation in place of what was kept before.
    Keep {
        conversation: u64,
        root: PathBuf,
        saved: Box<SavedConversation>,
    },
    /// Save the state of the project at `root`; the answer goes to
    /// `Editor::agent_snapshot` with `step`.
    Snapshot {
        conversation: u64,
        step: u64,
        root: PathBuf,
    },
    /// Compare two states; the answer goes to `Editor::agent_review`.
    Review {
        conversation: u64,
        ask: Box<ReviewAsk>,
    },
    /// Read what a file held at both ends of a review; the answer goes to
    /// `Editor::agent_review_file`.
    ReviewFile {
        conversation: u64,
        seq: u64,
        file: Box<ReviewFile>,
    },
    /// Save the state `tree` with the files named as the states beside
    /// them hold them; the answer goes to `Editor::agent_reviewed`.
    Reviewed {
        conversation: u64,
        seq: u64,
        root: PathBuf,
        tree: ObjectId,
        files: Vec<(ObjectId, Vec<PathBuf>)>,
    },
    /// The conversation is closed: its saved states go, unless something
    /// of it was kept.
    Leave { conversation: u64 },
    /// Follow what all other running editors say of their conversations: which
    /// there are goes to `Editor::agent_editors`, what each says to
    /// `Editor::agent_told`.
    WatchEditors,
    /// No longer follow them, nor the agents in terminals.
    LeaveEditors,
    /// Follow the agents running on this computer with the accounts in these
    /// folders or the one the agent takes by itself: which there are goes to
    /// `Editor::agent_terminals`.
    WatchTerminals { accounts: Vec<PathBuf> },
    /// List the conversations kept of all projects; the answer goes to
    /// `Editor::agent_earlier` with `ask`. `accounts` as for `List`.
    ListClosed { ask: u64, accounts: Vec<PathBuf> },
    /// Have the editor of the project at `root`, started if there is none, go
    /// on with its conversation `session` in a window with the focus.
    TakeUp { root: PathBuf, session: String },
    /// Have the editor `editor`, of the project called `project`, open a
    /// window with the focus, which shows its conversation `conversation` if
    /// given and what that asks.
    OpenElsewhere {
        editor: String,
        conversation: Option<u64>,
        project: String,
    },
    /// Have the editor `editor` stop the turn `turn` of its conversation
    /// `conversation`, unless it is over.
    StopElsewhere {
        editor: String,
        conversation: u64,
        turn: u64,
    },
    /// Ask all other running editors once how their conversations stand; the
    /// answer goes to `Editor::agent_waiting_elsewhere` with `ask`.
    FindWaiting { ask: u64 },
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
