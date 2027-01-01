use glyph_core::grapheme::{snap_to_grapheme_next, snap_to_grapheme_prev};
use glyph_core::{ChangeSet, RopeSlice, Selection};

use super::{Editor, scroll_off};
use crate::document::{Document, DocumentId};
use crate::error::EditorError;
use crate::layout::{
    Axis, Direction, Layout, LayoutRoom, MIN_SPLIT_COLUMNS, MIN_SPLIT_ROWS, Pair, ViewEdge,
};
use crate::mode::Mode;
use crate::rows::{ROW_UNITS, Top, ViewRows};
use crate::view::{FollowX, View, ViewId};
use crate::{commands, cursor};

impl Editor {
    pub fn views(&self) -> impl Iterator<Item = (ViewId, &View)> {
        self.views.iter().map(|(&id, view)| (id, view))
    }

    /// # Errors
    ///
    /// `UnknownView`.
    pub fn view(&self, id: ViewId) -> Result<&View, EditorError> {
        self.views.get(&id).ok_or(EditorError::UnknownView(id))
    }

    #[must_use]
    pub const fn focused(&self) -> ViewId {
        self.window.focused
    }

    /// How the views share the window.
    #[must_use]
    pub const fn layout(&self) -> &Layout {
        &self.window.layout
    }

    #[must_use]
    pub fn focused_view(&self) -> &View {
        &self.views[&self.window.focused]
    }

    #[must_use]
    pub fn focused_document(&self) -> &Document {
        &self.documents[&self.focused_view().document]
    }

    /// Drops what was drawn or offered for views and documents.
    pub(crate) fn forget_view_caches(&mut self) {
        self.caches.forget();
        self.histories.forget_offered();
    }

    /// The documents the tab bar lists, in open order: every open one
    /// but a document without a path, unmodified and in no view, which
    /// holds nothing to switch to, and a conversation only shown at the
    /// lines it is about.
    #[must_use]
    pub fn tabs(&self) -> Vec<DocumentId> {
        self.documents
            .iter()
            .filter(|&(id, doc)| {
                doc.base_of.is_none()
                    && !doc.is_agent_prompt()
                    && !self.is_aside(*id)
                    && (doc.path().is_some()
                        || doc.is_generated()
                        || doc.is_modified()
                        || self.views.values().any(|view| view.document == *id))
            })
            .map(|(&id, _)| id)
            .collect()
    }

    /// Goes to the tab `count` after (`forward`) or before the focused
    /// view's as `go_to_document` does, wrapping; nothing with one tab or
    /// from a document that has none.
    pub(crate) fn step_tab(&mut self, count: usize, forward: bool) {
        let tabs = self.tabs();
        let current = self.focused_view().document;
        let Some(at) = tabs.iter().position(|&id| id == current) else {
            return;
        };
        let step = count % tabs.len();
        let to = if forward {
            (at + step) % tabs.len()
        } else {
            (at + tabs.len() - step) % tabs.len()
        };
        if to != at {
            self.go_to_document(tabs[to], true);
        }
    }

