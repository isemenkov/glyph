//! The conversations of all running editors: says those of this one to the
//! editors that follow it, and follows the others over their sockets.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_editor::{AgentReport, Editor};
use log::{debug, info, warn};
use smol::channel::{self, Receiver, Sender};
use smol::future::{self, FutureExt};
use smol::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use smol::{Async, Executor, Timer};

use super::AgentDone;
use crate::files::watch::{Changed, Dir, Filter, Sink, Spec, Watcher};
use crate::instance;
use crate::workers::{Spawner, Workers};

/// The time between two reports to one editor.
const PACE: Duration = Duration::from_millis(250);
/// How long an editor may take to read a report.
const SLOW: Duration = Duration::from_millis(500);
/// How long an editor may take to answer, and to go on with a line begun.
const ANSWER: Duration = Duration::from_secs(2);
/// How long an editor asked once has to say how its conversations stand.
const AT_ONCE: Duration = Duration::from_millis(500);
/// How long until an editor that let go is asked again.
const AGAIN: Duration = Duration::from_secs(1);

/// What comes of following and being followed.
#[derive(Debug)]
pub(crate) enum PeerDone {
    /// A task is over that has nothing to say.
    Over,
    /// Sockets came or went, those at `paths` for sure.
    Changed {
        watch: u64,
        paths: BTreeSet<PathBuf>,
    },
    /// The editors whose sockets there are.
    Found {
        watch: u64,
        editors: BTreeSet<String>,
    },
    /// What an editor says; `None` once it let go.
    Told {
        editor: String,
        run: u64,
        report: Option<Box<AgentReport>>,
    },
    /// An editor is no longer followed, for this reason if it cannot be.
    Left {
        editor: String,
        run: u64,
        refused: Option<String>,
    },
    /// Whether another editor opened the window asked for; with the name of
    /// its project when the window may not have the focus.
    Went(Result<Option<String>, String>),
    /// Whether another editor stopped what its agent did.
    Stopped(Result<(), String>),
    /// What the editors asked once with `ask` said, and how many that are
    /// there said nothing in time.
    Said {
        ask: u64,
        reports: Vec<(String, AgentReport)>,
        silent: usize,
    },
    /// None had the project in this folder open, so one was started there.
    Started(PathBuf),
}

fn is_closed(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
    )
}

/// What `work` gives, unless it takes longer than `limit`.
async fn within<R>(limit: Duration, work: impl Future<Output = io::Result<R>>) -> io::Result<R> {
    work.or(async {
        Timer::after(limit).await;
        Err(io::ErrorKind::TimedOut.into())
    })
    .await
}

/// The editors that follow this one.
#[derive(Debug, Default)]
pub(crate) struct Watchers {
    /// Each keeps only the newest report until it is sent.
    newest: Vec<Sender<Arc<[u8]>>>,
    told: Option<AgentReport>,
}

impl Watchers {
    pub(crate) fn add<T>(&mut self, workers: &Workers<T>, stream: UnixStream)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let (newest, reports) = channel::bounded(1);
        self.newest.push(newest);
        self.told = None;
        workers.spawn(
            async move {
                if let Err(err) = send(stream, reports).await {
                    debug!("an editor that followed was let go: {err}");
                }
                T::from(AgentDone::Peer(PeerDone::Over))
            },
            |_| T::from(AgentDone::Peer(PeerDone::Over)),
        );
    }

    /// Lets all of them go.
    pub(crate) fn clear(&mut self) {
        self.newest.clear();
        self.told = None;
    }

    /// Says how the conversations are if that changed; makes no report while
    /// nobody follows.
    pub(crate) fn tell(&mut self, editor: &mut Editor, now: Instant) {
        self.newest.retain(|newest| !newest.is_closed());
        if self.newest.is_empty() {
            self.told = None;
            return;
        }
        let report = editor.agent_report(now);
        if self.told.as_ref() == Some(&report) {
            return;
        }
        match instance::line_of(&report) {
            Ok(line) => {
                let line: Arc<[u8]> = line.into();
                for newest in &self.newest {
                    newest.force_send(Arc::clone(&line)).ok();
                }
            }
            Err(err) => warn!("cannot say how the conversations are: {err}"),
        }
        self.told = Some(report);
    }
}

