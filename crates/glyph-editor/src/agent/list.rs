//! Several conversations: which one is current, the list of them, the ones
//! that wait for the user, and taking up an earlier one.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use glyph_agent::{Action, Event, Past, ToolCall};

use super::code::Around;
use super::conversation::{self, Key, Transcript};
use super::look::Block;
use super::progress::Progress;
use super::review::Review;
use super::review::saved::{SavedConversation, SavedReview};
use super::{
    Agents, Conversation, Follows, NAME, PLAN_NAME, PROMPT_NAME, Process, Shown, State, UNUSED,
    Writes,
};
use crate::command::Context;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::blame::age;
use crate::picker::{Cell, CellStyle, Item, Items, Picker, PickerKind, Target};
use crate::request::{AgentRequest, Request};
use crate::window::WindowId;

/// Chars of the first prompt that name a conversation in a message and in a
/// row.
const NAME_CHARS: usize = 32;
const ROW_CHARS: usize = 200;
/// Chars of what a conversation does in its row.
const STEP_CHARS: usize = 21;

/// An earlier conversation that is not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What the agent knows it by.
    pub session: String,
    /// Its first prompt.
    pub first: String,
    /// When it was last used, in seconds since 1970.
    pub used: i64,
    /// The files the agent reported to have changed; `None` for one Glyph
    /// kept nothing of.
    pub edited: Option<usize>,
    /// What names the state Glyph kept of it.
    pub kept: Option<String>,
    /// Whether the agent still has its text.
    pub resumable: bool,
    /// The config folder of its account; `None` for the one the agent takes
    /// by itself.
    pub account: Option<PathBuf>,
}

/// What there is of an earlier conversation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resumed {
    pub review: Option<SavedReview>,
    /// What was said; `None` when the agent no longer has it.
    pub past: Option<Vec<Past>>,
    /// The start of it was left out.
    pub cut: bool,
}

/// A row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentRow {
    Open(u64),
    /// By what the agent knows it by.
    Earlier(String),
}

/// A row as last shown: its state, account, files and time.
pub(super) type Listed = (AgentRow, String, Option<String>, usize, i64);

/// A folder asked about, and the earlier conversation to go on with there.
#[derive(Debug)]
pub(super) struct Checking {
    pub(super) root: PathBuf,
    pub(super) resumes: Option<Found>,
    pub(super) account: Option<PathBuf>,
    /// The account is still to be found out.
    pub(super) asks_account: bool,
    /// The talk whose first question waits for it; its conversation is not
    /// shown.
    pub(super) talk: Option<u64>,
    /// The window to show it in, when it is not to be the active one.
    pub(super) window: Option<WindowId>,
}

/// An earlier conversation to go on with, known only by its session.
#[derive(Debug)]
pub(super) struct Taking {
    session: String,
    window: WindowId,
    /// The list it is looked for in, once asked for.
    ask: Option<u64>,
}

/// A conversation that is not the current one.
#[derive(Debug)]
pub(super) struct Parked {
    pub(super) open: Conversation,
    review: Option<Review>,
}

pub(super) fn seconds() -> i64 {
    jiff::Timestamp::now().as_second()
}

impl Agents {
    /// The current one first.
    pub(super) fn all(&self) -> impl Iterator<Item = &Conversation> {
        self.open
            .iter()
            .chain(self.parked.iter().rev().map(|parked| &parked.open))
    }

    /// The current conversation, 0 without one.
    pub(super) fn current(&self) -> u64 {
        self.open.as_ref().map_or(0, |open| open.id)
    }

    fn reviews(&self) -> impl Iterator<Item = (u64, &Review)> {
        let parked = self
            .parked
            .iter()
            .filter_map(|parked| Some((parked.open.id, parked.review.as_ref()?)));
        self.open
            .iter()
            .filter_map(|open| Some((open.id, self.review.as_ref()?)))
            .chain(parked)
    }

