use std::error::Error;
use std::fmt;

use crate::layout::Axis;
use crate::view::ViewId;

mod agent;
mod file;
mod git;
mod lsp;
mod remote;
mod search;
mod session;
mod shell;
mod syntax;
mod ui;

pub use agent::AgentRequest;
pub use file::FileRequest;
pub use git::GitRequest;
pub use lsp::LspRequest;
pub use remote::RemoteRequest;
pub use search::SearchRequest;
pub use session::{SessionRequest, SettingChange};
pub use shell::ShellRequest;
pub use syntax::SyntaxRequest;
pub use ui::UiRequest;

/// How a picked project opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectOpen {
    /// This Glyph changes to the project in its window.
    Switch,
    /// The project opens in a window of its own; this Glyph stays.
    NewWindow,
}

/// An effect that needs I/O, by what it is about; the binary carries it
/// out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Git(GitRequest),
    Lsp(LspRequest),
    File(FileRequest),
    Search(SearchRequest),
    Syntax(SyntaxRequest),
    Remote(RemoteRequest),
    Session(SessionRequest),
    Shell(ShellRequest),
    Agent(AgentRequest),
    Ui(UiRequest),
}

/// Where an opened document is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Focused,
    /// In a new view split off `from`, or off the focused view once
    /// `from` is gone.
    Split {
        from: ViewId,
        axis: Axis,
    },
    /// In the views a restored session left waiting for this path, at
    /// their saved selections; focus stays and no jump is added. A file
    /// that cannot be opened closes those views instead of opening empty.
    Restored,
    /// In no view, for a workspace edit; a file that cannot be opened
    /// goes to `Editor::hidden_open_failed`.
    Hidden,
    /// In no view, as a tab; a file that cannot be opened says so as for
    /// `Focused`.
    Tab,
}

/// Why a system paste brought no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteError {
    NoText,
    NotUtf8,
    TooLarge,
    Unavailable,
    TimedOut,
    Failed(String),
}

impl fmt::Display for PasteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoText => f.write_str("clipboard has no text"),
            Self::NotUtf8 => f.write_str("clipboard text is not UTF-8"),
            Self::TooLarge => f.write_str("clipboard text too large"),
            Self::Unavailable => f.write_str("system clipboard not available"),
            Self::TimedOut => f.write_str("clipboard did not answer"),
            Self::Failed(why) => write!(f, "cannot read the clipboard: {why}"),
        }
    }
}

impl Error for PasteError {}
