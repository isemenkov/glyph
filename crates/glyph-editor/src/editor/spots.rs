use std::collections::BTreeMap;
use std::ops;
use std::path::Path;

use glyph_core::{ChangeSet, RopeSlice, Selection, Transaction};

use super::{Editor, PendingJump};
use crate::cursor;
use crate::document::{Document, DocumentId};
use crate::edit::jump::{self, Spot, Where};
use crate::error::EditorError;
use crate::layout::Axis;
use crate::request::Place;
use crate::rows::Top;
use crate::view::{View, ViewId};

impl Editor {
    /// `show_document` at `place`: in a new view split off as `split_from`
    /// does, which gets focus.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`; `NoRoom` for a split. Nothing changes then.
    pub fn show_document_at(&mut self, id: DocumentId, place: Place) -> Result<(), EditorError> {
        self.document(id)?;
        self.show_at(id, place, true)
    }

    pub(super) fn show_at(
        &mut self,
        id: DocumentId,
        place: Place,
        push: bool,
    ) -> Result<(), EditorError> {
        match place {
            Place::Focused => {
                if self.focused_view().document != id {
                    self.show(id, push);
                }
            }
            Place::Split { from, axis } => {
                self.split_from(from, axis, self.is_of_agent(id))?;
                self.show(id, push);
                self.complete_conversation(id);
            }
            Place::Restored => self.fill_restored(id),
            Place::Tab => {}
            Place::Hidden => {
                if let Some(path) = self.documents.get(&id).and_then(|doc| doc.path.clone()) {
                    self.hidden_opened(id, &path, false);
                }
            }
        }
        Ok(())
    }

    /// Splits a new view off `from`, the focused view once that is gone,
    /// and focuses it. For a document that is not the agent's, asked for in
    /// a view of the agent, the view for files is split, or without one the
    /// window (see `split_beside_agent`).
    ///
    /// # Errors
    ///
    /// `NoRoom`. Nothing changes then.
    pub(crate) fn split_from(
        &mut self,
        from: ViewId,
        axis: Axis,
        of_agent: bool,
    ) -> Result<(), EditorError> {
        let from = if self.views.contains_key(&from) {
            from
        } else {
            self.window.focused
        };
        if of_agent {
            self.room(from, axis)?;
            self.focus(from)?;
            return self.split_view(axis).map(drop);
        }
        self.room_for_files(from, axis)?;
        self.leave_agent_mode();
        let Some(view) = self.view_for_files(from) else {
            return self.split_beside_agent(from, axis);
        };
        self.focus(view)?;
        self.split_view(axis).map(drop)
    }

