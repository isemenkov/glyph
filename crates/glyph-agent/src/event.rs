use std::time::Duration;

use serde_json::{Map, Value};

/// What an agent said, in Glyph's own words.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Comes again at the start of every turn.
    Started(Session),
    Mode(Mode),
    Text(Text),
    ToolCall(ToolCall),
    ToolResult(ToolResult),
    /// What the agent does from now on, helper agents left out.
    Step(Step),
    /// The call with this id goes on without the agent waiting for it.
    Background(String),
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
    pub parent: Option<String>,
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
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Span {
    FiveHours,
    Week,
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
