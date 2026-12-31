//! The conversation with the coding agent installed on this machine: the
//! document of what was said, the state of the agent and what it is told.
//! The binary runs the agent.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_agent::{Action, End, Event, FailureKind, LimitState, Mode as AgentMode, Part, Text};
use glyph_config::Experiments;
use glyph_core::{Assoc, ChangeSet, Edit, Rope, Selection};

use crate::command::{Command, Context, Scope};
use crate::document::{DocumentId, ReadOnly};
use crate::edit::history::clock_text;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::layout::Axis;
use crate::mode::Mode;
use crate::request::{AgentRequest, Request};
use crate::rows::Top;
use crate::view::ViewId;

pub(crate) mod comment_box;
pub(crate) mod comments;
mod conversation;
pub(crate) mod files;
mod message;
mod place;
mod prompt;
pub(crate) mod review;

use comments::Comments;
use conversation::{Change, Key, Transcript};
use files::{Adding, Attachments, Naming};
use review::Review;

/// The experiment that turns the conversation on.
pub const EXPERIMENT: &str = "agents";

/// Whether `experiments` knows the experiment and has it on.
pub(crate) fn is_on(experiments: &Experiments) -> bool {
    experiments
        .known()
        .iter()
        .any(|known| known.name == EXPERIMENT)
        && experiments.is_on(EXPERIMENT)
}

const NAME: &str = "Claude";
const PROMPT_NAME: &str = "prompt to Claude";
/// Rows of the prompt's view when it opens.
const PROMPT_ROWS: usize = 5;
/// What the ids of Glyph's own requests to the agent start with.
const STOP_ID: &str = "glyph-stop-";
/// What the agent reads when its request cannot be shown.
const UNREADABLE: &str = "Glyph cannot read this request, so it was refused.";
const NO_CHOICES: &str =
    "Glyph cannot show a choice yet. Ask in plain text and end the turn to wait for the answer.";

pub(crate) const BUILTIN: [Command; 15] = [
    Command {
        name: "exp_agents_new",
        doc: "Start a conversation with Claude in the project, or go to the open one.",
        run: open,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_stop",
        doc: "Stop what Claude is doing; the conversation goes on.",
        run: stop,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_review",
        doc: "Pick a file that changed since your last review, whoever changed it, and open it with its changes.",
        run: review::review,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_reviewed",
        doc: "Mark the changes you opened from the review as reviewed; files not opened stay.",
        run: review::reviewed,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_comment",
        doc: "Write a comment for Claude on the selected lines, or on lines of its answer.",
        run: comment_box::comment,
        scope: Scope::Text,
    },
    Command {
        name: "exp_agents_ask",
        doc: "Ask Claude about the selected lines, nothing is changed for a question.",
        run: comment_box::ask,
        scope: Scope::Text,
    },
    Command {
        name: "exp_agents_comment_file",
        doc: "Write a comment for Claude on the whole file.",
        run: comment_box::comment_file,
        scope: Scope::Text,
    },
    Command {
        name: "exp_agents_comment_edit",
        doc: "Edit the comment at the cursor, or the one selected in the list.",
        run: comment_box::edit,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_comment_delete",
        doc: "Delete the comment at the cursor, or the one selected in the list.",
        run: comments::delete,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_comment_next",
        doc: "Go to the next comment, wrapping.",
        run: comments::next,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_comment_prev",
        doc: "Go to the previous comment, wrapping.",
        run: comments::previous,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_comments",
        doc: "Show the comments for Claude in a panel.",
        run: comments::list,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_send",
        doc: "Send Claude every comment not sent yet, and mark the changes you opened as reviewed.",
        run: comments::send,
        scope: Scope::Global,
    },
    Command {
        name: "exp_agents_add",
        doc: "Add the file or its selected lines to the conversation with Claude; nothing is sent yet.",
        run: files::add,
        scope: Scope::Text,
    },
    Command {
        name: "exp_agents_new_with",
        doc: "Start a conversation with the file or its selected lines, or go to the open one and add them.",
        run: files::new_with,
        scope: Scope::Text,
    },
];

/// What a document of a conversation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentPart {
    Conversation,
    /// The text to send next in the conversation shown by this document.
    Prompt(DocumentId),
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

/// What the status line of the prompt says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStatus {
    /// The agent, what it may do and what it does now.
    pub text: String,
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
    Ended,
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
}

