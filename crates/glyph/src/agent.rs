//! Runs the coding agents of the conversations: the folders it may start in,
//! its process and what goes through its pipes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use glyph_agent::{Event, Rule};
use glyph_editor::{
    AgentEnd, AgentRequest, Closed, CommitText, Editor, FileFacts, Found, ObjectId, Resumed,
    ReviewFile, ReviewList, SavedComment, Snapshot,
};
use log::{info, warn};
use smol::channel::{self, Receiver, Sender};

use crate::git::Runner;
use crate::git::snapshot::Store;
use crate::lsp::Groups;
use crate::paths::Paths;
use crate::workers::{self, Workers};
use accounts::{Chosen, ConfigFolders};
use peers::PeerDone;
use records::Records;
use store::CommentStore;
use task::{Message, Task};
use terminals::{TerminalDone, Terminals};
use usage::Asking;

pub(crate) mod accounts;
mod look;
pub(crate) mod peers;
pub(crate) mod processes;
mod records;
mod store;
mod task;
pub(crate) mod terminals;
mod trust;
mod usage;

pub(crate) use records::is_session;

pub(crate) const PROGRAM: &str = "claude";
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
    /// The account last chosen in the project at `root`.
    Account {
        root: PathBuf,
        last: Result<Option<PathBuf>, String>,
    },
    /// Whether the account chosen can be used, and is remembered.
    AccountFound {
        folder: PathBuf,
        found: Result<(), String>,
        kept: Result<(), String>,
    },
    /// Whether the trusted folder is remembered.
    Kept(Result<(), String>),
    Events {
        conversation: u64,
        run: u64,
        events: Vec<Event>,
    },
    Ended {
        conversation: u64,
        run: u64,
        end: AgentEnd,
    },
    /// What the agent that is only asked said.
    UsageEvents {
        ask: u64,
        events: Vec<Event>,
    },
    /// It ended, for this reason unless it answered everything.
    UsageOver {
        ask: u64,
        end: Option<AgentEnd>,
    },
    /// The earlier conversations of a project.
    Listed {
        ask: u64,
        result: Result<Vec<Found>, String>,
    },
    Resumed {
        conversation: u64,
        result: Result<Box<Resumed>, String>,
    },
    ConversationKept(Result<(), String>),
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
    /// Of other running editors.
    Peer(PeerDone),
    /// Of the agents running on this computer.
    Terminal(TerminalDone),
    /// The conversations kept of all projects.
    AllListed {
        ask: u64,
        result: Result<Vec<Closed>, String>,
    },
}

/// An agent running. Dropping it ends the agent.
#[derive(Debug)]
struct Running {
    run: u64,
    messages: Sender<Message>,
    /// Closed with this, which ends the agent.
    _open: Sender<()>,
    /// Closed once the agent and what it ran are gone.
    gone: Receiver<()>,
}

/// An agent that is only asked. Dropping it ends the agent.
#[derive(Debug)]
struct Asked {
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
    /// The folder of the conversations kept and of the projects' states
    /// saved for their reviews.
    snapshots: Option<PathBuf>,
    /// The folder of the comments not sent yet.
    comments: Option<PathBuf>,
    /// The file of the account last chosen in each project.
    accounts: Option<PathBuf>,
    /// The empty folder an agent that is only asked runs in.
    usage: Option<PathBuf>,
    /// Where the agent keeps its accounts and conversations.
    folders: ConfigFolders,
}

