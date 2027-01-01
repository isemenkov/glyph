use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_editor::AgentRequest;
use log::{debug, info, warn};

use super::host::Host;
use super::ssh::Route;
use super::window::TokenId;
use super::{App, Ctx, Then};
use crate::activity::Shown;
use crate::agent::peers::{PeerDone, Peers, Watchers};
use crate::agent::{AgentDone, AgentFiles, Agents, is_session};
use crate::instance::{self, Listening, Show};
use crate::lsp::Groups;
use crate::outcome::Outcome;
use crate::{RESUME, project, session};

/// The coding agents running, and what is said of them to other editors and
/// by them.
#[derive(Debug)]
pub(super) struct AgentDomain {
    agents: Agents,
    peers: Peers,
    watchers: Watchers,
    /// What names this editor to the others; `None` without a socket.
    own: Option<String>,
    /// Windows to ask other editors for, each once its token arrives.
    going: Vec<Going>,
}

/// A window of another editor that waits for the activation token asked for
/// it, until `deadline`.
#[derive(Debug)]
struct Going {
    token: TokenId,
    deadline: Instant,
    to: Elsewhere,
}

#[derive(Debug)]
pub(super) enum Elsewhere {
    /// Of the editor `editor`, with its conversation if one is given.
    Window {
        editor: String,
        conversation: Option<u64>,
    },
    /// Of the editor of the project at `root`, which goes on with the
    /// conversation `session`.
    TakeUp { root: PathBuf, session: String },
}

/// Where the sockets of running editors are.
fn sockets(host: &Host) -> io::Result<PathBuf> {
    let runtime = host
        .runtime()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    crate::askpass::socket_dir(Some(runtime.as_os_str()), rustix::process::getuid())
}

impl AgentDomain {
    pub(super) fn new(
        groups: &Groups,
        files: AgentFiles,
        host: &Host,
        listening: Option<&Listening>,
    ) -> Self {
        let mut agents = Agents::new(groups.clone(), files);
        agents.program.clone_from(&host.agent);
        Self {
            agents,
            peers: Peers::default(),
            watchers: Watchers::default(),
            own: listening.and_then(Listening::name),
            going: Vec::new(),
        }
    }

    /// This editor answers on another socket from now on, or on none.
    pub(super) fn is_now(&mut self, listening: Option<&Listening>) {
        self.watchers.clear();
        self.own = listening.and_then(Listening::name);
    }

    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: AgentRequest) {
        match request {
            AgentRequest::WatchEditors => match sockets(ctx.host) {
                Ok(dir) => self.peers.watch(ctx.workers, dir),
                Err(err) => warn!("cannot look for running editors: {err}"),
            },
            AgentRequest::LeaveEditors => {
                self.peers.leave();
                self.agents.terminals.leave();
            }
            request => self.agents.request(ctx.editor, ctx.workers, request),
        }
    }

    /// Another editor follows this one from now on.
    pub(super) fn watched(&mut self, ctx: &mut Ctx<'_>, stream: UnixStream) {
        debug!("another Glyph follows the conversations");
        self.watchers.add(ctx.workers, stream);
    }

    pub(super) fn tell_watchers(&mut self, ctx: &mut Ctx<'_>, now: Instant) {
        self.watchers.tell(ctx.editor, now);
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.going.iter().map(|going| going.deadline).min()
    }

    pub(super) fn token_done(&mut self, ctx: &mut Ctx<'_>, id: TokenId, token: String) {
        if let Some(at) = self.going.iter().position(|going| going.token == id) {
            let going = self.going.remove(at);
            go(ctx, going.to, Some(token));
        }
    }

    pub(super) fn token_timed_out(&mut self, ctx: &mut Ctx<'_>, now: Instant) {
        let late = self.going.extract_if(.., |going| going.deadline <= now);
        for going in late {
            debug!("no activation token in time");
            go(ctx, going.to, None);
        }
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, done: AgentDone) {
        match done {
            AgentDone::Peer(done) => {
                let own = self.own.as_deref();
                self.peers.finished(ctx.editor, ctx.workers, own, done);
            }
            AgentDone::Terminal(done) => {
                let terminals = &mut self.agents.terminals;
                terminals.finished(ctx.editor, ctx.workers, done);
            }
            done => self.agents.finished(ctx.editor, done, Instant::now()),
        }
        ctx.then(Then::Requests);
        ctx.then(Then::Redraw);
    }

    /// Ends every agent, for the quit.
    pub(super) fn stop(&mut self) {
        self.agents.stop();
    }
}

