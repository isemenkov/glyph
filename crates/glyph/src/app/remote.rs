//! A remote Glyph's connection: its states and questions, and the target
//! placed once connected.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::{env, io};

use glyph_editor::remote::RemoteStatus;
use glyph_editor::{Answer, Place, ProjectOpen, RemoteRequest};
use glyph_remote::{Target, TargetPath};
use log::{debug, info, warn};

use super::host::Host;
use super::ssh::Route;
use super::{App, Ctx, Then};
use crate::activity::{Guard, Loader, Shown};
use crate::instance;
use crate::outcome::{Outcome, RemoteOutcome, SessionOutcome};
use crate::remote::{self, Asker, Backend, Client, Remote, Spawn, State, ssh_config};
use crate::workers::Spawner;

/// What a remote Glyph's connection tells the event loop.
#[derive(Debug)]
pub(crate) enum RemoteEvent {
    State(State),
    /// Ssh asks `prompt`; the answer goes to `reply`, `None` refusing.
    Ask {
        prompt: String,
        reply: mpsc::Sender<Option<Answer>>,
    },
    /// Where the target points, once connected, and what shows until the
    /// project is entered.
    Placed {
        result: io::Result<remote::Place>,
        shown: Option<Guard>,
    },
    /// The project's socket claimed for the place.
    Claimed {
        place: remote::Place,
        claim: instance::Claim,
        shown: Option<Guard>,
    },
}

/// A remote Glyph's own state in the app.
#[derive(Debug, Default)]
pub(super) struct RemoteDomain {
    asks: BTreeMap<u64, mpsc::Sender<Option<Answer>>>,
    next_ask: u64,
    /// The target's place once known: requests that need the working
    /// directory or the project root wait for it.
    pub(super) place: Option<remote::Place>,
    /// Whether the place is being found or its socket claimed.
    pub(super) placing: bool,
    pub(super) home: Option<PathBuf>,
    /// The `ssh://` target `ssh_connect` starts a Glyph on once the
    /// activation token arrives.
    pub(super) launch: Option<String>,
    lsp_logged: bool,
}

