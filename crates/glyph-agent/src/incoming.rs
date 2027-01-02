use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::time::Duration;

use serde::de::{Error as _, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer as _};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use crate::changes;
use crate::commands::{self, COMMANDS_ID};
use crate::event::{
    Action, Choice, ChoiceOption, ChoiceQuestion, End, Event, FailureKind, Keep, LimitState,
    Limits, Mode, Part, Plan, Purpose, Question, Rule, Session, Span, Step, TakenBack, Task,
    TaskEnd, Text, Tool, ToolCall, ToolResult, Window,
};
use crate::lines::{Lines, TooLong};
use crate::outgoing::{OWN_RULES, SHARED_RULES};
use crate::usage;

/// What Claude Code gives back for a command that printed nothing.
const NO_OUTPUT: &str = "(Bash completed with no output)";
const PLAN: &str = "ExitPlanMode";
/// The argument of `PLAN` naming the file Claude Code keeps the plan in.
const PLAN_FILE: &str = "planFilePath";
const CHOICE: &str = "AskUserQuestion";
/// The model of messages Claude Code makes up itself; not documented.
pub(crate) const MADE_UP: &str = "<synthetic>";

/// Turns what Claude Code prints into events.
#[derive(Debug, Default)]
pub struct Reader {
    lines: Lines,
    blocks: u64,
    /// Messages arriving in pieces, by the call of their helper agent.
    streams: HashMap<Option<String>, Stream>,
    failure: Option<FailureKind>,
    /// Made-up texts that report an error. The end of a failed turn
    /// repeats them.
    held: Vec<Text>,
    /// The tasks under way, by id.
    tasks: HashMap<String, KnownTask>,
    /// What each message of the turn gave, by its id.
    given: HashMap<String, Given>,
    /// Blocks begun in pieces for a message that another one followed
    /// before their whole texts came, by the model's id of the message.
    cut_off: HashMap<String, Vec<u64>>,
}

#[derive(Debug, Default)]
struct KnownTask {
    call: Option<String>,
    what: String,
    ambient: bool,
    background: bool,
    paused: bool,
}

#[derive(Debug)]
struct Given {
    /// The model's id of the message, which several share.
    message: Option<String>,
    what: TakenBack,
}

impl Given {
    fn new<'a>(message: Option<String>, events: impl Iterator<Item = &'a Event>) -> Self {
        let mut what = TakenBack::default();
        for event in events {
            match event {
                Event::Text(text) => what.texts.push(text.block),
                Event::ToolCall(call) => what.calls.push(call.id.clone()),
                Event::ToolResult(result) => what.results.push(result.call.clone()),
                _ => {}
            }
        }
        Self { message, what }
    }
}

#[derive(Debug, Default)]
struct Stream {
    message: Option<String>,
    open: Option<u64>,
    /// Blocks begun in pieces whose whole text is still to come.
    pending: VecDeque<u64>,
}

type Read = serde_json::Result<()>;

/// What a kept message says.
pub(crate) struct KeptEvents {
    pub(crate) said: Vec<Event>,
    /// It reports an error.
    pub(crate) failed: bool,
}