impl AgentFiles {
    pub(crate) fn of(paths: &Paths) -> Self {
        Self {
            trusted: Some(paths.trusted_folders_file()),
            snapshots: Some(paths.snapshots_dir()),
            comments: Some(paths.agent_comments_dir()),
            accounts: Some(paths.agent_accounts_file()),
            usage: Some(paths.agent_usage_dir()),
            folders: ConfigFolders::find(|name| std::env::var_os(name)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Agents {
    groups: Groups,
    pub(crate) program: PathBuf,
    /// The file of trusted folders.
    trusted: Option<PathBuf>,
    running: BTreeMap<u64, Running>,
    runs: u64,
    /// Those only asked, by what they were asked with.
    asked: BTreeMap<u64, Asked>,
    ending: Vec<Receiver<()>>,
    /// The empty folder those run in.
    usage: Option<PathBuf>,
    /// The folder of the conversations kept.
    kept: Option<PathBuf>,
    folders: ConfigFolders,
    chosen: Chosen,
    /// What is kept of each open conversation.
    records: BTreeMap<u64, Records>,
    comments: CommentStore,
    pub(crate) terminals: Terminals,
}

impl Agents {
    pub(crate) fn new(groups: Groups, files: AgentFiles) -> Self {
        Self {
            kept: files.snapshots,
            usage: files.usage,
            asked: BTreeMap::new(),
            folders: files.folders,
            chosen: Chosen::new(files.accounts),
            records: BTreeMap::new(),
            comments: CommentStore::new(files.comments),
            terminals: Terminals::default(),
            groups,
            program: PathBuf::from(PROGRAM),
            trusted: files.trusted,
            running: BTreeMap::new(),
            runs: 0,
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
            AgentRequest::Trusted { root } => self.is_trusted(editor, workers, root),
            AgentRequest::Trust { root } => self.trust(editor, workers, root),
            AgentRequest::Account { root } => self.last_account(editor, workers, root),
            AgentRequest::UseAccount { root, folder } => {
                self.use_account(editor, workers, root, folder);
            }
            AgentRequest::Start {
                conversation,
                root,
                session,
                account,
                rules,
            } => self.start(workers, conversation, root, session, account, rules),
            AgentRequest::List {
                ask,
                root,
                accounts,
            } => self.list(editor, workers, ask, root, accounts),
            AgentRequest::Resume {
                conversation,
                root,
                session,
                kept,
                account,
            } => {
                let texts = self.folders.texts(account.as_deref());
                self.job(
                    editor,
                    workers,
                    conversation,
                    move |records| {
                        records
                            .resume(&texts, &root, &session, kept.as_deref())
                            .map(Box::new)
                    },
                    move |result| AgentDone::Resumed {
                        conversation,
                        result,
                    },
                );
            }
            AgentRequest::Keep {
                conversation,
                root,
                saved,
            } => {
                self.records(conversation).note(root, *saved);
                self.job(
                    editor,
                    workers,
                    conversation,
                    Records::write,
                    AgentDone::ConversationKept,
                );
            }
            AgentRequest::Send {
                conversation,
                message,
            } => self.tell(conversation, message, true),
            AgentRequest::Ask {
                conversation,
                message,
            } => self.tell(conversation, message, false),
            AgentRequest::AskUsage {
                ask,
                account,
                first,
                last,
            } => self.ask_usage(workers, ask, account, first, last),
            AgentRequest::EndUsage { ask } => self.end_asked(ask),
            AgentRequest::End { conversation } => self.end(conversation),
            AgentRequest::Snapshot { .. }
            | AgentRequest::Review { .. }
            | AgentRequest::ReviewFile { .. }
            | AgentRequest::Reviewed { .. } => self.review(editor, workers, request),
            AgentRequest::Leave { conversation } => {
                let records = self.records.remove(&conversation);
                if let Err(message) = workers::detached(move || drop(records)) {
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
            AgentRequest::WatchTerminals { .. } | AgentRequest::ListClosed { .. } => {
                self.look_everywhere(editor, workers, request);
            }
            // The app carries these out.
            AgentRequest::WatchEditors
            | AgentRequest::LeaveEditors
            | AgentRequest::TakeUp { .. }
            | AgentRequest::OpenElsewhere { .. }
            | AgentRequest::StopElsewhere { .. }
            | AgentRequest::FindWaiting { .. } => {}
        }
    }

    /// Finds what there is of all projects; other requests do nothing.
    fn look_everywhere<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        request: AgentRequest,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        match request {
            AgentRequest::WatchTerminals { accounts } => {
                self.terminals
                    .watch(workers, self.folders.clone(), accounts);
            }
            AgentRequest::ListClosed { ask, accounts } => {
                self.list_all(editor, workers, ask, accounts);
            }
            _ => {}
        }
    }

    /// Saves and compares the project's states; other requests do nothing.
    fn review<T>(&mut self, editor: &mut Editor, workers: &Workers<T>, request: AgentRequest)
    where
        T: From<AgentDone> + Send + 'static,
    {
        match request {
            AgentRequest::Snapshot {
                conversation,
                step,
                root,
            } => self.job(
                editor,
                workers,
                conversation,
                move |records| records.store.take(&root),
                move |result| AgentDone::Saved { step, result },
            ),
            AgentRequest::Review { conversation, ask } => {
                let seq = ask.seq;
                self.job(
                    editor,
                    workers,
                    conversation,
                    move |records| records.store.review(*ask),
                    move |result| AgentDone::Compared { seq, result },
                );
            }
            AgentRequest::ReviewFile {
                conversation,
                seq,
                file,
            } => {
                let read = file.clone();
                self.job(
                    editor,
                    workers,
                    conversation,
                    move |records| records.store.read(&read),
                    move |result| AgentDone::Read { seq, file, result },
                );
            }
            AgentRequest::Reviewed {
                conversation,
                seq,
                root,
                tree,
                files,
            } => self.job(
                editor,
                workers,
                conversation,
                move |records| records.store.mark(&root, &tree, &files),
                move |result| AgentDone::Marked { seq, result },
            ),
            _ => {}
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

    fn is_trusted<T>(&self, editor: &mut Editor, workers: &Workers<T>, root: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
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

    fn trust<T>(&self, editor: &mut Editor, workers: &Workers<T>, root: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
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

    fn last_account<T>(&self, editor: &mut Editor, workers: &Workers<T>, root: PathBuf)
    where
        T: From<AgentDone> + Send + 'static,
    {
        let chosen = self.chosen.clone();
        let failed = root.clone();
        let started = workers.blocking(
            move || {
                let last = chosen.last(&root);
                T::from(AgentDone::Account { root, last })
            },
            move |message| {
                T::from(AgentDone::Account {
                    root: failed,
                    last: Err(message),
                })
            },
        );
        if let Err(message) = started {
            editor.set_message(message);
        }
    }

    fn use_account<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        root: PathBuf,
        folder: PathBuf,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let chosen = self.chosen.clone();
        let failed = folder.clone();
        let started = workers.blocking(
            move || {
                let found = accounts::is_there(&folder);
                let kept = match found {
                    Ok(()) => chosen.choose(&root, &folder),
                    Err(_) => Ok(()),
                };
                T::from(AgentDone::AccountFound {
                    folder,
                    found,
                    kept,
                })
            },
            move |message| {
                T::from(AgentDone::AccountFound {
                    folder: failed,
                    found: Err(message),
                    kept: Ok(()),
                })
            },
        );
        if let Err(message) = started {
            editor.set_message(message);
        }
    }

    fn records(&mut self, conversation: u64) -> &Records {
        self.records.entry(conversation).or_insert_with(|| {
            let runner = Runner::new(self.groups.clone());
            Records::new(Store::new(self.kept.clone(), runner))
        })
    }

    fn list<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        ask: u64,
        root: PathBuf,
        accounts: Vec<PathBuf>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let (kept, folders) = (self.kept.clone(), self.folders.clone());
        let started = workers.blocking(
            move || {
                let result = Ok(records::list(kept.as_deref(), &folders, &accounts, &root));
                T::from(AgentDone::Listed { ask, result })
            },
            move |message| {
                T::from(AgentDone::Listed {
                    ask,
                    result: Err(message),
                })
            },
        );
        if let Err(message) = started {
            editor.agent_conversations(ask, Err(message));
        }
    }

    fn list_all<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        ask: u64,
        accounts: Vec<PathBuf>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let (kept, folders) = (self.kept.clone(), self.folders.clone());
        let started = workers.blocking(
            move || {
                let result = Ok(records::list_all(kept.as_deref(), &folders, &accounts));
                T::from(AgentDone::AllListed { ask, result })
            },
            move |message| {
                T::from(AgentDone::AllListed {
                    ask,
                    result: Err(message),
                })
            },
        );
        if let Err(message) = started {
            editor.agent_earlier(ask, Err(message));
        }
    }

    /// Runs `job` with what is kept of the conversation on a worker; a
    /// failure to start or a panic is its answer too.
    fn job<T, R>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        conversation: u64,
        job: impl FnOnce(&Records) -> Result<R, String> + Send + 'static,
        done: impl FnOnce(Result<R, String>) -> AgentDone + Clone + Send + 'static,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        let records = self.records(conversation).clone();
        let (panicked, not_started) = (done.clone(), done.clone());
        let started = workers.blocking(
            move || T::from(done(job(&records))),
            move |message| T::from(panicked(Err(message))),
        );
        if let Err(message) = started {
            self.finished(editor, not_started(Err(message)), Instant::now());
        }
    }

    fn start<T>(
        &mut self,
        workers: &Workers<T>,
        conversation: u64,
        root: PathBuf,
        session: Option<String>,
        account: Option<PathBuf>,
        rules: Vec<Rule>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        info!("starting an agent in {}", root.display());
        self.end(conversation);
        self.runs += 1;
        let run = self.runs;
        let (messages, received) = channel::unbounded();
        let (open, closed) = channel::bounded(1);
        let (left, gone) = channel::bounded(1);
        let task = Task {
            conversation,
            program: self.program.clone(),
            root,
            session,
            account,
            folders: self.folders.clone(),
            rules,
            run,
            messages: received,
            closed,
            events: workers.spawner(),
            groups: self.groups.clone(),
            _left: left,
        };
        self.running.insert(
            conversation,
            Running {
                run,
                messages,
                _open: open,
                gone,
            },
        );
        workers.spawn(task.run(), move |message| {
            T::from(AgentDone::Ended {
                conversation,
                run,
                end: AgentEnd::NotStarted(message),
            })
        });
    }

    fn tell(&self, conversation: u64, bytes: Vec<u8>, works: bool) {
        if let Some(running) = self.running.get(&conversation) {
            running.messages.try_send(Message { bytes, works }).ok();
        }
    }

    fn ask_usage<T>(
        &mut self,
        workers: &Workers<T>,
        ask: u64,
        account: Option<PathBuf>,
        first: Vec<Vec<u8>>,
        last: Option<Vec<u8>>,
    ) where
        T: From<AgentDone> + Send + 'static,
    {
        info!("asking an agent about usage");
        let (open, closed) = channel::bounded(1);
        let (left, gone) = channel::bounded(1);
        let asking = Asking {
            ask,
            program: self.program.clone(),
            folder: self.usage.clone(),
            account,
            folders: self.folders.clone(),
            first,
            last,
            closed,
            events: workers.spawner(),
            groups: self.groups.clone(),
            _left: left,
        };
        self.asked.insert(ask, Asked { _open: open, gone });
        workers.spawn(asking.run(), move |message| {
            T::from(AgentDone::UsageOver {
                ask,
                end: Some(AgentEnd::NotStarted(message)),
            })
        });
    }

    fn asked_is_over(&mut self, editor: &mut Editor, ask: u64, end: Option<AgentEnd>) {
        if self.asked.contains_key(&ask) {
            self.end_asked(ask);
            editor.agent_usage_over(ask, end);
        }
    }

    fn end_asked(&mut self, ask: u64) {
        self.ending.retain(|gone| !gone.is_closed());
        if let Some(asked) = self.asked.remove(&ask) {
            self.ending.push(asked.gone);
        }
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
            AgentDone::Account { root, last } => {
                let last = last.unwrap_or_else(|err| {
                    warn!("cannot read the accounts chosen: {err}");
                    None
                });
                editor.agent_account(&root, last.as_deref());
            }
            AgentDone::AccountFound {
                folder,
                found,
                kept,
            } => {
                editor.agent_account_found(&folder, found);
                if let Err(message) = kept {
                    warn!("cannot keep the account chosen: {message}");
                    editor.set_message(format!("cannot remember the account: {message}"));
                }
            }
            AgentDone::Peer(_)
            | AgentDone::Terminal(_)
            | AgentDone::Kept(Ok(()))
            | AgentDone::CommentsKept(Ok(()))
            | AgentDone::ConversationKept(Ok(())) => {}
            AgentDone::Kept(Err(message)) => {
                warn!("cannot keep the trusted folder: {message}");
                editor.set_message(format!("cannot remember that you trust this: {message}"));
            }
            AgentDone::Events {
                conversation,
                run,
                events,
            } => {
                if self.runs_as(conversation, run) {
                    editor.agent_events(conversation, events, now);
                }
            }
            AgentDone::Ended {
                conversation,
                run,
                end,
            } => {
                if self.runs_as(conversation, run) {
                    self.running.remove(&conversation);
                    editor.agent_ended(conversation, end);
                }
            }
            AgentDone::UsageEvents { ask, events } => {
                if self.asked.contains_key(&ask) {
                    editor.agent_usage_events(ask, events);
                }
            }
            AgentDone::UsageOver { ask, end } => self.asked_is_over(editor, ask, end),
            AgentDone::Listed { ask, result } => editor.agent_conversations(ask, result),
            AgentDone::AllListed { ask, result } => editor.agent_earlier(ask, result),
            AgentDone::Resumed {
                conversation,
                result,
            } => {
                if let Err(message) = &result {
                    warn!("cannot take up a conversation: {message}");
                }
                editor.agent_resumed(conversation, result.map(|resumed| *resumed));
            }
            AgentDone::ConversationKept(Err(message)) => {
                warn!("cannot keep the conversation: {message}");
                editor.set_message(format!("cannot keep the conversation: {message}"));
            }
            AgentDone::Saved { step, result } => {
                let result = result
                    .inspect_err(|message| warn!("cannot save the project's state: {message}"));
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
                let result =
                    result.inspect_err(|message| warn!("cannot read the comments kept: {message}"));
                editor.agent_comments(&root, result);
            }
            AgentDone::Looked { ask, result } => editor.agent_files(ask, result),
            AgentDone::CommentsKept(Err(message)) => {
                warn!("cannot keep the comments: {message}");
                editor.set_message(format!("cannot keep the comments: {message}"));
            }
        }
    }

    /// Whether `run` is the process the conversation has now.
    fn runs_as(&self, conversation: u64, run: u64) -> bool {
        self.running
            .get(&conversation)
            .is_some_and(|running| running.run == run)
    }

    /// Writes what is not kept yet, ends every agent and waits for
    /// them, at most `QUIT_WAIT`; what is left then goes with the process
    /// groups.
    pub(crate) fn stop(&mut self) {
        self.comments.finish();
        for records in self.records.values() {
            if let Err(message) = records.write() {
                warn!("cannot keep the conversation: {message}");
            }
        }
        let running: Vec<u64> = self.running.keys().copied().collect();
        for conversation in running {
            self.end(conversation);
        }
        let asked: Vec<u64> = self.asked.keys().copied().collect();
        for ask in asked {
            self.end_asked(ask);
        }
        let deadline = Instant::now() + QUIT_WAIT;
        while self.ending.iter().any(|gone| !gone.is_closed()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        self.records.clear();
    }
}

#[cfg(test)]
mod tests;