#[derive(Debug)]
struct Conversation {
    id: u64,
    root: PathBuf,
    document: DocumentId,
    prompt: DocumentId,
    state: State,
    mode: AgentMode,
    transcript: Transcript,
    questions: VecDeque<Asked>,
    unreadable: usize,
    stops: u64,
    /// When the usage limit reached ends, in seconds since 1970.
    resets: Option<u64>,
    /// The saving of the project's state the messages in `held` wait for.
    waits: Option<u64>,
    held: Vec<Vec<u8>>,
    /// The files that go with the next prompt.
    files: Attachments,
}

/// The conversation open, if any.
#[derive(Debug, Default)]
pub(crate) struct Agents {
    serial: u64,
    /// The folder asked about, until it is known whether it is trusted.
    checking: Option<PathBuf>,
    open: Option<Conversation>,
    /// When a key was pressed last.
    last_key: Option<Instant>,
    review: Option<Review>,
    pub(crate) comments: Comments,
    /// Files on their way to the conversation, in the order added.
    adding: VecDeque<Adding>,
    naming: Option<Naming>,
    /// States of the project asked to be saved so far.
    steps: u64,
    /// Other questions of reviews asked so far.
    asks: u64,
}

impl Agents {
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
    /// The status of the agent when the document is its prompt.
    #[must_use]
    pub fn agent_status(&self, document: DocumentId) -> Option<AgentStatus> {
        let open = self.agents.open.as_ref()?;
        if open.prompt != document {
            return None;
        }
        let state = match open.state {
            State::Untrusted => "waits for your trust",
            State::Ended => "ended",
            _ if !open.questions.is_empty() => "asks",
            State::Ready => "ready",
            State::Working if open.waits.is_some() => "saves the project's state",
            State::Working => "working",
            State::Stopping => "stopping",
        };
        let asks = !open.questions.is_empty() || open.state == State::Untrusted;
        Some(AgentStatus {
            text: format!("{NAME} · {} · {state}", mode_name(&open.mode)),
            hints: match open.state {
                State::Ended => String::new(),
                _ if asks => "ret answer".to_owned(),
                _ => open.files.hints(),
            },
        })
    }

    fn open_agent(&mut self) -> Result<(), EditorError> {
        if let Some(open) = &self.agents.open
            && open.state != State::Ended
        {
            self.show_agent();
            return Ok(());
        }
        let root = self.project_root().to_path_buf();
        if root.as_os_str().is_empty() {
            self.set_message("open a project first, the agent works in its folder");
            return Ok(());
        }
        if self.agents.open.is_none() {
            self.room(self.window.focused, Axis::Horizontal)?;
        }
        self.agents.checking = Some(root.clone());
        self.request(Request::Agent(AgentRequest::Trusted { root }));
        Ok(())
    }