impl Reader {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The events of the lines `bytes` completes; the stream may be split
    /// anywhere.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut out = Vec::new();
        for line in self.lines.feed(bytes) {
            match line {
                Ok(line) => self.line(line, &mut out),
                Err(TooLong { start }) => out.push(Event::TooLong {
                    request: cut_request(start),
                }),
            }
        }
        out
    }

    /// The events of a last line without a break, once the stream ended.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(line) = self.lines.finish() {
            self.line(line, &mut out);
        }
        out.extend(self.held.drain(..).map(Event::Text));
        out
    }

    /// The events of a line kept in a file, where no end of a turn follows
    /// that repeats an error.
    pub(crate) fn kept(&mut self, line: &[u8]) -> KeptEvents {
        let mut said = Vec::new();
        self.line(line.to_vec(), &mut said);
        said.extend(self.held.drain(..).map(Event::Text));
        self.given.clear();
        KeptEvents {
            said,
            failed: self.failure.take().is_some(),
        }
    }

    fn line(&mut self, mut line: Vec<u8>, out: &mut Vec<Event>) {
        mend_surrogates(&mut line);
        let raw = match String::from_utf8(line) {
            Ok(raw) => raw,
            Err(error) => {
                out.push(Event::Malformed {
                    reason: error.to_string(),
                    raw: String::from_utf8_lossy(error.as_bytes()).into_owned(),
                    request: None,
                });
                return;
            }
        };
        let head = match serde_json::from_str::<Head>(&raw) {
            Ok(head) => head,
            Err(error) => {
                out.push(Event::Malformed {
                    reason: error.to_string(),
                    raw,
                    request: None,
                });
                return;
            }
        };
        let request = head.request_id.filter(|_| head.kind == "control_request");
        let read = match (head.kind.as_str(), head.subtype.as_deref()) {
            ("assistant", _) => self.assistant(&raw, out),
            ("user", _) => self.user(&raw, out),
            ("stream_event", _) => self.stream(&raw, out),
            ("control_request", _) => control_request(&raw, out),
            ("control_response", _) => control_response(&raw, out),
            ("control_cancel_request", _) => withdrawn(&raw, out),
            ("rate_limit_event", _) => limits(&raw, out),
            ("result", _) => self.result(&raw, out),
            ("system", Some("init")) => started(&raw, out),
            ("system", Some("status")) => status(&raw, out),
            ("system", Some("model_refusal_fallback" | "model_refusal_no_fallback")) => {
                self.refusal(&raw, out)
            }
            ("system", Some("commands_changed")) => {
                out.push(commands::read(serde_json::from_str(&raw).ok()));
                Ok(())
            }
            ("conversation_reset", _) => {
                out.push(Event::Reset);
                Ok(())
            }
            ("system", Some("thinking_tokens")) => {
                out.extend(thinking(&raw));
                Ok(())
            }
            ("system", Some("task_started" | "task_updated" | "task_notification")) => {
                out.extend(self.task(&raw));
                Ok(())
            }
            ("system", Some("background_tasks_changed")) => {
                out.extend(tasks(&raw));
                Ok(())
            }
            ("system", Some("task_progress")) => {
                out.extend(task_step(&raw));
                Ok(())
            }
            ("tool_progress", _) => {
                out.extend(under_way(&raw));
                Ok(())
            }
            (kind, subtype) => {
                let kind = match subtype {
                    Some(subtype) => format!("{kind}/{subtype}"),
                    None => kind.to_owned(),
                };
                out.push(Event::Unknown {
                    kind,
                    raw: raw.clone(),
                    request: request.clone(),
                });
                Ok(())
            }
        };
        if let Err(error) = read {
            out.push(Event::Malformed {
                reason: error.to_string(),
                raw,
                request,
            });
        }
    }

    fn assistant(&mut self, raw: &str, out: &mut Vec<Event>) -> Read {
        let wire: Assistant = serde_json::from_str(raw)?;
        out.extend(self.take_back(wire.supersedes.as_ref()));
        let (id, message) = (wire.uuid.clone(), wire.message.id.clone());
        let (said, held) = (out.len(), self.held.len());
        let read = self.answer(wire, out);
        if let Some(id) = id {
            let mut given = Given::new(message, out[said..].iter());
            let held = self.held[held..].iter().map(|text| text.block);
            given.what.texts.extend(held);
            self.given.insert(id, given);
        }
        read
    }

    fn answer(&mut self, wire: Assistant, out: &mut Vec<Event>) -> Read {
        let made_up = wire.error.is_some() && wire.message.model.as_deref() == Some(MADE_UP);
        if let Some(error) = wire.error {
            self.failure = Some(match error.as_str() {
                "authentication_failed"
                | "oauth_org_not_allowed"
                | "account_on_hold"
                | "verification_required" => FailureKind::Login,
                "rate_limit" | "billing_error" => FailureKind::Limit,
                _ => FailureKind::Other,
            });
        }
        let parent = wire.parent_tool_use_id;
        for block in wire.message.content {
            let kind = serde_json::from_str::<Kind>(block.get())?.kind;
            match kind.as_str() {
                "text" => {
                    let text = serde_json::from_str::<TextBlock>(block.get())?.text;
                    let text = Text {
                        block: whole_block(
                            self.streams.get_mut(&parent),
                            wire.message.id.as_deref(),
                            &mut self.blocks,
                        ),
                        part: Part::Whole(text),
                        parent: parent.clone(),
                    };
                    if made_up {
                        self.held.push(text);
                    } else {
                        out.push(Event::Text(text));
                    }
                }
                "tool_use" => {
                    let call: ToolUse = serde_json::from_str(block.get())?;
                    if call.name != PLAN && call.name != CHOICE {
                        out.push(Event::ToolCall(ToolCall {
                            id: call.id,
                            action: action(call.name, call.input),
                            parent: parent.clone(),
                        }));
                    }
                }
                "thinking" | "redacted_thinking" => {}
                _ => out.push(unknown_block("assistant", &kind, block)),
            }
        }
        Ok(())
    }

    fn user(&mut self, raw: &str, out: &mut Vec<Event>) -> Read {
        let wire: User = serde_json::from_str(raw)?;
        let id = wire.uuid.clone();
        let said = out.len();
        let read = results(&wire, raw, out);
        if let Some(id) = id.filter(|_| out.len() > said) {
            self.given.insert(id, Given::new(None, out[said..].iter()));
        }
        read
    }

    fn refusal(&mut self, raw: &str, out: &mut Vec<Event>) -> Read {
        let wire: Refusal = serde_json::from_str(raw)?;
        out.extend(self.take_back(wire.retracted_message_uuids.as_ref()));
        let text = wire.content.filter(|text| !text.trim().is_empty());
        out.extend(text.map(Event::Notice));
        Ok(())
    }

    /// Forgets the messages with these ids; what they gave, if anything.
    /// Ids that are not known are passed over.
    fn take_back(&mut self, ids: Option<&Value>) -> Option<Event> {
        let ids = ids.and_then(Value::as_array).into_iter().flatten();
        let mut back = TakenBack::default();
        for id in ids.filter_map(Value::as_str) {
            let Some(Given { message, what }) = self.given.remove(id) else {
                continue;
            };
            back.texts.extend(what.texts);
            back.calls.extend(what.calls);
            back.results.extend(what.results);
            let Some(message) = message else {
                continue;
            };
            back.texts
                .extend(self.cut_off.remove(&message).unwrap_or_default());
            for stream in self.streams.values_mut() {
                if stream.message.as_ref() == Some(&message) {
                    stream.open = None;
                    back.texts.extend(stream.pending.drain(..));
                }
            }
        }
        // A text still held was never given.
        let held = &mut self.held;
        back.texts.retain(|block| {
            let before = held.len();
            held.retain(|text| text.block != *block);
            held.len() == before
        });
        back.texts.sort_unstable();
        (back != TakenBack::default()).then_some(Event::TakenBack(back))
    }

    fn stream(&mut self, raw: &str, out: &mut Vec<Event>) -> Read {
        let wire: StreamEvent = serde_json::from_str(raw)?;
        let parent = wire.parent_tool_use_id;
        let event = wire.event;
        match event.kind.as_str() {
            "message_start" => {
                let stream = Stream {
                    message: event.message.and_then(|message| message.id),
                    ..Stream::default()
                };
                if let Some(before) = self.streams.insert(parent, stream)
                    && let Some(message) = before.message
                    && !before.pending.is_empty()
                {
                    let blocks = self.cut_off.entry(message).or_default();
                    blocks.extend(before.pending);
                }
            }
            "content_block_start" => {
                let block = event.content_block;
                let text = block.as_ref().is_some_and(|block| block.kind == "text");
                if parent.is_none() {
                    out.extend(block.and_then(begun).map(Event::Step));
                }
                let open = text.then(|| next_block(&mut self.blocks));
                let stream = self.streams.entry(parent).or_default();
                stream.open = open;
                stream.pending.extend(open);
            }
            "content_block_delta" => {
                let text = event
                    .delta
                    .filter(|delta| delta.kind.as_deref() == Some("text_delta"))
                    .and_then(|delta| delta.text);
                let open = self.streams.get(&parent).and_then(|stream| stream.open);
                if let (Some(text), Some(block)) = (text, open) {
                    out.push(Event::Text(Text {
                        block,
                        part: Part::Piece(text),
                        parent,
                    }));
                }
            }
            "content_block_stop" => {
                if let Some(stream) = self.streams.get_mut(&parent) {
                    stream.open = None;
                }
            }
            "message_stop" => {
                if self
                    .streams
                    .get(&parent)
                    .is_some_and(|stream| stream.pending.is_empty())
                {
                    self.streams.remove(&parent);
                }
            }
            "message_delta" | "ping" => {}
            kind => out.push(Event::Unknown {
                kind: format!("stream_event/{kind}"),
                raw: raw.to_owned(),
                request: None,
            }),
        }
        Ok(())
    }

    /// Follows the tasks that calls run as; tells of those in the
    /// background.
    fn task(&mut self, raw: &str) -> Option<Event> {
        let wire: TaskNews = serde_json::from_str(raw).ok()?;
        match wire.subtype.as_str() {
            "task_started" => {
                let task = KnownTask {
                    call: wire.tool_use_id,
                    what: wire.description.unwrap_or_default(),
                    ambient: wire.ambient.unwrap_or_default(),
                    background: wire.is_backgrounded.unwrap_or_default(),
                    paused: false,
                };
                let told = task.background.then(|| goes_on(&wire.id, &task));
                self.tasks.insert(wire.id, task);
                told
            }
            "task_updated" => {
                let patch = wire.patch?;
                let task = self.tasks.get_mut(&wire.id)?;
                let moved = patch.is_backgrounded == Some(true);
                task.background |= moved;
                let paused = match patch.status.as_deref() {
                    Some("paused") => true,
                    Some("running") => false,
                    _ => task.paused,
                };
                let changed = std::mem::replace(&mut task.paused, paused) != paused;
                if !task.background {
                    None
                } else if paused && changed {
                    Some(Event::TaskEnded {
                        task: wire.id,
                        call: task.call.clone(),
                        how: Some(TaskEnd::Paused),
                    })
                } else {
                    (moved || changed).then(|| goes_on(&wire.id, task))
                }
            }
            _ => {
                let known = self.tasks.remove(&wire.id);
                let told = known
                    .as_ref()
                    .map_or(wire.reason.is_none(), |task| task.background);
                let how = match wire.status.as_deref() {
                    Some("completed") => Some(TaskEnd::Done),
                    Some("failed") => Some(TaskEnd::Failed),
                    Some("stopped" | "killed") => Some(TaskEnd::Stopped),
                    _ => None,
                };
                told.then(|| Event::TaskEnded {
                    task: wire.id,
                    call: known.and_then(|task| task.call).or(wire.tool_use_id),
                    how,
                })
            }
        }
    }

    fn result(&mut self, raw: &str, out: &mut Vec<Event>) -> Read {
        let wire: TurnResult = serde_json::from_str(raw)?;
        let failure = self.failure.take();
        let reason = wire.terminal_reason.as_deref();
        let end = if matches!(reason, Some("aborted_tools" | "aborted_streaming")) {
            End::Stopped
        } else if !wire.is_error && wire.subtype == "success" {
            End::Done
        } else {
            let kind = match reason {
                Some("blocking_limit" | "five_hour_line_reached") => FailureKind::Limit,
                _ => failure.unwrap_or(FailureKind::Other),
            };
            let message = if wire.errors.is_empty() {
                wire.result.unwrap_or(wire.subtype)
            } else {
                wire.errors.join("\n")
            };
            End::Failed { kind, message }
        };
        for text in self.held.drain(..) {
            if !repeats(&end, &text) {
                out.push(Event::Text(text));
            }
        }
        self.given.clear();
        self.cut_off.clear();
        out.push(Event::End(end));
        Ok(())
    }
}

