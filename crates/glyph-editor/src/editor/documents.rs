use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_core::position::Encoding as PositionEncoding;
use glyph_core::{ChangeSet, Revision, Rope, Selection, Transaction};

use super::{Editor, PendingJump};
use crate::document::{Document, DocumentId, Encoding, FileText, ReadOnly, detect_line_ending};
use crate::edit::indent::IndentUnit;
use crate::error::EditorError;
use crate::request::{FileRequest, LspRequest, Place, Request};
use crate::rows::Top;
use crate::sync::Synced;
use crate::undo_file::UndoSnapshot;
use crate::view::ViewId;

impl Editor {
    pub fn documents(&self) -> impl Iterator<Item = (DocumentId, &Document)> {
        self.documents.iter().map(|(&id, doc)| (id, doc))
    }

    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn document(&self, id: DocumentId) -> Result<&Document, EditorError> {
        self.documents
            .get(&id)
            .ok_or(EditorError::UnknownDocument(id))
    }

    /// Whether a result computed for `version` of the document still
    /// matches it; false once the document is closed or its text changed.
    #[must_use]
    pub fn is_current(&self, document: DocumentId, version: u64) -> bool {
        self.documents
            .get(&document)
            .is_some_and(|doc| doc.version == version)
    }

    pub fn open_document(&mut self, rope: Rope, path: Option<PathBuf>) -> DocumentId {
        let id = self.serials.next_document();
        self.documents.insert(id, Document::new(rope, path));
        if let Some(path) = self.documents.get(&id).and_then(|doc| doc.path.clone()) {
            self.commit_message_opened(id, &path);
            self.reword_message_opened(id, &path);
        }
        self.pick_language(id);
        self.reopen_spots(id);
        self.ask_git(id);
        id
    }

    /// Shows the file's text at `place`, cursor at 0. In the focused view
    /// the document shown there before stays open, unless it is a scratch
    /// without a path, unmodified and in no other view. A split without room leaves the document
    /// open in no view and says so in the message.
    ///
    /// A jump waiting for this path in the focused view lands its
    /// selection instead, and the document left is not added to the jump
    /// list. `Place::Restored` fills the views a restored session left
    /// waiting for the path.
    pub fn open_file(&mut self, path: PathBuf, file: FileText, place: Place) -> DocumentId {
        let focused = self.window.focused;
        let landing = self.window.pending_jump.take_if(|pending| {
            place == Place::Focused && pending.view == focused && pending.path == path
        });
        let previewed = place == Place::Focused
            && self
                .window
                .preview_path
                .take_if(|wanted| *wanted == path)
                .is_some();
        let id = self.serials.next_document();
        self.commit_message_opened(id, &path);
        self.reword_message_opened(id, &path);
        self.documents
            .insert(id, Document::from_file(file, Some(path)));
        self.pick_language(id);
        self.reopen_spots(id);
        self.ask_git(id);
        if place == Place::Hidden {
            if let Some(path) = self.documents.get(&id).and_then(|doc| doc.path.clone()) {
                self.hidden_opened(id, &path, true);
            }
            return id;
        }
        if place == Place::Restored {
            self.fill_restored(id);
            return id;
        }
        let too_late = previewed
            && self.window.panel_focus.is_none()
            && self.is_of_agent(self.focused_view().document);
        self.window.previewing = previewed;
        let shown = if too_late {
            Ok(())
        } else {
            self.show_at(id, place, landing.is_none())
        };
        self.window.previewing = false;
        if let Err(err) = shown {
            self.set_message(err.to_string());
        }
        if let Some(path) = self.documents.get(&id).and_then(|doc| doc.path.clone()) {
            self.review_file_opened(&path);
            self.show_status_changes(&path, place);
        }
        if previewed {
            self.replace_preview(id);
        }
        if let Some(landing) = landing.filter(|_| !too_late) {
            let selection = landing.landing(self.documents[&id].rope.slice(..));
            self.land_spot(self.window.focused, &selection);
        }
        id
    }

