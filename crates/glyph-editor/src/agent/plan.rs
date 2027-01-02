//! The plans the agent offers: each version as a document to read and
//! comment on, and accepting it.

use std::time::Instant;

use glyph_agent::{Mode as AgentMode, Plan};
use glyph_config::KeyCode;
use glyph_core::{ChangeSet, Edit, Rope, diff};

use super::conversation;
use super::look::Marks;
use super::prompt::{DEAF, Reply};
use super::{AgentPart, AgentStatus, Asked, Asks, Conversation, NAME, PLAN_NAME};
use crate::command::Context;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::{Base, ObjectId, Side};
use crate::input::KeyPress;
use crate::mode::Mode;
use crate::view::ViewId;

const NONE_WAITS: &str = "no plan waits for your answer";
const NO_TEXT: &str = "This plan has no text.";
/// What the state a version is compared with is called.
const BEFORE: &str = "the version before";
/// What the agent reads for a plan it replaced before it was answered.
const REPLACED: &str = "A newer plan took the place of this one.";

/// The plans of a conversation.
#[derive(Debug, Default)]
pub(super) struct Plans {
    /// Shows the last version, while it is open.
    pub(super) document: Option<DocumentId>,
    /// The texts since the last plan accepted.
    versions: Vec<Rope>,
    /// The lines of the last version before what comes with it.
    prose: usize,
    /// The question about the last version, until it is answered.
    pub(super) waits: Option<String>,
    accepted: bool,
    /// When it was shown, or last pressed a key too soon.
    since: Option<Instant>,
    /// The user was told that comments on it are not sent.
    warned: bool,
}

impl Plans {
    pub(super) const fn version(&self) -> usize {
        self.versions.len()
    }

    /// The last version is shown at `now`.
    pub(super) const fn seen(&mut self, now: Instant) {
        self.since = Some(now);
    }

    /// The last text.
    pub(super) fn text(&self) -> Option<&Rope> {
        self.versions.last()
    }

