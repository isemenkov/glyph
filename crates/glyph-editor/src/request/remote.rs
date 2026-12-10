use crate::git::sync::Answer;

/// What the ssh connections of remote Glyphs need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteRequest {
    /// Read the `Host` names of the ssh client config; the answer goes
    /// to `Editor::set_ssh_hosts` with `seq`.
    SshHosts { seq: u64 },
    /// Start a Glyph on the `ssh://` target `target`.
    SshConnect { target: String },
    /// Connect a remote Glyph again.
    SshReconnect,
    /// The answer to question `ask` of the connection's ssh; `None`
    /// refuses it.
    RemoteAnswer { ask: u64, answer: Option<Answer> },
}