    /// Makes `id` the preview document; the one before it closes unless
    /// it is modified or another view shows it.
    fn replace_preview(&mut self, id: DocumentId) {
        let Some(old) = self.window.preview_document.replace(id) else {
            return;
        };
        let shown = self.views.values().any(|view| view.document == old);
        if old != id && !shown {
            self.close_buffer_of(old, false).ok();
        }
    }

    /// The open document whose path is `path`, compared as written.
    #[must_use]
    pub fn document_at(&self, path: &Path) -> Option<DocumentId> {
        self.documents
            .iter()
            .find(|(_, doc)| doc.path() == Some(path))
            .map(|(&id, _)| id)
    }

    /// Gives the document a new path, after it was saved there.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn set_path(&mut self, document: DocumentId, path: PathBuf) -> Result<(), EditorError> {
        let moved = self.document_mut(document)?.path.replace(path.clone()) != Some(path);
        if let Some(path) = self.documents[&document].path.clone() {
            self.comments_follow_document(document, &path);
        }
        self.pick_language(document);
        self.reopen_spots(document);
        if moved {
            self.ask_git(document);
        }
        Ok(())
    }

    /// Tells the document's server it closed; its diagnostics go.
    pub(super) fn detach(&mut self, id: DocumentId) {
        let Some(doc) = self.documents.get_mut(&id) else {
            return;
        };
        if doc.server.take().is_some() {
            doc.synced = None;
            doc.server_states.clear();
            doc.diagnostics.clear();
            self.requests
                .push(Request::Lsp(LspRequest::DidClose { document: id }));
            doc.diagnostics_stamp = self.serials.next_diagnostics();
        }
    }

    /// Removes the document, telling its server first. Spots on it keep
    /// its path, or go with a document without one.
    pub(crate) fn remove_document(&mut self, id: DocumentId) {
        self.detach(id);
        self.forget_git(id);
        self.git_log_closed(id);
        self.agent_document_closed(id);
        self.forget_folds(id);
        let Some(doc) = self.documents.remove(&id) else {
            return;
        };
        self.close_spots(id, doc.path(), doc.rope.slice(..));
        self.keep_undo_of(&doc);
        for view in self.views.values_mut() {
            view.changes_shown.remove(&id);
            view.markdown.remove(&id);
        }
        for window in self.all_windows_mut() {
            window.preview_document.take_if(|preview| *preview == id);
        }
        self.serials.next_diagnostics();
    }

    /// Asks to keep the undo history of a document that closes.
    fn keep_undo_of(&mut self, doc: &Document) {
        if self.settings.undo_history()
            && let Some(undo) = doc.undo_to_keep()
        {
            self.requests
                .push(Request::File(FileRequest::KeepUndo(Box::new(undo))));
        }
    }

    /// The document's undo history to keep for the next run, once per
    /// state of it; `None` with `undo-history` off, without edits and
    /// without a file.
    pub fn take_undo(&mut self, document: DocumentId) -> Option<UndoSnapshot> {
        if !self.settings.undo_history() {
            return None;
        }
        let doc = self.documents.get_mut(&document)?;
        let undo = doc.undo_to_keep()?;
        doc.note_undo_kept();
        Some(undo)
    }

    /// Asks to read the focused document's file again as its hex dump,
    /// or as text when it shows the dump. Refused with a message for a
    /// document without a file or with unsaved changes.
    pub(crate) fn hex_toggle(&mut self) {
        let document = self.focused_view().document;
        let doc = self.focused_document();
        let Some(path) = doc.path().map(Path::to_path_buf) else {
            self.set_message("no file name");
            return;
        };
        if doc.is_modified() {
            self.set_message("save or undo the changes first");
            return;
        }
        let request = Request::File(FileRequest::Reread {
            document,
            version: doc.version,
            path,
            hex: doc.read_only != Some(ReadOnly::Hex),
        });
        self.requests.push(request);
    }

    /// Replaces the document with `file` read again from its path, as if
    /// it were closed and opened: a new history, unmodified, its language
    /// and git state asked for again. Each view keeps its top line,
    /// clamped, and gets a cursor at its start. False and no change when
    /// the document is no longer at `version` or is modified.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn replace_file(
        &mut self,
        document: DocumentId,
        version: u64,
        file: FileText,
    ) -> Result<bool, EditorError> {
        let doc = self.document(document)?;
        if doc.version != version || doc.is_modified() {
            return Ok(false);
        }
        self.detach(document);
        self.forget_git(document);
        self.forget_folds(document);
        let doc = self.document_mut(document)?;
        let mut fresh = Document::from_file(file, doc.path.clone());
        fresh.version = doc.version + 1;
        fresh.shown = doc.shown;
        fresh.note_undo_kept();
        let old = std::mem::replace(doc, fresh);
        self.close_spots(document, old.path(), old.rope.slice(..));
        self.keep_undo_of(&old);
        drop(old);
        self.pick_language(document);
        self.reopen_spots(document);
        self.ask_git(document);
        let text = self.document(document)?.rope.clone();
        let last = text.len_lines() - 1;
        for view in self.views.values_mut() {
            if view.document == document {
                let line = view.top.line.min(last);
                view.top = Top::line(line);
                view.selection = Selection::point(text.line_to_char(line));
                view.sticky = None;
                view.sticky_x = None;
                view.expansions = None;
            }
        }
        let ids: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.settle_view(id);
        }
        self.clear_hits();
        Ok(true)
    }

    /// Keeps the document in step with its server from now on: every edit
    /// becomes `TextChange`s with columns in `encoding`, sent as
    /// `LspRequest::DidChange`. The caller sends the text as it is now.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn sync(
        &mut self,
        document: DocumentId,
        encoding: PositionEncoding,
    ) -> Result<(), EditorError> {
        self.document_mut(document)?.synced = Some(Synced {
            encoding,
            pending: Vec::new(),
        });
        Ok(())
    }

    /// Stops `sync`; changes not taken yet are dropped. Nothing for a
    /// closed document.
    pub fn unsync(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.synced = None;
            doc.features = None;
            doc.symbols.ask_again();
        }
    }

    /// A `DidChange` with the document's pending changes, if any.
    pub(crate) fn flush_changes(&mut self, document: DocumentId) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let Some(synced) = &mut doc.synced else {
            return;
        };
        if synced.pending.is_empty() {
            return;
        }
        self.requests.push(Request::Lsp(LspRequest::DidChange {
            document,
            version: doc.version,
            changes: std::mem::take(&mut synced.pending),
            text: doc.rope.clone(),
        }));
    }

    /// Modified documents, the focused one first, the rest in id order.
    #[must_use]
    pub fn modified_documents(&self) -> Vec<DocumentId> {
        let focused = self.focused_view().document;
        let mut modified: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| doc.is_modified())
            .map(|(&id, _)| id)
            .collect();
        modified.sort_by_key(|&id| id != focused);
        modified
    }

    /// Closes the focused view's document as the user asked; every view
    /// showing it shows what `close_buffer_of` says instead, or a new
    /// scratch, which this window shows under the dashboard unless
    /// `dashboard-on-last-close` is off.
    ///
    /// # Errors
    ///
    /// `Unsaved` for a modified document without `force`; nothing
    /// changes then.
    pub(crate) fn close_buffer(&mut self, force: bool) -> Result<(), EditorError> {
        self.close_buffer_by_user(self.focused_view().document, force)
    }

    /// `close_buffer` for any open document.
    ///
    /// # Errors
    ///
    /// As `close_buffer`.
    pub(crate) fn close_buffer_by_user(
        &mut self,
        id: DocumentId,
        force: bool,
    ) -> Result<(), EditorError> {
        if self.close_buffer_of(id, force)? {
            self.dashboard_after_last_close();
        }
        Ok(())
    }

    /// The dashboard after a user's close left only a new scratch, unless
    /// `dashboard-on-last-close` is off.
    pub(crate) fn dashboard_after_last_close(&mut self) {
        if self.settings.dashboard_on_last_close() {
            self.show_dashboard();
        }
    }

    /// Closes the document without the dashboard, for closes the user did
    /// not ask for. Its views show the most recently shown other tab, a file
    /// while one is open.
    ///
    /// A conversation closes with its prompt, and with their views where the
    /// window shows something else. A plan or the usage page above a prompt
    /// gives its place back to the conversation. When only documents of the
    /// agent are left, a view closes if its window shows one already, else a
    /// conversation comes with its prompt. True when no other tab was left,
    /// so its views show a new scratch.
    ///
    /// # Errors
    ///
    /// As `close_buffer`.
    pub(crate) fn close_buffer_of(
        &mut self,
        id: DocumentId,
        force: bool,
    ) -> Result<bool, EditorError> {
        if !force && self.documents.get(&id).is_some_and(Document::is_modified) {
            return Err(EditorError::Unsaved);
        }
        if self.close_diff_base(id) {
            return Ok(false);
        }
        let id = self.closes_with(id);
        let prompt = self.prompt_of(id);
        self.bring_back_conversations(id);
        self.close_agent_parts(id);
        let next = self
            .tabs()
            .into_iter()
            .filter(|&tab| tab != id)
            .max_by_key(|tab| {
                let file = !self.is_of_agent(*tab);
                (file, self.documents[tab].shown, std::cmp::Reverse(*tab))
            })
            .map(|tab| self.shown_for(tab));
        let to_scratch = next.is_none();
        let next = next.unwrap_or_else(|| self.open_document(Rope::new(), None));
        self.seal_focused();
        let on: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == id)
            .map(|(&view, _)| view)
            .collect();
        let mut alone = Vec::new();
        for view in on {
            self.restoring.forget(view);
            for window in self.all_windows_mut() {
                window.pending_jump.take_if(|pending| pending.view == view);
            }
            let Some(window) = self.window_of_view(view) else {
                continue;
            };
            let closed = self.in_window(window, |editor| {
                let closes = if prompt.is_some() {
                    editor.window_view_count() > 1
                } else {
                    let shown = editor.view_of_agent().is_some_and(|shown| shown != view);
                    editor.is_of_agent(next) && shown
                        || editor.is_of_agent(id) && editor.view_here(next).is_some()
                };
                if closes {
                    editor.remove_view(view);
                } else {
                    editor.remove_lower_view(view);
                }
                closes
            });
            if closed == Some(true) {
                continue;
            }
            alone.push(window);
            let landing = self.landing(view, next);
            self.put(view, next, landing);
            if let Some(doc) = self.documents.get_mut(&next) {
                doc.shown = self.serials.next_shown();
            }
            self.settle_view(view);
            self.scroll_to_cursor(view);
        }
        self.window.pending.clear();
        if let Some(prompt) = prompt {
            self.remove_document(prompt);
        }
        self.remove_document(id);
        for window in alone {
            self.in_window(window, |editor| editor.show_conversation(next));
        }
        Ok(to_scratch)
    }

    /// Records that `revision` of the document is the text on disk now.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn mark_saved(
        &mut self,
        document: DocumentId,
        revision: Revision,
    ) -> Result<(), EditorError> {
        self.document_mut(document)?.saved = Some(revision);
        if self.documents[&document].server.is_some() {
            self.flush_changes(document);
            self.requests
                .push(Request::Lsp(LspRequest::DidSave { document }));
            self.refresh_code_lenses(document);
        }
        if let Some(path) = self.documents[&document].path().map(Path::to_path_buf) {
            self.note_own_change(&path);
            self.comments_on_disk(document);
            self.refresh_explorer_for(&path);
            self.refresh_explorer_git_for(&path);
        }
        Ok(())
    }

    /// Records that no revision of the document is on disk, so it reads
    /// as modified until saved.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn mark_unsaved(&mut self, document: DocumentId) -> Result<(), EditorError> {
        self.document_mut(document)?.saved = None;
        Ok(())
    }

    /// Replaces the text with the file's new text, given as `changes`
    /// computed against `version`, as one sealed revision that undo can
    /// take back. Views map their selections through it and settle into
    /// the mode; the document reads unmodified and takes the file's
    /// encoding, read-only state and line ending. Read-only documents
    /// reload too. False and no change when the document is no longer at
    /// `version`.
    ///
    /// # Errors
    ///
    /// `History` if `changes` does not fit the text. Nothing changes then.
    pub fn reload(
        &mut self,
        document: DocumentId,
        version: u64,
        changes: &ChangeSet,
        file: &FileText,
    ) -> Result<bool, EditorError> {
        if !self.is_current(document, version) {
            return Ok(false);
        }
        self.apply_sealed(document, changes)?;
        let doc = self.document_mut(document)?;
        debug_assert_eq!(doc.rope.len_chars(), file.text.len_chars());
        doc.saved = Some(doc.history.current());
        doc.encoding = file.encoding;
        let hex_changed =
            (doc.read_only == Some(ReadOnly::Hex)) != (file.read_only == Some(ReadOnly::Hex));
        doc.read_only = file.read_only;
        doc.line_ending = detect_line_ending(doc.rope.slice(..));
        doc.indent_unit = IndentUnit::detect(doc.rope.slice(..));
        self.map_spots(document, changes);
        if hex_changed {
            self.pick_language(document);
            self.ask_git(document);
        }
        self.map_views(document, changes);
        Ok(true)
    }

    /// Applies `changes` to the text as one sealed revision that undo can
    /// take back, as a change from outside the editor: no view's
    /// selection is the one it was made from.
    ///
    /// # Errors
    ///
    /// `History` if `changes` does not fit the text. Nothing changes then.
    pub(crate) fn apply_sealed(
        &mut self,
        document: DocumentId,
        changes: &ChangeSet,
    ) -> Result<(), EditorError> {
        let before = self
            .views
            .values()
            .find(|view| view.document == document)
            .map_or_else(|| Selection::point(0), |view| view.selection.clone());
        let tx = Transaction::new(changes.clone());
        let now = self.clock.at(Instant::now());
        let doc = self.document_mut(document)?;
        doc.history.seal();
        let text_before = doc.before_edit();
        doc.history.apply(&tx, &before, &mut doc.rope, now)?;
        doc.edited(text_before, changes);
        doc.history.seal();
        if !changes.is_identity() {
            doc.version += 1;
            doc.symbols.ask_again();
        }
        Ok(())
    }

    /// Shows the document already open at `path` at `place`, or queues
    /// its opening.
    ///
    /// # Errors
    ///
    /// `NoRoom` for a split. Nothing changes then.
    pub(crate) fn open_path(&mut self, path: PathBuf, place: Place) -> Result<(), EditorError> {
        if let Some(id) = self.document_at(&path) {
            if place == Place::Focused {
                self.show(id, true);
                return Ok(());
            }
            return self.show_at(id, place, true);
        }
        if place == Place::Focused && self.restoring.contains(&path) {
            self.push_jump(self.window.focused);
            self.window.pending_jump = Some(PendingJump {
                view: self.window.focused,
                path,
                selection: Selection::point(0),
                line: None,
            });
            return Ok(());
        }
        if let Place::Split { from, axis } = place {
            self.room_for_files(from, axis)?;
        }
        self.window.pending_jump = None;
        self.request(Request::File(FileRequest::Open { path, place }));
        Ok(())
    }

    /// A save of the document's current text, its history sealed first: to
    /// `to` as a new path, or to its own file.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`; `ReadOnly`; `NoPath` without `to` for a document
    /// without a file.
    pub(crate) fn save_request(
        &mut self,
        document: DocumentId,
        to: Option<PathBuf>,
        force: bool,
    ) -> Result<Request, EditorError> {
        self.commit_save_asked(document);
        let doc = self.writable(document)?;
        let (path, rename) = match to {
            Some(path) => (path, true),
            None => (doc.path().ok_or(EditorError::NoPath)?.to_path_buf(), false),
        };
        doc.history.seal();
        Ok(Request::File(FileRequest::Save {
            document,
            version: doc.version,
            revision: doc.history.current(),
            path,
            text: doc.rope.clone(),
            force,
            rename,
        }))
    }

    /// Removes the document and every view on it, one after the other as
    /// `close_view` does; a plan or the usage page above a prompt gives its
    /// place back to the conversation instead.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`; `LastView` if no view on another document would
    /// remain. Nothing changes then.
    pub fn close_document(&mut self, id: DocumentId) -> Result<(), EditorError> {
        self.document(id)?;
        let id = self.closes_with(id);
        let emptied = self.all_windows().any(|window| {
            window.layout.leaves().into_iter().all(|view| {
                let pair = window.layout.pair_of(view);
                let of = pair.map_or(view, |pair| pair.lower);
                let document = self.views[&of].document;
                self.closes_with(document) == id || self.is_plan_of(document, id)
            })
        });
        if emptied {
            return Err(EditorError::LastView);
        }
        let prompt = self.prompt_of(id);
        self.bring_back_conversations(id);
        self.close_agent_parts(id);
        self.in_every_window(|editor| {
            let on: Vec<ViewId> = editor
                .window
                .layout
                .leaves()
                .into_iter()
                .filter(|view| editor.views[view].document == id)
                .collect();
            for view in on {
                editor.remove_view(view);
            }
        });
        if let Some(prompt) = prompt {
            self.remove_document(prompt);
        }
        self.remove_document(id);
        Ok(())
    }

    /// Restores a document a crashed session left: opens `base` at `path`,
    /// or takes the document already open there, and applies `changes`
    /// as one sealed revision, so undo brings `base` back. A new document
    /// reads modified against `base` and takes `encoding`. The document is
    /// shown in the focused view; views on it settle in the mode.
    ///
    /// # Errors
    ///
    /// `ReadOnly` for a read-only document open at `path`; `History` if
    /// `changes` does not fit the text. Nothing changes then.
    pub fn restore(
        &mut self,
        path: Option<PathBuf>,
        base: FileText,
        changes: &ChangeSet,
        encoding: Encoding,
    ) -> Result<DocumentId, EditorError> {
        let tx = Transaction::new(changes.clone());
        let now = self.clock.at(Instant::now());
        let open = path.as_deref().and_then(|path| self.document_at(path));
        let Some(id) = open else {
            let mut doc = Document::from_file(base, path);
            doc.encoding = encoding;
            doc.history
                .apply(&tx, &Selection::point(0), &mut doc.rope, now)?;
            doc.history.seal();
            doc.indent_unit = IndentUnit::detect(doc.rope.slice(..));
            if !changes.is_identity() {
                doc.version += 1;
            }
            let id = self.serials.next_document();
            self.documents.insert(id, doc);
            self.pick_language(id);
            self.reopen_spots(id);
            self.show(id, true);
            return Ok(id);
        };
        let before = self
            .views
            .values()
            .find(|view| view.document == id)
            .map_or_else(|| Selection::point(0), |view| view.selection.clone());
        let doc = self.writable(id)?;
        doc.history.seal();
        let text_before = doc.before_edit();
        doc.history.apply(&tx, &before, &mut doc.rope, now)?;
        doc.edited(text_before, changes);
        doc.history.seal();
        if !changes.is_identity() {
            doc.version += 1;
        }
        let last = doc.rope.len_lines() - 1;
        self.map_spots(id, changes);
        let ids: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == id)
            .map(|(&view, _)| view)
            .collect();
        for view in ids {
            if let Some(v) = self.views.get_mut(&view) {
                v.selection = v.selection.map(changes);
                v.top = v.top.min_line(last);
                v.expansions = None;
            }
            self.settle_view(view);
        }
        self.show_document(id)?;
        self.scroll_to_cursor(self.window.focused);
        Ok(id)
    }

    pub(super) fn document_mut(&mut self, id: DocumentId) -> Result<&mut Document, EditorError> {
        self.documents
            .get_mut(&id)
            .ok_or(EditorError::UnknownDocument(id))
    }

    /// # Errors
    ///
    /// `UnknownDocument`, `ReadOnly`.
    pub(crate) fn writable(&mut self, id: DocumentId) -> Result<&mut Document, EditorError> {
        let doc = self.document_mut(id)?;
        match doc.read_only {
            Some(why) => Err(EditorError::ReadOnly(why)),
            None => Ok(doc),
        }
    }
}
