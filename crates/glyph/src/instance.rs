//! One Glyph per project: the first start in a project root listens on
//! a socket in the runtime dir, and a later start there hands its files
//! and activation token to it and exits, so the running Glyph opens a
//! linked window instead; so does one that is to go on with a conversation
//! of the project. Other running Glyphs ask it there to show a
//! conversation, to stop what the agent does in one, and what it says of its
//! conversations. All the user starts can write to the socket, also commands
//! of an agent, so nothing here may answer a question of an agent.
//!
//! Each connection begins with one JSON line, `{"ask": "open", "version":
//! 1, "files": [...], "token": ..., "conversation": ..., "session": ...}`, `{"ask":
//! "stop", "version": 1, "conversation": ..., "turn": ...}` or `{"ask":
//! "watch", "version": 1}`, and gets one back, `{"ok": true}` or `{"ok":
//! false, "error": ...}`. After a `watch` the reports follow, a line each,
//! for as long as the connection is open.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use glyph_editor::path_text;
use log::{debug, info, warn};
use rustix::process::Uid;
use serde::{Deserialize, Serialize};

use crate::session;

/// The hand-off's `version`; incompatible changes keep it until 1.0.
pub(crate) const VERSION: u32 = 1;
/// How long a hand-off may take each way before this start runs alone.
const TIMEOUT: Duration = Duration::from_millis(500);
/// How long the user may wait for a window of another Glyph.
const SHOW_WAIT: Duration = Duration::from_secs(2);
/// How long a start waits for another one checking the same project.
const LOCK_WAIT: Duration = Duration::from_secs(1);
const LOCK_POLL: Duration = Duration::from_millis(10);
/// The longest line read.
pub(crate) const MAX_LINE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
struct FilePath(#[serde(with = "path_text::serde")] PathBuf);

/// The first line of a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "lowercase", deny_unknown_fields)]
enum Handoff {
    /// Open a window, which shows the files, or the conversation open or to
    /// be taken up again.
    Open {
        version: u32,
        files: Vec<FilePath>,
        #[serde(default)]
        token: Option<String>,
        #[serde(default)]
        conversation: Option<u64>,
        /// What the agent knows a conversation that is not open by.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// Stop this turn of the conversation, unless it is over.
    Stop {
        version: u32,
        conversation: u64,
        turn: u64,
    },
    /// Say what becomes of the conversations.
    Watch { version: u32 },
}

impl Handoff {
    fn open(token: Option<&str>) -> Self {
        Self::Open {
            version: VERSION,
            files: Vec::new(),
            token: token.map(str::to_owned),
            conversation: None,
            session: None,
        }
    }

    fn files(paths: &[PathBuf], token: Option<&str>) -> Self {
        let mut open = Self::open(token);
        if let Self::Open { files, .. } = &mut open {
            *files = paths.iter().cloned().map(FilePath).collect();
        }
        open
    }

    fn conversation(id: Option<u64>, token: Option<&str>) -> Self {
        let mut open = Self::open(token);
        if let Self::Open { conversation, .. } = &mut open {
            *conversation = id;
        }
        open
    }

    fn session(name: &str, token: Option<&str>) -> Self {
        let mut open = Self::open(token);
        if let Self::Open { session, .. } = &mut open {
            *session = Some(name.to_owned());
        }
        open
    }

    const fn version(&self) -> u32 {
        match self {
            Self::Open { version, .. } | Self::Stop { version, .. } | Self::Watch { version } => {
                *version
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// What a joining start handed over: absolute paths, the token its window
/// takes the focus with, and the conversation to go on with by what the agent
/// knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Joined {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) token: Option<String>,
    pub(crate) session: Option<String>,
}

/// Another Glyph asks for a window with a conversation.
#[derive(Debug)]
pub(crate) struct Show {
    pub(crate) conversation: u64,
    pub(crate) token: Option<String>,
    pub(crate) asker: Asker,
}

/// Another Glyph asks to stop a turn.
#[derive(Debug)]
pub(crate) struct Stop {
    pub(crate) conversation: u64,
    pub(crate) turn: u64,
    pub(crate) asker: Asker,
}

/// Who waits to be told whether there is such a conversation or turn.
#[derive(Debug)]
pub(crate) struct Asker(UnixStream);

impl Asker {
    /// Never waits: the line fits in the empty buffer of the socket.
    pub(crate) fn answer(self, result: Result<(), String>) {
        reply(&self.0, result);
    }
}

/// What came over the socket.
#[derive(Debug)]
pub(crate) enum Arrival {
    Joined(Joined),
    Show(Show),
    Stop(Stop),
    /// Wants the reports, told already that it gets them.
    Watch(UnixStream),
}

/// How this start goes on.
#[derive(Debug)]
pub(crate) enum Claim {
    /// A running Glyph took the files; this start exits.
    Joined,
    /// This start owns the project and answers other starts.
    Own(Listening),
    /// No socket can be used; this start runs alone, as before.
    Alone,
}

/// The bound socket of the project this start owns.
struct Owner {
    path: PathBuf,
    listener: UnixListener,
    uid: Uid,
}

/// Hands `files` and `token` to the Glyph owning `root`, or else binds
/// its socket; with no `runtime` dir or any socket error, runs alone.
pub(crate) fn claim(
    runtime: Option<&Path>,
    root: &Path,
    files: &[PathBuf],
    token: Option<&str>,
) -> Claim {
    claim_on(runtime, None, root, files, token)
}

/// As `claim`, for `root` on the host of the `ssh://` authority
/// `target`: a local Glyph of the same path is another project.
pub(crate) fn claim_on(
    runtime: Option<&Path>,
    target: Option<&str>,
    root: &Path,
    files: &[PathBuf],
    token: Option<&str>,
) -> Claim {
    claim_as(runtime, (target, root), &Handoff::files(files, token))
}

/// As `claim`, to go on with the conversation `session` of the project.
pub(crate) fn claim_to_take_up(
    runtime: Option<&Path>,
    root: &Path,
    session: &str,
    token: Option<&str>,
) -> Claim {
    claim_as(runtime, (None, root), &Handoff::session(session, token))
}

fn claim_as(
    runtime: Option<&Path>,
    (target, root): (Option<&str>, &Path),
    handoff: &Handoff,
) -> Claim {
    let Some(runtime) = runtime.filter(|dir| !dir.as_os_str().is_empty()) else {
        warn!("XDG_RUNTIME_DIR is not set, so this Glyph does not link windows");
        return Claim::Alone;
    };
    let uid = rustix::process::getuid();
    match claim_in(runtime, (target, root), handoff, uid) {
        Ok(claim) => claim,
        Err(err) => {
            warn!("cannot link windows of {}: {err}", root.display());
            Claim::Alone
        }
    }
}

fn claim_in(
    runtime: &Path,
    (target, root): (Option<&str>, &Path),
    handoff: &Handoff,
    uid: Uid,
) -> io::Result<Claim> {
    let dir = crate::askpass::socket_dir(Some(runtime.as_os_str()), uid)?;
    let key = session::key_in(target, root);
    let _lock = lock(&dir.join(format!("{key}.lock")))?;
    let path = socket_of(&dir, &key);
    match UnixStream::connect(&path) {
        Ok(stream) => {
            hand_off(stream, handoff, TIMEOUT)?;
            info!("handed over to the Glyph running in {}", root.display());
            Ok(Claim::Joined)
        }
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            match fs::remove_file(&path) {
                Ok(()) => debug!("removed the stale socket {}", path.display()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
            let listener = UnixListener::bind(&path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            debug!("listening for other starts on {}", path.display());
            let owner = Owner {
                path,
                listener,
                uid,
            };
            Ok(Claim::Own(owner.listen()?))
        }
        Err(err) => Err(err),
    }
}

/// The lock file, held exclusively, waited for up to `LOCK_WAIT`.
fn lock(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let until = Instant::now() + LOCK_WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                thread::sleep(LOCK_POLL);
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::other("another start holds the lock"));
            }
            Err(fs::TryLockError::Error(err)) => return Err(err),
        }
    }
}

fn hand_off(mut stream: UnixStream, handoff: &Handoff, wait: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(&line_of(handoff)?)?;
    let mut answer = String::new();
    BufReader::new(stream.take(MAX_LINE)).read_line(&mut answer)?;
    accepted(answer.as_bytes()).map_err(io::Error::other)
}

pub(crate) fn line_of(value: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
    line.push(b'\n');
    Ok(line)
}

/// What asks a Glyph for its reports.
pub(crate) fn watch_line() -> io::Result<Vec<u8>> {
    line_of(&Handoff::Watch { version: VERSION })
}

/// Whether the answer to the first line is a yes, else why not.
pub(crate) fn accepted(answer: &[u8]) -> Result<(), String> {
    let reply: Reply = serde_json::from_slice(answer).map_err(|err| err.to_string())?;
    if reply.ok {
        Ok(())
    } else {
        Err(reply.error.unwrap_or_else(|| "refused".to_owned()))
    }
}

/// Has the Glyph listening at `path` open a window that takes the focus with
/// `token` and shows the conversation, if one is given.
pub(crate) fn go_to(
    path: &Path,
    conversation: Option<u64>,
    token: Option<&str>,
) -> Result<(), String> {
    let asked = ask(path, &Handoff::conversation(conversation, token))?;
    asked
        .then_some(())
        .ok_or_else(|| "that Glyph has ended".to_owned())
}

/// Has the Glyph listening at `path` stop this turn of its conversation.
pub(crate) fn stop_turn(path: &Path, conversation: u64, turn: u64) -> Result<(), String> {
    let stop = Handoff::Stop {
        version: VERSION,
        conversation,
        turn,
    };
    ask(path, &stop)?
        .then_some(())
        .ok_or_else(|| "that Glyph has ended".to_owned())
}

/// Has the Glyph listening at `path` go on with the conversation `session`
/// in a window that takes the focus with `token`; false when none listens.
pub(crate) fn take_up(path: &Path, session: &str, token: Option<&str>) -> Result<bool, String> {
    ask(path, &Handoff::session(session, token))
}

/// Hands this to the Glyph listening at `path`; false when none does.
fn ask(path: &Path, handoff: &Handoff) -> Result<bool, String> {
    let stream = match UnixStream::connect(path) {
        Ok(stream) => stream,
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Ok(false);
        }
        Err(err) => return Err(err.to_string()),
    };
    match hand_off(stream, handoff, SHOW_WAIT) {
        Ok(()) => Ok(true),
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Err("that Glyph does not answer".to_owned())
        }
        Err(err) => Err(err.to_string()),
    }
}

type Deliver = Box<dyn Fn(Arrival) + Send>;

/// Hand-offs answered before the editor can take them, then where they
/// go.
#[derive(Default)]
struct Inbox {
    held: Vec<Arrival>,
    deliver: Option<Deliver>,
}

impl Inbox {
    fn take(&mut self, arrival: Arrival) {
        match &self.deliver {
            Some(deliver) => deliver(arrival),
            None => self.held.push(arrival),
        }
    }
}

/// The owner's socket answering starts from the moment it is bound;
/// dropped, it stops and its file is removed.
pub(crate) struct Listening {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    inbox: Arc<Mutex<Inbox>>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Listening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listening")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Listening {
    /// What tells this Glyph from the others running.
    pub(crate) fn name(&self) -> Option<String> {
        name_of(&self.path)
    }

    /// Hands what comes to `deliver`, what came so far first.
    pub(crate) fn deliver(&self, deliver: impl Fn(Arrival) + Send + 'static) {
        let mut inbox = self.inbox.lock().unwrap_or_else(PoisonError::into_inner);
        for arrival in std::mem::take(&mut inbox.held) {
            deliver(arrival);
        }
        inbox.deliver = Some(Box::new(deliver));
    }
}

impl Owner {
    /// Answers each start on a thread of its own.
    fn listen(self) -> io::Result<Listening> {
        let Self {
            path,
            listener,
            uid,
        } = self;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let taking = Arc::clone(&inbox);
        let thread = thread::Builder::new()
            .name("glyph-instance".to_owned())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stopping.load(Ordering::Acquire) {
                        break;
                    }
                    match stream {
                        Ok(stream) => answer(stream, uid, |arrival| {
                            taking
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .take(arrival);
                        }),
                        Err(err) => debug!("start connection failed: {err}"),
                    }
                }
            })?;
        Ok(Listening {
            path,
            stop,
            inbox,
            thread: Some(thread),
        })
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        UnixStream::connect(&self.path).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
        fs::remove_file(&self.path).ok();
    }
}