fn goes_on(id: &str, task: &KnownTask) -> Event {
    Event::Background {
        task: Task {
            id: id.to_owned(),
            what: task.what.clone(),
            ambient: task.ambient,
        },
        call: task.call.clone(),
    }
}

/// Every task in the background; `None` when it cannot be read.
fn tasks(raw: &str) -> Option<Event> {
    let list: TaskList = serde_json::from_str(raw).ok()?;
    let tasks = list.tasks.into_iter().map(|task| Task {
        id: task.task_id,
        what: task.description.unwrap_or_default(),
        ambient: task.ambient.unwrap_or_default(),
    });
    Some(Event::Tasks(tasks.collect()))
}

/// What a helper agent does; `None` when it does not say.
fn task_step(raw: &str) -> Option<Event> {
    let wire: TaskNews = serde_json::from_str(raw).ok()?;
    let what = wire.description.filter(|what| !what.trim().is_empty())?;
    Some(Event::TaskStep {
        task: wire.id,
        what,
    })
}

fn repeats(end: &End, text: &Text) -> bool {
    match (end, &text.part) {
        (End::Failed { message, .. }, Part::Whole(text)) => message.contains(text.as_str()),
        _ => false,
    }
}

/// The block a whole text belongs to: the first of its message that came
/// in pieces and has no whole text yet, or a new one.
fn whole_block(stream: Option<&mut Stream>, message: Option<&str>, blocks: &mut u64) -> u64 {
    stream
        .filter(|stream| message.is_some() && stream.message.as_deref() == message)
        .and_then(|stream| stream.pending.pop_front())
        .unwrap_or_else(|| next_block(blocks))
}

