use std::ops;
use std::sync::Arc;

use super::{Editor, Inlaid};
use crate::agent::AgentPart;
use crate::cursor;
use crate::document::DocumentId;
use crate::error::EditorError;
use crate::lsp::inlays::{Inlay, InlaySource};
use crate::rows::{AFTER_TEXT, Block, BlockSource, Top, ViewRows, VirtualRow, Wrap};
use crate::view::{View, ViewId};
use crate::wrap::Measure;

impl Editor {
    /// Whether views wrap lines wider than their text area; each view
    /// keeps its cursor's line on screen.
    pub fn set_soft_wrap(&mut self, on: bool) {
        if self.settings.soft_wrap() == on {
            return;
        }
        self.settings.set_soft_wrap(on);
        self.rewrap();
    }

    #[must_use]
    pub const fn soft_wrap(&self) -> bool {
        self.settings.soft_wrap()
    }

    /// How text is measured for wrapping, as the binary's fonts lay it
    /// out; a new one rewraps every view.
    pub fn set_measure(&mut self, measure: Measure) {
        self.caches.set_measure(measure);
        if self.settings.soft_wrap() {
            self.rewrap();
        }
    }

    /// Every view's rows again after its wraps changed, its cursor's
    /// line on screen.
    fn rewrap(&mut self) {
        let ids: Vec<ViewId> = self.views.keys().copied().collect();
        for view in ids {
            if let Some(v) = self.views.get_mut(&view) {
                v.left = 0.0;
                v.follow = true;
            }
            self.sync_view_diagnostics(view);
            self.scroll_to_cursor(view);
        }
    }

    /// How `v` wraps its lines, when it does.
    pub(crate) fn wrap_of<'a>(&'a self, v: &'a View) -> Option<Wrap<'a>> {
        let (measure, generation) = self.caches.measure()?;
        let log = self.git_log_document() == Some(v.document);
        let doc = self.documents.get(&v.document)?;
        let wraps = self.settings.soft_wrap() || doc.agent.is_some();
        (wraps && !log && v.text_width > 0.0).then_some(Wrap {
            measure,
            generation,
            width: v
                .paired
                .map_or(v.text_width, |paired| paired.width.min(v.text_width)),
            cache: &v.wraps,
            inlays: &doc.inlays,
        })
    }

    /// The rows `v` shows of its document.
    pub(crate) fn layout_of<'a>(&'a self, v: &'a View) -> Option<ViewRows<'a>> {
        let doc = self.documents.get(&v.document)?;
        let rows = ViewRows::new(&v.rows, doc.rope.slice(..), self.wrap_of(v));
        let rows = match self.block_edges(v) {
            Some(edges) => rows.with_edges(edges),
            None => rows,
        };
        let conversation = (doc.agent == Some(AgentPart::Conversation))
            .then(|| self.transcript_of(v.document))
            .flatten()
            .filter(|transcript| transcript.is_shown_by(&doc.rope));
        let rows = match conversation {
            Some(conversation) => rows.with_conversation(conversation),
            None => rows,
        };
        Some(match self.rendered_of(v) {
            Some(rendered) => {
                let measure = self.caches.measure().map(|(measure, _)| measure);
                rows.with_rendered(rendered, measure)
            }
            None => rows,
        })
    }

