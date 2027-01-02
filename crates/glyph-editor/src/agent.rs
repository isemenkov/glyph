//! The conversations with the coding agent installed on this machine: the
//! documents of what was said, the state of each agent and what it is told.
//! The binary runs the agent.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glyph_agent::{
    Action, End, Event, FailureKind, Fill, LimitState, Part, Question, Session, Taken, Text,
};
use glyph_core::grapheme::next_grapheme_boundary;
use glyph_core::{Assoc, ChangeSet, Edit, Rope, Selection};

use crate::command::{Command, Context, Scope};
use crate::document::{DocumentId, ReadOnly};
use crate::edit::history::clock_text;
use crate::edit::motion::last_line;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::mode::Mode;
use crate::request::{AgentRequest, Request};
use crate::rows::Top;
use crate::view::{View, ViewId};

pub(crate) mod account;
mod board;
mod box_text;
mod changes;
pub(crate) mod choice;
mod code;
pub(crate) mod comment_box;
pub(crate) mod comments;
pub(crate) mod conversation;
pub(crate) mod elsewhere;
pub(crate) mod files;
pub(crate) mod list;
pub(crate) mod look;
mod message;
mod mode;
mod page;
mod place;
mod plan;
mod progress;
mod prompt;
pub(crate) mod report;
pub(crate) mod review;
mod rules;
mod slash;
pub(crate) mod status_box;
mod step_row;
pub(crate) mod talk;
mod tasks;
pub(crate) mod tasks_box;
mod usage;
pub(crate) mod views;

use account::AgentAccounts;
use board::Board;
use choice::Choosing;
use code::Around;
use comments::{CommentOn, Comments};
use conversation::{Change, Key, Shape, Transcript};
use files::{Adding, Attachments, Naming};
use list::{Checking, Found, Listed, Parked, Taking};
use look::{AgentLine, Block};
use mode::Modes;
use plan::Plans;
use progress::{Over, Progress, STATUS_CHARS};
use report::Anchor;
use review::Review;
use rules::{Offer, Rules};
use slash::Slash;
use status_box::Boxes;
use talk::Talks;
use usage::Usages;

const NAME: &str = "Claude";
const PROMPT_NAME: &str = "prompt to Claude";
const PLAN_NAME: &str = "plan by Claude";
/// Rows of the prompt's view when it opens.
const PROMPT_ROWS: usize = 5;
/// How long an agent nobody uses keeps its process.
const UNUSED: Duration = Duration::from_mins(30);
/// What the ids of Glyph's own requests to the agent start with.
const STOP_ID: &str = "glyph-stop-";
const MODE_ID: &str = "glyph-mode-";
/// What the agent reads when its request cannot be shown.
const UNREADABLE: &str = "Glyph cannot read this request, so it was refused.";

pub(crate) const BUILTIN: [Command; 33] = [
    Command {
        name: "agent_new",
        doc: "Start a conversation with Claude in the project.",
        run: open,
        scope: Scope::Global,
    },
    Command {
        name: "agent_stop",
        doc: "Stop what Claude is doing; the conversation goes on.",
        run: stop,
        scope: Scope::Global,
    },
    Command {
        name: "agent_tasks",
        doc: "Pick one of the commands and helper agents Claude runs in the background, to go to its row or to stop it.",
        run: tasks::list,
        scope: Scope::Global,
    },
    Command {
        name: "agent_clear",
        doc: "Go to a fresh conversation with Claude in place of this one, which closes and can be taken up again from the list; as /clear in the prompt.",
        run: slash::clear,
        scope: Scope::Global,
    },
    Command {
        name: "agent_commands",
        doc: "Go to the prompt to Claude and show the commands it can start with.",
        run: slash::commands,
        scope: Scope::Global,
    },
    Command {
        name: "agent_mode",
        doc: "Go to Claude's next mode: manual, where it asks before edits and commands, edits unasked, auto, where it decides itself what to ask, and plan, where it changes nothing and offers a plan first.",
        run: mode::switch,
        scope: Scope::Global,
    },
    Command {
        name: "agent_plan",
        doc: "Show the last plan Claude offered in the conversation.",
        run: plan::show,
        scope: Scope::Global,
    },
    Command {
        name: "agent_plan_accept",
        doc: "Accept the plan that waits for you: Claude starts the work in the mode manual.",
        run: plan::accept,
        scope: Scope::Global,
    },
    Command {
        name: "agent_plan_accept_in",
        doc: "Pick a mode in which Claude works without asking, and accept the plan that waits for you in it.",
        run: plan::accept_in,
        scope: Scope::Global,
    },
    Command {
        name: "agent_plan_changes",
        doc: "Show or hide what changed in the plan since the version before.",
        run: plan::changes,
        scope: Scope::Global,
    },
    Command {
        name: "agent_list",
        doc: "Pick a conversation with Claude in the project: an open one, an earlier one or one from the terminal.",
        run: list::list,
        scope: Scope::Global,
    },
    Command {
        name: "agent_account",
        doc: "Pick the Claude account of the conversation; one that has begun keeps its own, and a new one starts.",
        run: account::choose,
        scope: Scope::Global,
    },
    Command {
        name: "agent_usage",
        doc: "Show how much of the limits of each Claude account is used, when they reset, and what the conversation took.",
        run: usage::show,
        scope: Scope::Global,
    },
    Command {
        name: "agent_dashboard",
        doc: "Show the conversations with Claude of all running editors: how each stands, what it does or asks, and the limits of their accounts; also Claude running in terminals, and the latest closed conversations.",
        run: board::show,
        scope: Scope::Global,
    },
    Command {
        name: "toggle_agent_status",
        doc: "Show in a box over conversations with Claude how it stands and what is left of the limits, or hide it.",
        run: status_box::toggle,
        scope: Scope::Global,
    },
    Command {
        name: "toggle_agent_tasks_box",
        doc: "Show in a box over conversations with Claude what it runs in the background and how that ended, or hide it.",
        run: tasks_box::toggle,
        scope: Scope::Global,
    },
    Command {
        name: "agent_next_waiting",
        doc: "Go to the next conversation with Claude that waits for you, in another running editor when none of this one does.",
        run: list::next_waiting,
        scope: Scope::Global,
    },
    Command {
        name: "agent_review",
        doc: "Pick a file that changed since your last review, whoever changed it, and open it with its changes.",
        run: review::review,
        scope: Scope::Global,
    },
    Command {
        name: "agent_reviewed",
        doc: "Mark the changes you opened from the review as reviewed; files not opened stay.",
        run: review::reviewed,
        scope: Scope::Global,
    },
    Command {
        name: "agent_comment",
        doc: "Write a comment for Claude on the selected lines, or on lines of its answer.",
        run: comment_box::comment,
        scope: Scope::Text,
    },
    Command {
        name: "agent_ask",
        doc: "Ask Claude about the selected lines, nothing is changed for a question.",
        run: comment_box::ask,
        scope: Scope::Text,
    },
    Command {
        name: "agent_comment_file",
        doc: "Write a comment for Claude on the whole file.",
        run: comment_box::comment_file,
        scope: Scope::Text,
    },
    Command {
        name: "agent_comment_edit",
        doc: "Edit the comment at the cursor, or the one selected in the list.",
        run: comment_box::edit,
        scope: Scope::Global,
    },
    Command {
        name: "agent_comment_delete",
        doc: "Delete the comment at the cursor, or the one selected in the list.",
        run: comments::delete,
        scope: Scope::Global,
    },
    Command {
        name: "agent_comment_next",
        doc: "Go to the next comment, wrapping.",
        run: comments::next,
        scope: Scope::Global,
    },
    Command {
        name: "agent_comment_prev",
        doc: "Go to the previous comment, wrapping.",
        run: comments::previous,
        scope: Scope::Global,
    },
    Command {
        name: "agent_comments",
        doc: "Show the comments for Claude in a panel.",
        run: comments::list,
        scope: Scope::Global,
    },
    Command {
        name: "agent_send",
        doc: "Send Claude every comment not sent yet, and mark the changes you opened as reviewed; while a plan waits, ask for another version with them.",
        run: comments::send,
        scope: Scope::Global,
    },
    Command {
        name: "agent_add",
        doc: "Add the file or its selected lines to the conversation with Claude; nothing is sent yet.",
        run: files::add,
        scope: Scope::Text,
    },
    Command {
        name: "agent_new_with",
        doc: "Start a conversation with Claude with the file or its selected lines, which are added to it.",
        run: files::new_with,
        scope: Scope::Text,
    },
    Command {
        name: "agent_talk",
        doc: "Ask Claude about the selected lines in a conversation of its own, shown under them; on lines asked about already, reply.",
        run: talk::talk,
        scope: Scope::Text,
    },
    Command {
        name: "agent_talk_open",
        doc: "Show the whole conversation about the lines at the cursor beside them.",
        run: talk::open,
        scope: Scope::Text,
    },
    Command {
        name: "agent_talk_fold",
        doc: "Fold what was said about the lines at the cursor to one row, or show it again.",
        run: talk::fold,
        scope: Scope::Text,
    },
];