fn next_block(blocks: &mut u64) -> u64 {
    let block = *blocks;
    *blocks += 1;
    block
}

fn unknown_block(message: &str, kind: &str, block: &RawValue) -> Event {
    Event::Unknown {
        kind: format!("{message}/{kind}"),
        raw: block.get().to_owned(),
        request: None,
    }
}

fn started(raw: &str, out: &mut Vec<Event>) -> Read {
    let wire: Init = serde_json::from_str(raw)?;
    out.push(Event::Started(Session {
        id: wire.session_id,
        model: wire.model,
        folder: wire.cwd,
        version: wire.claude_code_version,
        mode: mode(wire.permission_mode),
    }));
    Ok(())
}

fn status(raw: &str, out: &mut Vec<Event>) -> Read {
    let wire: Status = serde_json::from_str(raw)?;
    out.extend(match wire.status.as_ref().and_then(Value::as_str) {
        Some("requesting") => Some(Event::Step(Step::Waits)),
        Some("compacting") => Some(Event::Step(Step::Compacts)),
        _ => None,
    });
    out.extend(wire.permission_mode.map(|name| Event::Mode(mode(name))));
    Ok(())
}

// What tells of progress is not documented: anything unexpected in it is
// passed over, never `Malformed`.

fn thinking(raw: &str) -> Option<Event> {
    let wire: ThinkingTokens = serde_json::from_str(raw).ok()?;
    Some(Event::Step(Step::Thinks(Some(wire.estimated_tokens))))
}

fn under_way(raw: &str) -> Option<Event> {
    let wire: ToolProgress = serde_json::from_str(raw).ok()?;
    Some(Event::Runs {
        call: wire.tool_use_id,
        took: Duration::try_from_secs_f64(wire.elapsed_time_seconds).ok()?,
    })
}

/// What the agent does while the block comes.
fn begun(block: StreamedBlock) -> Option<Step> {
    match block.kind.as_str() {
        "text" => Some(Step::Writes),
        "thinking" | "redacted_thinking" => Some(Step::Thinks(None)),
        "tool_use" => Some(Step::Prepares(tool(block.name?))),
        _ => None,
    }
}