    /// The last text and the one before it.
    fn last(&self) -> Option<(&Rope, Option<&Rope>)> {
        let (last, before) = self.versions.split_last()?;
        Some((last, before.last()))
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn show(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().show_plan(now);
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn accept(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().accept_plan_in_view(false, now);
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn accept_in(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().accept_plan_in_view(true, now);
    Ok(())
}

pub(super) fn changes(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().show_plan_changes(now)
}

/// The plan as shown, with one break at its end. What else a yes would
/// allow stands below it, from the line given with the text on.
fn text_of(plan: &Plan) -> (Rope, usize) {
    let mut text = conversation::prose(plan.text.trim_end());
    if text.trim().is_empty() {
        NO_TEXT.clone_into(&mut text);
    }
    let prose = text.split('\n').count();
    for (name, value) in &plan.more {
        text.push_str("\n\nIt comes with ");
        text.push_str(&conversation::one_line(name));
        text.push_str(":\n\n");
        text.push_str(&conversation::verbatim(value));
    }
    text.push('\n');
    (Rope::from_str(&text), prose)
}

/// The change that makes `new` of `old`, line by line.
pub(super) fn line_changes(old: &Rope, new: &Rope) -> Option<ChangeSet> {
    let edits = diff::lines(old, new).into_iter().map(|hunk| {
        let text =
            new.slice(new.line_to_char(hunk.current.start)..new.line_to_char(hunk.current.end));
        Edit::replace(
            old.line_to_char(hunk.base.start),
            old.line_to_char(hunk.base.end),
            text.to_string(),
        )
    });
    ChangeSet::from_edits(old.len_chars(), edits).ok()
}

/// `text` as what a document is compared with.
fn base_of(text: &Rope) -> Option<Base> {
    Some(Base {
        head: Some(Side {
            oid: ObjectId::parse(&"0".repeat(40))?,
            text: Some(text.clone()),
        }),
        index: None,
    })
}

impl Conversation {
    /// Whether the document is one of the conversation's.
    pub(super) fn shows(&self, document: DocumentId) -> bool {
        document == self.document
            || document == self.prompt
            || self.plans.document == Some(document)
    }
}

impl Editor {
    /// The lines of the plan `document` shows before what comes with it.
    pub(crate) fn plan_lines(&self, document: DocumentId) -> Option<usize> {
        self.agents
            .all()
            .find(|open| open.plans.document == Some(document))
            .map(|open| open.plans.prose)
    }

    pub(super) fn plan_status(&self, document: DocumentId) -> Option<AgentStatus> {
        let open = self
            .agents
            .all()
            .find(|open| open.plans.document == Some(document))?;
        let plans = &open.plans;
        let state = if plans.waits.is_some() {
            "waits"
        } else if plans.accepted {
            "accepted"
        } else {
            "not accepted"
        };
        let mut hints = Vec::new();
        if plans.waits.is_some() {
            hints.push("a accept".to_owned());
        }
        match self.agents.comments.unsent() {
            0 => {}
            n => hints.push(format!("s send {n}")),
        }
        if plans.version() > 1 {
            hints.push("d diff".to_owned());
        }
        if plans.waits.is_some() {
            hints.push("A accept in…".to_owned());
        }
        Some(AgentStatus {
            text: format!("Plan · version {} · {state}", plans.version()),
            usage: Vec::new(),
            hints: hints.join(" · "),
        })
    }

    pub(super) fn agent_plan(&mut self, plan: &Plan, now: Instant) {
        let replaced = self
            .agents
            .open
            .as_ref()
            .and_then(|open| open.plans.waits.clone());
        if let Some(id) = replaced {
            self.answer_agent(&id, Reply::No(REPLACED));
        }
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let plans = &mut open.plans;
        if std::mem::take(&mut plans.accepted) {
            plans.versions.clear();
        }
        let (text, prose) = text_of(plan);
        plans.versions.push(text);
        plans.prose = prose;
        plans.waits = Some(plan.id.clone());
        plans.since = Some(now);
        plans.warned = false;
        let text = format!(
            "**{NAME} offers a plan, version {}**\n\n\
             A yes ends the planning and starts the work, whatever the plan says. After a, edits \
             and commands ask as in the mode manual; A lets you pick a mode that asks less.",
            plans.version()
        );
        self.write_plan();
        let asked = Asked::new(&plan.id, &plan.call, "carry out this plan", Asks::Plan);
        self.agent_asks(asked, text, Marks::default(), now);
    }

    /// Brings the plan's document to the last version, compared with the
    /// one before.
    fn write_plan(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let (Some(document), Some((new, before))) = (open.plans.document, open.plans.last()) else {
            return;
        };
        let new = new.clone();
        let base = before.and_then(base_of);
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let old = doc.rope.clone();
        let Some(changes) = line_changes(&old, &new) else {
            debug_assert!(false, "a change outside the plan");
            return;
        };
        if !changes.is_identity() {
            doc.change_generated(&changes);
        }
        debug_assert_eq!(doc.rope, new, "the plan's lines");
        let compared = base.is_some();
        doc.git.set_review(base, BEFORE);
        self.map_spots(document, &changes);
        let shown: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| id)
            .collect();
        for view in self.views.values_mut().filter(|_| !compared) {
            view.changes_shown.remove(&document);
        }
        for id in shown {
            if let Some(window) = self.window_of_view(id) {
                self.in_window(window, |editor| editor.stay(id, &old, &changes));
            }
        }
        self.sync_change_blocks();
    }

    /// The document of the last version, opened unless it is; `None` when
    /// no plan was offered.
    fn plan_document(&mut self) -> Option<DocumentId> {
        let open = self.agents.open.as_ref()?;
        let (id, conversation) = (open.id, open.document);
        let text = open.plans.last()?.0.clone();
        if let Some(document) = open.plans.document {
            return Some(document);
        }
        let document = self.open_document(text.clone(), None);
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.read_only = Some(ReadOnly::Generated);
            doc.generated = Some(PLAN_NAME.to_owned());
            doc.agent = Some(AgentPart::Plan(conversation));
        }
        self.pick_language(document);
        if let Some(open) = &mut self.agents.open {
            open.plans.document = Some(document);
        }
        self.name_agent();
        self.agents.comments.plan_opened(id, document, &text);
        self.write_plan();
        Some(document)
    }

    /// Shows the last version in place of the conversation and goes there.
    pub(super) fn show_plan(&mut self, now: Instant) {
        self.follow_agent_focus();
        let Some(document) = self.plan_document() else {
            self.set_message(format!("{NAME} has offered no plan in this conversation"));
            return;
        };
        let Some((conversation, _)) = self.agent_documents() else {
            return;
        };
        if self.view_here(document).is_none() && !self.has_page_of(conversation) {
            self.show_agent();
        }
        self.set_mode(Mode::Normal);
        let page = self.window.layout.pair().map(|pair| pair.upper);
        if let Some(view) = self.view_here(document).or(page) {
            self.focus(view).ok();
        }
        self.show_document(document).ok();
        if let Some(open) = &mut self.agents.open {
            open.plans.since = Some(now);
        }
    }

    /// The conversation takes its place back from the plan, unless both
    /// show.
    pub(super) fn leave_plan(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let conversation = open.document;
        let shown = open.plans.document.and_then(|plan| self.view_here(plan));
        if let Some(view) = shown
            && self.view_here(conversation).is_none()
        {
            let landing = self.landing(view, conversation);
            self.put(view, conversation, landing);
            self.go_to_end(view);
        }
    }

    /// The fixed keys of a plan; `None` for others.
    pub(super) fn plan_key(
        &mut self,
        press: &KeyPress,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        if self.window.mode != Mode::Normal {
            return None;
        }
        let key = std::iter::once(press.key)
            .chain(press.fallback)
            .find_map(|key| match key.code {
                KeyCode::Char(c @ ('a' | 'A' | 's' | 'd')) if key.mods.is_empty() => Some(c),
                _ => None,
            })?;
        if key == 'd' {
            return Some(self.show_plan_changes(now));
        }
        let plans = &mut self.agents.open.as_mut()?.plans;
        let soon = plans
            .since
            .is_some_and(|since| now.saturating_duration_since(since) < DEAF);
        if soon && plans.waits.is_some() {
            plans.since = Some(now);
        } else if key == 'a' || key == 'A' {
            self.accept_plan(key == 'A', now);
        } else {
            self.send_comments();
        }
        Some(Ok(()))
    }

    /// `accept_plan`, but only of a plan the user is at: another is shown
    /// instead.
    fn accept_plan_in_view(&mut self, unasked: bool, now: Instant) {
        self.follow_agent_focus();
        let waits = self.agents.open.as_ref().and_then(|open| {
            open.plans.waits.as_ref()?;
            Some(open.plans.document)
        });
        match waits {
            Some(document) if document != Some(self.focused_view().document) => {
                self.show_plan(now);
                self.set_message("read the plan, then accept it");
            }
            _ => self.accept_plan(unasked, now),
        }
    }

    /// A yes to the plan that waits: the agent asks before each step from
    /// then on, or with `unasked` the user picks another mode first.
    fn accept_plan(&mut self, unasked: bool, now: Instant) {
        self.follow_agent_focus();
        let Some(open) = &mut self.agents.open else {
            self.set_message("no conversation is open");
            return;
        };
        let Some(id) = open.plans.waits.clone() else {
            self.set_message(NONE_WAITS);
            return;
        };
        let unsent = self.agents.comments.unsent_on_plan(open.id);
        if unsent > 0 && !std::mem::replace(&mut open.plans.warned, true) {
            let comments = match unsent {
                1 => "1 comment on the plan is".to_owned(),
                n => format!("{n} comments on the plan are"),
            };
            self.set_message(format!(
                "{comments} not sent, accept again to go on without"
            ));
            return;
        }
        if unasked {
            self.open_plan_modes(id);
        } else {
            self.say_yes_to_plan(&id, AgentMode::Ask, now);
        }
    }

    /// Accepts the plan `id`, if it still waits. The mode is told first, so
    /// that no other comes between, and `manual` before one that may be
    /// refused.
    pub(super) fn say_yes_to_plan(&mut self, id: &str, mode: AgentMode, now: Instant) {
        let Some(open) = self
            .agents
            .open
            .as_mut()
            .filter(|open| open.plans.waits.as_deref() == Some(id))
        else {
            self.set_message(NONE_WAITS);
            return;
        };
        open.plans.accepted = true;
        self.set_agent_mode(AgentMode::Ask);
        if mode != AgentMode::Ask {
            self.set_agent_mode(mode);
        }
        self.answer_agent(id, Reply::Yes);
        self.leave_plan();
        self.open_agent_question(now);
    }

    /// Shows or hides what changed since the version before.
    fn show_plan_changes(&mut self, now: Instant) -> Result<(), EditorError> {
        self.follow_agent_focus();
        let plan = self
            .agents
            .open
            .as_ref()
            .and_then(|open| open.plans.document);
        if plan != Some(self.focused_view().document) {
            self.show_plan(now);
        }
        match self.agents.open.as_ref().map(|open| open.plans.version()) {
            None | Some(0) => {}
            Some(1) => self.set_message("this is the first version of the plan"),
            Some(_) => {
                self.toggle_changes(self.window.focused)?;
            }
        }
        Ok(())
    }

    /// Closes the plan of the conversation, before the conversation itself
    /// closes.
    pub(super) fn close_plan(&mut self, conversation: DocumentId) {
        let plan = self
            .agents
            .all()
            .find(|open| open.document == conversation)
            .and_then(|open| open.plans.document);
        let Some(plan) = plan else {
            return;
        };
        self.in_every_window(|editor| {
            while let Some(view) = editor.view_here(plan) {
                let landing = editor.landing(view, conversation);
                editor.put(view, conversation, landing);
                editor.go_to_end(view);
            }
        });
        self.remove_document(plan);
    }

    /// The document of a plan closed; the next look at it opens another.
    pub(super) fn plan_closed(&mut self, document: DocumentId) {
        let closed = self
            .agents
            .all()
            .find(|open| open.plans.document == Some(document))
            .map(|open| open.id);
        if let Some(id) = closed {
            self.in_conversation(id, |editor| {
                if let Some(open) = &mut editor.agents.open {
                    open.plans.document = None;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn the_line_changes_make_the_next_version(
            old in "([ab]{0,2}\n){0,6}",
            new in "([ab]{0,2}\n){0,6}",
        ) {
            let (old, new) = (Rope::from_str(&old), Rope::from_str(&new));
            let mut text = old.clone();
            let changes = line_changes(&old, &new);
            prop_assert!(changes.is_some_and(|changes| changes.apply(&mut text).is_ok()));
            prop_assert_eq!(text, new);
        }
    }

    #[test]
    fn a_plan_shows_all_that_comes_with_it() {
        let plan = |text: &str, more: Vec<(String, String)>| {
            let (id, call) = (String::new(), String::new());
            let text = text.to_owned();
            text_of(&Plan {
                id,
                call,
                text,
                more,
            })
        };
        let shown = |text: &str, more: Vec<(String, String)>| plan(text, more).0.to_string();
        let more = vec![("allowed".to_owned(), "[\"ls\"]".to_owned())];
        assert_eq!(plan("1. A\n2. B", more).1, 2);
        assert_eq!(plan("1. A\n2. B", Vec::new()).1, 2);
        assert_eq!(shown("1. A\u{1b}\n\n", Vec::new()), "1. A\\u{1b}\n");
        assert_eq!(shown(" \n", Vec::new()), "This plan has no text.\n");
        assert_eq!(
            shown("1. A", vec![("allowed".to_owned(), "[\"ls\"]".to_owned())]),
            "1. A\n\nIt comes with allowed:\n\n    [\"ls\"]\n"
        );
    }
}