/// What a document of a conversation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentPart {
    Conversation,
    /// The text to send next in the conversation shown by this document.
    Prompt(DocumentId),
    /// The last plan offered in it.
    Plan(DocumentId),
    /// The page with usage and limits, of no conversation.
    Usage,
    /// The page with the conversations of all running editors.
    Board,
}

/// How the agent's process ended by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEnd {
    /// No such program.
    Missing,
    NotStarted(String),
    Ended {
        reason: String,
        /// The last lines it wrote to its stderr.
        stderr: Vec<String>,
    },
}

/// What the status line of the prompt, or of a plan, says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStatus {
    /// The agent, what it may do and what it does now; empty while the box
    /// over the conversation says it.
    pub text: String,
    /// The limits, the context, the price and the tokens, each part to stand
    /// after `text`; what does not fit is left out from the end.
    pub usage: Vec<String>,
    /// The keys that do something now.
    pub hints: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waits for the answer whether the folder is trusted.
    Untrusted,
    Ready,
    Working,
    Stopping,
    /// The last turn failed or the agent ended by itself; the next prompt
    /// goes on.
    Failed,
}

impl State {
    /// Whether a prompt starts a turn now.
    const fn rests(self) -> bool {
        matches!(self, Self::Ready | Self::Failed)
    }
}

/// A question of the agent without an answer.
#[derive(Debug)]
struct Asked {
    id: String,
    call: String,
    /// What a yes allows, on the line that asks for it.
    deed: String,
    /// Lines the question takes in the conversation.
    lines: usize,
    /// When it came.
    since: Option<Instant>,
    kind: Asks,
    offer: Offer,
}

impl AgentPart {
    /// What a comment on lines of it is on; `None` for the prompt.
    const fn commented(self) -> Option<CommentOn> {
        match self {
            Self::Conversation => Some(CommentOn::Answer),
            Self::Plan(_) => Some(CommentOn::Plan),
            Self::Prompt(_) | Self::Usage | Self::Board => None,
        }
    }
}

impl Asked {
    fn new(id: &str, call: &str, deed: impl Into<String>, kind: Asks) -> Self {
        Self {
            id: id.to_owned(),
            call: call.to_owned(),
            deed: deed.into(),
            lines: 0,
            since: None,
            kind,
            offer: Offer::default(),
        }
    }
}

/// What a question asks for.
#[derive(Debug)]
enum Asks {
    /// A yes or a no to a step.
    Leave,
    /// A yes to the last plan, or what to change in it.
    Plan,
    Choice(Box<Choosing>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Process {
    None,
    Runs,
}

/// Which views go to the end when the conversation changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follows {
    /// Those that show the end, see `goes_along`.
    AtEnd,
    All,
    Nobody,
}

/// Whether the turn changes files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writes {
    Nothing,
    Files,
    /// The user was told that another conversation does too.
    Warned,
}

/// Where a conversation was shown so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Whole,
    /// Only at the lines it is about: it does not become the current one
    /// by itself.
    AtLines,
}

#[derive(Debug)]
struct Conversation {
    id: u64,
    root: PathBuf,
    /// The config folder of its account; `None` for the one the agent
    /// takes by itself.
    account: Option<PathBuf>,
    /// It was said that a variable decides which login is used.
    told_login: bool,
    /// What the agent knows it by, once it said so.
    session: Option<String>,
    /// The first prompt, which names it.
    first: Option<String>,
    /// The last one, as shown.
    asked: String,
    shown: Shown,
    /// When it was last used, in seconds since 1970.
    used: i64,
    process: Process,
    /// When it was opened, by the clock of the conversations.
    opened: Option<Instant>,
    /// When something was last said in it.
    seen: Option<Instant>,
    /// The earlier conversation it goes on with, until its text is there.
    resumes: Option<Found>,
    /// The agent no longer has it.
    lost: bool,
    /// Calls that may change something, without a result yet.
    calls: BTreeSet<String>,
    writes: Writes,
    /// What is kept of it is not what there is.
    unkept: bool,
    document: DocumentId,
    prompt: DocumentId,
    state: State,
    modes: Modes,
    slash: Slash,
    plans: Plans,
    transcript: Transcript,
    progress: Progress,
    questions: VecDeque<Asked>,
    rules: Rules,
    unreadable: usize,
    stops: u64,
    /// The model of the last turn, by the agent's id of it.
    model: Option<String>,
    /// Why the last turn failed, if it did.
    failure: Option<FailureKind>,
    /// When the usage limit reached ends, in seconds since 1970.
    resets: Option<u64>,
    /// The saving of the project's state the messages in `held` wait for.
    waits: Option<u64>,
    held: Vec<Vec<u8>>,
    /// The files that go with the next prompt.
    files: Attachments,
    /// What it took and how full its context is, as last told.
    taken: Option<Taken>,
    context: Option<Fill>,
}