fn tool(name: String) -> Tool {
    match name.as_str() {
        "Read" => Tool::Read,
        "Edit" => Tool::Edit,
        "Write" => Tool::Write,
        "Bash" => Tool::Command,
        PLAN => Tool::Plan,
        CHOICE => Tool::Choice,
        "Agent" | "Task" => Tool::Helper,
        _ => Tool::Other(name),
    }
}

impl Action {
    /// What it is for, when it is `Other` and the tool is known.
    #[must_use]
    pub fn purpose(&self) -> Option<Purpose> {
        let Self::Other { name, input } = self else {
            return None;
        };
        if name == "ToolSearch" {
            return Some(Purpose::Tools);
        }
        let input: KnownInput = serde_json::from_str(input).ok()?;
        match name.as_str() {
            "Grep" => input.pattern.map(Purpose::Search),
            "Glob" => input.pattern.map(Purpose::Files),
            "WebFetch" => input.url.map(Purpose::Fetch),
            "WebSearch" => input.query.map(Purpose::Web),
            "Agent" | "Task" => input.description.map(Purpose::Helper),
            _ => None,
        }
    }
}

fn mode(name: String) -> Mode {
    match name.as_str() {
        "default" | "manual" => Mode::Ask,
        "acceptEdits" => Mode::Edit,
        "auto" => Mode::Auto,
        "plan" => Mode::Plan,
        "dontAsk" => Mode::Refuse,
        "bypassPermissions" => Mode::Everything,
        _ => Mode::Other(name),
    }
}

/// Results of tools; other texts of this kind are the user's own prompts
/// and notes for the model.
fn results(wire: &User, raw: &str, out: &mut Vec<Event>) -> Read {
    if is_string(wire.message.content) {
        return Ok(());
    }
    let said = out.len();
    for block in serde_json::from_str::<Vec<&RawValue>>(wire.message.content.get())? {
        let kind = serde_json::from_str::<Kind>(block.get())?.kind;
        match kind.as_str() {
            "tool_result" => {
                let result: ResultBlock = serde_json::from_str(block.get())?;
                let text = result.content.map_or(Ok(String::new()), result_text)?;
                out.push(Event::ToolResult(ToolResult {
                    call: result.tool_use_id,
                    text: if text == NO_OUTPUT {
                        String::new()
                    } else {
                        text
                    },
                    failed: result.is_error.unwrap_or_default(),
                    changes: None,
                    parent: wire.parent_tool_use_id.clone(),
                }));
            }
            "text" | "image" | "document" => {}
            _ => out.push(unknown_block("user", &kind, block)),
        }
    }
    // The report does not say which result it belongs to.
    let mut results = out[said..].iter_mut().filter_map(|event| match event {
        Event::ToolResult(result) => Some(result),
        _ => None,
    });
    if let (Some(result), None) = (results.next(), results.next()) {
        let report = wire.report.or(wire.kept_report);
        result.changes = report.and_then(|report| changes::read(report, raw));
    }
    Ok(())
}

fn is_string(raw: &RawValue) -> bool {
    raw.get().starts_with('"')
}

/// The texts of a result; images and references to tools are left out.
fn result_text(content: &RawValue) -> serde_json::Result<String> {
    if is_string(content) {
        return serde_json::from_str(content.get());
    }
    let parts: Vec<ResultPart> = serde_json::from_str(content.get())?;
    let texts: Vec<String> = parts.into_iter().filter_map(|part| part.text).collect();
    Ok(texts.join("\n"))
}

fn control_request(raw: &str, out: &mut Vec<Event>) -> Read {
    let wire: ControlRequest = serde_json::from_str(raw)?;
    let subtype = serde_json::from_str::<Subtype>(wire.request.get())?.subtype;
    if subtype != "can_use_tool" {
        out.push(Event::Unknown {
            kind: format!("control_request/{subtype}"),
            raw: raw.to_owned(),
            request: Some(wire.request_id),
        });
        return Ok(());
    }
    let ask: CanUseTool = serde_json::from_str(wire.request.get())?;
    let (id, call) = (wire.request_id, ask.tool_use_id);
    out.push(match ask.tool_name.as_str() {
        PLAN => {
            let input: PlanInput = serde_json::from_str(ask.input.get())?;
            Event::Plan(Plan {
                id,
                call,
                text: input.plan,
                more: input
                    .more
                    .into_iter()
                    .filter(|(name, _)| name != PLAN_FILE)
                    .map(|(name, value)| (name, value.to_string()))
                    .collect(),
            })
        }
        CHOICE => {
            let input: ChoiceInput = serde_json::from_str(ask.input.get())?;
            Event::Choice(Choice {
                id,
                call,
                questions: input.questions.into_iter().map(Into::into).collect(),
                input: serde_json::from_str(ask.input.get())?,
            })
        }
        _ => {
            let careful = ask.default_to_no.unwrap_or_default();
            let once = careful
                || ask.suppress_always_allow_rule.unwrap_or_default()
                || ask.auto_mode_unchecked.unwrap_or_default();
            let (rules, keeps) = if once {
                (Vec::new(), None)
            } else {
                ask.permission_suggestions.map_or_default(offered)
            };
            Event::Question(Question {
                id,
                call,
                action: action(ask.tool_name, ask.input),
                reason: ask.decision_reason,
                path: ask.blocked_path,
                careful,
                rules,
                keeps,
            })
        }
    });
    Ok(())
}