impl RemoteDomain {
    fn place_remote(&mut self, ctx: &mut Ctx<'_>, remote: Remote) {
        self.placing = true;
        let loader = ctx.loader.clone();
        let path = shown_path(&remote.target.path);
        let started = ctx.workers.blocking(
            move || {
                let connected = remote.client.session().is_ok();
                let shown =
                    connected.then(|| loader.start(format!("opening {path} on {}", remote.host())));
                let result = Backend::place(&remote);
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Placed { result, shown }))
            },
            |message| {
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Placed {
                    result: Err(io::Error::other(message)),
                    shown: None,
                }))
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            self.place_failed(ctx, message);
        }
    }

    /// The place will not be known: what waits for it ends, and the
    /// dashboard keeps the reason.
    fn place_failed(&mut self, ctx: &mut Ctx<'_>, message: String) {
        self.placing = false;
        ctx.editor.remote_place_failed(&message);
        ctx.editor.set_remote_error(message.clone());
        ctx.editor.set_message(message);
    }

    fn remote_state(&mut self, ctx: &mut Ctx<'_>, state: State) {
        let status = match &state {
            State::Connecting => RemoteStatus::Connecting,
            State::Connected => RemoteStatus::Connected,
            State::Lost(_) | State::Failed(_) => RemoteStatus::Down,
        };
        if state != State::Connecting {
            ctx.editor.ssh_questions_end();
            for (_, reply) in std::mem::take(&mut self.asks) {
                reply.send(None).ok();
            }
        }
        match state {
            State::Lost(message) | State::Failed(message) => {
                ctx.editor.set_remote_error(message.clone());
                ctx.editor.set_message(message);
            }
            State::Connected if self.place.is_some() => {
                let host = ctx.backend.remote().map_or_default(|r| r.host().to_owned());
                ctx.editor.set_message(format!("connected to {host}"));
                ctx.then(Then::CheckFiles);
            }
            State::Connected | State::Connecting => {}
        }
        ctx.editor.set_remote_status(status);
    }

    /// Claims the socket of the place's project on the target: a Glyph
    /// running there takes the file and this one quits.
    fn claim_remote(&mut self, ctx: &mut Ctx<'_>, place: remote::Place, shown: Option<Guard>) {
        let Some(remote) = ctx.backend.remote() else {
            return;
        };
        let target = remote.target.authority();
        let runtime = ctx.host.runtime();
        let token: Option<String> = None;
        let files: Vec<PathBuf> = place.file.iter().cloned().collect();
        let fallback = place.clone();
        let started = ctx.workers.blocking(
            move || {
                let claim = instance::claim_on(
                    runtime.as_deref(),
                    Some(&target),
                    &place.root,
                    &files,
                    token.as_deref(),
                );
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Claimed {
                    place,
                    claim,
                    shown,
                }))
            },
            move |_| {
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Claimed {
                    place: fallback,
                    claim: instance::Claim::Alone,
                    shown: None,
                }))
            },
        );
        if let Err(message) = started {
            warn!("{message}");
            self.place_failed(ctx, message);
        }
    }

    /// The answer to ssh's question `ask`.
    fn remote_answer(&mut self, ask: u64, answer: Option<Answer>) {
        if let Some(reply) = self.asks.remove(&ask) {
            reply.send(answer).ok();
        }
    }

    /// `ssh_reconnect`: the next request may connect, and one starts.
    fn ssh_reconnect(&mut self, ctx: &mut Ctx<'_>) {
        let Some(remote) = ctx.backend.remote().cloned() else {
            ctx.editor.set_message("not connected over ssh");
            return;
        };
        if !remote.client.allow_retry() {
            return;
        }
        if self.place.is_none() {
            self.place_remote(ctx, remote);
            return;
        }
        let started = ctx.workers.blocking(
            move || {
                let state = match remote.client.session() {
                    Ok(_) => State::Connected,
                    Err(err) => State::Failed(err.to_string()),
                };
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::State(state)))
            },
            |message| {
                Outcome::Remote(RemoteOutcome::Event(RemoteEvent::State(State::Failed(
                    message,
                ))))
            },
        );
        if let Err(message) = started {
            warn!("{message}");
        }
    }

    /// False the first time: the missing servers are logged once.
    pub(super) fn logged_lsp(&mut self) -> bool {
        std::mem::replace(&mut self.lsp_logged, true)
    }
}

impl App {
    pub(super) fn remote_request(&mut self, request: RemoteRequest) {
        match request {
            RemoteRequest::SshConnect { target } => self.ssh_connect(target),
            RemoteRequest::SshHosts { seq } => domain!(self, read_ssh_hosts(seq)),
            RemoteRequest::SshReconnect => domain!(self.remote.ssh_reconnect()),
            RemoteRequest::RemoteAnswer { ask, answer } => self.remote.remote_answer(ask, answer),
        }
    }

    pub(super) fn remote_finished(&mut self, outcome: RemoteOutcome) {
        match outcome {
            RemoteOutcome::Event(event) => self.remote_event(event),
            RemoteOutcome::SshHosts { seq, hosts } => self.editor.set_ssh_hosts(seq, hosts),
        }
    }

    /// Starts connecting a remote Glyph and finding where its target
    /// points.
    pub(super) fn start_remote(&mut self) {
        let Some(remote) = self.backend.remote().cloned() else {
            return;
        };
        info!("remote Glyph on {}", remote.target);
        domain!(self.remote.place_remote(remote));
    }