/// The conversations open.
#[derive(Debug, Default)]
pub(crate) struct Agents {
    serial: u64,
    /// The folder asked about, until it is known whether it is trusted.
    checking: Option<Checking>,
    accounts: AgentAccounts,
    usages: Usages,
    boxes: Boxes,
    board: Board,
    /// The clocks as last compared, for the points in time of reports.
    anchor: Option<Anchor>,
    /// The folder of the account chosen, until it is known to be there.
    choosing: Option<PathBuf>,
    /// The current one: the one last looked at or written to. `review` is
    /// its review.
    open: Option<Conversation>,
    /// The others, the one that was current last at the end.
    parked: Vec<Parked>,
    /// Those not open, as last listed.
    found: Vec<Found>,
    listing: Option<u64>,
    /// The earlier one asked for from elsewhere, until it is found.
    taking: Option<Taking>,
    /// The question to other editors what waits in them.
    finding: Option<u64>,
    /// The rows an open list shows, and what they say.
    listed: Vec<Listed>,
    listed_tasks: Vec<tasks::ListedTasks>,
    /// The conversations whose states are being saved, by step.
    saving: BTreeMap<u64, u64>,
    /// When a key was pressed last.
    last_key: Option<Instant>,
    /// The time as last told by a key, a message or a tick.
    clock: Option<Instant>,
    /// When the list of a choice opened, or last took a key too soon.
    choice_since: Option<Instant>,
    /// The same of the question whether to trust a folder, when it was gone
    /// to.
    trust_since: Option<Instant>,
    review: Option<Review>,
    pub(crate) comments: Comments,
    talks: Talks,
    /// Files on their way to the conversation, in the order added.
    adding: VecDeque<Adding>,
    naming: Option<Naming>,
    /// States of the project asked to be saved so far.
    steps: u64,
    /// Other questions of reviews asked so far.
    asks: u64,
}

/// How a view of a conversation stands, to see what a key did to it.
#[derive(Debug, PartialEq)]
pub(crate) struct Stand {
    view: ViewId,
    document: DocumentId,
    version: u64,
    top: Top,
    selection: Selection,
    line: usize,
    /// Whether the keys select in it.
    selects: bool,
}

/// A conversation as what its boxes come from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Given<'a>(&'a Conversation);

impl Given<'_> {
    /// Another one whenever the boxes may be others, or what they are of.
    pub(crate) fn state(self) -> (u64, u64, usize) {
        let (version, shape) = self.0.transcript.shape();
        (version, shape, self.0.questions.len())
    }

    /// Those over `lines` of `text`, which shows the conversation.
    pub(crate) fn shape_in(self, text: &Rope, lines: &Range<usize>) -> Shape {
        let waits = |key: &Key| self.0.waits_for(key);
        self.0.transcript.shape_in(text, lines, waits)
    }
}

impl Conversation {
    /// Whether the question of `key` has no answer yet.
    fn waits_for(&self, key: &Key) -> bool {
        match key {
            Key::Question(id) => self.questions.iter().any(|asked| asked.id == *id),
            // The question whether to trust the folder goes with its answer.
            _ => true,
        }
    }
}

impl Agents {
    fn tell_time(&mut self, now: Instant) {
        self.clock = self.clock.max(Some(now));
    }

    const fn next_ask(&mut self) -> u64 {
        self.asks += 1;
        self.asks
    }
}

