//! Runs the coding agent of a conversation: the folders it may start in,
//! its process and what goes through its pipes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use glyph_agent::Event;
use glyph_editor::{
    AgentEnd, AgentRequest, CommitText, Editor, FileFacts, ObjectId, ReviewFile, ReviewList,
    SavedComment, Snapshot,
};
use log::{info, warn};
use smol::channel::{self, Receiver, Sender};

use crate::git::Runner;
use crate::git::snapshot::Store;
use crate::lsp::Groups;
use crate::paths::Paths;
use crate::workers::{self, Workers};
use store::CommentStore;
use task::Task;

mod look;
pub(crate) mod processes;
mod store;
mod task;
mod trust;

const PROGRAM: &str = "claude";
/// How long quitting waits for the agents to end before what is left of
/// them is killed: both waits of the ending and some time around them.
const QUIT_WAIT: Duration = Duration::from_secs(5);

/// What the jobs of a conversation answer.
#[derive(Debug)]
pub(crate) enum AgentDone {
    /// Whether the user trusts the folder.
    Trusted {
        root: PathBuf,
        trusted: Result<bool, String>,
    },
    /// Whether the trusted folder is remembered.
    Kept(Result<(), String>),
    Events {
        conversation: u64,
        events: Vec<Event>,
    },
    Ended {
        conversation: u64,
        end: AgentEnd,
    },
    Saved {
        step: u64,
        result: Result<Snapshot, String>,
    },
    Compared {
        seq: u64,
        result: Result<ReviewList, String>,
    },
    Read {
        seq: u64,
        file: Box<ReviewFile>,
        result: Result<CommitText, String>,
    },
    Marked {
        seq: u64,
        result: Result<ObjectId, String>,
    },
    /// The comments kept for the project at `root`.
    Comments {
        root: PathBuf,
        result: Result<Vec<SavedComment>, String>,
    },
    CommentsKept(Result<(), String>),
    /// What the disk holds of the files to add.
    Looked {
        ask: u64,
        result: Result<Vec<FileFacts>, String>,
    },
}

/// An agent running. Dropping it ends the agent.
#[derive(Debug)]
struct Running {
    messages: Sender<Vec<u8>>,
    /// Closed with this, which ends the agent.
    _open: Sender<()>,
    /// Closed once the agent and what it ran are gone.
    gone: Receiver<()>,
}

/// What agents keep in the state dir.
#[derive(Debug, Default)]
pub(crate) struct AgentFiles {
    /// The file of the folders an agent may start in.
    trusted: Option<PathBuf>,
    /// The folder of the projects' states saved for reviews.
    snapshots: Option<PathBuf>,
    /// The folder of the comments not sent yet.
    comments: Option<PathBuf>,
}

