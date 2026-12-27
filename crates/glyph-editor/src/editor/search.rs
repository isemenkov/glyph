use std::time::Instant;

use glyph_core::search::{Found, Query, Searched, Skips};
use glyph_core::{Range, Rope, Selection};

use super::{Editor, FarSearch, FarState, Preview, Wanted};
use crate::command::{Context, Invocation};
use crate::document::{Document, DocumentId};
use crate::edit::jump;
use crate::error::EditorError;
use crate::input::{KeyPress, has_command_modifier, printable};
use crate::prompt::{Prompt, PromptKind, SearchKind};
use crate::register::SEARCH_REGISTER;
use crate::request::{Request, SearchRequest};
use crate::search::{self, Hits};

/// The bytes each key of a `/` or `?` prompt scans at most on the UI
/// thread, a few milliseconds; a worker does the rest.
const PROMPT_BOUND: usize = 4 * 1024 * 1024;

impl Editor {
    /// Opens a pattern prompt on the focused view, keeping its selection
    /// and top line for `esc`.
    pub(crate) fn open_search(&mut self, kind: SearchKind) {
        self.open_prompt(Prompt::new(PromptKind::Search(kind), kind.label()));
        self.save_place();
    }

    /// Keeps the focused view's selection and top line, for
    /// `end_preview` to put back.
    pub(crate) fn save_place(&mut self) {
        let view = self.focused_view();
        self.window.preview = Some(Preview {
            view: self.window.focused,
            version: self.documents[&view.document].version,
            mode: self.window.mode,
            selection: view.selection.clone(),
            top: view.top,
            far: None,
        });
    }

    /// Puts the selection and top line the pattern prompt found back, if
    /// the text and the mode did not change since.
    pub(crate) fn end_preview(&mut self) {
        self.drop_search_labels();
        let Some(preview) = self.window.preview.take() else {
            return;
        };
        let current = self
            .views
            .get(&preview.view)
            .and_then(|view| self.documents.get(&view.document))
            .is_some_and(|doc| doc.version == preview.version && self.window.mode == preview.mode);
        if current && let Some(view) = self.views.get_mut(&preview.view) {
            view.selection = preview.selection;
            view.top = preview.top;
        }
    }

    /// Shows in the focused view what the pattern typed so far would
    /// select, and for `/` and `?` labels the other visible matches when
    /// `search-labels` is on; an invalid pattern leaves the selection as
    /// it is and shows no labels. A `/` or `?` that does not know its match
    /// after `PROMPT_BOUND` bytes leaves the view as it is until a worker
    /// answers. Only documents with whole-file features.
    pub(super) fn preview_search(&mut self, kind: SearchKind) {
        self.drop_search_labels();
        let (Some(preview), Some(prompt)) = (&mut self.window.preview, &self.window.prompt) else {
            return;
        };
        preview.far = None;
        let input = prompt.input().to_owned();
        let Some(doc) = self.previewed() else {
            return;
        };
        if !doc.whole_file_features() {
            return;
        }
        if input.is_empty() {
            self.show_preview(None);
            return;
        }
        let Ok(query) = self.query(&input) else {
            return;
        };
        let (Some(preview), Some(doc)) = (&self.window.preview, self.previewed()) else {
            return;
        };
        let text = doc.rope.slice(..);
        let bound = self.settings.scan_limit();
        if !kind.picks_one() {
            let outcome = search::outcome(
                text,
                &preview.selection,
                &query,
                kind,
                self.window.mode,
                1,
                bound,
            );
            self.show_preview(match outcome {
                Ok(search::Outcome::Selected { selection, .. }) => Some(selection),
                Ok(search::Outcome::NoMatch) | Err(_) => None,
            });
            return;
        }
        let searched = search::find(
            text,
            &query,
            kind,
            preview.selection.primary(),
            bound.min(PROMPT_BOUND),
            &mut Skips::few(),
        );
        if let Ok(Searched { found, sure: true }) = searched {
            self.show_found(&query, found);
        } else if let Some(preview) = &mut self.window.preview {
            preview.far = Some(FarSearch {
                kind,
                pattern: input,
                state: FarState::Due,
            });
        }
    }

    /// The document a pattern prompt previews in, unless its text or the
    /// mode changed since the prompt opened.
    fn previewed(&self) -> Option<&Document> {
        let preview = self.window.preview.as_ref()?;
        let doc = self
            .documents
            .get(&self.views.get(&preview.view)?.document)?;
        (doc.version == preview.version && self.window.mode == preview.mode).then_some(doc)
    }

    /// Gives the previewed view `selection` and scrolls to it, or for
    /// `None` puts back what the prompt found.
    fn show_preview(&mut self, selection: Option<Selection>) {
        let Some(preview) = &self.window.preview else {
            return;
        };
        let id = preview.view;
        let selection = selection.filter(|selection| *selection != preview.selection);
        let back = selection.is_none();
        if let Some(view) = self.views.get_mut(&id) {
            view.selection = selection.unwrap_or_else(|| preview.selection.clone());
            if back {
                view.top = preview.top;
            }
        }
        if !back {
            self.scroll_to_cursor(id);
        }
    }

