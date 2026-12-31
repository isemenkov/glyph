//! The views of the agent, which other documents do not take: where those
//! open instead, and going to the agent's documents.

use super::AgentPart;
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

    fn part_in(&self, view: ViewId) -> Option<AgentPart> {
        self.part_of_agent(self.views.get(&view)?.document)
    }

    /// The first view of the active window on a document of the agent other
    /// than a prompt.
    pub(crate) fn view_of_agent(&self) -> Option<ViewId> {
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

    /// Closes the prompt's view; the one that is left for a file.
    fn give_agents_place(&mut self) -> ViewId {
        let focused = self.window.focused;
        let place = match self.part_in(focused) {
            Some(AgentPart::Prompt(_)) => self.view_of_agent().unwrap_or(focused),
            _ => focused,
        };
        for view in self.window.layout.leaves() {
            if view != place && matches!(self.part_in(view), Some(AgentPart::Prompt(_))) {
                self.remove_view(view);
            }
        }
        place
    }

    /// Goes to the tab of the document. A conversation in no view is shown
    /// with its prompt, where the keys go.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub(crate) fn show_tab(&mut self, document: DocumentId) -> Result<(), EditorError> {
        self.document(document)?;
        let hidden = self.view_here(document).is_none();
        match self.conversation_shown_by(document).filter(|_| hidden) {
            Some(conversation) => self.go_to_agent(conversation),
            None => self.go_to_document(document, true),
        }
        Ok(())
    }

    /// Shows the document in the focused view as `show` does, but one of
    /// the agent where it is shown, a conversation in no view with its
    /// prompt, and a plan or the usage page in the conversation's place.
    pub(crate) fn go_to_document(&mut self, document: DocumentId, push: bool) {
        if self.focused_view().document == document {
            return;
        }
        let Some(part) = self.part_of_agent(document) else {
            self.show(document, push);
            return;
        };
        if self.window.mode != Mode::Normal && !matches!(part, AgentPart::Prompt(_)) {
            self.set_mode(Mode::Normal);
            self.settle_view(self.window.focused);
        }
        if let Some(view) = self.view_here(document) {
            self.move_focus(view);
            self.settle_view(view);
            return;
        }
        if part == AgentPart::Conversation && !self.window.previewing {
            self.show_conversation(document);
            return;
        }
        if let Some(view) = self.view_of_agent() {
            self.move_focus(view);
        }
        self.show(document, push);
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
