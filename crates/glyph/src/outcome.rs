//! What the worker jobs answer the event loop with, by what it is about.

mod file;
mod git;
mod remote;
mod search;
mod session;
mod shell;
mod syntax;
mod ui;

pub(crate) use self::file::{FileOutcome, RereadDone};
pub(crate) use self::git::GitOutcome;
pub(crate) use self::remote::RemoteOutcome;
pub(crate) use self::search::SearchOutcome;
pub(crate) use self::session::SessionOutcome;
pub(crate) use self::shell::ShellOutcome;
pub(crate) use self::syntax::SyntaxOutcome;
pub(crate) use self::ui::UiOutcome;

use crate::agent::AgentDone;
use crate::lsp::LspDone;

/// A finished worker job.
#[derive(Debug)]
pub(crate) enum Outcome {
    Git(GitOutcome),
    Lsp(LspDone),
    File(FileOutcome),
    Search(SearchOutcome),
    Syntax(SyntaxOutcome),
    Remote(RemoteOutcome),
    Session(SessionOutcome),
    Shell(ShellOutcome),
    Agent(AgentDone),
    Ui(UiOutcome),
}

impl From<AgentDone> for Outcome {
    fn from(done: AgentDone) -> Self {
        Self::Agent(done)
    }
}

impl From<LspDone> for Outcome {
    fn from(done: LspDone) -> Self {
        Self::Lsp(done)
    }
}
