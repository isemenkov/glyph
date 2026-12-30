use std::path::PathBuf;
use std::time::Instant;

use glyph_editor::AgentRequest;

use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::Shown;
use crate::agent::{AgentDone, Agents};
use crate::lsp::Groups;

/// The coding agents running.
#[derive(Debug)]
pub(super) struct AgentDomain {
    agents: Agents,
}

impl AgentDomain {
    /// `trusted` is the file of the folders an agent may start in.
    pub(super) fn new(groups: &Groups, trusted: Option<PathBuf>) -> Self {
        Self {
            agents: Agents::new(groups.clone(), trusted),
        }
    }

    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: AgentRequest) {
        self.agents.request(ctx.editor, ctx.workers, request);
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, done: AgentDone) {
        self.agents.finished(ctx.editor, done, Instant::now());
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// Ends every agent, for the quit.
    pub(super) fn stop(&mut self) {
        self.agents.stop();
    }
}

/// The prompt's status line shows what the agent does.
pub(crate) const fn shown(_: &AgentRequest) -> Shown {
    Shown::Nothing
}

pub(super) const fn route(_: &AgentRequest) -> Route {
    Route::Refused("agents are not available over ssh")
}