/// The rules among what the agent offers that allow something, and where
/// all of them can be kept. Folders and modes would allow more than the
/// question shows, so they are left out, as is what cannot be read.
fn offered(suggestions: &RawValue) -> (Vec<Rule>, Option<Keep>) {
    let suggestions: Vec<&RawValue> = serde_json::from_str(suggestions.get()).unwrap_or_default();
    let mut rules = Vec::new();
    let mut keeps = Vec::new();
    for suggestion in suggestions {
        let Ok(suggestion) = serde_json::from_str::<Suggestion>(suggestion.get()) else {
            continue;
        };
        if suggestion.kind != "addRules" || suggestion.behavior.as_deref() != Some("allow") {
            continue;
        }
        keeps.push(match suggestion.destination.as_deref() {
            Some(OWN_RULES) => Some(Keep::Own),
            Some(SHARED_RULES) => Some(Keep::Shared),
            _ => None,
        });
        for rule in suggestion.rules {
            let rule = Rule {
                tool: rule.tool_name,
                calls: rule.rule_content,
            };
            let blank = rule
                .calls
                .as_ref()
                .is_some_and(|calls| calls.trim().is_empty());
            if !blank && !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
    let first = keeps.first().copied().flatten();
    let keeps = first.filter(|_| !rules.is_empty() && keeps.iter().all(|keep| *keep == first));
    (rules, keeps)
}

fn control_response(raw: &str, out: &mut Vec<Event>) -> Read {
    let response = serde_json::from_str::<ControlResponse>(raw)?.response;
    let error = match response.subtype.as_str() {
        "success" => None,
        _ => Some(response.error.unwrap_or(response.subtype)),
    };
    if response.request_id.starts_with(COMMANDS_ID) {
        out.push(commands::read(response.content.as_deref()));
        return Ok(());
    }
    if let Some(answer) = usage::answer(&response.request_id, response.content, error.as_deref()) {
        out.push(answer);
        return Ok(());
    }
    out.push(Event::Answered {
        id: response.request_id,
        error,
    });
    Ok(())
}

fn withdrawn(raw: &str, out: &mut Vec<Event>) -> Read {
    let wire: Withdrawal = serde_json::from_str(raw)?;
    out.push(Event::Withdrawn(wire.request_id));
    Ok(())
}

fn limits(raw: &str, out: &mut Vec<Event>) -> Read {
    let info = serde_json::from_str::<RateLimit>(raw)?.rate_limit_info;
    let Some(state) = limit_state(&info.status) else {
        return Err(serde_json::Error::custom(format!(
            "unknown limit status {:?}",
            info.status
        )));
    };
    let mut windows: Vec<Window> = info
        .unified_windows
        .unwrap_or_default()
        .into_iter()
        .map(|(name, window)| Window {
            span: span(name),
            used: window.utilization,
            resets: window.resets_at,
            state: window.status.as_deref().and_then(limit_state),
        })
        .collect();
    windows.sort_by(|a, b| a.span.cmp(&b.span));
    if let Some(name) = info.rate_limit_type {
        let span = span(name);
        if let Some(window) = windows.iter_mut().find(|window| window.span == span) {
            window.state.get_or_insert(state);
        } else {
            windows.push(Window {
                span,
                used: info.utilization,
                resets: info.resets_at,
                state: Some(state),
            });
        }
    }
    out.push(Event::Limits(Limits {
        state,
        windows,
        extra: info.is_using_overage.unwrap_or_default(),
    }));
    Ok(())
}

fn limit_state(status: &str) -> Option<LimitState> {
    match status {
        "allowed" => Some(LimitState::Allowed),
        "allowed_warning" => Some(LimitState::Warning),
        "rejected" => Some(LimitState::Reached),
        _ => None,
    }
}

pub(crate) fn span(name: String) -> Span {
    match name.as_str() {
        "five_hour" => Span::FiveHours,
        "seven_day" => Span::Week,
        "seven_day_opus" => Span::WeekOf("Opus".to_owned()),
        "seven_day_sonnet" => Span::WeekOf("Sonnet".to_owned()),
        _ => Span::Other(name),
    }
}

/// A call whose arguments are not those expected stays `Action::Other`.
fn action(name: String, input: &RawValue) -> Action {
    let known = match name.as_str() {
        "Read" => serde_json::from_str::<ReadInput>(input.get())
            .ok()
            .map(|input| Action::Read {
                path: input.file_path,
            }),
        "Edit" => serde_json::from_str::<EditInput>(input.get())
            .ok()
            .map(|input| Action::Edit {
                path: input.file_path,
                old: input.old_string,
                new: input.new_string,
                all: input.replace_all.unwrap_or_default(),
            }),
        "Write" => serde_json::from_str::<WriteInput>(input.get())
            .ok()
            .map(|input| Action::Write {
                path: input.file_path,
                text: input.content,
            }),
        "Bash" => serde_json::from_str::<CommandInput>(input.get())
            .ok()
            .map(|input| Action::Command {
                command: input.command,
                note: input.description,
                background: input.run_in_background.unwrap_or_default(),
                unsandboxed: input.dangerously_disable_sandbox.unwrap_or_default(),
                more: input
                    .more
                    .into_iter()
                    .map(|(name, value)| (name, value.to_string()))
                    .collect(),
            }),
        _ => None,
    };
    known.unwrap_or_else(|| Action::Other {
        name,
        input: input.get().to_owned(),
    })
}

/// The id of the request `start` begins, when both its kind and its id
/// come before the first value that is cut.
fn cut_request(mut start: Vec<u8>) -> Option<String> {
    mend_surrogates(&mut start);
    let mut head = CutHead::default();
    // Fails at the cut; the fields before it are in `head`.
    let _ = serde_json::Deserializer::from_slice(&start).deserialize_map(&mut head);
    head.request_id
        .filter(|_| head.kind.as_deref() == Some("control_request"))
}

/// Replaces halves of surrogate pairs by U+FFFD. Claude Code cuts long
/// output by UTF-16 units and prints a half left over as an escape, which
/// `serde_json` refuses together with the whole message.
fn mend_surrogates(line: &mut [u8]) {
    let mut at = 0;
    while let Some(found) = line[at..].iter().position(|&byte| byte == b'\\') {
        at += found;
        match escaped_unit(line, at) {
            Some(0xD800..=0xDBFF) => {
                if matches!(escaped_unit(line, at + 6), Some(0xDC00..=0xDFFF)) {
                    at += 12;
                } else {
                    line[at + 2..at + 6].copy_from_slice(b"fffd");
                    at += 6;
                }
            }
            Some(0xDC00..=0xDFFF) => {
                line[at + 2..at + 6].copy_from_slice(b"fffd");
                at += 6;
            }
            _ => at = (at + 2).min(line.len()),
        }
    }
}

/// The unit of a `\uXXXX` at `at`.
fn escaped_unit(line: &[u8], at: usize) -> Option<u16> {
    let digits = line.get(at..at + 6)?.strip_prefix(b"\\u")?;
    if !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

#[derive(Deserialize)]
struct Head {
    #[serde(rename = "type")]
    kind: String,
    subtype: Option<String>,
    request_id: Option<String>,
}

/// The fields of `Head` read so far, for a message that breaks off.
#[derive(Default)]
struct CutHead {
    kind: Option<String>,
    request_id: Option<String>,
}

impl<'de> Visitor<'de> for &mut CutHead {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a message")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            let field = match name.as_str() {
                "type" => &mut self.kind,
                "request_id" => &mut self.request_id,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                    continue;
                }
            };
            if field.replace(map.next_value()?).is_some() {
                *self = CutHead::default();
                return Err(A::Error::custom("a field comes twice"));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Subtype {
    subtype: String,
}

#[derive(Deserialize)]
struct Init {
    session_id: String,
    model: String,
    cwd: String,
    claude_code_version: String,
    #[serde(rename = "permissionMode")]
    permission_mode: String,
}

#[derive(Deserialize)]
struct Status {
    status: Option<Value>,
    #[serde(rename = "permissionMode")]
    permission_mode: Option<String>,
}

#[derive(Deserialize)]
struct ThinkingTokens {
    estimated_tokens: u64,
}

#[derive(Deserialize)]
struct TaskNews {
    subtype: String,
    #[serde(rename = "task_id")]
    id: String,
    tool_use_id: Option<String>,
    description: Option<String>,
    is_backgrounded: Option<bool>,
    ambient: Option<bool>,
    patch: Option<TaskPatch>,
    status: Option<String>,
    /// Why a new process closed a task of an earlier one.
    reason: Option<String>,
}

#[derive(Deserialize)]
struct TaskList {
    tasks: Vec<ListedTask>,
}

#[derive(Deserialize)]
struct ListedTask {
    task_id: String,
    description: Option<String>,
    ambient: Option<bool>,
}

#[derive(Deserialize)]
struct TaskPatch {
    is_backgrounded: Option<bool>,
    status: Option<String>,
}

#[derive(Deserialize)]
struct ToolProgress {
    tool_use_id: String,
    elapsed_time_seconds: f64,
}

/// The arguments that say what the calls of `Action::purpose` are for.
#[derive(Deserialize)]
struct KnownInput {
    pattern: Option<String>,
    url: Option<String>,
    query: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct Assistant<'a> {
    #[serde(borrow)]
    message: AssistantMessage<'a>,
    parent_tool_use_id: Option<String>,
    error: Option<String>,
    uuid: Option<String>,
    supersedes: Option<Value>,
}

#[derive(Deserialize)]
struct Refusal {
    content: Option<String>,
    retracted_message_uuids: Option<Value>,
}

#[derive(Deserialize)]
struct AssistantMessage<'a> {
    id: Option<String>,
    model: Option<String>,
    #[serde(borrow)]
    content: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
struct TextBlock {
    text: String,
}

#[derive(Deserialize)]
struct ToolUse<'a> {
    id: String,
    name: String,
    #[serde(borrow)]
    input: &'a RawValue,
}

#[derive(Deserialize)]
struct User<'a> {
    #[serde(borrow)]
    message: UserMessage<'a>,
    parent_tool_use_id: Option<String>,
    uuid: Option<String>,
    /// What a tool tells the program beside its text, and its name in the
    /// files of conversations.
    #[serde(borrow, rename = "tool_use_result")]
    report: Option<&'a RawValue>,
    #[serde(borrow, rename = "toolUseResult")]
    kept_report: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct UserMessage<'a> {
    #[serde(borrow)]
    content: &'a RawValue,
}

#[derive(Deserialize)]
struct ResultBlock<'a> {
    tool_use_id: String,
    #[serde(borrow)]
    content: Option<&'a RawValue>,
    is_error: Option<bool>,
}

