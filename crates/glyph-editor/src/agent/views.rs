//! The views of the agent, which other documents do not take: where those
//! open instead, and going to the agent's documents.

use glyph_core::Selection;

use super::{AgentPart, PROMPT_ROWS, Shown};
use crate::document::DocumentId;
use crate::edit::jump::{Spot, Where};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::layout::{Axis, Direction, Pair};
use crate::mode::Mode;
use crate::rows::Top;
use crate::view::{View, ViewId};

/// The views of the agent a panel's preview took the place of, until a
/// place is chosen there or the panel is left.
#[derive(Debug)]
pub(crate) struct Covered {
    /// The view the preview shows in, the upper one before.
    view: ViewId,
    upper: Left,
    lower: Option<(Left, Pair)>,
    /// Whether the lower one had the keys.
    from_lower: bool,
}

/// A view as it was, and the version of its text then.
#[derive(Debug)]
struct Left {
    view: View,
    version: u64,
}

impl Covered {
    pub(crate) fn is_in(&self, view: ViewId) -> bool {
        self.view == view
    }
}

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
    /// document that is not the agent's.
    ///
    /// # Errors
    ///
    /// `NoRoom`.
    pub(crate) fn room_for_files(&self, from: ViewId, axis: Axis) -> Result<(), EditorError> {
        match self.view_for_files(from) {
            Some(view) => self.room(view, axis),
            None => self.room_beside_agent(axis),
        }
    }

    /// Whether `split_beside_agent` has room.
    ///
    /// # Errors
    ///
    /// `NoRoom`.
    pub(crate) fn room_beside_agent(&self, axis: Axis) -> Result<(), EditorError> {
        let mut views = self.window.layout.leaves().into_iter();
        views.try_for_each(|view| self.room(view, axis))
    }

    /// Before `document` shows in the focused view: when that is one of the
    /// agent's and the document is not, focuses the view for files instead,
    /// in normal mode. Without one the document takes the place of the
    /// focused view, with the other part of its pair: only a command that
    /// splits splits the window. A focused panel keeps the keys. True when
    /// it was one of the agent's.
    pub(crate) fn leave_agent_for(&mut self, document: DocumentId) -> bool {
        let from = self.window.focused;
        if self.is_of_agent(document) || self.part_in(from).is_none() {
            return false;
        }
        self.leave_agent_mode();
        self.window
            .pending_jump
            .take_if(|pending| pending.view == from);
        let to = match self.view_for_files(from) {
            Some(view) => view,
            None => self.give_agents_place(),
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

    /// Adds a view along the whole left (`Vertical`) or upper edge of the
    /// window and focuses it, for a document asked for in a split from
    /// `from`, a view of the agent, without a view for files. Until that
    /// shows it is another view of what `from` or the part above it shows.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub(crate) fn split_beside_agent(
        &mut self,
        from: ViewId,
        axis: Axis,
    ) -> Result<(), EditorError> {
        let pair = self.window.layout.pair_of(from);
        let mut view = self.view(pair.map_or(from, |pair| pair.upper))?.twin();
        let edge = match axis {
            Axis::Vertical => {
                view.width /= 2;
                Direction::Left
            }
            Axis::Horizontal => {
                view.height /= 2;
                Direction::Up
            }
        };
        let id = self.insert_view_before(from, view);
        self.window.layout.move_to_edge(id, edge);
        self.focus(id)
    }

    /// The view a file takes without one for files: the focused one, or for
    /// a prompt and what is above it the space of both.
    fn give_agents_place(&mut self) -> ViewId {
        let focused = self.window.focused;
        let pair = self.window.layout.pair_of(focused);
        let view = pair.map_or(focused, |pair| pair.upper);
        if self.window.previewing {
            self.window.covered = self.left_as_it_is(view).map(|upper| Covered {
                view,
                upper,
                lower: pair.and_then(|pair| Some((self.left_as_it_is(pair.lower)?, pair))),
                from_lower: focused != view,
            });
        }
        if pair.is_some() {
            self.remove_lower_view(view);
        }
        view
    }

    fn left_as_it_is(&self, view: ViewId) -> Option<Left> {
        let view = self.views.get(&view)?;
        Some(Left {
            version: self.documents.get(&view.document)?.version(),
            view: View {
                markdown: view.markdown.clone(),
                ..view.twin()
            },
        })
    }

    /// Whether the spot is in an open document of the agent.
    pub(crate) fn is_agents_spot(&self, spot: &Spot) -> bool {
        matches!(spot.at, Where::Open(id) if self.is_of_agent(id))
    }

    /// Brings back the views of the agent a preview took the place of, as
    /// they were, when that still shows there; a file opened only for the
    /// preview closes.
    pub(crate) fn uncover(&mut self) {
        let Some(covered) = self.window.covered.take() else {
            return;
        };
        let Covered {
            view,
            upper,
            lower,
            from_lower,
        } = covered;
        let gone = !self.window.layout.contains(view) || self.part_in(view).is_some();
        if gone || !self.documents.contains_key(&upper.view.document) {
            return;
        }
        let (document, height, goes_along) = (
            upper.view.document,
            upper.view.height,
            upper.view.goes_along,
        );
        let landing = self.landing_as_left(view, &upper);
        self.put(view, document, landing);
        if let Some(back) = self.views.get_mut(&view) {
            back.height = height;
            back.goes_along = goes_along;
        }
        self.settle_view(view);
        if goes_along && self.is_conversation(view) && !self.end_is_in_sight(view) {
            self.go_to_end(view);
        }
        let lower = lower.filter(|(left, _)| {
            self.documents.contains_key(&left.view.document) && self.window.layout.pair().is_none()
        });
        if let Some((left, pair)) = lower {
            let (selection, top) = self.landing_as_left(view, &left);
            let back = View {
                selection,
                top,
                ..left.view
            };
            let id = self.insert_view_paired(view, back);
            self.window.layout.share_as(id, pair);
            self.settle_view(id);
            if from_lower && self.window.focused == view {
                self.move_focus(id);
            }
        }
        if let Some(preview) = self.window.preview_document
            && !self.views.values().any(|view| view.document == preview)
        {
            self.close_buffer_of(preview, false).ok();
        }
    }

    /// The place a view left had, while its text is the same, else where
    /// its document was left.
    fn landing_as_left(&self, view: ViewId, left: &Left) -> (Selection, Top) {
        let document = left.view.document;
        let same = self
            .documents
            .get(&document)
            .is_some_and(|doc| doc.version() == left.version);
        if same {
            (left.view.selection.clone(), left.view.top)
        } else {
            self.landing(view, document)
        }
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
    /// prompt, a page: what another conversation takes the place of.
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
    /// there, with the prompt below it as one item, where the keys go, in
    /// normal mode.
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
        self.set_mode(Mode::Normal);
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
            AgentPart::Prompt(_) | AgentPart::Usage | AgentPart::Board => false,
        };
        of_it.then_some(pair.upper)
    }

    /// Before the document closes: a plan or a page above a prompt gives its
    /// place back to the conversation.
    pub(crate) fn bring_back_conversations(&mut self, document: DocumentId) {
        if !matches!(
            self.part_of_agent(document),
            Some(AgentPart::Plan(_) | AgentPart::Usage | AgentPart::Board)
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
    /// the prompt, and a plan or a page in the conversation's place.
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
