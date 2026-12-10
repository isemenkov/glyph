use std::time::Instant;

use glyph_core::search::Query;
use glyph_core::{Range, Rope};

use super::{Editor, Preview, Wanted};
use crate::command::{Context, Invocation};
use crate::document::DocumentId;
use crate::edit::jump;
use crate::error::EditorError;
use crate::input::{KeyPress, has_command_modifier, printable};
use crate::prompt::{Prompt, PromptKind, SearchKind};
use crate::register::SEARCH_REGISTER;
use crate::request::{Request, SearchRequest};
use crate::search::{self, Hits};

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
    /// it is and shows no labels. Only documents with whole-file features.
    pub(super) fn preview_search(&mut self, kind: SearchKind) {
        self.drop_search_labels();
        let (Some(preview), Some(prompt)) = (&self.window.preview, &self.window.prompt) else {
            return;
        };
        let Some(view) = self.views.get(&preview.view) else {
            return;
        };
        let doc = &self.documents[&view.document];
        let stale = doc.version != preview.version || self.window.mode != preview.mode;
        if !doc.whole_file_features() || stale {
            return;
        }
        let input = prompt.input().to_owned();
        let mut labeled = None;
        let selection = if input.is_empty() {
            preview.selection.clone()
        } else {
            let Ok(query) = self.query(&input) else {
                return;
            };
            if kind.picks_one() {
                labeled = Some(query.clone());
            }
            let Some(preview) = &self.window.preview else {
                return;
            };
            let doc = &self.documents[&self.views[&preview.view].document];
            let outcome = search::outcome(
                doc.rope.slice(..),
                &preview.selection,
                &query,
                kind,
                self.window.mode,
                1,
                self.settings.scan_limit(),
            );
            match outcome {
                Ok(search::Outcome::Selected { selection, .. }) => selection,
                Ok(search::Outcome::NoMatch) | Err(_) => preview.selection.clone(),
            }
        };
        let Some(preview) = &self.window.preview else {
            return;
        };
        let (id, top, back) = (preview.view, preview.top, selection == preview.selection);
        if let Some(view) = self.views.get_mut(&id) {
            view.selection = selection;
            if back {
                view.top = top;
            }
        }
        if !back {
            self.scroll_to_cursor(id);
        }
        if let Some(query) = labeled
            && let Some(preview) = &self.window.preview
        {
            let from = preview.selection.primary();
            let picked = (!back)
                .then(|| self.views.get(&id).map(|view| view.selection.primary()))
                .flatten();
            self.label_search(id, &query, from, picked);
        }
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
    /// found; an empty line takes the `/` register.
    pub(super) fn accept_search(
        &mut self,
        kind: SearchKind,
        line: &str,
        now: Instant,
    ) -> Result<(), EditorError> {
        self.end_preview();
        let pattern = if line.is_empty() {
            self.search_pattern()
                .ok_or(EditorError::EmptyRegister(SEARCH_REGISTER))?
        } else {
            line.to_owned()
        };
        let query = self.query(&pattern)?;
        self.set_search_pattern(&pattern);
        let result = jump::jumping(&mut Context::new(self, None, Invocation::new(now)), |ctx| {
            search::run(ctx, kind, &query)
        });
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