    /// Previews the match `query` goes to and labels the others.
    fn show_found(&mut self, query: &Query, found: Option<Found>) {
        let (Some(preview), Some(doc)) = (&self.window.preview, self.previewed()) else {
            return;
        };
        let (id, start) = (preview.view, preview.selection.clone());
        let selection = found.map(|found| {
            search::select_match(doc.rope.slice(..), &start, found.range, self.window.mode)
        });
        self.show_preview(selection);
        let picked = self
            .views
            .get(&id)
            .filter(|view| view.selection != start)
            .map(|view| view.selection.primary());
        self.label_search(id, query, start.primary(), picked);
    }

    /// Asks a worker for the match the open `/` or `?` prompt does not
    /// know yet, unless that was asked already.
    pub(super) fn queue_prompt_search(&mut self) {
        let Some(text) = self.previewed().map(|doc| doc.rope.clone()) else {
            return;
        };
        let bound = self.settings.scan_limit();
        let Some(preview) = &mut self.window.preview else {
            return;
        };
        let Some(far) = preview
            .far
            .as_mut()
            .filter(|far| far.state == FarState::Due)
        else {
            return;
        };
        let generation = self.serials.next_generation();
        far.state = FarState::Asked(generation);
        self.requests
            .push(Request::Search(SearchRequest::FindPrompt {
                generation,
                pattern: far.pattern.clone(),
                text,
                from: search::start(far.kind, preview.selection.primary()),
                backward: far.kind == SearchKind::Backward,
                bound,
            }));
    }

    /// The answer to `SearchRequest::FindPrompt`, shown while the prompt
    /// waits for it and the text is the one searched. True when taken.
    pub(crate) fn prompt_result_here(&mut self, generation: u64, found: Option<Found>) -> bool {
        if self.previewed().is_none() {
            return false;
        }
        let Some(far) = self
            .window
            .preview
            .as_mut()
            .filter(|preview| preview.asked() == Some(generation))
            .and_then(|preview| preview.far.as_mut())
        else {
            return false;
        };
        far.state = FarState::Answered(found);
        let pattern = far.pattern.clone();
        let Ok(query) = self.query(&pattern) else {
            return false;
        };
        self.show_found(&query, found);
        true
    }

    /// What `ret` does with `kind` and `pattern` by a worker's answer, if
    /// there is one that still holds for the focused view.
    fn answered(&self, kind: SearchKind, pattern: &str) -> Option<search::Outcome> {
        let text = self.previewed()?.rope.slice(..);
        let preview = self.window.preview.as_ref()?;
        let far = preview.far.as_ref()?;
        let FarState::Answered(found) = far.state else {
            return None;
        };
        if preview.view != self.window.focused || far.kind != kind || far.pattern != pattern {
            return None;
        }
        Some(found.map_or(search::Outcome::NoMatch, |found| {
            search::Outcome::Selected {
                selection: search::select_match(
                    text,
                    &preview.selection,
                    found.range,
                    self.window.mode,
                ),
                wrapped: found.wrapped,
            }
        }))
    }

    /// Accepts the pattern prompt's `line` as `ret` does, but selecting
    /// `target`, a labeled match: the only range, or in select mode one
    /// more, the primary.
    pub(super) fn accept_search_label(
        &mut self,
        line: &str,
        target: Range,
        now: Instant,
    ) -> Result<(), EditorError> {
        self.window.prompt = None;
        self.histories.remember_search(line);
        self.end_preview();
        self.set_search_pattern(line);
        let result = jump::jumping(&mut Context::new(self, None, Invocation::new(now)), |ctx| {
            let selection =
                search::select_match(ctx.text().slice(..), ctx.selection(), target, ctx.mode());
            ctx.set_selection(selection)
        });
        self.after_command(result)
    }

    /// The match a key typed into a `/` or `?` prompt names as a label.
    pub(super) fn search_label_of(&self, press: &KeyPress) -> Option<Range> {
        if has_command_modifier(press.key) {
            return None;
        }
        let mut chars = printable(press.text.as_deref())?.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        self.search_label_target(c)
    }

    /// Runs the pattern accepted with `ret` from the selection the prompt
    /// found, or takes the match a worker answered for it; an empty line
    /// takes the `/` register.
    pub(super) fn accept_search(
        &mut self,
        kind: SearchKind,
        line: &str,
        now: Instant,
    ) -> Result<(), EditorError> {
        let answered = self.answered(kind, line);
        self.end_preview();
        let pattern = if line.is_empty() {
            self.search_pattern()
                .ok_or(EditorError::EmptyRegister(SEARCH_REGISTER))?
        } else {
            line.to_owned()
        };
        let query = self.query(&pattern)?;
        self.set_search_pattern(&pattern);
        let result =
            jump::jumping(
                &mut Context::new(self, None, Invocation::new(now)),
                |ctx| match answered {
                    Some(outcome) => search::apply(ctx, &query, outcome),
                    None => search::run(ctx, kind, &query),
                },
            );
        self.after_command(result)
    }