    fn remote_event(&mut self, event: RemoteEvent) {
        match event {
            RemoteEvent::State(state) => domain!(self.remote.remote_state(state)),
            RemoteEvent::Ask { prompt, reply } => {
                self.remote.next_ask += 1;
                let ask = self.remote.next_ask;
                self.remote.asks.insert(ask, reply);
                self.editor.ssh_ask(ask, prompt);
            }
            RemoteEvent::Placed {
                result: Ok(place),
                shown,
            } => domain!(self.remote.claim_remote(place, shown)),
            RemoteEvent::Placed {
                result: Err(err), ..
            } => {
                let host = self
                    .backend
                    .remote()
                    .map_or_default(|r| r.host().to_owned());
                let message = match err.kind() {
                    io::ErrorKind::NotConnected | io::ErrorKind::ConnectionAborted => {
                        err.to_string()
                    }
                    _ => format!("cannot open {host}: {err}"),
                };
                warn!("{message}");
                domain!(self.remote.place_failed(message));
            }
            RemoteEvent::Claimed {
                place,
                claim,
                shown,
            } => {
                self.enter_remote(place, claim);
                self.requests();
                drop(shown);
            }
        }
        self.requests();
        self.redraw_soon();
    }

    /// Takes the place: working directory and root set, the session of
    /// the root on the target restored, or the named file opened.
    fn enter_remote(&mut self, place: remote::Place, claim: instance::Claim) {
        self.remote.placing = false;
        let listening = match claim {
            instance::Claim::Joined => {
                info!("{} runs in another Glyph, quitting", place.root.display());
                self.quitting = Some(false);
                return;
            }
            instance::Claim::Own(listening) => Some(listening),
            instance::Claim::Alone => None,
        };
        if let Some(listening) = &listening {
            let spawner = self.workers.spawner();
            listening.deliver(move |joined| {
                spawner.deliver(Outcome::Session(SessionOutcome::Joined(joined)));
            });
        }
        self.session.instance = listening;
        info!(
            "remote working directory {}, project root {}",
            place.dir.display(),
            place.root.display()
        );
        self.remote.home = self
            .backend
            .remote()
            .and_then(|remote| remote.client.session().ok())
            .map(|session| session.home.clone());
        self.editor.set_remote_home(self.remote.home.clone());
        self.editor
            .set_directories(place.dir.clone(), place.root.clone());
        self.retitle();
        let restore = self.session.config.settings.config.restore_session;
        let files = self
            .session
            .saver
            .files_for(&place.root, restore && place.file.is_none());
        if let Some(job) = self.session.saver.switch(&self.editor, files.clone())
            && let Err(err) = job.run()
        {
            warn!("cannot save the session: {err}");
        }
        let file = place.file.clone();
        self.remote.place = Some(place);
        self.editor.set_remote_placed();
        if let Some(file) = file {
            self.open_file(&file, Place::Focused);
        } else {
            let workspace = files
                .as_ref()
                .filter(|_| restore)
                .map(crate::session::load_workspace);
            match workspace {
                Some(Ok(Some(workspace))) => {
                    self.editor.restore_session(workspace.active_first());
                }
                Some(Err(problem)) => self.editor.set_message(problem),
                Some(Ok(None)) | None => {}
            }
        }
        self.check_walk();
    }

    /// `path` as typed in a remote Glyph: `~` the remote home, relative
    /// to the remote working directory.
    pub(super) fn remote_typed(&self, typed: &Path) -> io::Result<PathBuf> {
        let not_yet = || {
            let host = self
                .backend
                .remote()
                .map_or_default(|r| r.host().to_owned());
            io::Error::new(
                io::ErrorKind::NotConnected,
                format!("connecting to {host}…"),
            )
        };
        if typed.is_absolute() {
            return Ok(typed.to_path_buf());
        }
        if let Ok(rest) = typed.strip_prefix("~") {
            let home = self.remote.home.as_ref().ok_or_else(not_yet)?;
            return Ok(if rest.as_os_str().is_empty() {
                home.clone()
            } else {
                home.join(rest)
            });
        }
        if self.remote.place.is_none() {
            return Err(not_yet());
        }
        Ok(self.editor.working_dir().join(typed))
    }

    /// `ssh_connect`'s target: a Glyph is started on it, given the
    /// activation token once the compositor sends it.
    pub(super) fn ssh_connect(&mut self, target: String) {
        if let Err(err) = Target::parse(target.as_bytes()) {
            self.editor.set_message(format!("{target}: {err}"));
            return;
        }
        if self.session.launch.is_some() {
            return;
        }
        let shown = self.loader.start(format!("starting Glyph on {target}"));
        self.remote.launch = Some(target);
        let dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        self.ask_launch_token(dir, ProjectOpen::NewWindow, shown);
    }