    pub(super) fn reviews_mut(&mut self) -> impl Iterator<Item = (&mut Conversation, &mut Review)> {
        let current = self.open.as_mut().zip(self.review.as_mut());
        let parked = self
            .parked
            .iter_mut()
            .filter_map(|parked| Some((&mut parked.open, parked.review.as_mut()?)));
        current.into_iter().chain(parked)
    }

    /// The conversation whose review is the one `wanted`.
    pub(super) fn of_review(&self, wanted: impl Fn(&Review) -> bool) -> Option<u64> {
        self.reviews()
            .find(|(_, review)| wanted(review))
            .map(|(id, _)| id)
    }

    /// Leaves no conversation current.
    pub(super) fn park(&mut self) {
        if let Some(open) = self.open.take() {
            let review = self.review.take();
            self.parked.push(Parked { open, review });
        }
    }

    /// As `park`, the comments not sent numbered as for no conversation.
    pub(super) fn leave(&mut self) {
        self.park();
        self.comments.go_to(0);
    }

    /// Makes the conversation the current one; false when it is gone.
    pub(super) fn take_up(&mut self, id: u64) -> bool {
        if self.open.as_ref().is_some_and(|open| open.id == id) {
            return true;
        }
        let Some(at) = self.parked.iter().position(|parked| parked.open.id == id) else {
            return false;
        };
        let Parked { open, review } = self.parked.remove(at);
        self.park();
        self.open = Some(open);
        self.review = review;
        self.comments.go_to(id);
        true
    }

    /// Lets the conversation and the current one change places; false when
    /// it is not a parked one.
    fn swap(&mut self, id: u64) -> bool {
        let Some(at) = self.parked.iter().position(|parked| parked.open.id == id) else {
            return false;
        };
        let Some(open) = &mut self.open else {
            return self.take_up(id);
        };
        std::mem::swap(open, &mut self.parked[at].open);
        std::mem::swap(&mut self.review, &mut self.parked[at].review);
        self.comments.go_to(id);
        true
    }
}

impl Conversation {
    /// Its first prompt, cut.
    pub(super) fn label(&self) -> String {
        self.first.as_deref().map_or_else(
            || "a new conversation".to_owned(),
            |first| format!("\"{}\"", conversation::name_of(first, NAME_CHARS)),
        )
    }

    pub(super) fn waits_for_user(&self) -> bool {
        self.state == State::Untrusted || !self.questions.is_empty()
    }

    /// Since when the first thing that waits for the user does.
    pub(super) fn waits_since(&self) -> Option<Instant> {
        let asked = self.questions.front();
        asked.map_or(self.opened, |asked| asked.since)
    }

    /// The turn that can be stopped.
    pub(super) fn turn_to_stop(&self) -> Option<u64> {
        let works = matches!(self.state, State::Working | State::Stopping);
        self.progress.turn().filter(|_| works)
    }

    /// Whether something changed that is not kept yet. Until an earlier one
    /// is read again its review is empty, which must not replace the kept
    /// one.
    const fn is_to_keep(&self) -> bool {
        self.unkept && self.resumes.is_none()
    }

    fn row_state(&self, now: Option<Instant>) -> (String, CellStyle) {
        let (state, style) = match self.state {
            _ if self.waits_for_user() => ("waits for you".to_owned(), CellStyle::Warning),
            _ if self.lost => ("cannot be resumed".to_owned(), CellStyle::Dim),
            State::Working => (self.step(STEP_CHARS, now), CellStyle::Normal),
            State::Stopping => ("stopping".to_owned(), CellStyle::Normal),
            State::Failed => ("failed".to_owned(), CellStyle::Error),
            State::Ready | State::Untrusted => ("ready".to_owned(), CellStyle::Dim),
        };
        (self.progress.with_tasks(state), style)
    }