    /// Maps the selections of the views on the document through
    /// `changes`, applied by `apply_sealed`, and settles them.
    pub(crate) fn map_views(&mut self, document: DocumentId, changes: &ChangeSet) {
        let Some(last) = self
            .documents
            .get(&document)
            .map(|doc| doc.rope.len_lines() - 1)
        else {
            return;
        };
        let ids: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            if let Some(view) = self.views.get_mut(&id) {
                view.selection = view.selection.map(changes);
                view.top = view.top.min_line(last);
                view.expansions = None;
            }
            self.settle_view(id);
        }
        self.scroll_to_cursor(self.window.focused);
    }

    /// Adds a view with a cursor at 0 right of the focused one and
    /// focuses it.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn open_view(&mut self, document: DocumentId) -> Result<ViewId, EditorError> {
        self.document(document)?;
        let id = self.insert_view(View::new(document), Axis::Vertical);
        self.focus(id)?;
        Ok(id)
    }

    /// A new view of the focused document right of (`Vertical`) or below
    /// (`Horizontal`) the focused view, with its selection, top line and
    /// size; it gets focus. Of the agent's page it is one of the upper
    /// part, outside the page.
    ///
    /// # Errors
    ///
    /// `NoRoom` when the focused view's size is known and a half would be
    /// under 2 rows or 10 columns. Nothing changes then.
    pub fn split_view(&mut self, axis: Axis) -> Result<ViewId, EditorError> {
        self.room(self.window.focused, axis)?;
        if let Some(pair) = self.window.layout.pair_of(self.window.focused) {
            if self.window.focused == pair.lower {
                self.leave_agent_mode();
            }
            self.focus(pair.upper)?;
        }
        let old = self.focused_view();
        let view = View {
            markdown: old.markdown.clone(),
            ..old.twin()
        };
        let id = self.insert_view(view, axis);
        self.focus(id)?;
        Ok(id)
    }

    /// Whether `view`, with the other part of its pair, splits along `axis`
    /// into halves big enough to read; a size of 0, not set yet, always
    /// does.
    pub(crate) fn room(&self, view: ViewId, axis: Axis) -> Result<(), EditorError> {
        let parts = self
            .window
            .layout
            .pair_of(view)
            .map_or([view; 2], Pair::views);
        for view in parts.iter().filter_map(|view| self.views.get(view)) {
            let (size, least) = match axis {
                Axis::Horizontal => (view.height, MIN_SPLIT_ROWS),
                Axis::Vertical => (view.width, MIN_SPLIT_COLUMNS),
            };
            if size != 0 && size / 2 < usize::from(least) {
                return Err(EditorError::NoRoom);
            }
        }
        Ok(())
    }

    /// Adds `view` to the views and the layout, next to the focused one.
    fn insert_view(&mut self, view: View, axis: Axis) -> ViewId {
        let id = self.serials.next_view();
        self.views.insert(id, view);
        let split = self.window.layout.split(self.window.focused, id, axis);
        debug_assert!(
            split,
            "focused view {} not in the layout",
            self.window.focused
        );
        id
    }

    /// Adds `view` to the views and the layout, below `at` as one item with
    /// it.
    pub(crate) fn insert_view_paired(&mut self, at: ViewId, view: View) -> ViewId {
        let id = self.serials.next_view();
        self.views.insert(id, view);
        let paired = self.window.layout.pair_below(at, id);
        debug_assert!(paired, "view {at} not alone in the layout");
        id
    }

    /// Adds `view` to the views and the layout, left of `at` in the
    /// active window.
    pub(crate) fn insert_view_before(&mut self, at: ViewId, view: View) -> ViewId {
        let id = self.serials.next_view();
        self.views.insert(id, view);
        let split = self.window.layout.split_before(at, id);
        debug_assert!(split, "view {at} not in the layout");
        id
    }

    /// Removes the view, with the other part of its pair, from the views and
    /// the layout; when one had focus the view taking the space gets it, its
    /// cursors settled into the mode. A pattern prompt's preview of it is
    /// dropped.
    pub(crate) fn remove_view(&mut self, id: ViewId) {
        let pair = self.window.layout.pair_of(id);
        let Some(heir) = self.window.layout.remove(id) else {
            return;
        };
        self.forget_view(id, heir);
        if let Some(pair) = pair {
            let other = if id == pair.upper {
                pair.lower
            } else {
                pair.upper
            };
            self.forget_view(other, heir);
        }
    }

    /// Removes the lower part of the pair `upper` is the other part of,
    /// which gets its space.
    pub(crate) fn remove_lower_view(&mut self, upper: ViewId) {
        if let Some(lower) = self.window.layout.unpair(upper) {
            self.forget_view(lower, upper);
        }
    }

    /// Drops a view that is no longer in the layout; `heir` gets its focus.
    fn forget_view(&mut self, id: ViewId, heir: ViewId) {
        if let Some(view) = self.views.remove(&id)
            && let Some(doc) = self.documents.get_mut(&view.document)
        {
            doc.left = Some((view.selection, view.top.line));
        }
        self.restoring.forget(id);
        if self
            .window
            .preview
            .as_ref()
            .is_some_and(|preview| preview.view == id)
        {
            self.window.preview = None;
        }
        if self
            .window
            .pending_jump
            .as_ref()
            .is_some_and(|pending| pending.view == id)
        {
            self.window.pending_jump = None;
        }
        if id == self.window.focused {
            self.window.focused = heir;
            self.stamp_focus();
            self.settle_view(heir);
            self.window.pending.clear();
        }
    }

    pub(crate) fn stamp_focus(&mut self) {
        let count = self.serials.next_focus();
        if let Some(view) = self.views.get_mut(&self.window.focused) {
            view.focused_at = count;
        }
    }

    /// Closing the focused view focuses the view that takes its space.
    /// The document stays open. The parts of a pair close together.
    ///
    /// # Errors
    ///
    /// `UnknownView`; `LastView` for the only view or pair. Nothing changes
    /// then.
    pub fn close_view(&mut self, id: ViewId) -> Result<(), EditorError> {
        self.view(id)?;
        if self.window_of_view(id) != Some(self.window.id) {
            return Err(EditorError::UnknownView(id));
        }
        if self.window_view_count() == 1 {
            return Err(EditorError::LastView);
        }
        let focused = self.window.focused;
        let pair = self.window.layout.pair_of(id);
        if id == focused || pair.is_some_and(|pair| pair.contains(focused)) {
            self.seal_focused();
            self.leave_agent_mode();
        }
        self.remove_view(id);
        Ok(())
    }

    /// Closes every view but the focused one and the other part of its
    /// pair.
    pub fn close_other_views(&mut self) {
        let focused = self.window.focused;
        let pair = self.window.layout.pair_of(focused);
        let others: Vec<ViewId> = self
            .window
            .layout
            .leaves()
            .into_iter()
            .filter(|&id| id != focused && !pair.is_some_and(|pair| pair.contains(id)))
            .collect();
        for id in others {
            self.remove_view(id);
        }
    }

    /// What the UI lays the views out in from now on; resizing needs it.
    pub fn set_layout_room(&mut self, room: LayoutRoom) {
        self.window.room = room;
    }

    /// Makes the focused view `cells` columns (`Vertical`) or rows
    /// (`Horizontal`) bigger, or smaller, at its neighbour's cost, by the
    /// nearest split or pair along `axis`; nothing without one, before the first
    /// frame or past the least size of a view.
    pub fn resize_view(&mut self, axis: Axis, cells: u16, grow: bool) {
        let units = self.window.room.units(axis, cells);
        let by = if grow { units } else { -units };
        self.window
            .layout
            .resize(self.window.focused, axis, by, &self.window.room);
    }

    /// Gives the views of every split one size; a pair counts as one and
    /// keeps the shares of its parts.
    pub fn equalize_views(&mut self) {
        self.window.layout.equalize();
    }

    /// Moves the focused view, with the other part of its pair, along the
    /// whole edge of the window towards `direction`.
    pub fn move_view_far(&mut self, direction: Direction) {
        self.window
            .layout
            .move_to_edge(self.window.focused, direction);
    }

    /// Moves the line between two views to start at `to`, in the units of
    /// the room last set, as far as the views' least sizes allow. False
    /// when it stayed or is gone.
    pub fn drag_edge(&mut self, edge: ViewEdge, to: i64) -> bool {
        self.window.layout.move_edge(edge, to, &self.window.room)
    }

    /// Seals the history of the document shown in the view losing focus.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn focus(&mut self, id: ViewId) -> Result<(), EditorError> {
        self.view(id)?;
        if self.window.panel_focus.take().is_some() {
            self.window.preview_origin = None;
            self.window.pending.clear();
            self.window.covered.take_if(|covered| covered.is_in(id));
            self.uncover();
        }
        self.move_focus(id);
        Ok(())
    }

    /// Focuses the view, one of the active window; a focused panel keeps
    /// the keys.
    pub(crate) fn move_focus(&mut self, id: ViewId) {
        if id != self.window.focused {
            self.seal_focused();
            self.window.focused = id;
            self.stamp_focus();
            self.window.pending.clear();
        }
    }

    /// Focuses the view next to the focused one towards `direction`: of
    /// those touching it there, the one focused last, else the one
    /// sharing the longest edge with it, the topmost or leftmost on a tie.
    /// Nothing without one.
    pub fn focus_direction(&mut self, direction: Direction) {
        if let Some(panel) = self.window.panel_focus {
            self.panel_direction(panel, direction);
            return;
        }
        let mut best: Option<(ViewId, u64, u32)> = None;
        for (id, overlap) in self
            .window
            .layout
            .candidates(self.window.focused, direction)
        {
            let at = self.views.get(&id).map_or(0, |view| view.focused_at);
            let better = best.is_none_or(|(_, best_at, best_overlap)| {
                at > best_at || (at == best_at && at == 0 && overlap > best_overlap)
            });
            if better {
                best = Some((id, at, overlap));
            }
        }
        if let Some((id, _, _)) = best {
            self.focus(id).ok();
            self.settle_view(id);
        } else if let Some(panel) = self.dock_towards(direction) {
            self.focus_panel(panel);
        }
    }

    /// Focuses the view after the focused one in layout order, wrapping;
    /// from a panel, the last focused view.
    pub fn focus_next(&mut self) {
        if self.window.panel_focus.is_some() {
            self.leave_panel();
            return;
        }
        if let Some(id) = self.window.layout.next(self.window.focused) {
            self.focus(id).ok();
            self.settle_view(id);
        }
    }

    /// A selection change alone; it records nothing in the history.
    ///
    /// # Errors
    ///
    /// `UnknownView`; `SelectionOutOfBounds` if it does not fit the text.
    pub fn set_selection(&mut self, view: ViewId, selection: Selection) -> Result<(), EditorError> {
        let document = self.view(view)?.document;
        let len = self.document(document)?.rope.len_chars();
        if !selection.is_within(len) {
            return Err(EditorError::SelectionOutOfBounds { len });
        }
        if let Some(v) = self.views.get_mut(&view) {
            v.selection = selection;
        }
        self.scroll_to_cursor(view);
        Ok(())
    }

    /// Sets how many lines and text columns the view shows and scrolls it
    /// to its cursor if the lines changed.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn set_view_size(
        &mut self,
        view: ViewId,
        rows: usize,
        columns: usize,
    ) -> Result<(), EditorError> {
        let v = self.view(view)?;
        let along = (v.width != columns || v.height != rows) && self.conversation_goes_along(view);
        let v = self
            .views
            .get_mut(&view)
            .ok_or(EditorError::UnknownView(view))?;
        let resized = v.width != columns;
        if resized {
            v.width = columns;
            v.follow = true;
        }
        if v.height != rows {
            v.height = rows;
            self.scroll_to_cursor(view);
        }
        if resized {
            self.sync_view_diagnostics(view);
            self.sync_step_row(view);
        }
        if along {
            self.keep_at_end(view);
        }
        self.align_diff_splits();
        self.fit_git_log();
        Ok(())
    }

    /// Sets the width of the view's text area in logical pixels, which
    /// lines wrap at; a new width keeps the cursor's line on screen.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn set_view_width(&mut self, view: ViewId, width: f32) -> Result<(), EditorError> {
        let v = self.view(view)?;
        let width = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        if v.text_width.to_bits() == width.to_bits() {
            return Ok(());
        }
        let along = self.conversation_goes_along(view);
        if let Some(v) = self.views.get_mut(&view) {
            v.text_width = width;
        }
        if self.wraps(view) {
            self.sync_view_diagnostics(view);
            self.scroll_to_cursor(view);
            if along {
                self.keep_at_end(view);
            }
            self.align_diff_splits();
        }
        Ok(())
    }

    /// Puts the view's cursors back into the model of the mode.
    pub(crate) fn settle_view(&mut self, id: ViewId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let Some(doc) = self.documents.get(&view.document) else {
            return;
        };
        let snap = match self.window.mode {
            Mode::Normal | Mode::Select => snap_to_grapheme_prev,
            Mode::Insert => snap_to_grapheme_next,
        };
        let settled = commands::settle(doc.rope.slice(..), &view.selection, self.window.mode, snap);
        if let Some(selection) = settled
            && let Some(view) = self.views.get_mut(&id)
        {
            view.selection = selection;
        }
    }

    /// The focused view's ranges fitted to normal mode, for a system
    /// paste that left select mode and pasted nothing.
    pub(super) fn fit_focused(&mut self) {
        if self.window.mode != Mode::Normal {
            return;
        }
        let Some(view) = self.views.get(&self.window.focused) else {
            return;
        };
        let Some(doc) = self.documents.get(&view.document) else {
            return;
        };
        if let Some(selection) = commands::fitted(doc.rope.slice(..), &view.selection)
            && let Some(view) = self.views.get_mut(&self.window.focused)
        {
            view.selection = selection;
        }
    }

    pub(crate) fn seal_focused(&mut self) {
        let document = self.focused_view().document;
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.history.seal();
        }
    }

    pub(crate) fn scroll_to_cursor(&mut self, view: ViewId) {
        self.scroll_to_cursor_keeping(view, true);
    }

    /// As `scroll_to_cursor`; `block` keeps the block above the cursor's
    /// line on screen with it when it fits.
    pub(crate) fn scroll_to_cursor_keeping(&mut self, view: ViewId, block: bool) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(doc) = self.documents.get(&v.document) else {
            return;
        };
        let at = Scroll {
            top: v.top,
            height: v.height,
            block,
        };
        let Some(layout) = self.layout_of(v) else {
            return;
        };
        let top = scrolled_top(doc.rope.slice(..), &v.selection, &layout, at);
        if let Some(v) = self.views.get_mut(&view) {
            v.top = top;
            v.follow = true;
        }
    }

    /// Takes what the UI drew of the view: with the cursor followed since
    /// the last call, moves `left` to it as `FollowX::followed` does. The
    /// wheel and the scrollbar scroll within what it measured. False when
    /// `left` stayed.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn follow_x(&mut self, view: ViewId, measured: FollowX) -> Result<bool, EditorError> {
        let wraps = self.wraps(view);
        let follows = self.follows_beside(view);
        let v = self
            .views
            .get_mut(&view)
            .ok_or(EditorError::UnknownView(view))?;
        v.measured = measured;
        if wraps {
            v.follow = false;
            let moved = v.left != 0.0;
            v.left = 0.0;
            return Ok(moved);
        }
        if !std::mem::take(&mut v.follow) || follows {
            return Ok(false);
        }
        let left = measured.followed(v.left);
        let moved = left.to_bits() != v.left.to_bits();
        v.left = left;
        if moved {
            self.scroll_beside_x(view);
        }
        Ok(moved)
    }

    /// Whether the row of `v`'s primary cursor is on screen.
    pub(crate) fn cursor_line_shown(&self, v: &View) -> bool {
        let Some(doc) = self.documents.get(&v.document) else {
            return false;
        };
        let text = doc.rope.slice(..);
        self.layout_of(v).is_some_and(|layout| {
            let row = layout.row_of_pos(cursor::cursor_position(text, v.selection.primary()));
            let top = layout.clamp(v.top);
            v.height > 0 && top <= row && row <= layout.forward_units(top, v.height * ROW_UNITS)
        })
    }

    /// The first top that shows the end of `v`'s text and, as far as they
    /// fit with a cursor there, the rows after it; `None` without a height.
    pub(crate) fn end_top(&self, v: &View) -> Option<Top> {
        let text = self.documents.get(&v.document)?.rope.slice(..);
        let layout = self.layout_of(v).filter(|_| v.height > 0)?;
        let at = Scroll {
            top: layout.backward_units(layout.last(), v.height * ROW_UNITS),
            height: v.height,
            block: true,
        };
        let end = Selection::point(text.len_chars());
        Some(scrolled_top(text, &end, &layout, at))
    }

    /// Whether `v` is scrolled down to `end_top`.
    pub(crate) fn end_shown(&self, v: &View) -> bool {
        self.end_top(v)
            .zip(self.layout_of(v))
            .is_some_and(|(end, layout)| layout.clamp(v.top) >= end)
    }

    /// Whether the last row of `v`'s text is on screen, whatever is after
    /// it.
    pub(crate) fn text_end_shown(&self, v: &View) -> bool {
        self.layout_of(v).is_some_and(|layout| {
            let end = layout.row_of_pos(layout.text().len_chars());
            let top = layout.clamp(v.top);
            v.height > 0 && end <= layout.forward_units(top, v.height * ROW_UNITS)
        })
    }
}