    /// Shows an open document in the focused view where it was left, as
    /// `open_file` does. Nothing when it is shown there already.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn show_document(&mut self, id: DocumentId) -> Result<(), EditorError> {
        self.document(id)?;
        if self.focused_view().document != id {
            self.show(id, true);
        }
        Ok(())
    }

    /// Turns the spots on the document into spots on `path` at their
    /// line and column in `text`; without a path they go.
    pub(super) fn close_spots(&mut self, id: DocumentId, path: Option<&Path>, text: RopeSlice<'_>) {
        self.comments_closed(id, path);
        for view in self.views.values_mut() {
            view.jumps.retain_map(|spot| spot.close(id, path, text));
        }
        self.histories
            .marks_mut()
            .retain_map(|spot| spot.close(id, path, text));
        let before = self.locations.places.len();
        let mut touched = false;
        self.locations.places = std::mem::take(&mut self.locations.places)
            .into_iter()
            .filter_map(|mut place| {
                touched |= place.spot.at == Where::Open(id);
                place.spot = place.spot.close(id, path, text)?;
                Some(place)
            })
            .collect();
        if touched || self.locations.places.len() != before {
            self.locations.current = None;
            self.locations.touched();
        }
    }

    /// Points the spots on the document's path at it again.
    pub(super) fn reopen_spots(&mut self, id: DocumentId) {
        self.comments_opened(id);
        let Self {
            documents,
            views,
            histories,
            locations,
            ..
        } = self;
        let Some(doc) = documents.get(&id) else {
            return;
        };
        let Some(path) = doc.path() else {
            return;
        };
        let text = doc.rope.slice(..);
        let spots = views
            .values_mut()
            .flat_map(|view| view.jumps.spots_mut())
            .chain(histories.marks_mut().spots_mut())
            .chain(locations.spots_mut());
        for spot in spots {
            spot.reopen(path, id, text);
        }
        locations.touched();
        self.serials.next_diagnostics();
    }

    /// Moves the spots on the document through `changes` to its text.
    pub(crate) fn map_spots(&mut self, document: DocumentId, changes: &ChangeSet) {
        if changes.is_identity() {
            return;
        }
        self.map_inserting(document, changes);
        self.map_comments(document, changes);
        if let Some((selection, _)) = self
            .documents
            .get_mut(&document)
            .and_then(|doc| doc.left.as_mut())
        {
            *selection = selection.map(changes);
        }
        let spots = self
            .views
            .values_mut()
            .flat_map(|view| view.jumps.spots_mut())
            .chain(self.histories.marks_mut().spots_mut());
        for spot in spots {
            spot.map(document, changes);
        }
        let mut touched = false;
        for spot in self.locations.spots_mut() {
            touched |= spot.at == Where::Open(document);
            spot.map(document, changes);
        }
        if touched {
            self.locations.touched();
        }
    }

    /// The focused view's document and selection.
    pub(crate) fn focused_spot(&self) -> Spot {
        let view = self.focused_view();
        Spot {
            at: Where::Open(view.document),
            selection: view.selection.clone(),
        }
    }

    /// Adds the view's present spot to its jump list.
    pub(crate) fn push_jump(&mut self, view: ViewId) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let spot = Spot {
            at: Where::Open(v.document),
            selection: v.selection.clone(),
        };
        self.push_spot(view, spot);
    }

    pub(crate) fn push_spot(&mut self, view: ViewId, spot: Spot) {
        let Self {
            views, documents, ..
        } = self;
        if let Some(v) = views.get_mut(&view) {
            v.jumps.push(spot, |a, b| same_place(documents, a, b));
        }
    }

    /// The spot `count` back in the view's jump list, which moves there.
    pub(crate) fn jump_back(&mut self, view: ViewId, count: usize) -> Option<Spot> {
        let Self {
            views, documents, ..
        } = self;
        let v = views.get_mut(&view)?;
        let present = Spot {
            at: Where::Open(v.document),
            selection: v.selection.clone(),
        };
        v.jumps
            .back(present, count, |a, b| same_place(documents, a, b))
    }

    /// The spot `count` forward in the view's jump list, which moves there.
    pub(crate) fn jump_ahead(&mut self, view: ViewId, count: usize) -> Option<Spot> {
        let Self {
            views, documents, ..
        } = self;
        let v = views.get_mut(&view)?;
        let present = Spot {
            at: Where::Open(v.document),
            selection: v.selection.clone(),
        };
        v.jumps
            .forward(&present, count, |a, b| same_place(documents, a, b))
    }

    /// `show` without a jump, unless the focused view shows it already.
    pub(crate) fn show_restored(&mut self, id: DocumentId) {
        if self.focused_view().document != id {
            self.show(id, false);
        }
    }

    /// Shows the spot in the focused view, or where `go_to_document` does,
    /// without adding to its jump list. A spot in a closed document opens
    /// it; the selection lands once it is shown from this view.
    ///
    /// # Errors
    ///
    /// As `open_path`; opening the file may still fail in the binary,
    /// which leaves the view as it is.
    pub(crate) fn go_to_spot(&mut self, spot: Spot) -> Result<(), EditorError> {
        let id = match &spot.at {
            Where::Open(id) if self.documents.contains_key(id) => *id,
            Where::Open(_) => return Ok(()),
            Where::Closed { path, line, .. } => {
                if let Some(id) = self.document_at(path) {
                    id
                } else {
                    let line = (spot.selection == Selection::point(0)).then_some(*line);
                    let path = path.clone();
                    if !self.restoring.contains(&path) {
                        self.open_path(path.clone(), Place::Focused)?;
                    }
                    self.window.pending_jump = Some(PendingJump {
                        view: self.window.focused,
                        path,
                        selection: spot.selection,
                        line,
                    });
                    return Ok(());
                }
            }
        };
        self.go_to_document(id, false);
        self.land_spot(self.window.focused, &spot.selection);
        Ok(())
    }

    /// Gives the view `selection` fitted to its text and the mode.
    pub(crate) fn land_spot(&mut self, view: ViewId, selection: &Selection) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(doc) = self.documents.get(&v.document) else {
            return;
        };
        let fitted = jump::fit(doc.rope.slice(..), selection, self.window.mode);
        if let Some(v) = self.views.get_mut(&view) {
            v.selection = fitted;
        }
        self.scroll_to_cursor(view);
        self.conversation_placed(view);
    }

    /// Shows the document in the focused view, or in the one for files (see
    /// `leave_agent_for`), where it was left (see `landing`); with `push`,
    /// or in the view for files, the place left joins the view's jump list
    /// first. The document shown before stays open unless it has no path,
    /// is unmodified and no other view shows it.
    pub(crate) fn show(&mut self, id: DocumentId, push: bool) {
        if !self.window.previewing {
            self.window.covered = None;
            self.window
                .preview_document
                .take_if(|preview| *preview == id);
        }
        let moved = self.leave_agent_for(id);
        let push = push || moved && !self.window.previewing;
        self.seal_focused();
        self.restoring.forget(self.window.focused);
        if let Some(doc) = self.documents.get_mut(&id) {
            doc.shown = self.serials.next_shown();
        }
        let focused = self.window.focused;
        let left = self.focused_spot();
        let landing = self.landing(focused, id);
        if push && (left.at != Where::Open(id) || left.selection != landing.0) {
            self.push_spot(focused, left);
        }
        if self
            .window
            .pending_jump
            .as_ref()
            .is_some_and(|pending| pending.view == focused)
        {
            self.window.pending_jump = None;
        }
        let previous = self.focused_view().document;
        self.put(focused, id, landing);
        self.window.pending.clear();
        let shown = self.views.values().any(|view| view.document == previous);
        if !shown
            && self.documents.get(&previous).is_some_and(|doc| {
                doc.path().is_none() && !doc.is_modified() && !doc.is_generated()
            })
        {
            self.remove_document(previous);
        }
        self.settle_view(focused);
        self.scroll_to_cursor(focused);
    }

    /// Where `id` opens in `view`: where the view is when it shows `id`
    /// already, else where the document was left, clamped to its text,
    /// else at 0.
    pub(crate) fn landing(&self, view: ViewId, id: DocumentId) -> (Selection, Top) {
        if let Some(v) = self.views.get(&view)
            && v.document == id
        {
            return (v.selection.clone(), v.top);
        }
        self.documents
            .get(&id)
            .and_then(|doc| {
                let (selection, top) = doc.left.as_ref()?;
                let text = doc.rope.slice(..);
                let top = (*top).min(text.len_lines().saturating_sub(1));
                Some((jump::clamp(text, selection), Top::line(top)))
            })
            .unwrap_or((Selection::point(0), Top::default()))
    }

    /// Shows `id` in `view` at `landing`, keeping the view's size, focus
    /// stamp, jump list and the documents it shows changes for; the
    /// document left keeps the view's place.
    pub(crate) fn put(&mut self, view: ViewId, id: DocumentId, (selection, top): (Selection, Top)) {
        let Some(v) = self.views.get_mut(&view) else {
            return;
        };
        let next = View {
            height: v.height,
            width: v.width,
            focused_at: v.focused_at,
            jumps: std::mem::take(&mut v.jumps),
            changes_shown: std::mem::take(&mut v.changes_shown),
            markdown: std::mem::take(&mut v.markdown),
            selection,
            top,
            ..View::new(id)
        };
        let replaced = std::mem::replace(v, next);
        if replaced.document != id
            && let Some(doc) = self.documents.get_mut(&replaced.document)
        {
            doc.left = Some((replaced.selection, replaced.top.line));
        }
    }

    /// The marks on `document` whose primary cursor is on a line of
    /// `lines`, one per line in line order, `a`–`z` before `A`–`Z`.
    #[must_use]
    pub fn marks_on(&self, document: DocumentId, lines: ops::Range<usize>) -> Vec<(usize, char)> {
        let Some(doc) = self.documents.get(&document) else {
            return Vec::new();
        };
        let text = doc.rope.slice(..);
        let mut out: Vec<(usize, char)> = self
            .histories
            .marks()
            .iter()
            .filter(|(_, spot)| spot.at == Where::Open(document))
            .map(|(name, spot)| {
                let pos = cursor::cursor_position(text, spot.selection.primary());
                (text.char_to_line(pos.min(text.len_chars())), name)
            })
            .filter(|(line, _)| lines.contains(line))
            .collect();
        out.sort_by_key(|&(line, _)| line);
        out.dedup_by_key(|&mut (line, _)| line);
        out
    }

    pub(super) fn land_step(
        &mut self,
        view: ViewId,
        document: DocumentId,
        tx: Option<Transaction>,
    ) -> bool {
        let Some(tx) = tx else {
            return false;
        };
        self.snippet_undone(document);
        self.close_popups();
        for v in self.views.values_mut().filter(|v| v.document == document) {
            v.move_run = None;
        }
        let after = tx
            .selection()
            .cloned()
            .unwrap_or_else(|| self.views[&view].selection.map(tx.changes()));
        self.land(view, document, tx.changes(), after);
        true
    }

    /// After `changes` went into the document's rope: gives `view` its
    /// selection and scrolls it to its cursor, maps the other views on the
    /// document and keeps their top line, raises the version.
    pub(crate) fn land(
        &mut self,
        view: ViewId,
        document: DocumentId,
        changes: &ChangeSet,
        after: Selection,
    ) {
        self.snippet_land(view, document, changes);
        self.popups_land(view, document, changes);
        let last = self
            .documents
            .get(&document)
            .map_or(0, |doc| doc.rope.len_lines() - 1);
        for (&id, v) in &mut self.views {
            if v.document != document {
                continue;
            }
            v.expansions = None;
            if id != view {
                v.selection = v.selection.map(changes);
                v.top = v.top.min_line(last);
            }
        }
        if let Some(v) = self.views.get_mut(&view) {
            v.selection = after;
        }
        self.map_spots(document, changes);
        self.scroll_to_cursor(view);
        if !changes.is_identity()
            && let Some(doc) = self.documents.get_mut(&document)
        {
            let version = doc.version;
            doc.version += 1;
            let windows = std::iter::once(&mut self.window).chain(self.parked.values_mut());
            for window in windows {
                if let Some(hits) = window
                    .hits
                    .as_mut()
                    .filter(|hits| hits.document == document && hits.version == version)
                {
                    hits.push(changes);
                    hits.version = version + 1;
                    hits.provisional = true;
                    hits.serial = self.serials.next_hits();
                }
            }
        }
    }
}