    /// When its process ends for want of use.
    fn unused_at(&self) -> Option<Instant> {
        let rests = self.process == Process::Runs
            && self.state.rests()
            && self.waits.is_none()
            && self.held.is_empty()
            && self.questions.is_empty()
            && !self.progress.has_tasks();
        self.seen.filter(|_| rests).map(|seen| seen + UNUSED)
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn list(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().list_agents();
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn next_waiting(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().go_to_waiting_agent(now);
    Ok(())
}

fn write_row(transcript: &mut Transcript, progress: &Progress, id: String, around: Around<'_>) {
    if let Some(row) = progress.row(&id, around) {
        let key = Key::Call(id);
        transcript.mark(&key, row.marks);
        transcript.replace(&key, &row.text);
    }
}

impl Editor {
    /// Runs `act` with the conversation as the current one, and then goes
    /// back to the one before; `None` when it is not open.
    pub(super) fn in_conversation<R>(
        &mut self,
        id: u64,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let before = self.agents.current();
        if before != id && !self.agents.swap(id) {
            return None;
        }
        let done = act(self);
        if before == 0 && self.agents.current() == id {
            self.agents.leave();
        } else if self.agents.current() == id {
            self.agents.swap(before);
        } else {
            self.agents.take_up(before);
        }
        Some(done)
    }

    /// The conversation the focused view shows becomes the current one.
    pub(super) fn follow_agent_focus(&mut self) {
        if self.agents.parked.is_empty() {
            return;
        }
        let document = self.focused_view().document;
        let shown = self
            .agents
            .all()
            .find(|open| open.shows(document))
            .map(|open| open.id);
        if let Some(id) = shown {
            self.agents.take_up(id);
            if let Some(open) = &mut self.agents.open {
                open.shown = Shown::Whole;
            }
        }
    }

    pub(super) fn go_to_agent(&mut self, id: u64) {
        if self.agents.take_up(id) {
            self.show_agent();
        }
    }

    /// Once per round of input: the current conversation is the one in
    /// view, what changed of any is kept, and an open list says how they
    /// are.
    pub(crate) fn sync_agents(&mut self) {
        self.follow_agent_focus();
        self.look_for_taken();
        let unkept: Vec<u64> = self
            .agents
            .all()
            .filter(|open| open.is_to_keep())
            .map(|open| open.id)
            .collect();
        for id in unkept {
            self.in_conversation(id, Self::keep_conversation);
        }
        self.refresh_agent_list();
        self.refresh_agent_tasks();
        self.ask_for_status_boxes();
        self.sync_usage_page();
        self.sync_board();
        self.sync_step_rows();
    }

    /// Has what changed of the current conversation kept, once it has
    /// something to resume.
    pub(super) fn keep_conversation(&mut self) {
        let Some(review) = &self.agents.review else {
            return;
        };
        let Some(open) = self.agents.open.as_mut().filter(|open| open.is_to_keep()) else {
            return;
        };
        let (Some(session), Some(first)) = (&open.session, &open.first) else {
            return;
        };
        let request = AgentRequest::Keep {
            conversation: open.id,
            root: open.root.clone(),
            saved: Box::new(SavedConversation {
                session: session.clone(),
                first: conversation::name_of(first, ROW_CHARS),
                used: open.used,
                account: open.account.clone(),
                review: review.saved(),
            }),
        };
        open.unkept = false;
        self.requests.push(Request::Agent(request));
    }

    /// Names the documents of the current conversation after it.
    pub(super) fn name_agent(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let of = open
            .first
            .as_deref()
            .map(|first| conversation::name_of(first, NAME_CHARS));
        let plan = open.plans.document.map(|plan| (plan, PLAN_NAME));
        let named = [(open.document, NAME), (open.prompt, PROMPT_NAME)];
        for (document, name) in named.into_iter().chain(plan) {
            if let Some(doc) = self.documents.get_mut(&document) {
                doc.generated = Some(match &of {
                    Some(of) => format!("{name}: {of}"),
                    None => name.to_owned(),
                });
            }
        }
    }

    /// Notes the prompt sent; the first one names the conversation.
    pub(super) fn note_agent_prompt(&mut self, text: &str) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.used = seconds();
        open.unkept = true;
        if open.first.is_none() {
            open.first = Some(text.to_owned());
            self.name_agent();
        }
    }

    pub(super) fn agent_has_session(&mut self, session: String) {
        if let Some(open) = &mut self.agents.open
            && !session.is_empty()
            && open.session.as_ref() != Some(&session)
        {
            open.session = Some(session);
            open.unkept = true;
        }
    }

    /// Whether a prompt can be sent in the current conversation; says why
    /// not.
    pub(super) fn agent_takes_prompts(&mut self) -> bool {
        let why = match &self.agents.open {
            None => "no conversation is open, agent_new starts one",
            Some(open) if open.state == State::Untrusted => {
                "answer first whether to start the agent here"
            }
            Some(open) if open.resumes.is_some() => "the earlier text is still being read",
            Some(open) if open.lost => {
                "this conversation cannot be resumed, agent_new starts a new one"
            }
            Some(_) => return true,
        };
        self.set_message(why);
        false
    }

    /// Notes a call under way that may change something.
    pub(super) fn note_agent_step(&mut self, call: &ToolCall) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if matches!(call.action, Action::Read { .. }) {
            return;
        }
        open.calls.insert(call.id.clone());
        if matches!(call.action, Action::Edit { .. } | Action::Write { .. }) {
            self.agent_writes();
        }
    }

    /// The agent is about to change files: says once a turn which other
    /// conversation is doing so in the same folder.
    pub(super) fn agent_writes(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if open.writes == Writes::Warned {
            return;
        }
        open.writes = Writes::Files;
        let other = self
            .agents
            .parked
            .iter()
            .map(|parked| &parked.open)
            .find(|other| {
                other.writes != Writes::Nothing && !other.state.rests() && other.root == open.root
            })
            .map(Conversation::label);
        if let Some(other) = other {
            open.writes = Writes::Warned;
            self.say(format!(
                "**Careful: the conversation {other} is changing files in this folder too.**"
            ));
        }
    }

    /// The conversation that waits for the user while they look at another
    /// document, as the status line names it.
    #[must_use]
    pub fn agent_waiting(&self) -> Option<String> {
        let document = self.focused_view().document;
        let mut waiting = self
            .agents
            .all()
            .filter(|open| open.waits_for_user())
            .filter(|open| !open.shows(document));
        let first = waiting.next()?.label();
        Some(match waiting.count() {
            0 => format!("waits for you: {first}"),
            more => format!("wait for you: {first} and {more} more"),
        })
    }

    /// Those of this editor come first, others are asked for theirs when none
    /// of it waits.
    fn go_to_waiting_agent(&mut self, now: Instant) {
        let current = self.agents.current();
        let mut waiting: Vec<u64> = self
            .agents
            .all()
            .filter(|open| open.waits_for_user())
            .map(|open| open.id)
            .collect();
        waiting.sort_unstable();
        let next = waiting
            .iter()
            .find(|&&id| id > current)
            .or_else(|| waiting.first());
        let Some(&next) = next else {
            let ask = self.agents.next_ask();
            self.agents.finding = Some(ask);
            self.requests
                .push(Request::Agent(AgentRequest::FindWaiting { ask }));
            return;
        };
        self.go_to_agent(next);
        self.open_agent_question(now);
    }

    pub(crate) fn list_agents(&mut self) {
        let root = self.project_root().to_path_buf();
        if root.as_os_str().is_empty() {
            self.set_message("open a project first, the agent works in its folder");
            return;
        }
        let ask = self.ask_for_list(root);
        self.agents.listing = Some(ask);
        let items = self.agent_items();
        self.place_picker(|id| Picker::new(id, PickerKind::Agents, items, false));
    }

    fn ask_for_list(&mut self, root: PathBuf) -> u64 {
        let ask = self.agents.next_ask();
        let accounts = self.agents.accounts.folders();
        self.requests.push(Request::Agent(AgentRequest::List {
            ask,
            root,
            accounts,
        }));
        ask
    }

    /// Goes to the conversation of the project the agent knows by `session`
    /// in the active window, taken up again unless it is open.
    pub fn take_up_agent(&mut self, session: String) {
        let open = self
            .agents
            .all()
            .find(|open| open.session.as_ref() == Some(&session))
            .map(|open| open.id);
        if let Some(id) = open {
            self.go_to_agent(id);
            return;
        }
        self.agents.taking = Some(Taking {
            session,
            window: self.window.id,
            ask: None,
        });
    }

    /// Has the conversation to take up looked for. Files of a restored
    /// session come first: they would take the place it is shown in.
    fn look_for_taken(&mut self) {
        if self.is_restoring()
            || self
                .agents
                .taking
                .as_ref()
                .is_none_or(|taking| taking.ask.is_some())
        {
            return;
        }
        let root = self.project_root().to_path_buf();
        if root.as_os_str().is_empty() {
            self.agents.taking = None;
            self.set_message("open a project first, the agent works in its folder");
            return;
        }
        let ask = self.ask_for_list(root);
        if let Some(taking) = &mut self.agents.taking {
            taking.ask = Some(ask);
        }
    }

    fn take_up_found(&mut self, taking: Taking, result: Result<Vec<Found>, String>) {
        let Taking {
            session, window, ..
        } = taking;
        let found = result.map(|found| found.into_iter().find(|found| found.session == session));
        self.in_window_or_here(Some(window), |editor| {
            let checked = match found {
                Ok(Some(found)) => {
                    let account = found.account.clone();
                    editor.check_agent(Some(found), account)
                }
                Ok(None) => {
                    editor.set_message("this project has no such conversation any more");
                    return;
                }
                Err(message) => {
                    editor.set_message(format!("cannot look for the conversation: {message}"));
                    return;
                }
            };
            if let Err(err) = checked {
                editor.set_message(err.to_string());
            } else if let Some(checking) = &mut editor.agents.checking {
                checking.window = Some(window);
            }
        });
    }

    /// Runs `act` with the window active, or with the one that is when it is
    /// closed or none is given.
    pub(super) fn in_window_or_here(
        &mut self,
        window: Option<WindowId>,
        act: impl FnOnce(&mut Self),
    ) {
        let window = window.filter(|window| self.windows().contains(window));
        self.in_window(window.unwrap_or(self.window.id), act);
    }

    /// The answer to `AgentRequest::List`, newest first.
    pub fn agent_conversations(&mut self, ask: u64, result: Result<Vec<Found>, String>) {
        let taking = self.agents.taking.take_if(|taking| taking.ask == Some(ask));
        if let Some(taking) = taking {
            self.take_up_found(taking, result);
            return;
        }
        if self
            .agents
            .listing
            .take_if(|listing| *listing == ask)
            .is_none()
        {
            return;
        }
        match result {
            Ok(found) => self.agents.found = found,
            Err(message) => {
                self.set_message(format!("cannot list the earlier conversations: {message}"));
            }
        }
        self.refresh_agent_list();
    }

    /// Those not open.
    fn earlier(&self) -> impl Iterator<Item = &Found> {
        self.agents.found.iter().filter(|found| {
            self.agents
                .all()
                .all(|open| open.session.as_ref() != Some(&found.session))
        })
    }

    /// The account an earlier conversation is taken up with, as its row
    /// names it; none for one no account has.
    fn account_of(&self, found: &Found) -> Option<String> {
        let account = found.account.as_deref();
        self.account_shown(account)
            .filter(|_| found.resumable || account.is_some())
    }

    /// The open conversations, those that wait and work first, then the
    /// earlier ones.
    pub(crate) fn agent_items(&self) -> Items {
        let now = seconds();
        let files = |count: usize| match count {
            0 => String::new(),
            1 => "1 file".to_owned(),
            count => format!("{count} files"),
        };
        let row = |(state, style): (String, _),
                   first: &str,
                   account: Option<String>,
                   count: usize,
                   used,
                   target| {
            Item::new(
                [
                    Cell::new(state, style, true),
                    Cell::matched(conversation::name_of(first, ROW_CHARS)),
                    Cell::new(account.unwrap_or_default(), CellStyle::Dim, true),
                    Cell::styled(files(count), CellStyle::Dim),
                    Cell::styled(age(now, used), CellStyle::Dim),
                ],
                Target::Agent(target),
            )
        };
        let mut open: Vec<(&Conversation, usize)> = self
            .agents
            .all()
            .map(|open| {
                let review = self.agents.reviews().find(|(id, _)| *id == open.id);
                (open, review.map_or(0, |(_, review)| review.edited()))
            })
            .collect();
        open.sort_by_key(|(open, _)| {
            let rank = match open.state {
                _ if open.waits_for_user() => 0,
                State::Working | State::Stopping => 1,
                _ => 2,
            };
            (rank, std::cmp::Reverse(open.used), open.id)
        });
        let open = open.into_iter().map(|(open, edited)| {
            let first = open.first.as_deref().unwrap_or("new conversation");
            let target = AgentRow::Open(open.id);
            row(
                open.row_state(self.agents.clock),
                first,
                self.account_shown(open.account.as_deref()),
                edited,
                open.used,
                target,
            )
        });
        let earlier = self.earlier().map(|found| {
            let state = if !found.resumable {
                "cannot be resumed"
            } else if found.kept.is_none() {
                "from a terminal"
            } else {
                "closed"
            };
            row(
                (state.to_owned(), CellStyle::Dim),
                &found.first,
                self.account_of(found),
                found.edited.unwrap_or_default(),
                found.used,
                AgentRow::Earlier(found.session.clone()),
            )
        });
        open.chain(earlier).collect()
    }

    /// Builds the rows of an open list again when one of them changed.
    pub(super) fn refresh_agent_list(&mut self) {
        let shown = self.all_windows().any(|window| {
            window
                .picker
                .as_ref()
                .is_some_and(|picker| *picker.kind() == PickerKind::Agents)
        });
        if !shown {
            self.agents.listed.clear();
            return;
        }
        let edited = |id| {
            let mut reviews = self.agents.reviews();
            reviews
                .find(|(of, _)| *of == id)
                .map_or(0, |(_, review)| review.edited())
        };
        let open = self.agents.all().map(|open| {
            let state = open.row_state(self.agents.clock).0;
            let account = self.account_shown(open.account.as_deref());
            let row = AgentRow::Open(open.id);
            (row, state, account, edited(open.id), open.used)
        });
        let earlier = self.earlier().map(|found| {
            let row = AgentRow::Earlier(found.session.clone());
            (row, String::new(), self.account_of(found), 0, found.used)
        });
        let listed: Vec<_> = open.chain(earlier).collect();
        if listed == self.agents.listed {
            return;
        }
        self.agents.listed = listed;
        self.in_every_window(|editor| {
            let lists = editor
                .window
                .picker
                .as_ref()
                .is_some_and(|picker| *picker.kind() == PickerKind::Agents);
            if lists {
                editor.rebuild_picker();
            }
        });
    }

    /// A row chosen: goes to the conversation, or takes it up again.
    pub(crate) fn choose_agent(&mut self, row: &AgentRow) -> Result<(), EditorError> {
        match row {
            AgentRow::Open(id) => {
                self.go_to_agent(*id);
                Ok(())
            }
            AgentRow::Earlier(session) => {
                let found = self.earlier().find(|found| found.session == *session);
                match found.cloned() {
                    Some(found) => {
                        let account = found.account.clone();
                        self.check_agent(Some(found), account)
                    }
                    None => Ok(()),
                }
            }
        }
    }

    /// The answer to `AgentRequest::Resume`.
    pub fn agent_resumed(&mut self, conversation: u64, result: Result<Resumed, String>) {
        self.in_conversation(conversation, |editor| match result {
            Ok(resumed) => editor.agent_taken_up(resumed),
            Err(message) => {
                editor.close_agent();
                editor.set_message(message);
            }
        });
    }

    fn agent_taken_up(&mut self, resumed: Resumed) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.resumes = None;
        if let Some(saved) = resumed.review {
            let review = Review::restored(&open.root, saved);
            self.agents.steps = self.agents.steps.max(review.last_step());
            self.agents.review = Some(review);
        }
        let Some(past) = resumed.past else {
            open.lost = true;
            self.say_failure(format!(
                "**This conversation cannot be resumed: {NAME} no longer has its text.** \
                 What changed in it can still be reviewed."
            ));
            return;
        };
        let unread = past.is_empty();
        let calls = self.show_past(past, resumed.cut);
        self.say_login_variable();
        if unread {
            self.say(format!(
                "The earlier text cannot be shown. {NAME} still knows it: your next prompt goes on with it."
            ));
        }
        if !calls.is_empty() {
            self.ask_since();
        }
    }

