use std::path::PathBuf;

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
}
