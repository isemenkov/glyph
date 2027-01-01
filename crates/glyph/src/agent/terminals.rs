//! The agents running on this computer, by the files Claude Code keeps of its
//! processes: finds them, sees them change and sees them end.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use glyph_agent::{RunStand, Running};
use glyph_editor::{Editor, Terminal, TerminalStand};
use log::warn;
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use smol::Async;
use smol::channel::{self, Receiver, Sender};
use smol::future::FutureExt;

use super::AgentDone;
use super::accounts::ConfigFolders;
use super::processes;
use crate::files::walk;
use crate::files::watch::{Changed, Dir, Filter, Sink, Spec, Watcher};
use crate::workers::Workers;

/// The folder of the files in the config folder of an account.
const FOLDER: &str = "sessions";

/// What comes of following the agents running.
#[derive(Debug)]
pub(crate) enum TerminalDone {
    /// A task is over that has nothing to say.
    Over,
    /// Files changed below the config folder `folder`, or anything may have.
    Changed {
        watch: u64,
        folder: Option<PathBuf>,
        paths: BTreeSet<PathBuf>,
    },
    /// The agents that run, and what tells when one ends.
    Found {
        look: u64,
        running: Vec<Terminal>,
        ends: Vec<OwnedFd>,
    },
    /// One of those found last ended.
    Ended { look: u64 },
}

fn is_no_file(path: &Path) -> bool {
    path.extension().is_none_or(|kind| kind != "json")
}

/// The files of the account in `folder`, or, until there are any, the place
/// they will be in.
fn spec(folder: &Path) -> Spec {
    let files = folder.join(FOLDER);
    let dir = |path: &Path| {
        vec![Dir {
            path: path.to_path_buf(),
            recursive: false,
        }]
    };
    if files.is_dir() {
        Spec {
            dirs: dir(&files),
            filter: Filter::Ignore(is_no_file),
        }
    } else if folder.is_dir() {
        Spec {
            dirs: dir(folder),
            filter: Filter::Only(BTreeSet::from([files])),
        }
    } else {
        Spec {
            dirs: Vec::new(),
            filter: Filter::Only(BTreeSet::new()),
        }
    }
}

/// What is remembered from one look to the next.
#[derive(Debug, Default)]
struct Seen {
    /// The first prompts by session.
    firsts: BTreeMap<String, String>,
    /// It was logged that a file cannot be read.
    told: bool,
}

/// One look at the files, on a worker.
struct Look {
    accounts: Vec<PathBuf>,
    folders: ConfigFolders,
    seen: Arc<Mutex<Seen>>,
}

impl Look {
    /// The agents that run, each with what tells when it ends.
    fn find(&self) -> (Vec<Terminal>, Vec<OwnedFd>) {
        let namespace = fs::read_link("/proc/self/ns/pid").ok();
        let namespace = namespace.as_deref().and_then(Path::to_str);
        let mut known = BTreeSet::new();
        let mut found = (Vec::new(), Vec::new());
        for account in &self.accounts {
            let Ok(entries) = fs::read_dir(account.join(FOLDER)) else {
                continue;
            };
            let files = entries.flatten().map(|entry| entry.path());
            for file in files.filter(|file| !is_no_file(file)) {
                let Some(running) = self.read(&file) else {
                    continue;
                };
                let elsewhere =
                    running.namespace.is_some() && running.namespace.as_deref() != namespace;
                if elsewhere || known.contains(&running.pid) {
                    continue;
                }
                if let Some((starter, end)) = follow(&running) {
                    known.insert(running.pid);
                    found.0.push(self.terminal(account, running, starter));
                    found.1.push(end);
                }
            }
        }
        found
    }

    fn read(&self, file: &Path) -> Option<Running> {
        let read = match fs::read(file) {
            Ok(read) => Running::read(&read),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return None,
            Err(err) => Err(err.to_string()),
        };
        read.inspect_err(|err| {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if !std::mem::replace(&mut seen.told, true) {
                warn!(
                    "an agent in a terminal may not be shown, {} cannot be read: {err}",
                    file.display()
                );
            }
        })
        .ok()
    }

    fn terminal(&self, account: &Path, running: Running, starter: i32) -> Terminal {
        let first = self.first_prompt(account, &running);
        Terminal {
            process: running.pid,
            starter,
            root: walk::project_root(&running.folder),
            first,
            stands: match running.stands {
                RunStand::Works => TerminalStand::Works,
                RunStand::Rests => TerminalStand::Rests,
                RunStand::Unknown => TerminalStand::Runs,
            },
            since: running.since,
            background: !running.in_terminal,
            session: running.session,
        }
    }

    fn first_prompt(&self, account: &Path, running: &Running) -> Option<String> {
        let seen = || self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(first) = seen().firsts.get(&running.session) {
            return Some(first.clone());
        }
        let texts = self.folders.texts(Some(account));
        let first = texts.first_prompt(&running.folder, &running.session)?;
        seen().firsts.insert(running.session.clone(), first.clone());
        Some(first)
    }
}