impl AgentFiles {
    pub(crate) fn of(paths: &Paths) -> Self {
        Self {
            trusted: Some(paths.trusted_folders_file()),
            snapshots: Some(paths.snapshots_dir()),
            comments: Some(paths.agent_comments_dir()),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Agents {
    groups: Groups,
    program: PathBuf,
    /// The file of trusted folders.
    trusted: Option<PathBuf>,
    running: BTreeMap<u64, Running>,
    ending: Vec<Receiver<()>>,
    /// The project's states saved for the conversation.
    store: Store,
    comments: CommentStore,
}

impl Agents {
    pub(crate) fn new(groups: Groups, files: AgentFiles) -> Self {
        Self {
            store: Store::new(files.snapshots, Runner::new(groups.clone())),
            comments: CommentStore::new(files.comments),
            groups,
            program: PathBuf::from(PROGRAM),
            trusted: files.trusted,
            running: BTreeMap::new(),
            ending: Vec::new(),
        }
    }

    pub(crate) fn request<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        request: AgentRequest,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        match request {
            AgentRequest::Trusted { root } => {
                let file = self.trusted.clone();
                let failed = root.clone();
                let started = workers.blocking(
                    move || {
                        let trusted = file.map_or(Ok(false), |file| trust::holds(&file, &root));
                        T::from(AgentDone::Trusted { root, trusted })
                    },
                    move |message| {
                        T::from(AgentDone::Trusted {
                            root: failed,
                            trusted: Err(message),
                        })
                    },
                );
                if let Err(message) = started {
                    editor.set_message(message);
                }
            }
            AgentRequest::Trust { root } => {
                let file = self.trusted.clone();
                let started = workers.blocking(
                    move || {
                        let kept = file
                            .ok_or_else(|| "there is no state directory".to_owned())
                            .and_then(|file| trust::add(&file, &root));
                        T::from(AgentDone::Kept(kept))
                    },
                    |message| T::from(AgentDone::Kept(Err(message))),
                );
                if let Err(message) = started {
                    editor.set_message(message);
                }
            }
            AgentRequest::Start { conversation, root } => {
                self.start(workers, conversation, root);
            }
            AgentRequest::Send {
                conversation,
                message,
            } => {
                if let Some(running) = self.running.get(&conversation) {
                    running.messages.try_send(message).ok();
                }
            }
            AgentRequest::End { conversation } => self.end(conversation),
            AgentRequest::Snapshot { step, root } => self.store_job(
                editor,
                workers,
                move |store| store.take(&root),
                move |result| AgentDone::Saved { step, result },
            ),
            AgentRequest::Review(ask) => {
                let seq = ask.seq;
                self.store_job(
                    editor,
                    workers,
                    move |store| store.review(*ask),
                    move |result| AgentDone::Compared { seq, result },
                );
            }
            AgentRequest::ReviewFile { seq, file } => {
                let read = file.clone();
                self.store_job(
                    editor,
                    workers,
                    move |store| store.read(&read),
                    move |result| AgentDone::Read { seq, file, result },
                );
            }
            AgentRequest::Reviewed {
                seq,
                root,
                tree,
                files,
            } => self.store_job(
                editor,
                workers,
                move |store| store.mark(&root, &tree, &files),
                move |result| AgentDone::Marked { seq, result },
            ),
            AgentRequest::ForgetSnapshots => {
                let folder = self.store.take_folder();
                if let Err(message) = workers::detached(move || drop(folder)) {
                    warn!("{message}");
                }
            }
            AgentRequest::LookAt { ask, root, paths } => {
                self.look_at(editor, workers, ask, root, paths);
            }
            AgentRequest::ReadComments { root } => self.read_comments(editor, workers, root),
            AgentRequest::KeepComments { root, comments } => {
                self.keep_comments(editor, workers, root, comments);
            }
        }
    }

    /// Finds what the disk holds at `paths` on a worker.
    fn look_at<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        ask: u64,
        root: PathBuf,
        paths: Vec<PathBuf>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let runner = Runner::new(self.groups.clone());
        let started = workers.blocking(
            move || {
                let result = Ok(look::look(&runner, &root, paths));
                T::from(AgentDone::Looked { ask, result })
            },
            move |message| {
                T::from(AgentDone::Looked {
                    ask,
                    result: Err(message),
                })
            },
        );
        if let Err(message) = started {
            editor.agent_files(ask, Err(message));
        }
    }

    fn read_comments<T>(&self, editor: &mut Editor, workers: &Workers<T>, root: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let store = self.comments.clone();
        let (failed, unstarted) = (root.clone(), root.clone());
        let started = workers.blocking(
            move || {
                let result = store.read(&root);
                T::from(AgentDone::Comments { root, result })
            },
            move |message| {
                T::from(AgentDone::Comments {
                    root: failed,
                    result: Err(message),
                })
            },
        );
        if let Err(message) = started {
            editor.agent_comments(&unstarted, Err(message));
        }
    }

    fn keep_comments<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        root: PathBuf,
        comments: Vec<SavedComment>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        self.comments.keep(root.clone(), comments);
        let store = self.comments.clone();
        let started = workers.blocking(
            move || T::from(AgentDone::CommentsKept(store.write(&root))),
            |message| T::from(AgentDone::CommentsKept(Err(message))),
        );
        if let Err(message) = started {
            editor.set_message(message);
        }
    }