/// A view's scroll place and height for `scrolled_top`; `block` keeps
/// the block above the cursor's line with it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scroll {
    pub(super) top: Top,
    pub(super) height: usize,
    pub(super) block: bool,
}

/// The top that keeps the primary cursor's row inside `height` rows,
/// counted in units with the gaps between rows, with the scroll-off
/// rows around it, moving as little as it can and
/// not past the last row. With `block`, the rows of the block above the
/// cursor's line and the line's rows above it show too when they fit
/// with it and the scroll-off below.
pub(super) fn scrolled_top(
    text: RopeSlice<'_>,
    selection: &Selection,
    layout: &ViewRows<'_>,
    at: Scroll,
) -> Top {
    let top = layout.clamp(at.top);
    let height = at.height;
    if height == 0 {
        return top;
    }
    let pos = cursor::cursor_position(text, selection.primary());
    let row = layout.row_of_pos(pos);
    let off = scroll_off(height);
    let units = height * ROW_UNITS;
    let mut low = layout.backward(row, off);
    if at.block && layout.units_between(Top::line(row.line), row) + off * ROW_UNITS <= units {
        low = low.min(Top::line(row.line));
    }
    let high = layout.forward(row, off);
    let mut new = top;
    if high > layout.forward_units(new, units) {
        new = layout.backward_units(high, units);
    }
    if low < new {
        new = low;
    }
    new
}