    /// Writes what was said earlier; the calls without a known end.
    fn show_past(&mut self, past: Vec<Past>, cut: bool) -> BTreeSet<String> {
        let mut unknown = BTreeSet::new();
        self.sync_steps_before_change();
        let Some(open) = &mut self.agents.open else {
            return unknown;
        };
        let written = open.transcript.chars();
        let (transcript, progress) = (&mut open.transcript, &mut open.progress);
        let around = Around {
            root: &open.root,
            languages: &self.languages,
        };
        if cut {
            let note = "The start of the conversation is left out.".to_owned();
            transcript.note(Block::Note, note);
        }
        for said in past {
            match said {
                Past::Prompt(text) => {
                    transcript.note(Block::Prompt, conversation::quoted(&text));
                }
                Past::Stopped => {
                    transcript.note(Block::TurnEnd, "Stopped.".to_owned());
                }
                Past::Lost(call) => {
                    if transcript.holds(&Key::Call(call.clone())) {
                        unknown.insert(call);
                    }
                }
                Past::Said(Event::Text(text)) => {
                    if let glyph_agent::Part::Whole(whole) = &text.part {
                        transcript.note(Block::Answer, conversation::prose(whole));
                    }
                }
                Past::Said(Event::ToolCall(call)) => {
                    let acts = !matches!(call.action, Action::Read { .. });
                    let id = call.id.clone();
                    progress.earlier_call(call, &open.root);
                    let row = progress.row(&id, around).unwrap_or_default();
                    let key = Key::Call(id.clone());
                    transcript.push(key.clone(), true, row.text);
                    transcript.mark(&key, row.marks);
                    if acts {
                        unknown.insert(id);
                    }
                }
                Past::Said(Event::ToolResult(result)) => {
                    unknown.remove(&result.call);
                    let id = result.call.clone();
                    progress.earlier_result(result, around);
                    write_row(transcript, progress, id, around);
                }
                Past::Said(_) => {}
            }
        }
        for id in progress.make_room() {
            write_row(transcript, progress, id, around);
        }
        let change = transcript.whole(written);
        self.write_conversation(Some(change), Follows::All);
        unknown
    }

    /// When the first process nobody uses is to end, or a mode is to be
    /// told.
    pub(crate) fn agents_deadline(&self) -> Option<Instant> {
        let due = |open: &Conversation| [open.unused_at(), open.mode_due()];
        self.agents.all().flat_map(due).flatten().min()
    }

    /// Tells the modes that are due and ends the processes nobody used for
    /// long; the next prompt starts them again.
    pub(crate) fn agents_tick(&mut self, now: Instant) {
        let due: Vec<u64> = self
            .agents
            .all()
            .filter(|open| open.mode_due().is_some_and(|at| at <= now))
            .map(|open| open.id)
            .collect();
        for conversation in due {
            self.in_conversation(conversation, Self::tell_mode_due);
        }
        let unused: Vec<u64> = self
            .agents
            .all()
            .filter(|open| open.unused_at().is_some_and(|at| at <= now))
            .map(|open| open.id)
            .collect();
        for conversation in unused {
            self.in_conversation(conversation, Self::agent_process_gone);
            self.end_agent(conversation);
        }
    }
}