/// The name of the Glyph whose socket is at `path`; `None` for other files.
pub(crate) fn name_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.strip_suffix(".sock")?;
    let is_key = name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_key.then(|| name.to_owned())
}

/// Where the Glyph `name` listens.
pub(crate) fn socket_of(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.sock"))
}

fn reply(mut stream: &UnixStream, result: Result<(), String>) {
    let reply = Reply {
        ok: result.is_ok(),
        error: result.err(),
    };
    if let Ok(line) = line_of(&reply) {
        stream.write_all(&line).ok();
    }
}

/// Reads the first line of a connection and answers it, but for what is asked
/// of one conversation, which the editor answers; a peer of another user,
/// or a line that is not a hand-off of this version, is refused.
fn answer(stream: UnixStream, uid: Uid, take: impl FnOnce(Arrival)) {
    match rustix::net::sockopt::socket_peercred(&stream) {
        Ok(peer) if peer.uid == uid => {}
        Ok(peer) => {
            warn!("refused a start of user {}", peer.uid.as_raw());
            return;
        }
        Err(err) => {
            debug!("no peer credentials: {err}");
            return;
        }
    }
    stream.set_read_timeout(Some(TIMEOUT)).ok();
    stream.set_write_timeout(Some(TIMEOUT)).ok();
    let mut line = String::new();
    let read = match stream.try_clone() {
        Ok(reader) => BufReader::new(reader.take(MAX_LINE)).read_line(&mut line),
        Err(err) => Err(err),
    };
    let handed = read
        .map_err(|err| err.to_string())
        .and_then(|_| serde_json::from_str::<Handoff>(&line).map_err(|err| err.to_string()))
        .and_then(|handoff| match handoff.version() {
            VERSION => Ok(handoff),
            version => Err(format!("version {version} is not {VERSION}")),
        });
    match handed {
        Ok(Handoff::Open {
            token,
            conversation: Some(conversation),
            ..
        }) => take(Arrival::Show(Show {
            conversation,
            token,
            asker: Asker(stream),
        })),
        Ok(Handoff::Open {
            files,
            token,
            session,
            ..
        }) => {
            take(Arrival::Joined(Joined {
                files: files.into_iter().map(|file| file.0).collect(),
                token,
                session,
            }));
            reply(&stream, Ok(()));
        }
        Ok(Handoff::Stop {
            conversation, turn, ..
        }) => take(Arrival::Stop(Stop {
            conversation,
            turn,
            asker: Asker(stream),
        })),
        Ok(Handoff::Watch { .. }) => {
            reply(&stream, Ok(()));
            take(Arrival::Watch(stream));
        }
        Err(error) => {
            warn!("refused a start: {error}");
            reply(&stream, Err(error));
        }
    }
}

#[cfg(test)]
mod tests;