/// Whether two spots are on the same document with their primary
/// cursors on the same line.
fn same_place(documents: &BTreeMap<DocumentId, Document>, a: &Spot, b: &Spot) -> bool {
    let line = |spot: &Spot| match &spot.at {
        Where::Open(id) => documents.get(id).map(|doc| {
            let text = doc.rope.slice(..);
            cursor::line_of(
                text,
                cursor::cursor_position(text, spot.selection.primary()),
            )
        }),
        Where::Closed { line, .. } => Some(*line),
    };
    let same_document = match (&a.at, &b.at) {
        (Where::Open(x), Where::Open(y)) => x == y,
        (Where::Closed { path: x, .. }, Where::Closed { path: y, .. }) => x == y,
        _ => false,
    };
    same_document && line(a) == line(b)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn closed(path: &str, line: usize, column: usize) -> Spot {
        Spot {
            at: Where::Closed {
                path: PathBuf::from(path),
                line,
                column,
            },
            selection: Selection::point(column),
        }
    }

    #[test]
    fn spots_in_one_closed_file_are_one_place_on_one_line() {
        let same = |b: &Spot| same_place(&BTreeMap::new(), &closed("/a", 2, 0), b);
        assert!(same(&closed("/a", 2, 5)));
        assert!(!same(&closed("/a", 3, 0)));
        assert!(!same(&closed("/b", 2, 0)));
    }

    #[test]
    fn a_spot_in_a_document_that_is_gone_is_not_gone_to() {
        let mut editor = Editor::new();
        let shown = editor.focused_view().document;
        let gone = editor.open_document(glyph_core::Rope::from_str("abc"), None);
        assert_eq!(editor.close_document(gone), Ok(()));
        let spot = Spot {
            at: Where::Open(gone),
            selection: Selection::point(2),
        };
        assert_eq!(editor.go_to_spot(spot), Ok(()));
        assert_eq!(editor.focused_view().document, shown);
    }
}