    /// Accepted patterns of this session, oldest first.
    pub fn search_history(&self) -> impl Iterator<Item = &str> {
        self.histories.searches().iter().map(String::as_str)
    }

    /// The last search pattern, from the `/` register.
    pub(crate) fn search_pattern(&self) -> Option<String> {
        self.histories
            .registers()
            .get(SEARCH_REGISTER)
            .and_then(<[Rope]>::first)
            .map(ToString::to_string)
            .filter(|pattern| !pattern.is_empty())
    }

    /// `pattern` compiled, the last one kept for the next call.
    pub(crate) fn query(&mut self, pattern: &str) -> Result<Query, EditorError> {
        if let Some(query) = self.query.as_ref().filter(|q| q.pattern() == pattern) {
            return Ok(query.clone());
        }
        let query = Query::new(pattern)?;
        self.query = Some(query.clone());
        Ok(query)
    }

    /// Stores the pattern in the `/` register and shows its hits.
    pub(crate) fn set_search_pattern(&mut self, pattern: &str) {
        self.write_register(SEARCH_REGISTER, vec![Rope::from_str(pattern)]);
        self.window.hits_on = true;
    }

    pub(crate) const fn show_hits(&mut self) {
        self.window.hits_on = true;
    }

    /// Hides the hits until the next search.
    pub(crate) fn clear_hits(&mut self) {
        self.window.hits_on = false;
        self.window.hits = None;
        self.window.wanted = None;
    }

    /// The last search's hits in the focused document at its version.
    #[must_use]
    pub fn search_hits(&self) -> Option<&Hits> {
        let doc = self.focused_view().document;
        let version = self.documents[&doc].version;
        self.window
            .hits
            .as_ref()
            .filter(|hits| self.window.hits_on && hits.document == doc && hits.version == version)
    }

    /// The answer to `SearchRequest::FindAll`; dropped unless it answers the
    /// last one asked for and the document is still at its version. True
    /// when taken.
    pub(crate) fn search_result_here(
        &mut self,
        document: DocumentId,
        version: u64,
        generation: u64,
        ranges: Vec<Range>,
        capped: bool,
    ) -> bool {
        let wanted = self
            .window
            .wanted
            .as_ref()
            .is_some_and(|wanted| wanted.generation == generation);
        if !wanted || !self.is_current(document, version) {
            return false;
        }
        let serial = self.serials.next_hits();
        self.window.hits = Some(Hits {
            document,
            version,
            ranges: ranges.into(),
            edits: Vec::new(),
            capped,
            provisional: false,
            serial,
        });
        true
    }

    /// The bytes a search, regex selection or replace on this thread
    /// scans at most; `WHOLE_FILE_LIMIT` unless set.
    #[must_use]
    pub const fn scan_limit(&self) -> usize {
        self.settings.scan_limit()
    }

    pub const fn set_scan_limit(&mut self, bytes: usize) {
        self.settings.set_scan_limit(bytes);
    }

    /// Asks for the hits of the focused document when the shown ones are
    /// not for its text and the last pattern, unless that was asked
    /// already. The shown ones are provisional until the answer.
    pub(super) fn queue_find_all(&mut self) {
        if !self.window.hits_on {
            return;
        }
        let Some(pattern) = self.search_pattern() else {
            return;
        };
        let document = self.focused_view().document;
        let doc = &self.documents[&document];
        if !doc.whole_file_features() {
            return;
        }
        let version = doc.version;
        let asked = self.window.wanted.as_ref().is_some_and(|wanted| {
            wanted.document == document && wanted.version == version && wanted.pattern == pattern
        });
        if asked {
            return;
        }
        let text = doc.rope.clone();
        let generation = self.serials.next_generation();
        self.window.wanted = Some(Wanted {
            document,
            version,
            pattern: pattern.clone(),
            generation,
        });
        if let Some(hits) = &mut self.window.hits {
            hits.provisional = true;
        }
        self.requests.push(Request::Search(SearchRequest::FindAll {
            document,
            version,
            generation,
            pattern,
            text,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_taken_for_its_view_kind_and_pattern_only() {
        let mut editor = Editor::new();
        let doc = editor.open_document(Rope::from_str("a b"), None);
        let other = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
        let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
        editor.save_place();
        if let Some(preview) = &mut editor.window.preview {
            preview.far = Some(FarSearch {
                kind: SearchKind::Forward,
                pattern: "a".to_owned(),
                state: FarState::Answered(None),
            });
        }
        let taken = |editor: &Editor, kind, pattern| editor.answered(kind, pattern).is_some();
        assert!(taken(&editor, SearchKind::Forward, "a"));
        assert!(!taken(&editor, SearchKind::Backward, "a"));
        assert!(!taken(&editor, SearchKind::Forward, "b"));
        assert_eq!(editor.focus(other), Ok(()));
        assert!(!taken(&editor, SearchKind::Forward, "a"));
        assert_eq!(editor.focus(view), Ok(()));
        assert!(taken(&editor, SearchKind::Forward, "a"));
    }
}
