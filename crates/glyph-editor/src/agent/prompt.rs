//! What is typed to the agent: the prompt, the answers to its questions
//! and to whether its folder is trusted.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use glyph_agent::{Keep, Rule};
use glyph_config::{Key as Pressed, KeyCode, Modifiers};
use glyph_core::{ChangeSet, Edit, Selection, Transaction};

use super::conversation::{self, Key};
use super::look::Marks;
use super::{Asked, Asks, Conversation, Follows, NAME, State, Writes};
use crate::command::Invocation;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::mode::Mode;
use crate::picker::PickerKind;
use crate::prompt::{Prompt, PromptKind};
use crate::request::{AgentRequest, Request};
use crate::window::WindowId;

/// How long no key was pressed before a question opens by itself.
const IDLE: Duration = Duration::from_secs(1);
/// How long an open question takes no key, counted again from each one
/// pressed meanwhile, so that keys meant for a text answer nothing.
pub(super) const DEAF: Duration = Duration::from_millis(300);
/// What the agent reads for a no without a reason.
const REFUSED: &str = "The user refused this.";

impl Editor {
    pub(crate) fn note_agent_key(&mut self, now: Instant) {
        self.agents.last_key = Some(now);
        self.agents.tell_time(now);
    }

    /// The fixed keys of the conversation and its prompt; `None` for
    /// others.
    pub(crate) fn agent_key(
        &mut self,
        press: &KeyPress,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        self.follow_agent_focus();
        let document = self.focused_view().document;
        if let Some(result) = self.usage_key(press, document, now) {
            return Some(result);
        }
        if let Some(result) = self.board_key(press, document, now) {
            return Some(result);
        }
        let open = self.agents.open.as_mut()?;
        if !open.shows(document) {
            return None;
        }
        open.seen = Some(now);
        if open.plans.document == Some(document) {
            return self.plan_key(press, now);
        }
        let in_prompt = document == open.prompt;
        let waits = open.state == State::Untrusted || !open.questions.is_empty();
        let inserting = in_prompt && self.window.mode == Mode::Insert;
        let pressed = |code: KeyCode, mods: Modifiers| {
            std::iter::once(press.key)
                .chain(press.fallback)
                .any(|key| key == Pressed { code, mods })
        };
        let is = |mods: Modifiers| pressed(KeyCode::Enter, mods);
        if matches!(self.window.mode, Mode::Insert | Mode::Normal)
            && matches!(open.state, State::Working | State::Stopping)
            && pressed(KeyCode::Char('c'), Modifiers::CTRL)
        {
            if open.state == State::Working {
                self.stop_agent();
            }
            return Some(Ok(()));
        }
        if in_prompt
            && matches!(self.window.mode, Mode::Insert | Mode::Normal)
            && pressed(KeyCode::Tab, Modifiers::SHIFT)
        {
            return Some(self.run("agent_mode", Invocation::new(now)));
        }
        if in_prompt && let Some(result) = self.agent_files_key(press) {
            return Some(result);
        }
        if inserting && let Some(result) = self.agent_name_key(press, now) {
            return Some(result);
        }
        if inserting && is(Modifiers::ALT) {
            return Some(self.run("insert_newline", Invocation::new(now)));
        }
        if !is(Modifiers::NONE) {
            return None;
        }
        let untrusted = self.agents.open.as_ref()?.state == State::Untrusted;
        if inserting && !self.agent_prompt_is_blank() && !untrusted {
            return Some(self.send_agent_prompt(now));
        }
        if waits {
            self.open_agent_question(now);
            return Some(Ok(()));
        }
        if !in_prompt && self.window.mode == Mode::Normal && self.toggle_agent_call() {
            return Some(Ok(()));
        }
        let files = self
            .agents
            .open
            .as_ref()
            .is_some_and(|open| !open.files.is_empty());
        if inserting && files {
            self.set_message("write what to do with the files first");
        }
        inserting.then_some(Ok(()))
    }

    pub(super) fn agent_prompt_is_blank(&self) -> bool {
        self.agents
            .open
            .as_ref()
            .and_then(|open| self.documents.get(&open.prompt))
            .is_none_or(|doc| doc.rope.chars().all(char::is_whitespace))
    }

