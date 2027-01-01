use std::time::Instant;

use glyph_editor::AgentRequest;

use super::host::Host;
use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::Shown;
use crate::agent::{AgentDone, AgentFiles, Agents};
use crate::lsp::Groups;

/// The coding agents running.
#[derive(Debug)]
pub(super) struct AgentDomain {
    agents: Agents,
}

impl AgentDomain {
    pub(super) fn new(groups: &Groups, files: AgentFiles, host: &Host) -> Self {
        let mut agents = Agents::new(groups.clone(), files);
        agents.program.clone_from(&host.agent);
        Self { agents }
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

/// The prompt's status line shows what the agent does, and that it waits
/// for a state to be saved.
pub(crate) fn shown(request: &AgentRequest) -> Shown {
    match request {
        AgentRequest::Review { .. } => Shown::Label("reading what changed".to_owned()),
        AgentRequest::ReviewFile { file, .. } => {
            Shown::Label(format!("reading {}", file.file.path.display()))
        }
        AgentRequest::Reviewed { .. } => Shown::Label("marking as reviewed".to_owned()),
        AgentRequest::Trusted { .. }
        | AgentRequest::Trust { .. }
        | AgentRequest::Account { .. }
        | AgentRequest::UseAccount { .. }
        | AgentRequest::Start { .. }
        | AgentRequest::Send { .. }
        | AgentRequest::Ask { .. }
        | AgentRequest::AskUsage { .. }
        | AgentRequest::EndUsage { .. }
        | AgentRequest::End { .. }
        | AgentRequest::Snapshot { .. }
        | AgentRequest::Leave { .. }
        | AgentRequest::List { .. }
        | AgentRequest::Resume { .. }
        | AgentRequest::Keep { .. }
        | AgentRequest::LookAt { .. }
        | AgentRequest::ReadComments { .. }
        | AgentRequest::KeepComments { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(_: &AgentRequest) -> Route {
    Route::Refused("agents are not available over ssh")
}