    /// The rows the view shows of its document.
    ///
    /// # Errors
    ///
    /// `UnknownView`, `UnknownDocument`.
    pub fn view_rows(&self, view: ViewId) -> Result<ViewRows<'_>, EditorError> {
        let v = self.view(view)?;
        self.layout_of(v)
            .ok_or(EditorError::UnknownDocument(v.document))
    }

    /// Whether the view wraps its lines.
    #[must_use]
    pub fn wraps(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|v| self.wrap_of(v).is_some())
    }

    /// Replaces the blocks `source` gave the view. The first shown row
    /// stays where it was in its block, at the line itself when that
    /// block is gone; a cursor line on screen stays on screen.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn set_blocks(
        &mut self,
        view: ViewId,
        source: BlockSource,
        mut blocks: Vec<Block>,
    ) -> Result<(), EditorError> {
        blocks.sort_by_key(|block| block.line);
        let generation = self.caches.next_blocks_generation();
        let v = self
            .views
            .get(&view)
            .ok_or(EditorError::UnknownView(view))?;
        let Some(doc) = self.documents.get(&v.document) else {
            return Ok(());
        };
        let text = doc.rope.slice(..);
        let shown = self.cursor_line_shown(v);
        let rows = Arc::new(v.rows.with(source, blocks, generation));
        let v = self
            .views
            .get_mut(&view)
            .ok_or(EditorError::UnknownView(view))?;
        let line = v.top.line;
        let old = v.rows.block_len(line, text.len_lines());
        let new = rows.block_len(line, text.len_lines());
        v.top.skip = if v.top.skip >= old {
            new + (v.top.skip - old)
        } else {
            v.top.skip.min(new)
        };
        v.rows = rows;
        let follow = v.follow;
        if shown {
            self.scroll_to_cursor_keeping(view, false);
            if let Some(v) = self.views.get_mut(&view) {
                v.follow = follow;
            }
        }
        Ok(())
    }

    /// As `set_blocks`, a cursor row on screen kept at its height rather
    /// than the first shown row; a view at the start of its text stays
    /// there, so rows above the first line show.
    pub(crate) fn set_blocks_holding_cursor(
        &mut self,
        view: ViewId,
        source: BlockSource,
        blocks: Vec<Block>,
    ) -> Result<(), EditorError> {
        let held = self.held(view);
        self.set_blocks(view, source, blocks)?;
        if let Some(held) = held {
            self.hold(view, held);
        }
        Ok(())
    }

    /// Replaces the rows `source` shows after the text. Nothing scrolls,
    /// but for a view that began in rows now gone.
    pub(crate) fn set_rows_after_text(
        &mut self,
        view: ViewId,
        source: BlockSource,
        rows: Vec<VirtualRow>,
    ) {
        let blocks = if rows.is_empty() {
            Vec::new()
        } else {
            vec![Block {
                line: AFTER_TEXT,
                rows: rows.into(),
            }]
        };
        let generation = self.caches.next_blocks_generation();
        let Some(v) = self.views.get_mut(&view) else {
            return;
        };
        v.rows = Arc::new(v.rows.with(source, blocks, generation));
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let top = self
            .layout_of(v)
            .filter(|layout| v.top.line >= layout.lines())
            .map(|layout| layout.clamp(v.top));
        if let (Some(top), Some(v)) = (top, self.views.get_mut(&view)) {
            v.top = top;
        }
    }

    /// The row of `v`'s primary cursor.
    pub(crate) fn cursor_row(&self, v: &View, layout: &ViewRows<'_>) -> Option<Top> {
        let text = self.documents.get(&v.document)?.rope.slice(..);
        Some(layout.row_of_pos(cursor::cursor_position(text, v.selection.primary())))
    }

    /// The view's blocks of every source, merged per line in line order.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn blocks(&self, view: ViewId) -> Result<&[Block], EditorError> {
        Ok(self.view(view)?.rows.blocks())
    }

    /// Replaces the inlays `source` gave the document. A view's cursor
    /// line on screen stays on screen when the inlays wrap its lines
    /// again.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn set_inlays(
        &mut self,
        document: DocumentId,
        source: InlaySource,
        inlays: Vec<Inlay>,
    ) -> Result<(), EditorError> {
        let views: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, v)| v.document == document)
            .map(|(&id, _)| id)
            .collect();
        let shown: Vec<ViewId> = views
            .iter()
            .copied()
            .filter(|&id| {
                self.views
                    .get(&id)
                    .is_some_and(|v| self.wrap_of(v).is_some() && self.cursor_line_shown(v))
            })
            .collect();
        let doc = self.document_mut(document)?;
        let len = doc.rope.len_chars();
        doc.inlays.set(source, inlays, len);
        for &view in &views {
            self.sync_view_diagnostics(view);
        }
        for view in shown {
            let follow = self.views.get(&view).is_some_and(|v| v.follow);
            self.scroll_to_cursor_keeping(view, false);
            if let Some(v) = self.views.get_mut(&view) {
                v.follow = follow;
            }
        }
        Ok(())
    }

    /// The inlays on `lines` of the view's document in the order they
    /// show, cached per view until the text, the inlays or the lines
    /// change.
    #[must_use]
    pub fn inlays(&self, view: ViewId, lines: ops::Range<usize>) -> Arc<[Inlay]> {
        let Some((document, doc)) = self.views.get(&view).and_then(|view| {
            self.documents
                .get(&view.document)
                .map(|doc| (view.document, doc))
        }) else {
            return Arc::new([]);
        };
        if doc.inlays.is_empty() {
            return Arc::new([]);
        }
        let mut inlaid = self.caches.inlaid().borrow_mut();
        if let Some(last) = inlaid.get(&view)
            && last.document == document
            && last.version == doc.version
            && last.generation == doc.inlays.generation()
            && last.lines == lines
        {
            return Arc::clone(&last.inlays);
        }
        let text = doc.rope.slice(..);
        let count = text.len_lines();
        let char_of = |line: usize| {
            if line >= count {
                text.len_chars() + 1
            } else {
                text.line_to_char(line)
            }
        };
        let (from, to) = (char_of(lines.start), char_of(lines.end));
        let inlays: Arc<[Inlay]> = doc.inlays.between(from, to).into_iter().cloned().collect();
        inlaid.retain(|id, _| self.views.contains_key(id));
        inlaid.insert(
            view,
            Inlaid {
                document,
                version: doc.version,
                generation: doc.inlays.generation(),
                lines,
                inlays: Arc::clone(&inlays),
            },
        );
        inlays
    }

    /// The generation of the inlays of the view's document, raised by
    /// every `set_inlays`; 0 for an unknown view.
    #[must_use]
    pub fn inlays_generation(&self, view: ViewId) -> u64 {
        self.views
            .get(&view)
            .and_then(|v| self.documents.get(&v.document))
            .map_or(0, |doc| doc.inlays.generation())
    }
}
