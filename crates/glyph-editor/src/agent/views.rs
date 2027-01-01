//! The views of the agent, which other documents do not take: where those
//! open instead, and going to the agent's documents.

use super::{AgentPart, PROMPT_ROWS, Shown};
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::layout::{Axis, Direction};
use crate::mode::Mode;
use crate::view::{View, ViewId};

impl Editor {
    pub(crate) fn is_of_agent(&self, document: DocumentId) -> bool {
        self.part_of_agent(document).is_some()
    }

    fn part_of_agent(&self, document: DocumentId) -> Option<AgentPart> {
        self.documents.get(&document)?.agent
    }

    pub(crate) fn is_plan_of(&self, document: DocumentId, conversation: DocumentId) -> bool {
        self.part_of_agent(document) == Some(AgentPart::Plan(conversation))
    }

    /// What a view left empty shows for the tab: the conversation for a plan
    /// of it.
    pub(crate) fn shown_for(&self, tab: DocumentId) -> DocumentId {
        match self.part_of_agent(tab) {
            Some(AgentPart::Plan(conversation)) => conversation,
            _ => tab,
        }
    }

    fn part_in(&self, view: ViewId) -> Option<AgentPart> {
        self.part_of_agent(self.views.get(&view)?.document)
    }

    /// The view of the active window above a prompt, else the first one on
    /// another document of the agent.
    pub(crate) fn view_of_agent(&self) -> Option<ViewId> {
        if let Some(pair) = self.window.layout.pair() {
            return Some(pair.upper);
        }
        self.window.layout.leaves().into_iter().find(|&view| {
            self.part_in(view)
                .is_some_and(|part| !matches!(part, AgentPart::Prompt(_)))
        })
    }

    /// Where a document that is not the agent's opens from `view`: there,
    /// or for a view of the agent in the one of the active window used last
    /// that is not. `None` when there is none.
    pub(crate) fn view_for_files(&self, view: ViewId) -> Option<ViewId> {
        if self.part_in(view).is_none() {
            return Some(view);
        }
        self.window
            .layout
            .leaves()
            .into_iter()
            .filter(|&view| self.part_in(view).is_none())
            .max_by_key(|view| self.views.get(view).map_or(0, |view| view.focused_at))
    }

    /// Whether a split along `axis` asked for in `from` has room for a
    /// document that is not the agent's; without a view for files the new
    /// one beside the agent's views is the split.
    ///
    /// # Errors
    ///
    /// `NoRoom`.
    pub(crate) fn room_for_files(&self, from: ViewId, axis: Axis) -> Result<(), EditorError> {
        match self.view_for_files(from) {
            Some(view) => self.room(view, axis),
            None => self.room_beside_agent(),
        }
    }

    pub(crate) fn room_beside_agent(&self) -> Result<(), EditorError> {
        let mut views = self.window.layout.leaves().into_iter();
        views.try_for_each(|view| self.room(view, Axis::Vertical))
    }

    /// Before `document` shows in the focused view: when that is one of the
    /// agent's and the document is not, focuses the view for files instead,
    /// in normal mode. Without one it opens left of the agent's views, or
    /// takes the place of the conversation when there is no room. A focused
    /// panel keeps the keys. True when the focus moved on.
    pub(crate) fn leave_agent_for(&mut self, document: DocumentId) -> bool {
        let from = self.window.focused;
        if self.is_of_agent(document) || self.part_in(from).is_none() {
            return false;
        }
        self.leave_agent_mode();
        self.window
            .pending_jump
            .take_if(|pending| pending.view == from);
        let to = if let Some(view) = self.view_for_files(from) {
            view
        } else if self.room_beside_agent().is_ok() {
            self.open_view_for_files(document)
        } else {
            self.give_agents_place()
        };
        self.move_focus(to);
        if self.window.previewing {
            self.window.preview_origin = Some(self.focused_spot());
        }
        true
    }

    /// Normal mode, when the focused view is the agent's: keys meant for
    /// the prompt do nothing elsewhere.
    pub(crate) fn leave_agent_mode(&mut self) {
        let focused = self.window.focused;
        if self.part_in(focused).is_some() && self.window.mode != Mode::Normal {
            self.set_mode(Mode::Normal);
            self.settle_view(focused);
        }
    }

