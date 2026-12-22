use crate::document::DocumentId;
use crate::picker::PickerId;
use crate::view::ViewId;
use crate::window::WindowId;

/// The editor's counters: each only increases, and a value given out is
/// never given again, so a late answer for something gone matches nothing.
#[derive(Debug)]
pub(crate) struct Serials {
    /// Raised for each find-all asked.
    generation: u64,
    hits_serial: u64,
    /// The sequence number of the last `LspRequest::DocumentColors`.
    colors_serial: u64,
    /// The sequence number of the last `LspRequest::SemanticTokens`.
    semantic_serial: u64,
    /// The sequence number of the last `LspRequest::InlayHints`.
    hints_serial: u64,
    /// The sequence number of the last `LspRequest::CodeLenses`.
    lenses_serial: u64,
    /// Raised whenever a document's diagnostics or the open documents
    /// change, for the Problems panel.
    diagnostics_serial: u64,
    /// The last popup request asked, counted over every window.
    popup_seq: u64,
    /// Raised each time a view gets focus.
    focus_count: u64,
    /// Given to the document shown next, so the buffer picker lists the
    /// most recently shown first.
    next_shown: u64,
    next_document: u32,
    next_view: u32,
    next_window: u32,
    next_picker: u64,
}

impl Default for Serials {
    fn default() -> Self {
        Self {
            generation: 0,
            hits_serial: 0,
            colors_serial: 0,
            semantic_serial: 0,
            hints_serial: 0,
            lenses_serial: 0,
            diagnostics_serial: 0,
            popup_seq: 0,
            focus_count: 1,
            next_shown: 1,
            next_document: 1,
            next_view: 1,
            next_window: 1,
            next_picker: 1,
        }
    }
}

impl Serials {
    pub(crate) const fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    pub(crate) const fn next_hits(&mut self) -> u64 {
        self.hits_serial += 1;
        self.hits_serial
    }

    pub(crate) const fn next_colors(&mut self) -> u64 {
        self.colors_serial += 1;
        self.colors_serial
    }

    pub(crate) const fn next_hints(&mut self) -> u64 {
        self.hints_serial += 1;
        self.hints_serial
    }

    pub(crate) const fn next_lenses(&mut self) -> u64 {
        self.lenses_serial += 1;
        self.lenses_serial
    }

    pub(crate) const fn next_semantic(&mut self) -> u64 {
        self.semantic_serial += 1;
        self.semantic_serial
    }

    pub(crate) const fn diagnostics(&self) -> u64 {
        self.diagnostics_serial
    }

    pub(crate) const fn next_diagnostics(&mut self) -> u64 {
        self.diagnostics_serial += 1;
        self.diagnostics_serial
    }

    pub(crate) const fn next_popup(&mut self) -> u64 {
        self.popup_seq += 1;
        self.popup_seq
    }

    pub(crate) const fn next_focus(&mut self) -> u64 {
        self.focus_count += 1;
        self.focus_count
    }

    pub(crate) const fn next_shown(&mut self) -> u64 {
        let shown = self.next_shown;
        self.next_shown += 1;
        shown
    }

    pub(crate) const fn next_document(&mut self) -> DocumentId {
        let id = DocumentId(self.next_document);
        self.next_document += 1;
        id
    }

    pub(crate) const fn next_view(&mut self) -> ViewId {
        let id = ViewId(self.next_view);
        self.next_view += 1;
        id
    }

    /// The id `next_view` gives next, for ids handed out before they are
    /// known to be kept; `skip_views_to` then marks them taken.
    pub(crate) const fn peek_view(&self) -> u32 {
        self.next_view
    }

    pub(crate) fn skip_views_to(&mut self, next: u32) {
        self.next_view = self.next_view.max(next);
    }

    pub(crate) const fn next_window(&mut self) -> WindowId {
        let id = WindowId(self.next_window);
        self.next_window += 1;
        id
    }

    pub(crate) const fn next_picker(&mut self) -> PickerId {
        let id = PickerId(self.next_picker);
        self.next_picker += 1;
        id
    }
}
