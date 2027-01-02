use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::changes::Changes;

/// What an agent said, in Glyph's own words.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Comes again at the start of every turn.
    Started(Session),
    Mode(Mode),
    Text(Text),
    ToolCall(ToolCall),
    ToolResult(ToolResult),
    /// What it names no longer counts, as after a refused answer that
    /// another model begins again.
    TakenBack(TakenBack),
    /// Said to the user beside the answer.
    Notice(String),
    /// What the agent does from now on, helper agents left out.
    Step(Step),
    /// The task goes on without the agent waiting for it, started by the
    /// call with this id.
    Background {
        task: Task,
        call: Option<String>,
    },
    /// Every task in the background from now on, in place of those told
    /// before. Not every version of the agent tells it; it may come before
    /// the `Background` of a task or after.
    Tasks(Vec<Task>),
    /// The task no longer runs in the background; how it ended, if that was
    /// said. It may come before the result of its call.
    TaskEnded {
        task: String,
        call: Option<String>,
        how: Option<TaskEnd>,
    },
    /// What the helper agent that runs as this task does now, in the
    /// background or not.
    TaskStep {
        task: String,
        what: String,
    },
    /// The call with this id is still under way, for this long.
    Runs {
        call: String,
        took: Duration,
    },
    /// Waits for `allow` or `deny`.
    Question(Question),
    /// Waits for `choose` or `deny`.
    Choice(Choice),
    /// Waits for `allow` or `deny`.
    Plan(Plan),
    /// The agent no longer waits for the answer to this id.
    Withdrawn(String),
    /// The agent took the request with this id, or said why not.
    Answered {
        id: String,
        error: Option<String>,
    },
    Limits(Limits),
    /// The answer to `usage` with this id, or why there is none.
    Usage {
        id: String,
        usage: Result<Box<Usage>, String>,
    },
    /// The answer to `context` with this id, or why there is none.
    Context {
        id: String,
        context: Result<Fill, String>,
    },
    /// The answer to `login` with this id, or why there is none.
    Login {
        id: String,
        login: Result<Login, String>,
    },
    /// What can be typed after a `/`, in place of what was told before;
    /// empty when the agent did not say.
    Commands(Vec<SlashCommand>),
    /// The agent forgot the conversation and began another one.
    Reset,
    /// The end of a turn.
    End(End),
    Unknown {
        kind: String,
        raw: String,
        /// The agent waits for `refuse` with this id.
        request: Option<String>,
    },
    /// A message that is not JSON or lacks what its kind needs.
    Malformed {
        reason: String,
        raw: String,
        /// The agent waits for `refuse` with this id.
        request: Option<String>,
    },
    /// A message over `MAX_LINE` was skipped.
    TooLong {
        /// The agent waits for `refuse` with this id.
        request: Option<String>,
    },
}

/// What goes on in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    /// What it is for; empty when the agent did not say.
    pub what: String,
    /// It is no work, such as one that only watches.
    pub ambient: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskEnd {
    Done,
    Failed,
    Stopped,
    /// It may go on later.
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub model: String,
    pub folder: String,
    pub version: String,
    pub mode: Mode,
}

/// What the agent does without asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Asks before edits and commands.
    Ask,
    /// Edits unasked, and runs commands it takes for edits.
    Edit,
    /// Decides by itself when to ask.
    Auto,
    /// Changes nothing and offers a plan.
    Plan,
    /// Refuses what it would have to ask for.
    Refuse,
    /// Never asks.
    Everything,
    Other(String),
}

impl Mode {
    /// What Claude Code calls it.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Ask => "default",
            Self::Edit => "acceptEdits",
            Self::Auto => "auto",
            Self::Plan => "plan",
            Self::Refuse => "dontAsk",
            Self::Everything => "bypassPermissions",
            Self::Other(name) => name,
        }
    }
}

/// A part of an answer. `parent` is the call of the helper agent it comes
/// from, here and in `ToolCall` and `ToolResult`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// Counts the blocks of text of a `Reader`.
    pub block: u64,
    pub part: Part,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Goes after the pieces of the same block.
    Piece(String),
    /// Takes the place of all pieces of the same block.
    Whole(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Waits for the model.
    Waits,
    /// With the tokens thought so far, once they are told.
    Thinks(Option<u64>),
    Writes,
    /// Writes the arguments of a call.
    Prepares(Tool),
    /// Shortens the conversation to go on with it.
    Compacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Read,
    Edit,
    Write,
    Command,
    Plan,
    Choice,
    Helper,
    Other(String),
}

/// What a call of a tool without an `Action` of its own is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// Looks for a pattern in the text of files.
    Search(String),
    /// Looks for files by a pattern of their names.
    Files(String),
    /// Reads an address.
    Fetch(String),
    /// Searches the web.
    Web(String),
    /// Gives a task to a helper agent.
    Helper(String),
    /// Looks up which tools it has.
    Tools,
}

/// A call under way. `Plan` and `Choice` stand for their own calls, so a
/// `ToolResult` may name a call no `ToolCall` came for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub action: Action,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Read {
        path: String,
    },
    Edit {
        path: String,
        old: String,
        new: String,
        all: bool,
    },
    Write {
        path: String,
        text: String,
    },
    Command {
        command: String,
        note: Option<String>,
        background: bool,
        /// Asks to run outside the agent's sandbox.
        unsandboxed: bool,
        /// Every other argument, its value as JSON.
        more: Vec<(String, String)>,
    },
    Other {
        name: String,
        /// JSON.
        input: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub call: String,
    pub text: String,
    /// Failed, refused or stopped.
    pub failed: bool,
    /// `None` when the agent told of none.
    pub changes: Option<Changes>,
    pub parent: Option<String>,
}