/// Asks the other editor for the window on a worker, or starts one.
fn go(ctx: &mut Ctx<'_>, to: Elsewhere, token: Option<String>) {
    let done = |done| Outcome::from(AgentDone::Peer(done));
    let dir = sockets(ctx.host).map_err(|err| err.to_string());
    let exe = ctx.host.exe().map_err(|err| err.to_string());
    let started = ctx.workers.blocking(
        move || {
            let went = match to {
                Elsewhere::Window {
                    editor,
                    conversation,
                } => dir.and_then(|dir| {
                    let path = instance::socket_of(&dir, &editor);
                    instance::go_to(&path, conversation, token.as_deref())
                }),
                Elsewhere::TakeUp { root, session } => {
                    match take_up(dir.ok().as_deref(), exe, &root, &session, token.as_deref()) {
                        Ok(true) => return done(PeerDone::Started(root)),
                        Ok(false) => Ok(()),
                        Err(why) => Err(why),
                    }
                }
            };
            done(PeerDone::Went(went))
        },
        move |message| done(PeerDone::Went(Err(message))),
    );
    if let Err(message) = started {
        ctx.editor.set_message(message);
    }
}

/// Has the Glyph of the project at `root` go on with the conversation, one
/// started for it if none has a socket in `dir`; whether one was.
fn take_up(
    dir: Option<&Path>,
    exe: Result<PathBuf, String>,
    root: &Path,
    session: &str,
    token: Option<&str>,
) -> Result<bool, String> {
    if !root.is_dir() {
        return Err(format!("{} no longer exists", root.display()));
    }
    if let Some(dir) = dir {
        let path = instance::socket_of(dir, &session::key_in(None, root));
        if instance::take_up(&path, session, token)? {
            return Ok(false);
        }
    }
    if !is_session(session) {
        return Err("what names the conversation cannot be used".to_owned());
    }
    let mut command = project::command(&exe?, root, token);
    command.args([RESUME, session]);
    project::start(command)
        .map(|()| true)
        .map_err(|err| format!("cannot start Glyph: {err}"))
}

impl App {
    /// Has another editor open a window with the focus, once the compositor
    /// gave a token for it.
    pub(super) fn go_elsewhere(&mut self, to: Elsewhere) {
        if let Some(token) = self.ask_token() {
            self.agent.going.push(Going {
                token,
                deadline: Instant::now() + project::TOKEN_WAIT,
                to,
            });
        } else {
            domain!(self, go(to, None));
        }
    }

    /// Opens a window with the conversation another editor asked for; none
    /// for one closed meanwhile, which it is told.
    pub(super) fn show_asked(&mut self, show: Show) {
        let Show {
            conversation,
            token,
            asker,
        } = show;
        if !self.editor.has_agent(conversation) {
            asker.answer(Err("that conversation is closed".to_owned()));
            return;
        }
        info!("another Glyph asked for a conversation");
        let window = self.editor.new_window();
        if let Some(token) = token {
            self.joined_tokens.insert(window, token);
        }
        self.in_window(window, false, |app| {
            app.editor.show_agent_here(conversation);
            app.requests();
        });
        self.requests();
        asker.answer(Ok(()));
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
        | AgentRequest::WatchEditors
        | AgentRequest::LeaveEditors
        | AgentRequest::OpenElsewhere { .. }
        | AgentRequest::WatchTerminals { .. }
        | AgentRequest::ListClosed { .. }
        | AgentRequest::TakeUp { .. }
        | AgentRequest::ReadComments { .. }
        | AgentRequest::KeepComments { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &AgentRequest) -> Route {
    match request {
        // Of this computer.
        AgentRequest::WatchEditors
        | AgentRequest::LeaveEditors
        | AgentRequest::WatchTerminals { .. }
        | AgentRequest::ListClosed { .. }
        | AgentRequest::TakeUp { .. }
        | AgentRequest::OpenElsewhere { .. } => Route::Here,
        _ => Route::Refused("agents are not available over ssh"),
    }
}