    /// Sends the text of the focused prompt and empties it.
    fn send_agent_prompt(&mut self, now: Instant) -> Result<(), EditorError> {
        let text = self.focused_document().rope.to_string();
        let text = text.trim_end();
        if self.takes_slash_command(text, now)? || !self.agent_takes_prompts() {
            return Ok(());
        }
        let (files, named) = match self.files_to_send() {
            Ok(files) => files,
            Err(why) => {
                self.set_message(why);
                return Ok(());
            }
        };
        if files.is_empty() {
            self.tell_agent_text(text);
        } else {
            self.tell_agent_shown(&format!("{text}\n\n{files}"), &format!("{text}\n\n{named}"));
        }
        if let Some(open) = &mut self.agents.open {
            open.files.clear();
        }
        self.window.popups.close_completion();
        self.replace_agent_prompt("", now)
    }

    /// Puts `text` in place of what is in the focused prompt, as one step to
    /// undo.
    pub(super) fn replace_agent_prompt(
        &mut self,
        text: &str,
        now: Instant,
    ) -> Result<(), EditorError> {
        self.seal_focused();
        let len = self.focused_document().rope.len_chars();
        let changes = ChangeSet::from_edits(len, [Edit::replace(0, len, text)])?;
        let end = Selection::point(text.chars().count());
        let tx = Transaction::new(changes).with_selection(end);
        self.apply(self.window.focused, &tx, now)?;
        self.seal_focused();
        Ok(())
    }

    /// Sends the text, shown in the conversation; it starts a turn, or
    /// waits for the end of the one under way. While a plan waits, it is the
    /// no to it that says what to change.
    pub(super) fn tell_agent_text(&mut self, text: &str) {
        self.tell_agent_shown(text, text);
    }