/// Sends the reports until there are no more or the peer is gone.
async fn send(stream: UnixStream, reports: Receiver<Arc<[u8]>>) -> io::Result<()> {
    let stream = Async::new(stream)?;
    let sent = async {
        while let Ok(report) = reports.recv().await {
            within(SLOW, (&stream).write_all(&report)).await?;
            Timer::after(PACE).await;
        }
        Ok(())
    };
    let left = async {
        let mut said = [0; 64];
        while (&stream).read(&mut said).await? > 0 {}
        Ok(())
    };
    sent.or(left).await
}

/// The dir of the sockets, the one key of its watcher.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Sockets(PathBuf);

// The watcher names a key it cannot watch by its `Debug` form.
impl fmt::Debug for Sockets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the sockets in {}", self.0.display())
    }
}

fn is_no_socket(path: &Path) -> bool {
    instance::name_of(path).is_none()
}

fn running(dir: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(dir).inspect_err(|err| {
        warn!("cannot look for running editors: {err}");
    });
    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| instance::name_of(&entry.ok()?.path()))
        .collect()
}

/// An editor followed. Dropped, it is let go.
#[derive(Debug)]
struct Followed {
    run: u64,
    _open: Sender<()>,
}

/// Where the editors are looked for. Dropped, nobody looks any more.
#[derive(Debug)]
struct Looking {
    dir: PathBuf,
    watch: u64,
    _watcher: Option<Watcher<Sockets>>,
}

/// The other editors, while a page shows their conversations.
#[derive(Debug, Default)]
pub(crate) struct Peers {
    looking: Option<Looking>,
    followed: BTreeMap<String, Followed>,
    /// Those that cannot be followed, until their sockets change.
    refused: BTreeSet<String>,
    serial: u64,
}

impl Peers {
    /// Finds the editors with a socket in `dir` and follows them, and those
    /// that start later.
    pub(crate) fn watch<T>(&mut self, workers: &Workers<T>, dir: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
        self.leave();
        self.serial += 1;
        let watch = self.serial;
        let spawner = workers.spawner();
        let sink: Sink<Sockets> = Arc::new(move |changed| {
            let paths = match changed {
                Changed::Paths(_, paths) => paths,
                Changed::Overflow => BTreeSet::new(),
                Changed::Stopped => return,
            };
            let changed = PeerDone::Changed { watch, paths };
            spawner.deliver(T::from(AgentDone::Peer(changed)));
        });
        let watcher = match Watcher::start(sink) {
            Ok((watcher, task)) => {
                workers.spawn(
                    async move {
                        task.await;
                        T::from(AgentDone::Peer(PeerDone::Over))
                    },
                    |_| T::from(AgentDone::Peer(PeerDone::Over)),
                );
                let key = Sockets(dir.clone());
                let spec = Spec {
                    dirs: vec![Dir {
                        path: dir.clone(),
                        recursive: false,
                    }],
                    filter: Filter::Ignore(is_no_socket),
                };
                watcher.watch(key.clone(), spec);
                watcher.announce(key);
                Some(watcher)
            }
            Err(err) => {
                warn!("editors that start from now on are not seen: {err}");
                None
            }
        };
        let unwatched = watcher.is_none();
        self.looking = Some(Looking {
            dir,
            watch,
            _watcher: watcher,
        });
        if unwatched {
            self.look(workers);
        }
    }

    /// Lets all editors go and looks for no more.
    pub(crate) fn leave(&mut self) {
        self.looking = None;
        self.followed.clear();
        self.refused.clear();
    }

