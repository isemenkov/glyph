use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use crate::config_files::Read;
use crate::config_watch::ConfigKey;
use crate::files::watch::Changed;
use crate::instance;
use crate::recovery::{Recovered, Restored, WriteDone};

/// Recovery files, the session file, the config and the project's
/// socket.
#[derive(Debug)]
pub(crate) enum SessionOutcome {
    RecoveryWritten(WriteDone),
    /// Documents crashed sessions left; `manual` for `:recover`.
    Scanned {
        manual: bool,
        found: Vec<Recovered>,
    },
    Restored(Restored),
    SessionWritten(Result<(), String>),
    /// The config files read again; `asked` by a command.
    ConfigRead {
        asked: bool,
        read: Result<Box<Read>, String>,
    },
    ConfigWatched(Changed<ConfigKey>),
    /// Another start in the project handed over its files.
    Joined(instance::Joined),
    /// Another Glyph asked for a window with a conversation.
    Show(instance::Show),
    /// Another Glyph asked to stop a turn.
    Stop(instance::Stop),
    /// Another Glyph wants to follow the conversations.
    Watch(UnixStream),
    /// The socket of the project at `root` claimed for a switch; `None`
    /// when the claim failed.
    Claimed {
        root: PathBuf,
        claim: Option<instance::Claim>,
    },
}