    /// As `tell_agent_text`, the conversation showing `shown` for it.
    pub(super) fn tell_agent_shown(&mut self, text: &str, shown: &str) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let plan = open.plans.waits.clone();
        self.tell_mode_due();
        if let Some(plan) = &plan {
            self.answer_agent(plan, Reply::No(text));
            self.leave_plan();
        }
        let now = self.agents.clock;
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.progress.forget_ended();
        let starts = open.state.rests();
        if starts {
            if let Some(now) = now {
                open.progress.begin(now);
            }
            open.state = State::Working;
            open.writes = Writes::Nothing;
        }
        shown.clone_into(&mut open.asked);
        self.sync_steps_before_change();
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let change = open
            .transcript
            .push(Key::Asked, false, conversation::quoted(shown));
        self.write_conversation(Some(change), Follows::All);
        self.note_agent_prompt(shown);
        if plan.is_some() {
            return;
        }
        self.start_agent();
        if starts {
            let waits = self.save_before_prompt();
            if let Some(open) = &mut self.agents.open {
                open.waits = waits;
            }
        }
        self.tell_agent(glyph_agent::prompt(text));
    }

    /// A question came: it opens when the user is at the conversation and
    /// not typing, else a message says so.
    pub(super) fn agent_asks(&mut self, asked: Asked, text: String, marks: Marks, now: Instant) {
        self.agent_works_on(&asked.call);
        let id = asked.id.clone();
        let plan = matches!(asked.kind, Asks::Plan);
        let asked = Asked {
            lines: text.lines().count(),
            since: Some(now),
            ..asked
        };
        self.with_transcript(|open| {
            open.questions.push_back(asked);
            let key = Key::Question(id);
            let change = open.transcript.push(key.clone(), false, text);
            open.transcript.mark(&key, marks);
            Some(change)
        });
        self.count_agent_wait();
        if self.may_open_question(now) {
            let typing = (self.window.mode == Mode::Insert).then_some(self.window.focused);
            self.open_agent_question(now);
            if let Some(prompt) = typing.filter(|_| plan) {
                self.focus(prompt).ok();
                self.set_mode(Mode::Insert);
            }
        } else if !self.agent_question_is_open() {
            let others = !self.agents.parked.is_empty();
            let asks = if plan {
                "offers a plan"
            } else {
                "asks a question"
            };
            let message = match &self.agents.open {
                Some(open) if others || open.is_aside() => {
                    format!("{} {asks}, agent_next_waiting goes there", open.label())
                }
                _ if plan => format!("{NAME} {asks}, ret in its conversation opens it"),
                _ => format!("{NAME} {asks}, ret in its conversation answers it"),
            };
            self.set_message(message);
        }
    }

    fn may_open_question(&self, now: Instant) -> bool {
        let Some(open) = &self.agents.open else {
            return false;
        };
        let document = self.focused_view().document;
        let window = &self.window;
        open.shows(document)
            && window.panel_focus.is_none()
            && window.prompt.is_none()
            && window.picker.is_none()
            && window.explorer.is_none()
            && window.labels.is_none()
            && window.pending.is_empty()
            && (window.mode != Mode::Insert || self.agent_prompt_is_blank())
            && self
                .agents
                .last_key
                .is_none_or(|last| now.saturating_duration_since(last) >= IDLE)
    }

    fn agent_question_is_open(&self) -> bool {
        self.window
            .prompt
            .as_ref()
            .is_some_and(|prompt| prompt.kind().is_of_agent())
            || self
                .window
                .picker
                .as_ref()
                .is_some_and(|picker| matches!(picker.kind(), PickerKind::AgentChoice { .. }))
    }

    /// Opens the first question without an answer, or whether to trust
    /// the folder.
    pub(super) fn open_agent_question(&mut self, now: Instant) {
        let Some(open) = &self.agents.open else {
            return;
        };
        if open.state == State::Untrusted {
            self.ask_agent_trust(Some(now));
            return;
        }
        let Some(asked) = open.questions.front() else {
            return;
        };
        match asked.kind {
            Asks::Leave => {}
            Asks::Plan => {
                self.show_plan(now);
                return;
            }
            Asks::Choice(_) => {
                let id = asked.id.clone();
                self.open_choice(&id, now);
                return;
            }
        }
        let long = self.lines_above(open, asked);
        let from_now_on = if open.rules.new_in(&asked.offer).is_empty() {
            ""
        } else {
            " a from now on,"
        };
        let question = format!("{}?{long} y yes,{from_now_on} n no, esc later ", asked.deed);
        let kind = PromptKind::AgentQuestion {
            id: asked.id.clone(),
            since: now,
        };
        self.open_prompt(Prompt::new(kind, question));
    }

    /// Says how long the question is when the conversation cannot show it
    /// at once.
    pub(super) fn lines_above(&self, open: &Conversation, asked: &Asked) -> String {
        let height = self
            .views
            .values()
            .filter(|view| view.document == open.document)
            .map(|view| view.height)
            .max()
            .unwrap_or(0);
        if asked.lines > height {
            format!(" {} lines, read them all above;", asked.lines)
        } else {
            String::new()
        }
    }

    /// With `since` the question takes no key right after it opened then.
    pub(super) fn ask_agent_trust(&mut self, since: Option<Instant>) {
        self.agents.trust_since = since;
        let Some(open) = &self.agents.open else {
            return;
        };
        let question = format!(
            "trust {}? y yes, n no ",
            conversation::one_line(&self.root_label(&open.root))
        );
        self.open_prompt(Prompt::new(PromptKind::AgentTrust, question));
    }

    /// The window is seen for the first time: what the agent asks in it takes
    /// no key yet, as when it opens.
    pub fn agent_question_seen(&mut self, now: Instant) {
        self.agents.trust_since = Some(now);
        self.agents.choice_since = Some(now);
        let document = self.focused_view().document;
        if let Some(open) = &mut self.agents.open
            && open.plans.document == Some(document)
        {
            open.plans.seen(now);
        }
        if let Some(prompt) = &mut self.window.prompt
            && let PromptKind::AgentQuestion { id, .. } = prompt.kind()
        {
            let id = id.clone();
            prompt.set_kind(PromptKind::AgentQuestion { id, since: now });
        }
    }

    /// Closes the question whether to trust the folder of the current
    /// conversation in every window that is at it.
    fn close_agent_trust(&mut self) {
        self.window.prompt = None;
        let Some(open) = &self.agents.open else {
            return;
        };
        let views = &self.views;
        let at: Vec<WindowId> = self
            .all_windows()
            .filter(|window| {
                let view = views.get(&window.focused);
                view.is_some_and(|view| open.shows(view.document))
            })
            .map(|window| window.id)
            .collect();
        for window in self.all_windows_mut() {
            if at.contains(&window.id) {
                window
                    .prompt
                    .take_if(|prompt| *prompt.kind() == PromptKind::AgentTrust);
            }
        }
    }

    /// `y` starts the agent, `n` and `esc` close the conversation; other
    /// keys do nothing, nor do any too soon after it was gone to.
    pub(crate) fn agent_trust_key(&mut self, press: &KeyPress, now: Instant) {
        self.follow_agent_focus();
        let open = self.agents.open.as_ref();
        if open.is_none_or(|open| open.state != State::Untrusted) {
            self.window.prompt = None;
            return;
        }
        let since = self.agents.trust_since;
        if since.is_some_and(|since| now.saturating_duration_since(since) < DEAF) {
            self.agents.trust_since = Some(now);
            return;
        }
        match answer_of(press) {
            Some(Answer::Yes) => {
                self.close_agent_trust();
                self.sync_steps_before_change();
                let Some(open) = &mut self.agents.open else {
                    return;
                };
                let root = open.root.clone();
                let cleared = open.transcript.clear();
                self.write_conversation(Some(cleared), Follows::All);
                self.requests
                    .push(Request::Agent(AgentRequest::Trust { root }));
                self.agent_is_trusted();
            }
            Some(Answer::No | Answer::Later) => {
                self.window.prompt = None;
                self.close_agent();
            }
            None => {}
        }
    }

    /// `y` allows, `a` shows the rules offered, `n` asks why not, `esc`
    /// leaves the question open; other keys, and any too soon after it
    /// opened, do nothing.
    pub(crate) fn agent_question_key(
        &mut self,
        press: &KeyPress,
        id: &str,
        since: Instant,
        now: Instant,
    ) {
        self.follow_agent_focus();
        let answer = answer_of(press);
        if answer != Some(Answer::Later) && now.saturating_duration_since(since) < DEAF {
            if let Some(prompt) = &mut self.window.prompt {
                prompt.set_kind(PromptKind::AgentQuestion {
                    id: id.to_owned(),
                    since: now,
                });
            }
            return;
        }
        match answer {
            Some(Answer::Yes) => {
                self.window.prompt = None;
                self.answer_agent(id, Reply::Yes);
                self.open_agent_question(now);
            }
            Some(Answer::No) => {
                let kind = PromptKind::AgentRefusal { id: id.to_owned() };
                self.open_prompt(Prompt::new(kind, "refuse, and say why: "));
            }
            Some(Answer::Later) => self.window.prompt = None,
            None if is_plain(press, 'a') => self.ask_agent_rules(id, now),
            None => {}
        }
    }

    /// The line typed for a no, sent to the agent with it.
    pub(crate) fn accept_agent_refusal(&mut self, id: &str, line: &str, now: Instant) {
        self.follow_agent_focus();
        let why = match line.trim() {
            "" => REFUSED,
            why => why,
        };
        self.answer_agent(id, Reply::No(why));
        self.open_agent_question(now);
    }

    pub(super) fn answer_agent(&mut self, id: &str, reply: Reply<'_>) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let Some(n) = open.questions.iter().position(|asked| asked.id == id) else {
            return;
        };
        let Some(asked) = open.questions.remove(n) else {
            return;
        };
        let plan = matches!(asked.kind, Asks::Plan);
        if plan {
            open.plans.waits = None;
            self.close_choice(id);
        }
        self.close_agent_question(id);
        let (message, said) = match reply {
            Reply::Yes if plan => (
                glyph_agent::allow(&asked.id, &asked.call),
                "\n\nYou accepted it.".to_owned(),
            ),
            Reply::No(why) if plan => (
                glyph_agent::deny(&asked.id, &asked.call, why),
                "\n\nIt was not accepted.".to_owned(),
            ),
            Reply::Yes => (
                glyph_agent::allow(&asked.id, &asked.call),
                "\n\nYou allowed it.".to_owned(),
            ),
            Reply::FromNowOn(rules, keep) => (
                glyph_agent::allow_from_now_on(&asked.id, &asked.call, rules, keep),
                "\n\nYou allowed it from now on.".to_owned(),
            ),
            Reply::No(why) => (
                glyph_agent::deny(&asked.id, &asked.call, why),
                if why == REFUSED {
                    "\n\nYou refused it.".to_owned()
                } else {
                    format!("\n\nYou refused it: {}", conversation::one_line(why))
                },
            ),
        };
        if matches!(asked.kind, Asks::Leave) {
            if let (Some(open), Some(now)) = (&mut self.agents.open, self.agents.clock) {
                if let Reply::No(why) = reply {
                    let why = Some(why).filter(|why| *why != REFUSED);
                    open.progress.refuse(&asked.call, why);
                    open.calls.remove(&asked.call);
                } else {
                    open.progress.allow(&asked.call, now);
                }
            }
            self.fold_question(&asked, &said);
        } else {
            self.with_transcript(|open| open.transcript.extend(&Key::Question(asked.id), &said));
        }
        self.count_agent_wait();
        self.tell_agent(message);
    }

    /// Closes what was opened in any window to answer the question `id`.
    pub(super) fn close_agent_question(&mut self, id: &str) {
        for window in self.all_windows_mut() {
            window.prompt.take_if(|prompt| {
                matches!(
                    prompt.kind(),
                    PromptKind::AgentQuestion { id: of, .. }
                    | PromptKind::AgentRules { id: of, .. }
                    | PromptKind::AgentRefusal { id: of }
                    | PromptKind::AgentAnswer { id: of } if of == id
                )
            });
        }
    }

    /// The agent no longer waits for the answer to `id`.
    pub(super) fn agent_withdraws(&mut self, id: &str) {
        self.withdraw(|asked| asked.id == id);
    }

    pub(super) fn withdraw_questions(&mut self) {
        self.withdraw(|_| true);
    }

    pub(super) fn withdraw_questions_of_turn(&mut self) {
        let open = self.agents.open.as_ref();
        let gone = open.map_or_default(Conversation::questions_of_turn);
        self.withdraw(|asked| gone.contains(&asked.id));
    }

    fn withdraw(&mut self, gone: impl Fn(&Asked) -> bool) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let (withdrawn, kept): (VecDeque<Asked>, VecDeque<Asked>) =
            std::mem::take(&mut open.questions)
                .into_iter()
                .partition(gone);
        open.questions = kept;
        if withdrawn
            .iter()
            .any(|asked| matches!(asked.kind, Asks::Plan))
        {
            open.plans.waits = None;
        }
        for asked in withdrawn {
            let id = &asked.id;
            self.close_choice(id);
            self.close_agent_question(id);
            let said = "\n\nIt was not answered and is no longer asked.";
            if matches!(asked.kind, Asks::Leave) {
                if let Some(open) = &mut self.agents.open {
                    open.progress.withdraw(&asked.call);
                }
                self.fold_question(&asked, said);
            } else {
                self.with_transcript(|open| {
                    let key = Key::Question(asked.id.clone());
                    open.transcript.extend(&key, said)
                });
            }
        }
        self.count_agent_wait();
    }
}

/// What the agent is told to a question or a plan.
#[derive(Debug, Clone, Copy)]
pub(super) enum Reply<'a> {
    Yes,
    /// Yes, and to all these rules allow for as long as told.
    FromNowOn(&'a [Rule], Keep),
    /// The agent reads why.
    No(&'a str),
}

/// Whether the key is `char` alone.
pub(super) fn is_plain(press: &KeyPress, char: char) -> bool {
    std::iter::once(press.key)
        .chain(press.fallback)
        .any(|key| key.code == KeyCode::Char(char) && key.mods.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Yes,
    No,
    Later,
}

pub(super) fn answer_of(press: &KeyPress) -> Option<Answer> {
    std::iter::once(press.key)
        .chain(press.fallback)
        .find_map(|key| match key.code {
            KeyCode::Char('y') if key.mods.is_empty() => Some(Answer::Yes),
            KeyCode::Char('n') if key.mods.is_empty() => Some(Answer::No),
            KeyCode::Esc if key.mods.is_empty() => Some(Answer::Later),
            KeyCode::Char('c') if key.mods == Modifiers::CTRL => Some(Answer::Later),
            _ => None,
        })
}