    /// Adds a view of the document along the whole left edge of the window.
    fn open_view_for_files(&mut self, document: DocumentId) -> ViewId {
        let from = self.window.focused;
        let (selection, top) = self.landing(from, document);
        let leaves = self.window.layout.leaves();
        let shown = leaves.iter().filter_map(|view| self.views.get(view));
        let view = View {
            selection,
            top,
            height: shown.map(|view| view.height).max().unwrap_or(0),
            width: self.views.get(&from).map_or(0, |view| view.width / 2),
            ..View::new(document)
        };
        let id = self.insert_view_before(from, view);
        self.window.layout.move_to_edge(id, Direction::Left);
        id
    }

    /// The view a file takes when there is no room beside the agent's: the
    /// focused one, or for a prompt and what is above it the space of both.
    fn give_agents_place(&mut self) -> ViewId {
        let focused = self.window.focused;
        let Some(pair) = self.window.layout.pair_of(focused) else {
            return focused;
        };
        self.remove_lower_view(pair.upper);
        pair.upper
    }

    pub(super) fn shows(&self, view: ViewId, document: DocumentId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|view| view.document == document)
    }

    /// Whether the active window shows the prompt of the conversation, with
    /// it or what took its place above.
    pub(super) fn has_page_of(&self, conversation: DocumentId) -> bool {
        let prompt = self.prompt_of(conversation);
        self.window
            .layout
            .pair()
            .zip(prompt)
            .is_some_and(|(pair, prompt)| self.shows(pair.lower, prompt))
    }

    /// Where the active window shows a conversation or its plan, or, above a
    /// prompt, the usage page: what another conversation takes the place of.
    pub(super) fn place_of_agent(&self) -> Option<ViewId> {
        if let Some(pair) = self.window.layout.pair() {
            return Some(pair.upper);
        }
        self.window.layout.leaves().into_iter().find(|&view| {
            matches!(
                self.part_in(view),
                Some(AgentPart::Conversation | AgentPart::Plan(_))
            )
        })
    }

    /// Whether the active window has room for a conversation with its
    /// prompt, where `show_agent` puts them.
    ///
    /// # Errors
    ///
    /// `NoRoom`.
    pub(super) fn room_for_agent(&self) -> Result<(), EditorError> {
        if self.window.layout.pair().is_some() {
            return Ok(());
        }
        let place = self.place_of_agent().unwrap_or(self.window.focused);
        self.room(place, Axis::Horizontal)
    }

    /// Shows the conversation in the window, in place of another one shown
    /// there, with the prompt below it as one item, where the keys go.
    pub(super) fn show_agent(&mut self) {
        let Some((document, prompt)) = self.agent_documents() else {
            return;
        };
        if let Some(open) = &mut self.agents.open {
            open.shown = Shown::Whole;
        }
        let pair = self.window.layout.pair();
        let place = match pair {
            Some(pair) => Some(pair.upper),
            None => self.view_here(document).or(self.place_of_agent()),
        };
        if let Some(view) = place {
            self.focus(view).ok();
        }
        let upper = self.window.focused;
        if !self.shows(upper, document) {
            self.show_document(document).ok();
            self.go_to_end(upper);
        }
        if let Some(pair) = pair {
            self.focus(pair.lower).ok();
            self.show_document(prompt).ok();
        } else {
            self.open_prompt_below(upper, prompt);
        }
        self.set_mode(Mode::Insert);
        self.settle_view(self.window.focused);
    }

    /// Adds a view of the prompt below `upper`, `PROMPT_ROWS` high where
    /// there is more room, and focuses it.
    fn open_prompt_below(&mut self, upper: ViewId, prompt: DocumentId) {
        let (selection, top) = self.landing(upper, prompt);
        let Some(above) = self.views.get(&upper) else {
            return;
        };
        let height = above.height;
        let view = View {
            selection,
            top,
            height,
            width: above.width,
            jumps: above.jumps.clone(),
            ..View::new(prompt)
        };
        let lower = self.insert_view_paired(upper, view);
        self.focus(lower).ok();
        self.scroll_to_cursor(lower);
        let extra = (height / 2).saturating_sub(PROMPT_ROWS);
        if let Ok(extra @ 1..) = u16::try_from(extra) {
            self.resize_view(Axis::Horizontal, extra, false);
        }
    }

    /// The view above the prompt of the conversation in the active window,
    /// while it shows the conversation or its plan.
    pub(crate) fn view_above_prompt(&self, conversation: DocumentId) -> Option<ViewId> {
        let pair = self.window.layout.pair()?;
        let of_it = match self.part_in(pair.upper)? {
            AgentPart::Conversation => self.shows(pair.upper, conversation),
            AgentPart::Plan(of) => of == conversation,
            AgentPart::Prompt(_) | AgentPart::Usage => false,
        };
        of_it.then_some(pair.upper)
    }

    /// Before the document closes: a plan or the usage page above a prompt
    /// gives its place back to the conversation.
    pub(crate) fn bring_back_conversations(&mut self, document: DocumentId) {
        if !matches!(
            self.part_of_agent(document),
            Some(AgentPart::Plan(_) | AgentPart::Usage)
        ) {
            return;
        }
        self.in_every_window(|editor| {
            let Some(pair) = editor.window.layout.pair() else {
                return;
            };
            if editor.shows(pair.upper, document)
                && let Some(AgentPart::Prompt(conversation)) = editor.part_in(pair.lower)
            {
                let landing = editor.landing(pair.upper, conversation);
                editor.put(pair.upper, conversation, landing);
                editor.go_to_end(pair.upper);
            }
        });
    }

    /// Whether a conversation shown in the active window has its prompt
    /// there, or the prompt there is of another one.
    fn is_shown_whole(&self, document: DocumentId) -> bool {
        self.view_here(document).is_some() && self.window.layout.pair().is_some()
    }

    /// Goes to the tab of the document. A conversation in no view, or in one
    /// without its prompt, is shown with it, where the keys go.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub(crate) fn show_tab(&mut self, document: DocumentId) -> Result<(), EditorError> {
        self.document(document)?;
        let whole = self.is_shown_whole(document);
        match self.conversation_shown_by(document).filter(|_| !whole) {
            Some(conversation) => self.go_to_agent(conversation),
            None => self.go_to_document(document, true),
        }
        Ok(())
    }

    /// Shows the document in the focused view as `show` does, but one of
    /// the agent where it is shown, a conversation and a plan in no view with
    /// the prompt, and a plan or the usage page in the conversation's place.
    pub(crate) fn go_to_document(&mut self, document: DocumentId, push: bool) {
        if self.focused_view().document == document {
            return;
        }
        let previews = self.window.previewing;
        let Some(part) = self.part_of_agent(document) else {
            self.show(document, push);
            return;
        };
        if self.window.mode != Mode::Normal && !matches!(part, AgentPart::Prompt(_)) {
            self.set_mode(Mode::Normal);
            self.settle_view(self.window.focused);
        }
        let conversation = part == AgentPart::Conversation;
        if conversation && !previews && !self.is_shown_whole(document) {
            self.show_conversation(document);
            return;
        }
        if let Some(view) = self.view_here(document) {
            self.move_focus(view);
            self.settle_view(view);
            return;
        }
        match part {
            AgentPart::Prompt(of) => {
                if let Some(id) = self.conversation_shown_by(of) {
                    self.go_to_agent(id);
                    self.set_mode(Mode::Normal);
                    self.settle_view(self.window.focused);
                }
                return;
            }
            AgentPart::Plan(of) if !previews && !self.has_page_of(of) => {
                self.show_conversation(of);
            }
            _ => {}
        }
        if let Some(view) = self.view_of_agent() {
            self.move_focus(view);
        }
        self.show(document, push);
    }

    /// Gives the conversation, if the document is one and was just shown, its
    /// prompt.
    pub(crate) fn complete_conversation(&mut self, document: DocumentId) {
        if !self.is_shown_whole(document) {
            self.show_conversation(document);
        }
    }

    /// Shows the conversation with its prompt and goes to the conversation.
    pub(crate) fn show_conversation(&mut self, document: DocumentId) {
        let Some(conversation) = self.conversation_shown_by(document) else {
            return;
        };
        self.go_to_agent(conversation);
        self.set_mode(Mode::Normal);
        self.settle_view(self.window.focused);
        if let Some(view) = self.view_here(document) {
            self.move_focus(view);
            self.settle_view(view);
        }
    }

    fn conversation_shown_by(&self, document: DocumentId) -> Option<u64> {
        self.agents
            .all()
            .find(|open| open.document == document)
            .map(|open| open.id)
    }
}