    /// Starts a Glyph on `target` in `dir`.
    pub(super) fn launch_ssh(&mut self, dir: &Path, target: &str, token: Option<&str>) {
        let started = self.host.exe().and_then(|exe| {
            let mut command = crate::project::command(&exe, dir, token);
            command.arg("--").arg(target);
            crate::project::start(command)
        });
        match started {
            Ok(()) => {
                info!("started Glyph on {target}");
                self.editor
                    .set_message(format!("started Glyph on {target}"));
            }
            Err(err) => {
                warn!("cannot start Glyph on {target}: {err}");
                self.editor
                    .set_message(format!("cannot start Glyph on {target}: {err}"));
            }
        }
        self.redraw_soon();
    }
}

pub(crate) fn shown(request: &RemoteRequest, host: Option<&str>) -> Shown {
    match request {
        RemoteRequest::SshConnect { target } => Shown::Label(format!("starting Glyph on {target}")),
        RemoteRequest::SshReconnect => {
            Shown::Label(format!("connecting to {}", host.unwrap_or_default()))
        }
        RemoteRequest::SshHosts { .. } | RemoteRequest::RemoteAnswer { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &RemoteRequest) -> Route {
    match request {
        RemoteRequest::SshReconnect
        | RemoteRequest::SshConnect { .. }
        | RemoteRequest::RemoteAnswer { .. }
        | RemoteRequest::SshHosts { .. } => Route::Here,
    }
}

/// Reads the ssh config's hosts on a worker for the target prompt.
fn read_ssh_hosts(ctx: &mut Ctx<'_>, seq: u64) {
    let home = ctx.host.home();
    let started = ctx.workers.blocking(
        move || {
            Outcome::Remote(RemoteOutcome::SshHosts {
                seq,
                hosts: ssh_config::hosts(home.as_deref(), Path::new(ssh_config::SYSTEM)),
            })
        },
        move |message| {
            debug!("cannot read the ssh hosts: {message}");
            Outcome::Remote(RemoteOutcome::SshHosts {
                seq,
                hosts: Vec::new(),
            })
        },
    );
    if let Err(message) = started {
        debug!("{message}");
    }
}

/// The client of `target`: its states and questions delivered to the
/// event loop, its ssh asking through Glyph's own binary.
pub(super) fn client(
    target: &Target,
    groups: crate::lsp::Groups,
    spawner: &Spawner<Outcome>,
    loader: Loader,
    host: &Host,
) -> Arc<Client> {
    let events = {
        let spawner = spawner.clone();
        Arc::new(move |state| {
            spawner.deliver(Outcome::Remote(RemoteOutcome::Event(RemoteEvent::State(
                state,
            ))));
        })
    };
    let runtime = host.variable("XDG_RUNTIME_DIR");
    let uid = rustix::process::getuid();
    let asker = match (
        host.exe(),
        crate::askpass::socket_dir(runtime.as_deref(), uid),
    ) {
        (Ok(program), Ok(sockets)) => {
            let spawner = spawner.clone();
            Some(Asker {
                program,
                sockets,
                uid,
                ask: Arc::new(move |prompt| {
                    let (reply, answer) = mpsc::channel();
                    spawner.deliver(Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Ask {
                        prompt,
                        reply,
                    })));
                    answer
                }),
            })
        }
        (Err(err), _) | (_, Err(err)) => {
            warn!("ssh cannot ask for passwords: {err}");
            None
        }
    };
    Client::new(
        target.host.clone(),
        Spawn {
            program: host.ssh.clone().into(),
            ..Spawn::ssh(target)
        },
        asker,
        groups,
        events,
        loader,
    )
}

/// The target's path as `opening <path> on <host>` says it.
fn shown_path(path: &TargetPath) -> String {
    match path {
        TargetPath::Absolute(path) => path.display().to_string(),
        TargetPath::Home(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        TargetPath::Home(rest) => format!("~/{}", rest.display()),
    }
}