    fn look<T>(&self, workers: &Workers<T>)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let Some(Looking { dir, watch, .. }) = &self.looking else {
            return;
        };
        let (dir, watch) = (dir.clone(), *watch);
        let started = workers.blocking(
            move || {
                let editors = running(&dir);
                T::from(AgentDone::Peer(PeerDone::Found { watch, editors }))
            },
            |_| T::from(AgentDone::Peer(PeerDone::Over)),
        );
        if let Err(message) = started {
            warn!("{message}");
        }
    }

    fn is_of(&self, editor: &str, run: u64) -> bool {
        self.followed
            .get(editor)
            .is_some_and(|followed| followed.run == run)
    }

    /// Takes what came of following; `own` names this editor.
    pub(crate) fn finished<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        own: Option<&str>,
        done: PeerDone,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let now = self.looking.as_ref().map(|looking| looking.watch);
        match done {
            PeerDone::Over | PeerDone::Went(Ok(None)) | PeerDone::Stopped(Ok(())) => {}
            PeerDone::Changed { watch, paths } => {
                if now == Some(watch) {
                    for name in paths.iter().filter_map(|path| instance::name_of(path)) {
                        self.refused.remove(&name);
                    }
                    self.look(workers);
                }
            }
            PeerDone::Found { watch, mut editors } => {
                if now == Some(watch) {
                    editors.retain(|name| Some(name.as_str()) != own);
                    editor.agent_editors(&editors);
                    self.follow(workers, &editors);
                }
            }
            PeerDone::Told {
                editor: name,
                run,
                report,
            } => {
                if self.is_of(&name, run) {
                    editor.agent_told(&name, report.map(|report| *report));
                }
            }
            PeerDone::Left {
                editor: name,
                run,
                refused,
            } => {
                if self.is_of(&name, run) {
                    self.followed.remove(&name);
                    editor.agent_told(&name, None);
                    if let Some(why) = refused {
                        warn!("the conversations of another Glyph cannot be shown: {why}");
                        self.refused.insert(name);
                    }
                }
            }
            PeerDone::Started(root) => {
                info!("started Glyph in {}", root.display());
                let label = editor.root_label(&root);
                editor.set_message(format!("started Glyph in {label}"));
            }
            PeerDone::Went(Ok(Some(project))) => {
                editor.set_message(format!("opened in a new window of {project}"));
            }
            PeerDone::Stopped(Err(why)) => {
                info!("another Glyph stopped nothing: {why}");
                editor.set_message(format!("cannot stop it: {why}"));
            }
            PeerDone::Said {
                ask,
                reports,
                silent,
            } => editor.agent_waiting_elsewhere(ask, &reports, silent),
            PeerDone::Went(Err(why)) => {
                info!("another Glyph opened no window: {why}");
                editor.set_message(format!("cannot go there: {why}"));
            }
        }
    }

    /// Follows these editors and no others.
    fn follow<T>(&mut self, workers: &Workers<T>, editors: &BTreeSet<String>)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let Some(Looking { dir, .. }) = &self.looking else {
            return;
        };
        self.followed.retain(|name, _| editors.contains(name));
        self.refused.retain(|name| editors.contains(name));
        for name in editors {
            if self.followed.contains_key(name) || self.refused.contains(name) {
                continue;
            }
            self.serial += 1;
            let (open, closed) = channel::bounded(1);
            let following = Following {
                editor: name.clone(),
                run: self.serial,
                path: instance::socket_of(dir, name),
                reports: workers.spawner(),
            };
            let (editor, run) = (name.clone(), self.serial);
            workers.spawn(following.run(closed), move |message| {
                T::from(AgentDone::Peer(PeerDone::Left {
                    editor,
                    run,
                    refused: Some(message),
                }))
            });
            self.followed.insert(
                name.clone(),
                Followed {
                    run: self.serial,
                    _open: open,
                },
            );
        }
    }
}

/// Why a connection to an editor is over.
#[derive(Debug)]
enum End {
    /// Nobody listens there.
    Gone,
    /// It says nothing this Glyph knows.
    Refused(String),
    /// It let go, or did not go on.
    Cut(io::Error),
}

impl From<io::Error> for End {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::InvalidData => Self::Refused(err.to_string()),
            _ => Self::Cut(err),
        }
    }
}

/// One editor followed, on the workers.
struct Following<T> {
    editor: String,
    run: u64,
    path: PathBuf,
    reports: Spawner<T>,
}

/// Connects to the editor listening at `path` and asks for its reports.
async fn connect(path: &Path) -> Result<BufReader<Async<UnixStream>>, End> {
    let stream = match Async::<UnixStream>::connect(path).await {
        Ok(stream) => stream,
        Err(err) if is_closed(&err) => return Err(End::Gone),
        Err(err) => return Err(End::Cut(err)),
    };
    let asks = instance::watch_line()?;
    within(ANSWER, (&stream).write_all(&asks)).await?;
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    within(ANSWER, read_line(&mut reader, &mut line)).await?;
    instance::accepted(&line).map_err(End::Refused)?;
    Ok(reader)
}

async fn next_report(
    reader: &mut (impl AsyncBufRead + Unpin),
    line: &mut Vec<u8>,
) -> Result<AgentReport, End> {
    read_line(reader, line).await?;
    serde_json::from_slice(line).map_err(|err| End::Refused(err.to_string()))
}