#[derive(Deserialize)]
struct ResultPart {
    text: Option<String>,
}

#[derive(Deserialize)]
struct StreamEvent {
    event: Streamed,
    parent_tool_use_id: Option<String>,
}

#[derive(Deserialize)]
struct Streamed {
    #[serde(rename = "type")]
    kind: String,
    message: Option<StreamedMessage>,
    content_block: Option<StreamedBlock>,
    delta: Option<Delta>,
}

#[derive(Deserialize)]
struct StreamedBlock {
    #[serde(rename = "type")]
    kind: String,
    name: Option<String>,
}

#[derive(Deserialize)]
struct StreamedMessage {
    id: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct ControlRequest<'a> {
    request_id: String,
    #[serde(borrow)]
    request: &'a RawValue,
}

#[derive(Deserialize)]
struct CanUseTool<'a> {
    tool_name: String,
    #[serde(borrow)]
    input: &'a RawValue,
    tool_use_id: String,
    decision_reason: Option<String>,
    blocked_path: Option<String>,
    default_to_no: Option<bool>,
    suppress_always_allow_rule: Option<bool>,
    auto_mode_unchecked: Option<bool>,
    #[serde(borrow)]
    permission_suggestions: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Suggestion {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    rules: Vec<WireRule>,
    behavior: Option<String>,
    destination: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireRule {
    tool_name: String,
    rule_content: Option<String>,
}

#[derive(Deserialize)]
struct ControlResponse {
    response: Response,
}

#[derive(Deserialize)]
struct Response {
    subtype: String,
    request_id: String,
    error: Option<String>,
    #[serde(rename = "response")]
    content: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
struct Withdrawal {
    request_id: String,
}

#[derive(Deserialize)]
struct RateLimit {
    rate_limit_info: RateLimitInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitInfo {
    status: String,
    rate_limit_type: Option<String>,
    utilization: Option<f64>,
    resets_at: Option<u64>,
    unified_windows: Option<HashMap<String, WireWindow>>,
    is_using_overage: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireWindow {
    status: Option<String>,
    utilization: Option<f64>,
    resets_at: Option<u64>,
}

#[derive(Deserialize)]
struct TurnResult {
    subtype: String,
    #[serde(default)]
    is_error: bool,
    result: Option<String>,
    #[serde(default)]
    errors: Vec<String>,
    terminal_reason: Option<String>,
}

#[derive(Deserialize)]
struct PlanInput {
    plan: String,
    #[serde(flatten)]
    more: Map<String, Value>,
}

#[derive(Deserialize)]
struct ChoiceInput {
    questions: Vec<WireQuestion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireQuestion {
    question: String,
    #[serde(default)]
    header: String,
    options: Vec<WireOption>,
    #[serde(default)]
    multi_select: bool,
}

#[derive(Deserialize)]
struct WireOption {
    label: String,
    #[serde(default)]
    description: String,
}

impl From<WireQuestion> for ChoiceQuestion {
    fn from(wire: WireQuestion) -> Self {
        Self {
            text: wire.question,
            header: wire.header,
            options: wire
                .options
                .into_iter()
                .map(|option| ChoiceOption {
                    label: option.label,
                    description: option.description,
                })
                .collect(),
            several: wire.multi_select,
        }
    }
}

#[derive(Deserialize)]
struct ReadInput {
    file_path: String,
}

#[derive(Deserialize)]
struct EditInput {
    file_path: String,
    old_string: String,
    new_string: String,
    replace_all: Option<bool>,
}

#[derive(Deserialize)]
struct WriteInput {
    file_path: String,
    content: String,
}

#[derive(Deserialize)]
struct CommandInput {
    command: String,
    description: Option<String>,
    run_in_background: Option<bool>,
    #[serde(rename = "dangerouslyDisableSandbox")]
    dangerously_disable_sandbox: Option<bool>,
    #[serde(flatten)]
    more: Map<String, Value>,
}

#[cfg(test)]
mod tests;