/// Said or done earlier in the turn; each is named once. A call that ran
/// is not undone by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TakenBack {
    /// The blocks of `Text`.
    pub texts: Vec<u64>,
    /// The ids of `ToolCall`.
    pub calls: Vec<String>,
    /// The calls of `ToolResult`.
    pub results: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub call: String,
    pub action: Action,
    /// Why the agent asks; may hold control characters.
    pub reason: Option<String>,
    /// The path the question is about.
    pub path: Option<String>,
    /// A yes should not be the answer a stray key gives.
    pub careful: bool,
    /// What the agent offers to allow from now on; empty when a yes may
    /// hold for this call only.
    pub rules: Vec<Rule>,
    /// Where in the project the rules can be kept, if they can.
    pub keeps: Option<Keep>,
}

/// What the agent may do without asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub tool: String,
    /// The calls of the tool it is for, as the agent writes them; `None`
    /// for every call.
    pub calls: Option<String>,
}

impl Display for Rule {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.calls {
            Some(calls) => write!(f, "{}({calls})", self.tool),
            None => f.write_str(&self.tool),
        }
    }
}

/// How long a rule holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Until the agent's process ends.
    Process,
    /// In the project, for this user.
    Own,
    /// In the project, for all who work on it.
    Shared,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: String,
    pub call: String,
    pub questions: Vec<ChoiceQuestion>,
    /// Goes back with the answers.
    pub(crate) input: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceQuestion {
    pub text: String,
    pub header: String,
    pub options: Vec<ChoiceOption>,
    /// More than one option may be chosen.
    pub several: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: String,
    pub call: String,
    /// Markdown.
    pub text: String,
    /// Every other argument, its value as JSON.
    pub more: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub state: LimitState,
    pub windows: Vec<Window>,
    /// The turn is paid for beyond the plan.
    pub extra: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitState {
    Allowed,
    Warning,
    Reached,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub span: Span,
    /// From 0 to 1.
    pub used: Option<f64>,
    /// Seconds since 1970.
    pub resets: Option<u64>,
    /// How this window stands, where the agent says so.
    pub state: Option<LimitState>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Span {
    FiveHours,
    Week,
    /// A week of one model alone, by its name.
    WeekOf(String),
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Done,
    /// By `interrupt`.
    Stopped,
    Failed {
        kind: FailureKind,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Login,
    Limit,
    Other,
}

/// What an account and a conversation used. A part the agent did not give,
/// or gave in another shape, is left out alone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub taken: Option<Taken>,
    pub plan: PlanUse,
    pub causes: Option<Causes>,
}

/// What a conversation took.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Taken {
    /// How long it was open.
    pub time: Option<Duration>,
    /// How long the model answered.
    pub answering: Option<Duration>,
    /// Lines added and removed.
    pub lines: Option<(u64, u64)>,
    /// In dollars, an estimate.
    pub price: Option<f64>,
    /// The most expensive first.
    pub models: Vec<ModelTokens>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelTokens {
    /// The agent's id of the model.
    pub model: String,
    pub read: u64,
    /// Read again at a lower price.
    pub cached: u64,
    pub written: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum PlanUse {
    #[default]
    Unknown,
    /// The login has no plan with limits, or there is none.
    None,
    Plan(PlanLimits),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanLimits {
    pub name: Option<String>,
    pub windows: Vec<Window>,
    pub extra: Option<Extra>,
}

/// Use paid for beyond the plan.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extra {
    pub on: bool,
    /// From 0 to 1.
    pub used: Option<f64>,
    pub spent: Option<f64>,
    /// The most that may be spent in a month.
    pub limit: Option<f64>,
    pub currency: Option<String>,
}

/// What used the limits, by the conversations on this computer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Causes {
    pub day: Vec<Share>,
    pub week: Vec<Share>,
}

/// Shares overlap.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub cause: Cause,
    /// From 0 to 1.
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    /// Text read again that was no longer in the cache.
    Uncached,
    LongConversations,
    Helpers,
    /// Several conversations at the same time.
    Parallel,
    Scheduled,
    HighEffort,
    Workflows,
    /// What goes along with every prompt, such as skills.
    AlwaysSent,
    LongResults,
    Helper(String),
    Skill(String),
    Plugin(String),
    Server(String),
}

/// A command a prompt can start with, after a `/`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlashCommand {
    /// One of an MCP server ends in ` (MCP)`, which is typed too.
    pub name: String,
    pub description: String,
    /// The description for a list.
    pub short: String,
    /// What it takes after its name, as a hint.
    pub takes: Option<String>,
    /// Other names of it. A command that has one of them as its own name
    /// goes first.
    pub aliases: Vec<String>,
    /// The agent's own, not one of the user, the project or a plugin.
    pub builtin: bool,
}

/// How full the context of a conversation is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fill {
    pub tokens: Option<u64>,
    pub room: Option<u64>,
    /// From 0 to 1.
    pub share: Option<f64>,
    /// In the order of `Filled`, those without tokens left out.
    pub parts: Vec<(Filled, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Filled {
    Messages,
    Tools,
    Memory,
    Other,
}

/// What the agent signs in with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Login {
    /// Not signed in.
    None,
    Plan,
    /// A key or a cloud service, paid by use.
    Paid,
    Other,
}