/// Asks every editor with a socket in `dir` but `own` once how its
/// conversations stand, on a worker.
///
/// # Errors
///
/// As `Workers::blocking`.
pub(crate) fn find_waiting<T>(
    workers: &Workers<T>,
    ask: u64,
    dir: PathBuf,
    own: Option<String>,
) -> Result<(), String>
where
    T: From<AgentDone> + Send + 'static,
{
    let said = move |(reports, silent)| {
        T::from(AgentDone::Peer(PeerDone::Said {
            ask,
            reports,
            silent,
        }))
    };
    workers.blocking(
        move || {
            let mut editors = running(&dir);
            editors.retain(|name| Some(name) != own.as_ref());
            said(smol::block_on(ask_once(&dir, editors)))
        },
        move |_| said((Vec::new(), 0)),
    )
}

/// The first report of each of the editors, and how many that are there gave
/// none in time.
async fn ask_once(dir: &Path, editors: BTreeSet<String>) -> (Vec<(String, AgentReport)>, usize) {
    let asking = Executor::new();
    let asked: Vec<_> = editors
        .into_iter()
        .map(|name| {
            let path = instance::socket_of(dir, &name);
            asking.spawn(async move {
                let first = async {
                    let mut reader = connect(&path).await?;
                    next_report(&mut reader, &mut Vec::new()).await
                };
                let late = async {
                    Timer::after(AT_ONCE).await;
                    Err(End::Cut(io::ErrorKind::TimedOut.into()))
                };
                (name, first.or(late).await)
            })
        })
        .collect();
    asking
        .run(async {
            let (mut reports, mut silent) = (Vec::new(), 0);
            for task in asked {
                match task.await {
                    (name, Ok(report)) => reports.push((name, report)),
                    (_, Err(End::Gone)) => {}
                    (name, Err(End::Cut(err))) => {
                        debug!("the Glyph {name} did not say how it stands: {err}");
                        silent += 1;
                    }
                    (name, Err(End::Refused(why))) => {
                        warn!("the Glyph {name} cannot be asked how it stands: {why}");
                        silent += 1;
                    }
                }
            }
            (reports, silent)
        })
        .await
}

impl<T: From<AgentDone> + Send + 'static> Following<T> {
    async fn run(self, closed: Receiver<()>) -> T {
        let refused = self
            .listen_on()
            .or(async {
                closed.recv().await.ok();
                None
            })
            .await;
        T::from(AgentDone::Peer(PeerDone::Left {
            editor: self.editor,
            run: self.run,
            refused,
        }))
    }

    fn tell(&self, report: Option<Box<AgentReport>>) {
        self.reports
            .deliver(T::from(AgentDone::Peer(PeerDone::Told {
                editor: self.editor.clone(),
                run: self.run,
                report,
            })));
    }

    /// Connects again each time the editor lets go, until it is gone; why it
    /// cannot be followed, if so.
    async fn listen_on(&self) -> Option<String> {
        loop {
            match self.listen().await {
                End::Gone => return None,
                End::Refused(why) => return Some(why),
                End::Cut(err) => debug!("another Glyph let go: {err}"),
            }
            self.tell(None);
            Timer::after(AGAIN).await;
        }
    }

    async fn listen(&self) -> End {
        match self.read().await {
            Ok(never) => match never {},
            Err(end) => end,
        }
    }

    async fn read(&self) -> Result<std::convert::Infallible, End> {
        let mut reader = connect(&self.path).await?;
        let mut line = Vec::new();
        loop {
            let report = next_report(&mut reader, &mut line).await?;
            self.tell(Some(Box::new(report)));
        }
    }
}

/// The next line without its end. One may be long in coming, but not stop
/// halfway.
async fn read_line(reader: &mut (impl AsyncBufRead + Unpin), line: &mut Vec<u8>) -> io::Result<()> {
    line.clear();
    loop {
        let limit = if line.is_empty() {
            future::pending().boxed()
        } else {
            async {
                Timer::after(ANSWER).await;
                Err(io::ErrorKind::TimedOut.into())
            }
            .boxed()
        };
        let (read, ends) = {
            let bytes = reader.fill_buf().or(limit).await?;
            if bytes.is_empty() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let end = bytes.iter().position(|&byte| byte == b'\n');
            line.extend_from_slice(&bytes[..end.unwrap_or(bytes.len())]);
            (end.map_or(bytes.len(), |end| end + 1), end.is_some())
        };
        reader.consume(read);
        if line.len() as u64 > instance::MAX_LINE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "what it says is too long",
            ));
        }
        if ends {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;