/// What started the process and what tells when it ends; `None` when it does
/// not run any more.
fn follow(running: &Running) -> Option<(i32, OwnedFd)> {
    let end = pidfd_open(Pid::from_raw(running.pid)?, PidfdFlags::NONBLOCK).ok()?;
    // Asked only now, so that the process is the one `end` is of.
    let starter = processes::starter(running.pid, running.started)?;
    Some((starter, end))
}

/// Waits until one of the processes ends or nobody wants to know any more.
async fn wait(ends: Vec<OwnedFd>, closed: Receiver<()>) {
    let mut first = async move {
        closed.recv().await.ok();
    }
    .boxed();
    for end in ends {
        match Async::new_nonblocking(end) {
            Ok(end) => {
                first = first
                    .or(async move {
                        end.readable().await.ok();
                    })
                    .boxed();
            }
            Err(err) => warn!("the end of an agent in a terminal is not seen: {err}"),
        }
    }
    first.await;
}

#[derive(Debug)]
struct Following {
    watch: u64,
    accounts: Vec<PathBuf>,
    folders: ConfigFolders,
    watcher: Option<Watcher<PathBuf>>,
    /// The last look asked for.
    look: u64,
    /// Closed with this, which ends the waiting for the ends of those found.
    waits: Option<Sender<()>>,
}

/// The agents running, while a page shows them.
#[derive(Debug, Default)]
pub(crate) struct Terminals {
    following: Option<Following>,
    seen: Arc<Mutex<Seen>>,
    serial: u64,
}

impl Terminals {
    /// Follows those of `accounts` and of the account used when nothing is
    /// chosen.
    pub(super) fn watch<T>(
        &mut self,
        workers: &Workers<T>,
        folders: ConfigFolders,
        mut accounts: Vec<PathBuf>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let own = folders.own().map(Path::to_path_buf);
        accounts.extend(own.filter(|own| own.is_absolute() && !accounts.contains(own)));
        self.serial += 1;
        let watch = self.serial;
        let over = || T::from(AgentDone::Terminal(TerminalDone::Over));
        let spawner = workers.spawner();
        let sink: Sink<PathBuf> = Arc::new(move |changed| {
            let (folder, paths) = match changed {
                Changed::Paths(folder, paths) => (Some(folder), paths),
                Changed::Overflow => (None, BTreeSet::new()),
                Changed::Stopped => return,
            };
            spawner.deliver(T::from(AgentDone::Terminal(TerminalDone::Changed {
                watch,
                folder,
                paths,
            })));
        });
        let watcher = match Watcher::start(sink) {
            Ok((watcher, task)) => {
                workers.spawn(
                    async move {
                        task.await;
                        over()
                    },
                    move |_| over(),
                );
                Some(watcher)
            }
            Err(err) => {
                warn!("changes of agents in terminals are not seen: {err}");
                None
            }
        };
        let following = Following {
            watch,
            accounts,
            folders,
            watcher,
            look: 0,
            waits: None,
        };
        for folder in &following.accounts {
            following.watch(folder);
        }
        self.following = Some(following);
        self.look(workers);
    }

    /// Follows them no longer.
    pub(crate) fn leave(&mut self) {
        self.following = None;
    }

    fn look<T>(&mut self, workers: &Workers<T>)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let Some(following) = &mut self.following else {
            return;
        };
        self.serial += 1;
        let look = self.serial;
        following.look = look;
        let job = Look {
            accounts: following.accounts.clone(),
            folders: following.folders.clone(),
            seen: Arc::clone(&self.seen),
        };
        let started = workers.blocking(
            move || {
                let (running, ends) = job.find();
                T::from(AgentDone::Terminal(TerminalDone::Found {
                    look,
                    running,
                    ends,
                }))
            },
            |_| T::from(AgentDone::Terminal(TerminalDone::Over)),
        );
        if let Err(message) = started {
            warn!("{message}");
        }
    }

    pub(crate) fn finished<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        done: TerminalDone,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let Some(following) = &mut self.following else {
            return;
        };
        match done {
            TerminalDone::Changed {
                watch,
                folder,
                paths,
            } if watch == following.watch => {
                // The folder of the files itself came or went.
                if let Some(folder) = folder.filter(|folder| paths.contains(&folder.join(FOLDER))) {
                    following.watch(&folder);
                }
                self.look(workers);
            }
            TerminalDone::Found {
                look,
                running,
                ends,
            } if look == following.look => {
                editor.agent_terminals(running);
                let (waits, closed) = channel::bounded(1);
                following.waits = Some(waits);
                let ended = move || T::from(AgentDone::Terminal(TerminalDone::Ended { look }));
                workers.spawn(
                    async move {
                        wait(ends, closed).await;
                        ended()
                    },
                    |_| T::from(AgentDone::Terminal(TerminalDone::Over)),
                );
            }
            TerminalDone::Ended { look } if look == following.look => self.look(workers),
            _ => {}
        }
    }
}

impl Following {
    fn watch(&self, folder: &Path) {
        if let Some(watcher) = &self.watcher {
            let made = folder.to_path_buf();
            watcher.watch_made(folder.to_path_buf(), move || spec(&made));
            // What came between the look and the watch.
            watcher.announce(folder.to_path_buf());
        }
    }
}

#[cfg(test)]
mod tests;