    /// Whether the user trusts `root`, asked for by a new conversation:
    /// it opens, and the agent starts or the question comes first.
    pub fn agent_trust(&mut self, root: &Path, trusted: bool) {
        if self
            .agents
            .checking
            .take_if(|checking| checking == root)
            .is_none()
            || !self.experiment(EXPERIMENT)
        {
            return;
        }
        self.agents.comments.conversation_over();
        self.agents.serial += 1;
        let id = self.agents.serial;
        let before = self.agents.open.take();
        let (document, prompt) = before.as_ref().map_or_else(
            || self.open_agent_documents(),
            |ended| (ended.document, ended.prompt),
        );
        let (mut transcript, files) =
            before.map_or_default(|ended| (ended.transcript, ended.files));
        let cleared = transcript.clear();
        self.agents.open = Some(Conversation {
            id,
            root: root.to_path_buf(),
            document,
            prompt,
            state: State::Untrusted,
            mode: AgentMode::Ask,
            transcript,
            questions: VecDeque::new(),
            unreadable: 0,
            stops: 0,
            resets: None,
            waits: None,
            held: Vec::new(),
            files,
        });
        self.begin_review(root);
        self.write_conversation(Some(cleared), true);
        self.show_agent();
        self.look_at_added();
        if trusted {
            self.start_agent();
        } else {
            self.say(self.trust_text(root));
            self.ask_agent_trust();
        }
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

    fn start_agent(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.state = State::Ready;
        let request = AgentRequest::Start {
            conversation: open.id,
            root: open.root.clone(),
        };
        self.requests.push(Request::Agent(request));
    }

    /// Shows the conversation in the window with the prompt below it,
    /// where the keys go.
    fn show_agent(&mut self) {
        let Some((document, prompt)) = self.agent_documents() else {
            return;
        };
        if let Some(view) = self.view_here(document) {
            self.focus(view).ok();
        } else {
            self.show_document(document).ok();
            self.go_to_end(self.window.focused);
        }
        if let Some(view) = self.view_here(prompt) {
            self.focus(view).ok();
        } else {
            let height = self.focused_view().height;
            if let Err(err) = self.split_view(Axis::Horizontal) {
                self.set_message(err.to_string());
                return;
            }
            self.show_document(prompt).ok();
            let extra = (height / 2).saturating_sub(PROMPT_ROWS);
            if let Ok(extra @ 1..) = u16::try_from(extra) {
                self.resize_view(Axis::Horizontal, extra, false);
            }
        }
        self.set_mode(Mode::Insert);
        self.settle_view(self.window.focused);
    }

    fn agent_documents(&self) -> Option<(DocumentId, DocumentId)> {
        let open = self.agents.open.as_ref()?;
        Some((open.document, open.prompt))
    }

    /// The view of the active window on the document.
    fn view_here(&self, document: DocumentId) -> Option<ViewId> {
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
        let message = glyph_agent::interrupt(&format!("{STOP_ID}{}", open.stops));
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
        for event in events {
            if self
                .agents
                .open
                .as_ref()
                .is_none_or(|open| open.id != conversation || open.state == State::Ended)
            {
                return;
            }
            self.agent_event(event, now);
        }
    }

    fn agent_event(&mut self, event: Event, now: Instant) {
        match event {
            Event::Started(session) => {
                self.agent_works();
                self.agent_mode(session.mode);
            }
            Event::Mode(mode) => self.agent_mode(mode),
            Event::Text(text) => {
                self.agent_works();
                self.agent_text(&text);
            }
            Event::ToolCall(call) => {
                self.agent_works();
                self.note_agent_call(&call.id, &call.action);
                self.with_transcript(|open| {
                    let row =
                        conversation::call_row(&call.action, &open.root, call.parent.is_some());
                    Some(open.transcript.push(Key::Call(call.id), true, row))
                });
            }
            Event::ToolResult(result) => {
                self.note_agent_result(&result.call, result.failed);
                if result.failed {
                    self.with_transcript(|open| {
                        let failed = if open.state == State::Stopping {
                            " (stopped)".to_owned()
                        } else {
                            conversation::failed(&result.text)
                        };
                        open.transcript.extend(&Key::Call(result.call), &failed)
                    });
                }
            }
            Event::Question(question) => {
                let deed = conversation::deed(&question.action);
                let root = self.agent_root();
                let text = conversation::asked(
                    &question.action,
                    &root,
                    question.reason.as_deref(),
                    question.path.as_deref().filter(|path| {
                        !matches!(
                            &question.action,
                            Action::Read { path: of }
                            | Action::Edit { path: of, .. }
                            | Action::Write { path: of, .. } if of == path
                        )
                    }),
                );
                self.agent_asks(question.id, question.call, deed, text, now);
            }
            Event::Plan(plan) => {
                let text = format!(
                    "**{NAME} asks to carry out this plan**\n\n{}",
                    conversation::prose(&plan.text)
                );
                let deed = "carry out this plan".to_owned();
                self.agent_asks(plan.id, plan.call, deed, text, now);
            }
            Event::Choice(choice) => {
                self.tell_agent(glyph_agent::deny(&choice.id, &choice.call, NO_CHOICES));
                self.say(format!(
                    "{NAME} offered a choice, which Glyph cannot show yet; it was told to ask in plain text."
                ));
            }
            Event::Withdrawn(id) => self.agent_withdraws(&id),
            Event::Answered { id, error } => {
                if let Some(error) = error {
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
            }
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

    fn agent_root(&self) -> PathBuf {
        self.agents
            .open
            .as_ref()
            .map_or_default(|open| open.root.clone())
    }

    /// Something came that only a turn under way brings.
    fn agent_works(&mut self) {
        if let Some(open) = &mut self.agents.open
            && open.state == State::Ready
        {
            open.state = State::Working;
            self.turn_goes_on();
        }
    }

    fn agent_mode(&mut self, mode: AgentMode) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if open.mode == mode {
            return;
        }
        let name = mode_name(&mode);
        let unasked = !matches!(mode, AgentMode::Ask | AgentMode::Plan | AgentMode::Refuse);
        open.mode = mode;
        self.say(if unasked {
            format!("**{NAME} is in the mode {name} now and may act without asking.**")
        } else {
            format!("{NAME} is in the mode {name} now.")
        });
    }

    /// Text of a helper agent stays out: its calls show what it does, and
    /// its answer goes to the agent that asked.
    fn agent_text(&mut self, text: &Text) {
        if text.parent.is_some() {
            return;
        }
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
    }

    fn agent_refused(&mut self, id: &str, error: &str) {
        let error = conversation::one_line(error);
        if id.starts_with(STOP_ID) {
            if let Some(open) = &mut self.agents.open
                && open.state == State::Stopping
            {
                open.state = State::Working;
            }
            self.say(format!("{NAME} could not be stopped: {error}"));
        } else {
            self.say(format!("{NAME} did not take an answer: {error}"));
        }
    }

    /// Refuses what cannot be read, so that nothing runs unseen and the
    /// agent does not wait, and counts it in the conversation.
    fn agent_unreadable(&mut self, request: Option<String>) {
        if let Some(id) = request {
            self.tell_agent(glyph_agent::refuse(&id, UNREADABLE));
            self.say(format!(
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
        self.withdraw_questions();
        self.agents.comments.turn_ended();
        self.save_after_answer();
        let resets = self.agents.open.as_mut().and_then(|open| {
            open.state = State::Ready;
            open.resets.take()
        });
        match end {
            End::Done => {}
            End::Stopped => self.say("Stopped.".to_owned()),
            End::Failed { kind, message } => {
                let said = conversation::verbatim(message.trim());
                let text = match kind {
                    FailureKind::Login => format!(
                        "**{NAME} is not signed in: sign in by running claude in a terminal.**\n\n{said}"
                    ),
                    FailureKind::Limit => {
                        let until = resets
                            .and_then(clock_time)
                            .map_or_default(|time| format!(", it resets {time}"));
                        format!("**The usage limit is reached{until}.**\n\n{said}")
                    }
                    FailureKind::Other => format!("**{NAME} failed.**\n\n{said}"),
                };
                self.say(text);
            }
        }
    }

    /// The agent of `conversation` ended by itself or did not start.
    pub fn agent_ended(&mut self, conversation: u64, end: AgentEnd) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if open.id != conversation || open.state == State::Ended {
            return;
        }
        let worked = matches!(open.state, State::Working | State::Stopping);
        open.state = State::Ended;
        self.agents.comments.agent_gone();
        if worked {
            self.save_after_answer();
        }
        self.withdraw_questions();
        self.say(match end {
            AgentEnd::Missing => {
                "**claude was not found: install Claude Code, or put its folder in PATH.**"
                    .to_owned()
            }
            AgentEnd::NotStarted(why) => {
                format!("**claude did not start: {}**", conversation::one_line(&why))
            }
            AgentEnd::Ended { reason, stderr } => {
                let mut text = format!(
                    "**{NAME} ended: {}. exp_agents_new starts a new conversation.**",
                    conversation::one_line(&reason)
                );
                if !stderr.is_empty() {
                    text.push_str("\n\n");
                    text.push_str(&conversation::verbatim(&stderr.join("\n")));
                }
                text
            }
        });
    }

    /// Adds a note of Glyph's own to the conversation.
    fn say(&mut self, text: String) {
        self.with_transcript(|open| Some(open.transcript.push(Key::Note, false, text)));
    }

    fn with_transcript(&mut self, change: impl FnOnce(&mut Conversation) -> Option<Change>) {
        let change = self.agents.open.as_mut().and_then(change);
        self.write_conversation(change, false);
    }

    /// Makes the change in the conversation's document. A view with its
    /// cursor in sight on the last line goes to the new end, with `all`
    /// every view; the others stay on what they show.
    fn write_conversation(&mut self, change: Option<Change>, all: bool) {
        let (Some(change), Some((document, _))) = (change, self.agent_documents()) else {
            return;
        };
        let Some(doc) = self.documents.get(&document) else {
            return;
        };
        let old = doc.rope.clone();
        let edit = Edit::replace(change.at, change.at + change.removed, change.text);
        let Ok(changes) = ChangeSet::from_edits(old.len_chars(), [edit]) else {
            debug_assert!(false, "a change outside the conversation");
            return;
        };
        let shown: Vec<(ViewId, bool)> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, view)| (id, all || self.at_end(view, &old)))
            .collect();
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.change_generated(&changes);
        }
        self.map_spots(document, &changes);
        for (id, follows) in shown {
            let Some(window) = self.window_of_view(id) else {
                continue;
            };
            self.in_window(window, |editor| {
                if follows {
                    editor.go_to_end(id);
                } else {
                    editor.stay(id, &old, &changes);
                }
            });
        }
    }

    fn at_end(&self, view: &crate::view::View, text: &Rope) -> bool {
        let range = view.selection.primary();
        view.selection.len() == 1
            && range.to() - range.from() <= 1
            && text.char_to_line(range.head.min(text.len_chars())) + 1 == text.len_lines()
            && (view.height == 0 || self.cursor_line_shown(view))
    }

    fn go_to_end(&mut self, id: ViewId) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        let Some(doc) = self.documents.get(&view.document) else {
            return;
        };
        view.selection = Selection::point(doc.rope.len_chars());
        view.sticky = None;
        view.sticky_x = None;
        view.expansions = None;
        self.settle_view(id);
        self.scroll_to_cursor(id);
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

    /// Ends the agent of the conversation this document showed.
    pub(crate) fn agent_document_closed(&mut self, document: DocumentId) {
        let Some(open) = self.agents.open.take_if(|open| open.document == document) else {
            return;
        };
        if open.state != State::Ended && open.state != State::Untrusted {
            self.requests.push(Request::Agent(AgentRequest::End {
                conversation: open.id,
            }));
        }
        self.agents.adding.clear();
        self.agents.comments.conversation_over();
        self.end_review();
        for window in self.all_windows_mut() {
            window.prompt.take_if(|prompt| prompt.kind().is_of_agent());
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

    /// Closes the prompt of the conversation, before the conversation
    /// itself closes.
    pub(crate) fn close_agent_prompt(&mut self, conversation: DocumentId) {
        let Some((_, prompt)) = self
            .agent_documents()
            .filter(|(document, _)| *document == conversation)
        else {
            return;
        };
        self.in_every_window(|editor| {
            while let Some(view) = editor.view_here(prompt) {
                if editor.window.focused == view {
                    editor.set_mode(Mode::Normal);
                }
                if editor.window_view_count() > 1 {
                    editor.remove_view(view);
                } else {
                    let landing = editor.landing(view, conversation);
                    editor.put(view, conversation, landing);
                }
            }
        });
        self.remove_document(prompt);
    }

    /// Whether a conversation is open or about to be.
    pub(crate) const fn has_agent(&self) -> bool {
        self.agents.open.is_some() || self.agents.checking.is_some()
    }

    /// Opens no conversation for a folder asked about but left.
    pub(crate) fn forget_agent_check(&mut self) {
        self.agents.checking = None;
        self.agents.adding.clear();
    }

    /// Closes the conversation, as when its experiment is turned off.
    pub(crate) fn close_agent(&mut self) {
        self.forget_agent_check();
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
             Glyph does not limit any of it.",
            conversation::one_line(&self.root_label(root))
        )
    }
}

fn mode_name(mode: &AgentMode) -> String {
    match mode {
        AgentMode::Ask => "manual".to_owned(),
        AgentMode::Edit => "edits unasked".to_owned(),
        AgentMode::Auto => "decides itself".to_owned(),
        AgentMode::Plan => "plan".to_owned(),
        AgentMode::Refuse => "refuses what needs asking".to_owned(),
        AgentMode::Everything => "never asks".to_owned(),
        AgentMode::Other(name) => conversation::one_line(name),
    }
}

/// The local time, with the date unless it is today.
fn clock_time(seconds: u64) -> Option<String> {
    let at = jiff::Timestamp::from_second(i64::try_from(seconds).ok()?).ok()?;
    let at = at.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(clock_text(&at, &jiff::ZonedDateTime::now()))
}