fn open(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().open_agent()
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
fn stop(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().stop_agent();
    Ok(())
}

impl Editor {
    /// The status of the agent when the document is its prompt or a plan of
    /// it.
    #[must_use]
    pub fn agent_status(&self, document: DocumentId) -> Option<AgentStatus> {
        if let Some(plan) = self.plan_status(document) {
            return Some(plan);
        }
        let open = self.agents.all().find(|open| open.prompt == document)?;
        let state = match open.state {
            State::Untrusted => "waits for your trust".to_owned(),
            _ if open.plans.waits.is_some() => "offers a plan".to_owned(),
            _ if !open.questions.is_empty() => "asks".to_owned(),
            _ if open.resumes.is_some() => "reads the earlier text".to_owned(),
            _ if open.lost => "cannot be resumed".to_owned(),
            State::Failed => "failed".to_owned(),
            State::Ready => "ready".to_owned(),
            State::Working => open.step(STATUS_CHARS, self.agents.clock),
            State::Stopping => "stopping".to_owned(),
        };
        let asks = !open.questions.is_empty() || open.state == State::Untrusted;
        let works = open.state == State::Working;
        let writes = self.window.mode == Mode::Insert;
        let hints = if open.plans.waits.is_some() {
            "ret open · or send what to change".to_owned()
        } else if asks {
            "ret answer".to_owned()
        } else {
            let next = open.modes.next_name();
            open.files.hints(writes, (!works).then_some(next.as_str()))
        };
        let account = self
            .account_shown(open.account.as_deref())
            .map_or_default(|account| format!(" {account}"));
        let taken = open.taken.as_ref().map_or_default(page::taken);
        let (text, mut usage) = if self.whole_box_is_shown(open.document) {
            (String::new(), Vec::new())
        } else {
            let mode = open.mode_shown();
            let state = open.progress.with_tasks(state);
            let text = format!("{NAME}{account} · {mode} · {state}");
            (text, self.usage_status(open))
        };
        usage.extend(taken);
        Some(AgentStatus {
            text,
            usage,
            hints: if works {
                format!("C-c stop · {hints}")
            } else {
                hints
            },
        })
    }

    /// Opens a new conversation; one without a prompt yet is gone to
    /// instead.
    fn open_agent(&mut self) -> Result<(), EditorError> {
        if let Some(id) = self.agents.unused() {
            self.go_to_agent(id);
            return Ok(());
        }
        let only = self.agents.accounts.only();
        self.check_agent(None, only)
    }

    /// Asks whether the project's folder is trusted, for a new conversation
    /// or to go on with an earlier one. With several accounts and none given
    /// for a new one, that is found out first.
    fn check_agent(
        &mut self,
        resumes: Option<Found>,
        account: Option<PathBuf>,
    ) -> Result<(), EditorError> {
        let root = self.project_root().to_path_buf();
        if root.as_os_str().is_empty() {
            self.set_message("open a project first, the agent works in its folder");
            return Ok(());
        }
        self.room_for_agent()?;
        self.begin_agent_check(root, resumes, account, None);
        Ok(())
    }

    /// As `check_agent`, for the first question of the talk with `talk`.
    fn begin_agent_check(
        &mut self,
        root: PathBuf,
        resumes: Option<Found>,
        account: Option<PathBuf>,
        talk: Option<u64>,
    ) {
        let asks_account = resumes.is_none() && account.is_none() && self.agents.accounts.several();
        self.agents.choosing = None;
        self.give_up_agent_check();
        self.agents.checking = Some(Checking {
            root: root.clone(),
            resumes,
            account,
            asks_account,
            talk,
            window: None,
        });
        if asks_account {
            self.request(Request::Agent(AgentRequest::Account { root }));
        } else {
            self.ask_trusted(root);
        }
    }

    /// Opens no conversation for the folder asked about; a question about
    /// lines that waits for it is not sent.
    fn give_up_agent_check(&mut self) {
        let talk = self.agents.checking.take().and_then(|given| given.talk);
        if let Some(talk) = talk {
            self.put_talk_back(talk, true, None);
        }
    }

    fn ask_trusted(&mut self, root: PathBuf) {
        self.requests
            .push(Request::Agent(AgentRequest::Trusted { root }));
    }

    /// Whether the user trusts `root`, asked for by a conversation to open:
    /// it opens, and is ready or the question comes first.
    pub fn agent_trust(&mut self, root: &Path, trusted: bool) {
        let Some(checking) = self
            .agents
            .checking
            .take_if(|checking| checking.root == root && !checking.asks_account)
        else {
            return;
        };
        if let Some(talk) = checking.talk {
            self.talk_checked(talk, checking.account, trusted);
            return;
        }
        let window = checking.window;
        self.in_window_or_here(window, |editor| {
            editor.new_agent(checking);
            if trusted {
                editor.agent_is_trusted();
            } else {
                editor.say_as(Block::Question, editor.trust_text(root));
                editor.ask_agent_trust(None);
            }
        });
    }

    /// Opens a conversation and shows it; whether its folder is trusted is
    /// still to be said.
    fn new_agent(&mut self, checking: Checking) {
        self.add_agent(checking);
        self.show_agent();
        self.look_at_added();
    }

    /// Opens a conversation in a trusted folder that is neither shown nor
    /// the current one; its id.
    fn open_aside(&mut self, root: PathBuf, account: Option<PathBuf>) -> u64 {
        let before = self.agents.current();
        self.add_agent(Checking {
            root,
            resumes: None,
            account,
            asks_account: false,
            talk: None,
            window: None,
        });
        if let Some(open) = &mut self.agents.open {
            open.shown = Shown::AtLines;
        }
        self.agent_is_trusted();
        let id = self.agents.current();
        if !self.agents.take_up(before) {
            self.agents.leave();
        }
        id
    }

    /// Adds a conversation as the current one.
    fn add_agent(&mut self, checking: Checking) {
        self.agents.park();
        self.agents.serial += 1;
        let id = self.agents.serial;
        let (document, prompt) = self.open_agent_documents();
        let Checking {
            root,
            resumes,
            account,
            ..
        } = checking;
        self.agents.open = Some(Conversation {
            id,
            root: root.clone(),
            account,
            told_login: false,
            session: resumes.as_ref().map(|found| found.session.clone()),
            first: resumes.as_ref().map(|found| found.first.clone()),
            asked: String::new(),
            shown: Shown::Whole,
            used: resumes
                .as_ref()
                .map_or_else(list::seconds, |found| found.used),
            process: Process::None,
            opened: self.agents.clock,
            seen: None,
            resumes,
            lost: false,
            calls: BTreeSet::new(),
            writes: Writes::Nothing,
            unkept: false,
            document,
            prompt,
            state: State::Untrusted,
            modes: Modes::default(),
            slash: Slash::default(),
            plans: Plans::default(),
            transcript: Transcript::default(),
            progress: Progress::default(),
            questions: VecDeque::new(),
            rules: Rules::default(),
            unreadable: 0,
            stops: 0,
            model: None,
            failure: None,
            resets: None,
            waits: None,
            held: Vec::new(),
            files: Attachments::default(),
            taken: None,
            context: None,
        });
        self.agents.review = Some(Review::new(root));
        self.agents.comments.go_to(id);
        self.name_agent();
    }

    fn open_agent_documents(&mut self) -> (DocumentId, DocumentId) {
        let document = self.open_document(Rope::new(), None);
        let prompt = self.open_document(Rope::new(), None);
        for (id, name, read_only, part) in [
            (
                document,
                NAME,
                Some(ReadOnly::Generated),
                AgentPart::Conversation,
            ),
            (prompt, PROMPT_NAME, None, AgentPart::Prompt(document)),
        ] {
            if let Some(doc) = self.documents.get_mut(&id) {
                doc.read_only = read_only;
                doc.generated = Some(name.to_owned());
                doc.agent = Some(part);
            }
            self.pick_language(id);
        }
        (document, prompt)
    }

    /// The conversation is ready for a prompt, or its earlier text is
    /// asked for first.
    fn agent_is_trusted(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.state = State::Ready;
        if let Some(found) = &open.resumes {
            self.requests.push(Request::Agent(AgentRequest::Resume {
                conversation: open.id,
                root: open.root.clone(),
                session: found.session.clone(),
                kept: found.kept.clone(),
                account: open.account.clone(),
            }));
        } else {
            self.say_login_variable();
        }
    }

    /// Starts the process for the first prompt or a `/` before it, or for
    /// the next prompt after it ended.
    fn start_agent(&mut self) {
        let Some(open) = self
            .agents
            .open
            .as_mut()
            .filter(|open| open.process == Process::None)
        else {
            return;
        };
        open.process = Process::Runs;
        open.transcript.seal();
        let request = AgentRequest::Start {
            conversation: open.id,
            root: open.root.clone(),
            session: open.session.clone(),
            account: open.account.clone(),
            rules: open.rules.give_again(),
        };
        self.requests.push(Request::Agent(request));
        self.ask_commands();
        self.say_login_variable();
        self.start_agent_mode();
    }

    fn agent_documents(&self) -> Option<(DocumentId, DocumentId)> {
        let open = self.agents.open.as_ref()?;
        Some((open.document, open.prompt))
    }

    /// What the conversation `document` shows says, item by item.
    pub(crate) fn transcript_of(&self, document: DocumentId) -> Option<&Transcript> {
        self.agents
            .all()
            .find(|open| open.document == document)
            .map(|open| &open.transcript)
    }

    /// How `lines` of the conversation the view shows look, in order, or of
    /// the page with all; those of answers are left out.
    #[must_use]
    pub fn agent_looks(&self, view: ViewId, lines: &Range<usize>) -> Vec<AgentLine> {
        let document = self.views.get(&view).map(|view| view.document);
        document
            .and_then(|document| {
                let doc = self.documents.get(&document)?;
                if doc.agent == Some(AgentPart::Board) {
                    return Some(self.agents.board.looks_in(lines));
                }
                let open = self.agents.all().find(|open| open.document == document)?;
                let waits = |key: &Key| open.waits_for(key);
                Some(open.transcript.looks_in(&doc.rope, lines, waits))
            })
            .unwrap_or_default()
    }

    /// What the document's boxes come from when it is a conversation.
    pub(crate) fn given_boxes(&self, document: DocumentId) -> Option<Given<'_>> {
        let open = self.agents.all().find(|open| open.document == document)?;
        Some(Given(open))
    }

    /// The view of the active window on the document.
    pub(crate) fn view_here(&self, document: DocumentId) -> Option<ViewId> {
        self.window
            .layout
            .leaves()
            .into_iter()
            .find(|view| self.views.get(view).is_some_and(|v| v.document == document))
    }

    fn stop_agent(&mut self) {
        let Some(open) = &mut self.agents.open else {
            self.set_message("no conversation is open");
            return;
        };
        if !matches!(open.state, State::Working | State::Stopping) {
            self.set_message(format!("{NAME} is not working"));
            return;
        }
        open.state = State::Stopping;
        open.stops += 1;
        let message = glyph_agent::stop_turn(&format!("{STOP_ID}{}", open.stops));
        self.tell_agent(message);
    }

    fn tell_agent(&mut self, message: Vec<u8>) {
        if let Some(open) = &mut self.agents.open {
            if open.waits.is_some() {
                open.held.push(message);
                return;
            }
            self.requests.push(Request::Agent(AgentRequest::Send {
                conversation: open.id,
                message,
            }));
        }
    }

    /// What the agent of `conversation` said; nothing for one that is
    /// closed.
    pub fn agent_events(&mut self, conversation: u64, events: Vec<Event>, now: Instant) {
        self.agents.tell_time(now);
        self.in_conversation(conversation, |editor| {
            if let Some(open) = &mut editor.agents.open {
                open.seen = Some(now);
            }
            for event in events {
                // What comes after it is of a conversation Glyph does not show.
                let over = event == Event::Reset;
                editor.agent_event(event, now);
                if over {
                    break;
                }
            }
        });
    }

    fn agent_event(&mut self, event: Event, now: Instant) {
        match event {
            Event::Started(session) => self.agent_begins(session),
            Event::Mode(mode) => self.agent_mode(mode),
            Event::Text(text) => self.agent_text(&text),
            Event::ToolCall(call) => {
                // A helper agent in the background goes on after the turn.
                if call.parent.is_none() {
                    self.agent_works();
                }
                self.note_agent_call(&call.id, &call.action);
                self.note_agent_step(&call);
                if let Some(open) = &mut self.agents.open {
                    open.progress.call(&call, &open.root, now);
                }
                if let Some(helper) = &call.parent {
                    self.write_call(helper);
                }
                self.place_call(&call.id);
            }
            Event::ToolResult(result) => {
                self.note_agent_result(&result.call, result.failed);
                let call = result.call.clone();
                let mut changed = Vec::new();
                if let Some(open) = &mut self.agents.open {
                    open.calls.remove(&call);
                    let stopping = open.state == State::Stopping;
                    let around = Around {
                        root: &open.root,
                        languages: &self.languages,
                    };
                    open.progress.result(result, around, stopping, now);
                    changed = open.progress.make_room();
                }
                changed.push(call);
                for call in changed {
                    self.write_call(&call);
                }
            }
            Event::TakenBack(back) => self.agent_takes_back(&back, now),
            Event::Notice(text) => self.agent_notice(&text),
            Event::Step(step) => {
                if let Some(open) = &mut self.agents.open {
                    open.progress.step(step, now);
                }
            }
            Event::Background { .. }
            | Event::Tasks(_)
            | Event::TaskEnded { .. }
            | Event::TaskStep { .. } => {
                self.agent_tasks(&event, now);
            }
            Event::Runs { call, took } => {
                if let Some(open) = &mut self.agents.open {
                    open.progress.runs(&call, took, now);
                }
                self.write_call(&call);
            }
            Event::Question(question) => self.agent_question(&question, now),
            Event::Plan(plan) => self.agent_plan(&plan, now),
            Event::Choice(choice) => self.agent_choice(choice, now),
            Event::Withdrawn(id) => self.agent_withdraws(&id),
            Event::Answered { id, error } => {
                if id.starts_with(MODE_ID) {
                    self.agent_mode_answered(error.as_deref());
                } else if let Some(error) = error {
                    self.agent_refused(&id, &error);
                }
            }
            Event::Limits(limits) => {
                if let Some(open) = &mut self.agents.open
                    && limits.state == LimitState::Reached
                {
                    open.resets = limits
                        .windows
                        .iter()
                        .filter(|window| window.used.is_none_or(|used| used >= 1.0))
                        .filter_map(|window| window.resets)
                        .max();
                }
                self.note_limits(&limits);
            }
            Event::Usage { usage, .. } => self.agent_usage(usage.map(|usage| *usage)),
            Event::Context { context, .. } => {
                if let (Some(open), Ok(context)) = (&mut self.agents.open, context) {
                    open.context = Some(context);
                }
            }
            Event::Login { login, .. } => self.agent_login(login.ok()),
            Event::Commands(commands) => self.agent_commands(commands),
            Event::Reset => self.agent_forgot(),
            Event::End(end) => self.agent_turn_ended(end),
            Event::Unknown { request, .. } => {
                if request.is_some() {
                    self.agent_unreadable(request);
                }
            }
            Event::Malformed { request, .. } | Event::TooLong { request } => {
                self.agent_unreadable(request);
            }
        }
    }

    fn agent_begins(&mut self, session: Session) {
        self.agent_works();
        if let Some(open) = &mut self.agents.open {
            open.model = Some(session.model).filter(|model| !model.is_empty());
        }
        self.agent_has_session(session.id);
        self.agent_mode(session.mode);
    }

    fn agent_question(&mut self, question: &Question, now: Instant) {
        self.agent_works_on(&question.call);
        if matches!(
            question.action,
            Action::Command { .. } | Action::Edit { .. } | Action::Write { .. }
        ) {
            self.agent_writes();
        }
        let deed = conversation::deed(&question.action);
        let root = self.agent_root();
        let about = question.path.as_deref().filter(|path| {
            !matches!(
                &question.action,
                Action::Read { path: of }
                | Action::Edit { path: of, .. }
                | Action::Write { path: of, .. } if of == path
            )
        });
        let around = Around {
            root: &root,
            languages: &self.languages,
        };
        let reason = question.reason.as_deref();
        let mut shown = conversation::asked(&question.action, around, reason, about);
        if let Some(open) = &mut self.agents.open {
            shown.text.push_str(&open.rules.not_enough(&question.rules));
            open.progress.ask(question, about, &root);
        }
        self.write_call(&question.call);
        let asked = Asked {
            offer: Offer::new(question),
            ..Asked::new(&question.id, &question.call, deed, Asks::Leave)
        };
        self.agent_asks(asked, shown.text, shown.marks, now);
    }

    fn agent_root(&self) -> PathBuf {
        self.agents
            .open
            .as_ref()
            .map_or_default(|open| open.root.clone())
    }

    /// Something came that only a turn under way brings.
    fn agent_works(&mut self) {
        let (Some(open), Some(now)) = (&mut self.agents.open, self.agents.clock) else {
            return;
        };
        open.progress.begin(now);
        if open.state.rests() {
            open.state = State::Working;
            self.turn_goes_on();
        }
    }

    /// As `agent_works`, unless the call is one of a helper agent in the
    /// background, which needs no turn.
    fn agent_works_on(&mut self, call: &str) {
        let open = self.agents.open.as_ref();
        if !open.is_some_and(|open| open.progress.asks_aside(call)) {
            self.agent_works();
        }
    }

    /// Text of a helper agent stays out: its calls show what it does, and
    /// its answer goes to the agent that asked.
    fn agent_text(&mut self, text: &Text) {
        if text.parent.is_some() {
            return;
        }
        self.agent_works();
        let key = Key::Text(text.block);
        self.with_transcript(|open| match &text.part {
            Part::Piece(piece) => {
                let piece = conversation::prose(piece);
                if open.transcript.holds(&key) {
                    open.transcript.extend(&key, &piece)
                } else if piece.is_empty() {
                    None
                } else {
                    Some(open.transcript.push(key, false, piece))
                }
            }
            Part::Whole(whole) => {
                let whole = conversation::prose(whole);
                if open.transcript.holds(&key) {
                    open.transcript.replace(&key, &whole)
                } else if whole.is_empty() {
                    None
                } else {
                    Some(open.transcript.push(key, false, whole))
                }
            }
        });
        if let Part::Whole(whole) = &text.part {
            self.say_other_way(whole);
        }
    }

    fn agent_refused(&mut self, id: &str, error: &str) {
        let error = conversation::one_line(error);
        if id.starts_with(STOP_ID) {
            if let Some(open) = &mut self.agents.open
                && open.state == State::Stopping
            {
                open.state = State::Working;
            }
            self.say_failure(format!("{NAME} could not be stopped: {error}"));
        } else if let Some(asked) = id.strip_prefix(tasks::TASK_ID) {
            self.agent_task_not_stopped(asked, &error);
        } else {
            self.say_failure(format!("{NAME} did not take an answer: {error}"));
        }
    }

    /// Refuses what cannot be read, so that nothing runs unseen and the
    /// agent does not wait, and counts it in the conversation.
    fn agent_unreadable(&mut self, request: Option<String>) {
        if let Some(id) = request {
            self.tell_agent(glyph_agent::refuse(&id, UNREADABLE));
            self.say_failure(format!(
                "{NAME} asked something Glyph cannot read; it was refused."
            ));
            return;
        }
        self.with_transcript(|open| {
            open.unreadable += 1;
            let text = match open.unreadable {
                1 => format!("A message of {NAME} could not be read."),
                n => format!("{n} messages of {NAME} could not be read."),
            };
            if open.transcript.holds(&Key::Unreadable) {
                open.transcript.replace(&Key::Unreadable, &text)
            } else {
                Some(open.transcript.push(Key::Unreadable, false, text))
            }
        });
    }

    fn agent_turn_ended(&mut self, end: End) {
        self.withdraw_questions_of_turn();
        self.agents.comments.turn_ended(self.agents.current());
        self.save_after_answer();
        let resets = self.agents.open.as_mut().and_then(|open| {
            open.state = if matches!(end, End::Failed { .. }) {
                State::Failed
            } else {
                State::Ready
            };
            open.failure = match &end {
                End::Failed { kind, .. } => Some(*kind),
                End::Done | End::Stopped => None,
            };
            open.calls.clear();
            open.used = list::seconds();
            open.unkept = true;
            open.resets.take()
        });
        self.end_agent_turn(match end {
            End::Done => Over::Done,
            End::Stopped => Over::Stopped,
            End::Failed { .. } => Over::Failed,
        });
        self.ask_usage_after_turn();
        match end {
            End::Done | End::Stopped => {}
            End::Failed { kind, message } => {
                let said = conversation::verbatim(message.trim());
                let text = match kind {
                    FailureKind::Login => format!("{}\n\n{said}", self.sign_in_text()),
                    FailureKind::Limit => {
                        let until = resets
                            .and_then(clock_time)
                            .map_or_default(|time| format!(", it resets {time}"));
                        format!("**The usage limit is reached{until}.**\n\n{said}")
                    }
                    FailureKind::Other => format!("**{NAME} failed.**\n\n{said}"),
                };
                self.say_failure(text);
            }
        }
    }

    /// Brings the rows of the turn's calls to its end and says how long it
    /// took.
    fn end_agent_turn(&mut self, over: Over) {
        let (Some(open), Some(now)) = (&mut self.agents.open, self.agents.clock) else {
            return;
        };
        let (line, calls) = open.progress.end(over, now);
        for call in calls {
            self.write_call(&call);
        }
        if let Some(line) = line {
            self.say_as(Block::TurnEnd, line);
        }
    }

    /// The agent of `conversation` ended by itself or did not start.
    pub fn agent_ended(&mut self, conversation: u64, end: AgentEnd) {
        self.in_conversation(conversation, |editor| editor.agent_gone(end));
    }

    fn agent_gone(&mut self, end: AgentEnd) {
        let again = match &self.agents.open {
            Some(open) if open.session.is_some() => "Your next prompt goes on with it.",
            _ => "Your next prompt starts it again.",
        };
        let text = match end {
            AgentEnd::Missing => {
                "**claude was not found: install Claude Code, or put its folder in PATH.**"
                    .to_owned()
            }
            AgentEnd::NotStarted(why) => {
                format!("**claude did not start: {}**", conversation::one_line(&why))
            }
            AgentEnd::Ended { reason, stderr } => {
                let mut text = format!(
                    "**{NAME} ended: {}. {again}**",
                    conversation::one_line(&reason)
                );
                if !stderr.is_empty() {
                    text.push_str("\n\n");
                    text.push_str(&conversation::verbatim(&stderr.join("\n")));
                }
                text
            }
        };
        self.agent_over(State::Failed, text);
    }

    /// The process of the current conversation is gone, or about to be; its
    /// state is `state` then, and `text` says why.
    fn agent_over(&mut self, state: State, text: String) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let worked = matches!(open.state, State::Working | State::Stopping);
        let block = if state == State::Failed {
            Block::Failure
        } else {
            Block::Note
        };
        open.state = state;
        open.failure = None;
        open.waits = None;
        open.held.clear();
        open.unkept = true;
        for asked in &open.questions {
            open.calls.remove(&asked.call);
        }
        let unknown = !std::mem::take(&mut open.calls).is_empty();
        self.agents.comments.agent_gone(self.agents.current());
        self.usage_agent_gone();
        self.withdraw_questions();
        self.end_agent_turn(Over::Gone);
        self.agent_process_gone();
        self.say_as(block, text);
        if unknown {
            self.ask_since();
        }
        if worked {
            self.save_after_answer();
        }
    }

    fn end_agent(&mut self, conversation: u64) {
        self.requests
            .push(Request::Agent(AgentRequest::End { conversation }));
    }

    fn agent_notice(&mut self, text: &str) {
        let text = conversation::prose(text.trim());
        self.say(format!("**Claude Code:** {text}"));
    }

    /// Adds a note of Glyph's own to the conversation.
    fn say(&mut self, text: String) {
        self.say_as(Block::Note, text);
    }

    /// As `say`, for something that went wrong.
    fn say_failure(&mut self, text: String) {
        self.say_as(Block::Failure, text);
    }

    fn say_as(&mut self, block: Block, text: String) {
        self.with_transcript(|open| Some(open.transcript.note(block, text)));
    }

    fn with_transcript(&mut self, change: impl FnOnce(&mut Conversation) -> Option<Change>) {
        self.sync_steps_before_change();
        let change = self.agents.open.as_mut().and_then(change);
        self.write_conversation(change, Follows::AtEnd);
    }

    /// To be called before the transcript changes: what the views show is
    /// measured by its boxes, which until `write_conversation` are not
    /// those of the document.
    fn sync_steps_before_change(&mut self) {
        if let Some((document, _)) = self.agent_documents() {
            self.sync_step_rows_of(document);
        }
    }

    /// Makes the change in the conversation's document. The views that do
    /// not follow to the new end stay on what they show.
    fn write_conversation(&mut self, change: Option<Change>, follows: Follows) {
        let (Some(change), Some((document, _))) = (change, self.agent_documents()) else {
            return;
        };
        let Some(doc) = self.documents.get(&document) else {
            return;
        };
        let old = doc.rope.clone();
        let appended = change.at == old.len_chars();
        let at = change.at;
        let edit = Edit::replace(change.at, change.at + change.removed, change.text);
        let Ok(changes) = ChangeSet::from_edits(old.len_chars(), [edit]) else {
            debug_assert!(false, "a change outside the conversation");
            return;
        };
        let shown: Vec<(ViewId, bool)> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| {
                let goes = match follows {
                    Follows::AtEnd => self.goes_along(id),
                    Follows::All => true,
                    Follows::Nobody => false,
                };
                (id, goes)
            })
            .collect();
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.change_generated(&changes);
        }
        self.map_spots(document, &changes);
        let waits = self
            .question_place()
            .filter(|place| follows == Follows::AtEnd && !(appended && place.start >= at));
        for (id, follows) in shown {
            let Some(window) = self.window_of_view(id) else {
                continue;
            };
            self.in_window(window, |editor| {
                if !follows || waits.is_some() {
                    editor.stay(id, &old, &changes);
                }
                match &waits {
                    _ if !follows => {}
                    Some(place) => editor.go_along_to(id, place),
                    None => editor.go_to_end(id),
                }
            });
        }
    }

    /// Where the first question without an answer stands.
    fn question_place(&self) -> Option<Range<usize>> {
        let open = self.agents.open.as_ref()?;
        let asked = open.questions.front()?;
        open.transcript.place(&Key::Question(asked.id.clone()))
    }

    /// Goes to the end, unless the question at `place` is in sight and some
    /// of it would leave: then the view stands still until it is answered.
    fn go_along_to(&mut self, id: ViewId, place: &Range<usize>) {
        let row = |editor: &Self, pos| {
            let layout = editor.layout_of(editor.views.get(&id)?)?;
            Some(layout.row_of_pos(pos))
        };
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let before = (view.top, view.selection.clone());
        let in_sight = row(self, place.end).is_some_and(|end| end >= before.0);
        self.go_to_end(id);
        let start = row(self, place.start);
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        if in_sight && view.top > before.0 && start.is_some_and(|start| start < view.top) {
            view.top = before.0;
            view.selection = before.1;
            self.settle_view(id);
        }
    }

    /// Whether the view shows new text as it comes: until the user leaves
    /// its end, and not while the pointer is pressed in it.
    fn goes_along(&self, id: ViewId) -> bool {
        let pressed = self
            .all_windows()
            .any(|window| window.drag.as_ref().is_some_and(|drag| drag.is_in(id)));
        !pressed && self.views.get(&id).is_some_and(|view| view.goes_along)
    }

    fn set_goes_along(&mut self, id: ViewId, goes: bool) {
        if let Some(view) = self.views.get_mut(&id) {
            view.goes_along = goes;
        }
    }

    fn has_lone_cursor(&self, view: &View) -> bool {
        let range = view.selection.primary();
        view.selection.len() == 1
            && self.documents.get(&view.document).is_some_and(|doc| {
                range.to() <= next_grapheme_boundary(doc.rope.slice(..), range.from())
            })
    }

    fn is_conversation(&self, id: ViewId) -> bool {
        self.views
            .get(&id)
            .and_then(|view| self.documents.get(&view.document))
            .is_some_and(|doc| doc.agent == Some(AgentPart::Conversation))
    }

    fn end_is_in_sight(&self, id: ViewId) -> bool {
        self.views
            .get(&id)
            .is_some_and(|view| view.height == 0 || self.end_shown(view))
    }

    /// Whether a new size is to keep the end in the view: one of a
    /// conversation that goes along and does not stand still for a question.
    pub(crate) fn conversation_goes_along(&self, id: ViewId) -> bool {
        self.is_conversation(id) && self.goes_along(id) && self.end_is_in_sight(id)
    }

    /// Brings the end back into the view after its size changed.
    pub(crate) fn keep_at_end(&mut self, id: ViewId) {
        if self.views.get(&id).is_none_or(|view| self.end_shown(view)) {
            return;
        }
        if let Some(window) = self.window_of_view(id) {
            self.in_window(window, |editor| editor.go_to_end(id));
        }
    }

    /// The pointer scrolled the view from `before`, or tried to, `down` or
    /// up. A conversation goes along once its end came into sight, and no
    /// more once it left that.
    pub(crate) fn conversation_scrolled(&mut self, id: ViewId, before: Top, down: bool) {
        let Some(view) = self.views.get(&id).filter(|_| self.is_conversation(id)) else {
            return;
        };
        let up = view.top < before;
        let selects = self.window.mode == Mode::Select || !self.has_lone_cursor(view);
        if !self.end_is_in_sight(id) {
            if up {
                self.set_goes_along(id, false);
            }
        } else if down && !selects {
            self.go_to_end(id);
        }
    }

    /// The pointer set the selection of the view: a click with the end in
    /// sight goes along, a text selected does not.
    pub(crate) fn conversation_pointed(&mut self, id: ViewId) {
        let Some(view) = self.views.get(&id).filter(|_| self.is_conversation(id)) else {
            return;
        };
        if self.window.mode == Mode::Select || !self.has_lone_cursor(view) {
            self.set_goes_along(id, false);
        } else if self.end_is_in_sight(id) {
            self.set_goes_along(id, true);
        }
    }

    /// The cursor of the view was put at a place to read: a conversation
    /// goes along from there on only at its last line.
    pub(crate) fn conversation_placed(&mut self, id: ViewId) {
        if self.is_conversation(id) {
            let goes = self.is_on_last_line(id);
            self.set_goes_along(id, goes);
        }
    }

    fn is_on_last_line(&self, id: ViewId) -> bool {
        let document = self.views.get(&id).map(|view| view.document);
        document
            .and_then(|document| self.documents.get(&document))
            .is_some_and(|doc| self.cursor_line(id) >= last_line(doc.rope.slice(..)))
    }

    /// How the conversations in the window stand before a key; none while
    /// the key answers the agent, which moves no cursor of the user's.
    pub(crate) fn conversations_before(&self) -> Vec<Stand> {
        let answers = self
            .window
            .prompt
            .as_ref()
            .is_some_and(|prompt| prompt.kind().is_of_agent());
        if answers || self.agents.open.is_none() && self.agents.parked.is_empty() {
            return Vec::new();
        }
        let views = self.window.layout.leaves().into_iter();
        views.filter_map(|id| self.stand_of(id)).collect()
    }

    fn stand_of(&self, id: ViewId) -> Option<Stand> {
        let view = self.views.get(&id).filter(|_| self.is_conversation(id))?;
        Some(Stand {
            view: id,
            document: view.document,
            version: self.documents.get(&view.document)?.version(),
            top: view.top,
            selection: view.selection.clone(),
            line: self.cursor_line(id),
            selects: id == self.window.focused && self.window.mode == Mode::Select,
        })
    }

    /// After that key: what it did to the cursor or the scroll place of a
    /// conversation decides whether that goes along.
    pub(crate) fn conversations_after(&mut self, before: Vec<Stand>) {
        for was in before {
            let id = was.view;
            let Some(now) = self.stand_of(id).filter(|now| now.document == was.document) else {
                continue;
            };
            if now == was && !now.selects {
                continue;
            }
            let lone = self
                .views
                .get(&id)
                .is_some_and(|view| self.has_lone_cursor(view));
            let in_sight = self.end_is_in_sight(id);
            let text_ends = self
                .views
                .get(&id)
                .is_some_and(|view| self.text_end_shown(view));
            if now.selects || !lone {
                self.set_goes_along(id, false);
            } else if (in_sight || text_ends) && self.is_on_last_line(id) {
                self.set_goes_along(id, true);
            } else if now.version == was.version && (now.line < was.line || !in_sight) {
                self.set_goes_along(id, false);
            }
        }
    }

    /// Goes to the end of the text, with the rows after it in sight.
    fn go_to_end(&mut self, id: ViewId) {
        let end = self
            .views
            .get(&id)
            .and_then(|view| self.documents.get(&view.document))
            .map(|doc| doc.rope.len_chars());
        if let Some(end) = end {
            self.go_to_char(id, end);
            let top = self.views.get(&id).and_then(|view| self.end_top(view));
            if let (Some(top), Some(view)) = (top, self.views.get_mut(&id)) {
                view.top = view.top.max(top);
            }
            self.set_goes_along(id, true);
        }
    }

    fn go_to_char(&mut self, id: ViewId, char: usize) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        view.selection = Selection::point(char);
        view.sticky = None;
        view.sticky_x = None;
        view.expansions = None;
        self.settle_view(id);
        self.leave_hidden(id);
        self.scroll_to_cursor(id);
    }

    /// Brings the end of what the conversation says under `key` into its
    /// views in this window; whether there is one.
    fn show_in_conversation(&mut self, key: &Key) -> bool {
        let Some((document, end)) = self
            .agents
            .open
            .as_ref()
            .and_then(|open| Some((open.document, open.transcript.place(key)?.end)))
        else {
            return false;
        };
        let views: Vec<ViewId> = self
            .window
            .layout
            .leaves()
            .into_iter()
            .filter(|view| {
                self.views
                    .get(view)
                    .is_some_and(|view| view.document == document)
            })
            .collect();
        for &view in &views {
            self.go_to_char(view, end);
        }
        !views.is_empty()
    }

    /// Keeps the view on the text it shows through `changes`.
    fn stay(&mut self, id: ViewId, old: &Rope, changes: &ChangeSet) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        let Some(doc) = self.documents.get(&view.document) else {
            return;
        };
        let line = view.top.line.min(old.len_lines() - 1);
        let start = changes.map_pos(old.line_to_char(line), Assoc::Before);
        let moved = doc.rope.char_to_line(start);
        if moved != view.top.line {
            view.top = Top::line(moved);
        }
        view.selection = view.selection.map(changes);
        view.expansions = None;
        self.settle_view(id);
    }

    /// Ends the agent of the conversation this document showed. The one
    /// used before becomes the current one.
    pub(crate) fn agent_document_closed(&mut self, document: DocumentId) {
        self.plan_closed(document);
        self.usage_page_closed(document);
        self.board_closed(document);
        let closed = self
            .agents
            .all()
            .find(|open| open.document == document)
            .map(|open| open.id);
        if let Some(id) = closed {
            self.in_conversation(id, Self::agent_closed);
        }
    }

    fn agent_closed(&mut self) {
        self.keep_conversation();
        self.usage_agent_gone();
        let Some(open) = self.agents.open.take() else {
            return;
        };
        if open.process != Process::None {
            self.requests.push(Request::Agent(AgentRequest::End {
                conversation: open.id,
            }));
        }
        self.agents
            .adding
            .retain(|adding| adding.is_not_for(open.id));
        self.agents.comments.conversation_over(open.id);
        self.talk_over(open.id);
        self.end_review(&open);
        for asked in &open.questions {
            self.close_choice(&asked.id);
        }
        for window in self.all_windows_mut() {
            window.prompt.take_if(|prompt| prompt.kind().is_of_agent());
        }
        let mut others = self.agents.parked.iter().rev();
        let last = others.find(|parked| !parked.open.is_aside());
        if let Some(last) = last.map(|parked| parked.open.id) {
            self.agents.take_up(last);
        }
    }

    /// The document that closes when `document` is told to: the
    /// conversation for its prompt.
    pub(crate) fn closes_with(&self, document: DocumentId) -> DocumentId {
        match self.documents.get(&document).and_then(|doc| doc.agent) {
            Some(AgentPart::Prompt(conversation)) => conversation,
            _ => document,
        }
    }

    /// Closes the prompt and the plan of the conversation before it closes
    /// itself. What stood above the prompt gives way to the conversation, and
    /// the prompt is left in the lower parts of its pairs only.
    pub(crate) fn close_agent_parts(&mut self, conversation: DocumentId) {
        self.close_plan(conversation);
        let Some(prompt) = self.prompt_of(conversation) else {
            return;
        };
        self.in_every_window(|editor| {
            let Some(pair) = editor.window.layout.pair() else {
                return;
            };
            if !editor.shows(pair.lower, prompt) {
                return;
            }
            if editor.window.focused == pair.lower {
                editor.leave_agent_mode();
            }
            if !editor.shows(pair.upper, conversation) {
                let landing = editor.landing(pair.upper, conversation);
                editor.put(pair.upper, conversation, landing);
            }
        });
    }

    /// The prompt of the conversation `document` shows.
    pub(crate) fn prompt_of(&self, document: DocumentId) -> Option<DocumentId> {
        self.agents
            .all()
            .find(|open| open.document == document)
            .map(|open| open.prompt)
    }

    /// Opens no conversation for a folder asked about but left.
    pub(crate) fn forget_agent_check(&mut self) {
        self.agents.checking = None;
        self.agents.choosing = None;
        self.agents.adding.clear();
        self.agents.talks.clear();
        self.agents.found.clear();
        self.agents.listing = None;
    }

    /// Closes the current conversation.
    pub(crate) fn close_agent(&mut self) {
        if let Some((document, _)) = self.agent_documents() {
            self.close_buffer_of(document, true).ok();
        }
    }

    fn trust_text(&self, root: &Path) -> String {
        format!(
            "**Start {NAME} in {}?**\n\n\
             It runs as you: it can read your files, use the network and the keys in your \
             environment. Commands it runs can do all of this.\n\n\
             Settings in this folder can run commands at the start, without asking. Rules in \
             them or in your own settings can answer in Glyph's place, so that some commands \
             and changes come without a question.\n\n\
             It works in the mode `auto`: it edits files, runs commands and decides itself what to \
             ask you. `S-tab` in the prompt changes that. Glyph does not limit any of it.",
            conversation::one_line(&self.root_label(root))
        )
    }
}

/// The local time, with the date unless it is today.
fn clock_time(seconds: u64) -> Option<String> {
    let at = jiff::Timestamp::from_second(i64::try_from(seconds).ok()?).ok()?;
    let at = at.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(clock_text(&at, &jiff::ZonedDateTime::now()))
}