    /// Runs `job` on a worker; a failure to start or a panic is its answer
    /// too.
    fn store_job<T, R>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        job: impl FnOnce(&Store) -> Result<R, String> + Send + 'static,
        done: impl FnOnce(Result<R, String>) -> AgentDone + Clone + Send + 'static,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let store = self.store.clone();
        let (panicked, not_started) = (done.clone(), done.clone());
        let started = workers.blocking(
            move || T::from(done(job(&store))),
            move |message| T::from(panicked(Err(message))),
        );
        if let Err(message) = started {
            self.finished(editor, not_started(Err(message)), Instant::now());
        }
    }

    fn start<T>(&mut self, workers: &Workers<T>, conversation: u64, root: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
        info!("starting an agent in {}", root.display());
        let (messages, received) = channel::unbounded();
        let (open, closed) = channel::bounded(1);
        let (left, gone) = channel::bounded(1);
        let task = Task {
            conversation,
            program: self.program.clone(),
            root,
            messages: received,
            closed,
            events: workers.spawner(),
            groups: self.groups.clone(),
            _left: left,
        };
        self.running.insert(
            conversation,
            Running {
                messages,
                _open: open,
                gone,
            },
        );
        workers.spawn(task.run(), move |message| {
            T::from(AgentDone::Ended {
                conversation,
                end: AgentEnd::NotStarted(message),
            })
        });
    }

    fn end(&mut self, conversation: u64) {
        self.ending.retain(|gone| !gone.is_closed());
        if let Some(running) = self.running.remove(&conversation) {
            info!("ending the agent");
            self.ending.push(running.gone);
        }
    }

    pub(crate) fn finished(&mut self, editor: &mut Editor, done: AgentDone, now: Instant) {
        match done {
            AgentDone::Trusted { root, trusted } => {
                let trusted = trusted.unwrap_or_else(|err| {
                    warn!("cannot read the trusted folders: {err}");
                    false
                });
                editor.agent_trust(&root, trusted);
            }
            AgentDone::Kept(Ok(())) | AgentDone::CommentsKept(Ok(())) => {}
            AgentDone::Kept(Err(message)) => {
                warn!("cannot keep the trusted folder: {message}");
                editor.set_message(format!("cannot remember that you trust this: {message}"));
            }
            AgentDone::Events {
                conversation,
                events,
            } => editor.agent_events(conversation, events, now),
            AgentDone::Ended { conversation, end } => {
                self.running.remove(&conversation);
                editor.agent_ended(conversation, end);
            }
            AgentDone::Saved { step, result } => {
                if let Err(message) = &result {
                    warn!("cannot save the project's state: {message}");
                }
                editor.agent_snapshot(step, result);
            }
            AgentDone::Compared { seq, result } => {
                editor.agent_review(seq, result);
            }
            AgentDone::Read { seq, file, result } => {
                editor.agent_review_file(seq, &file, result);
            }
            AgentDone::Marked { seq, result } => {
                editor.agent_reviewed(seq, result);
            }
            AgentDone::Comments { root, result } => {
                if let Err(message) = &result {
                    warn!("cannot read the comments kept: {message}");
                }
                editor.agent_comments(&root, result);
            }
            AgentDone::Looked { ask, result } => editor.agent_files(ask, result),
            AgentDone::CommentsKept(Err(message)) => {
                warn!("cannot keep the comments: {message}");
                editor.set_message(format!("cannot keep the comments: {message}"));
            }
        }
    }

    /// Writes the comments not written yet, ends every agent and waits for
    /// them, at most `QUIT_WAIT`; what is left then goes with the process
    /// groups.
    pub(crate) fn stop(&mut self) {
        self.comments.finish();
        let running: Vec<u64> = self.running.keys().copied().collect();
        for conversation in running {
            self.end(conversation);
        }
        let deadline = Instant::now() + QUIT_WAIT;
        while self.ending.iter().any(|gone| !gone.is_closed()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        drop(self.store.take_folder());
    }
}

#[cfg(test)]
mod tests;
