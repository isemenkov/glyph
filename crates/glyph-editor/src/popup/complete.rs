use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use glyph_config::{Languages, Snippet};
use glyph_core::grapheme::snap_to_grapheme_next;
use glyph_core::{Assoc, ChangeSet, Range, Transaction};

use super::{Asking, CompletionTrigger, Doc, Listing, Menu, PathAsk, PathMenu, RESOLVE_DELAY};
use crate::document::{Document, DocumentId};
use crate::edit::motion::{Class, class_of};
use crate::edit::words::{self, WORD_ITEMS, WordSource};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::explorer::DirEntry;
use crate::lsp::completion::{self, CompletionItem, Source, word_start};
use crate::lsp::completion_style::{Rules, Shown, Style};
use crate::lsp::server_messages::ServerFailure;
use crate::markup::{Markup, Role};
use crate::mode::Mode;
use crate::path_complete::{self, PathToken};
use crate::request::{FileRequest, LspRequest, Request};
use crate::view::ViewId;
use crate::{commands, cursor, sync};

impl Editor {
    /// The `completion` command: as `ask_completion`, a failure shown.
    pub(super) fn command_completion(&mut self) {
        self.ask_completion(CompletionTrigger::Invoked);
        if let Some(asking) = &mut self.window.popups.asking {
            asking.commanded = true;
        }
    }

    pub(crate) fn completion_failed_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        failure: ServerFailure,
        now: Instant,
    ) -> bool {
        let commanded = self
            .window
            .popups
            .asking
            .as_ref()
            .is_some_and(|asking| asking.commanded);
        if !self.completion_result_here(document, seq, false, Vec::new(), now) {
            return false;
        }
        if commanded {
            self.show_failure(failure);
        }
        true
    }

    /// Asks the focused document's server for completion at the primary
    /// cursor, or without one opens the menu of snippets and words at once;
    /// on a path lists its directory too, in place of them. Nothing outside
    /// insert mode.
    pub(crate) fn ask_completion(&mut self, trigger: CompletionTrigger) {
        if self.window.mode != Mode::Insert {
            return;
        }
        if self.command_word_here().is_some() {
            self.offer_commands();
            return;
        }
        let view = self.window.focused;
        let document = self.focused_view().document();
        let token = self.path_token_here();
        let encoding = match self.features(document) {
            Some((features, encoding)) if features.completion.is_some() => encoding,
            _ => {
                if let Some(token) = &token {
                    self.list_path(token);
                } else if trigger != CompletionTrigger::Incomplete {
                    self.open_word_menu(trigger == CompletionTrigger::Invoked);
                }
                return;
            }
        };
        let pos = self.primary_cursor();
        let text = self.focused_document().text().clone();
        let incomplete = trigger == CompletionTrigger::Incomplete;
        let start = match (&self.window.popups.menu, &self.window.popups.asking) {
            (Some(menu), _) if incomplete => menu.start,
            (_, Some(asking)) if incomplete => asking.start,
            _ => token
                .as_ref()
                .map_or_else(|| word_start(text.slice(..), pos), |token| token.start),
        };
        let invoked = match (&self.window.popups.menu, &self.window.popups.asking) {
            (Some(menu), _) if incomplete => menu.invoked,
            (_, Some(asking)) if incomplete => asking.invoked,
            _ => trigger == CompletionTrigger::Invoked,
        };
        if !incomplete {
            self.window.popups.menu = None;
        }
        self.flush_changes(document);
        let seq = self.next_popup_seq();
        let version = self.focused_document().version();
        self.window.popups.due = None;
        self.window.popups.asking = Some(Asking {
            seq,
            view,
            document,
            start,
            since: ChangeSet::identity(text.len_chars()),
            incomplete,
            invoked,
            path: token.as_ref().map(|token| token.dir.clone()),
            commanded: false,
        });
        self.requests.push(Request::Lsp(LspRequest::Completion {
            document,
            version,
            seq,
            position: sync::position(text.slice(..), pos, encoding),
            text,
            trigger,
        }));
        if let Some(token) = &token {
            self.list_path(token);
        }
    }

    /// The answer to `LspRequest::Completion`; dropped unless it is the
    /// latest asked and the cursor is still in the word. True when taken.
    pub(crate) fn completion_result_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        incomplete: bool,
        items: Vec<CompletionItem>,
        now: Instant,
    ) -> bool {
        let Some(asking) = self
            .window
            .popups
            .asking
            .take_if(|a| a.seq == seq && a.document == document)
        else {
            return false;
        };
        let old = self.window.popups.menu.as_ref();
        let kept_words = old
            .filter(|old| old.view == asking.view && old.document == document)
            .and_then(|old| {
                let query = old.words_query.clone()?;
                Some((query, old.word_items().to_vec()))
            });
        let mut menu = if let Some(dir) = asking.path {
            let pos = self.primary_cursor();
            let text = self.focused_document().text().slice(..);
            let hidden = asking.start < pos && text.char(asking.start) == '.';
            let listed = self.listed_items(&dir, hidden);
            if items.is_empty() && listed.as_ref().is_none_or(Vec::is_empty) {
                self.window.popups.drop_menu();
                return true;
            }
            let held = listed.is_some().then_some(hidden);
            let mut all = listed.unwrap_or_default();
            all.extend(items);
            let style = self.menu_style(document);
            let mut menu = Menu::new(
                asking.view,
                document,
                seq,
                asking.start,
                asking.since,
                all,
                style,
            );
            menu.path = Some(PathMenu { dir, hidden: held });
            menu
        } else {
            let mut items = items;
            let (words_query, words) = self.words_for(asking.start, &items, kept_words);
            items.extend(self.snippet_items(document));
            if items.is_empty() && words.is_empty() {
                self.window.popups.close_completion();
                return true;
            }
            items.extend(words);
            let style = self.menu_style(document);
            let mut menu = Menu::new(
                asking.view,
                document,
                seq,
                asking.start,
                asking.since,
                items,
                style,
            );
            menu.words_query = words_query;
            menu.invoked = asking.invoked;
            menu
        };
        menu.incomplete = incomplete;
        let kept = self
            .window
            .popups
            .menu
            .as_ref()
            .filter(|_| asking.incomplete)
            .map(|old| (old.selected, old.scroll));
        self.window.popups.menu = Some(menu);
        self.refilter_menu();
        if let (Some((selected, scroll)), Some(menu)) = (kept, &mut self.window.popups.menu)
            && selected < menu.len()
        {
            menu.selected = selected;
            menu.scroll = scroll.min(selected);
        }
        self.highlight_menu();
        self.selected_changed(now);
        true
    }

    /// Whether the user has snippets for `document`.
    pub(super) fn has_snippets(&self, document: DocumentId) -> bool {
        self.snippets_for(document).next().is_some()
    }

    fn snippets_for(&self, document: DocumentId) -> impl Iterator<Item = &Snippet> {
        let language = self.documents.get(&document).and_then(Document::language);
        self.snippets
            .iter()
            .filter(move |snippet| snippet.is_for(language))
    }

    fn snippet_items(&self, document: DocumentId) -> Vec<CompletionItem> {
        self.snippets_for(document)
            .flat_map(CompletionItem::snippets)
            .collect()
    }

    /// The menu of snippets and words alone at the primary cursor, ranked
    /// at once; nothing with words off and no snippets, or none matching.
    fn open_word_menu(&mut self, invoked: bool) {
        let document = self.focused_view().document();
        let mut items = self.snippet_items(document);
        if items.is_empty() && !self.words_on() {
            return;
        }
        let pos = self.primary_cursor();
        let text = self.focused_document().text();
        let start = word_start(text.slice(..), pos);
        let len = text.len_chars();
        let (words_query, words) = self.words_for(start, &[], None);
        items.extend(words);
        if items.is_empty() {
            self.window.popups.close_completion();
            return;
        }
        let seq = self.next_popup_seq();
        self.window.popups.close_completion();
        let mut menu = Menu::new(
            self.window.focused,
            document,
            seq,
            start,
            ChangeSet::identity(len),
            items,
            self.menu_style(document),
        );
        menu.words_query = words_query;
        menu.invoked = invoked;
        self.window.popups.menu = Some(menu);
        self.refilter_menu();
    }

    /// The menu of a choice tabstop's options at `start`, in their order.
    pub(crate) fn open_choice_menu(&mut self, start: usize, choices: &[String]) {
        let items: Vec<CompletionItem> = choices
            .iter()
            .map(|choice| CompletionItem {
                source: Source::Choice,
                label: choice.clone(),
                ..CompletionItem::default()
            })
            .collect();
        self.open_menu_of(start, items);
    }

    /// The menu of `items` alone, at `start`.
    pub(super) fn open_menu_of(&mut self, start: usize, items: Vec<CompletionItem>) {
        let seq = self.next_popup_seq();
        self.window.popups.close_completion();
        let document = self.focused_view().document();
        let len = self.focused_document().text().len_chars();
        let menu = Menu::new(
            self.window.focused,
            document,
            seq,
            start,
            ChangeSet::identity(len),
            items,
            self.menu_style(document),
        );
        self.window.popups.menu = Some(menu);
        self.refilter_menu();
    }

    /// The path before the primary cursor, with path completion on; a
    /// command of an agent is none.
    pub(super) fn path_token_here(&self) -> Option<PathToken> {
        if !self.window.popups.settings.paths || self.command_word_here().is_some() {
            return None;
        }
        let doc = self.focused_document();
        let base = doc
            .path()
            .and_then(Path::parent)
            .unwrap_or_else(|| self.project_root());
        path_complete::token(
            doc.text().slice(..),
            self.primary_cursor(),
            base,
            self.project.home(),
        )
    }

    /// The items of the held listing of `dir` for the focused view.
    fn listed_items(&self, dir: &Path, hidden: bool) -> Option<Vec<CompletionItem>> {
        let listing = self.window.popups.listing.as_ref()?;
        let here = listing.view == self.window.focused
            && listing.document == self.focused_view().document()
            && listing.dir == dir;
        here.then(|| path_complete::items(&listing.entries, hidden))
    }

    /// Lists the directory `token` names: from the held listing at once,
    /// else asked of a worker unless asked already.
    pub(super) fn list_path(&mut self, token: &PathToken) {
        let view = self.window.focused;
        let document = self.focused_view().document();
        let popups = &self.window.popups;
        let ours =
            |v: ViewId, d: DocumentId, dir: &Path| v == view && d == document && dir == token.dir;
        if popups
            .listing
            .as_ref()
            .is_some_and(|l| ours(l.view, l.document, &l.dir))
        {
            let shown = popups.menu.as_ref().is_some_and(|m| {
                m.path
                    .as_ref()
                    .is_some_and(|p| p.hidden.is_some() && ours(m.view, m.document, &p.dir))
            });
            if !shown {
                self.show_path_items();
            }
            return;
        }
        if popups
            .path_ask
            .as_ref()
            .is_some_and(|a| ours(a.view, a.document, &a.dir))
        {
            return;
        }
        let seq = self.next_popup_seq();
        self.window.popups.listing = None;
        self.window.popups.path_ask = Some(PathAsk {
            seq,
            view,
            document,
            dir: token.dir.clone(),
        });
        self.requests.push(Request::File(FileRequest::ListPathDir {
            seq,
            dir: token.dir.clone(),
        }));
    }

    /// The answer to `FileRequest::ListPathDir`; dropped unless it is the
    /// latest asked and the cursor is still on a path in that directory.
    /// True when taken.
    pub(crate) fn path_dir_result_here(
        &mut self,
        seq: u64,
        entries: Vec<DirEntry>,
        now: Instant,
    ) -> bool {
        let Some(ask) = self.window.popups.path_ask.take_if(|ask| ask.seq == seq) else {
            return false;
        };
        let here = self.window.mode == Mode::Insert
            && self.window.focused == ask.view
            && self.focused_view().document() == ask.document
            && self
                .path_token_here()
                .is_some_and(|token| token.dir == ask.dir);
        if !here {
            return true;
        }
        let mut entries = entries;
        entries.truncate(path_complete::PATH_ENTRIES);
        self.window.popups.listing = Some(Listing {
            view: ask.view,
            document: ask.document,
            dir: ask.dir,
            entries,
        });
        self.show_path_items();
        self.selected_changed(now);
        true
    }

    /// The held listing's items at the path before the primary cursor: in
    /// place of the path items of a menu on it, else in a new menu.
    fn show_path_items(&mut self) {
        let Some(token) = self.path_token_here() else {
            return;
        };
        let hidden = token.query.starts_with('.');
        let Some(paths) = self.listed_items(&token.dir, hidden) else {
            return;
        };
        let view = self.window.focused;
        let document = self.focused_view().document();
        let on_it = self.window.popups.menu.as_ref().is_some_and(|m| {
            m.view == view
                && m.document == document
                && m.start == token.start
                && m.path.as_ref().is_some_and(|p| p.dir == token.dir)
        });
        if on_it {
            if let Some(menu) = &mut self.window.popups.menu {
                menu.set_paths(paths, hidden);
                menu.version = u64::MAX;
            }
        } else {
            let seq = self.next_popup_seq();
            let len = self.focused_document().text().len_chars();
            let mut menu = Menu::new(
                view,
                document,
                seq,
                token.start,
                ChangeSet::identity(len),
                paths,
                self.menu_style(document),
            );
            menu.path = Some(PathMenu {
                dir: token.dir,
                hidden: Some(hidden),
            });
            self.window.popups.drop_menu();
            self.window.popups.menu = Some(menu);
        }
        self.refilter_menu();
    }

    /// The word items for the word from `start` to the primary cursor,
    /// with the query they were picked for: `kept`, those picked for a
    /// shorter query, filtered on when the word grew from it, else picked
    /// again. `None` with words off.
    fn words_for(
        &self,
        start: usize,
        server: &[CompletionItem],
        kept: Option<(String, Vec<CompletionItem>)>,
    ) -> (Option<String>, Vec<CompletionItem>) {
        if !self.words_on() {
            return (None, Vec::new());
        }
        let pos = self.primary_cursor();
        let text = self.focused_document().text().slice(..);
        let query: String = text.slice(start.min(pos)..pos).chars().collect();
        let taken = taken_texts(server);
        let words = match kept {
            Some((old, words)) if query.starts_with(&old) => words
                .into_iter()
                .filter(|item| !taken.contains(item.label.as_str()))
                .collect(),
            _ => self.word_items(&query, &taken),
        };
        (Some(query), words)
    }

    /// The best `WORD_ITEMS` words for `query`: from the focused view's
    /// visible lines, then its document's, then every other open
    /// document's, the last shown first; without `taken` and the word
    /// under the cursor while it occurs once.
    fn word_items(&self, query: &str, taken: &HashSet<&str>) -> Vec<CompletionItem> {
        let view = self.focused_view();
        let focused = view.document();
        let here = self.focused_document();
        let text = here.text().slice(..);
        let pos = self.primary_cursor();
        let cursor_line = text.char_to_line(pos);
        let top = view.top().min(cursor_line);
        let bottom = view
            .top()
            .saturating_add(view.height())
            .max(cursor_line + 1);
        let visible = words::scan_lines(text, top..bottom);
        let start = word_start(text, pos);
        let mut end = pos;
        while end < text.len_chars() && class_of(text.char(end)) == Class::Word {
            end += 1;
        }
        let under: String = text.slice(start..end).chars().collect();
        let mut others: Vec<&Document> = self
            .documents
            .iter()
            .filter(|&(&id, other)| id != focused && !other.words.set.is_empty())
            .map(|(_, other)| other)
            .collect();
        others.sort_by_key(|other| Reverse(other.shown));
        let names: Vec<String> = others.iter().map(|other| other.name()).collect();
        let lone = visible.count(&under).max(here.words.set.count(&under)) < 2
            && others
                .iter()
                .all(|other| other.words.set.count(&under) == 0);
        let mut sources = vec![
            WordSource {
                words: &visible,
                detail: None,
            },
            WordSource {
                words: &here.words.set,
                detail: None,
            },
        ];
        sources.extend(others.iter().zip(&names).map(|(other, name)| WordSource {
            words: &other.words.set,
            detail: Some(name),
        }));
        let skip = |word: &str| taken.contains(word) || (lone && word == under);
        words::candidates(&sources, query, &skip, WORD_ITEMS)
            .into_iter()
            .map(|found| CompletionItem::word(found.word, found.detail))
            .collect()
    }

    /// The menu filtered by the text from its query start to the cursor;
    /// closed when nothing matches. Its words are picked again when the
    /// word shrank below their query, its path items when hidden entries
    /// come or go.
    pub(super) fn refilter_menu(&mut self) {
        let Some(menu) = &self.window.popups.menu else {
            return;
        };
        let version = self.focused_document().version();
        if menu.version == version {
            return;
        }
        let text = self.focused_document().text().slice(..);
        let pos = self.primary_cursor();
        let start = menu.query_start();
        let from = start.min(pos);
        let query: String = text.slice(from..pos).chars().collect();
        let word_start = menu.start.min(pos);
        let word: String = text.slice(word_start..pos).chars().collect();
        let shrank = menu
            .words_query
            .as_ref()
            .is_some_and(|old| !word.starts_with(old.as_str()));
        if shrank {
            let taken = taken_texts(menu.server_items());
            let words = self.word_items(&word, &taken);
            if let Some(menu) = &mut self.window.popups.menu {
                menu.set_words(word.clone(), words);
            }
        }
        let hidden = query.starts_with('.');
        let relist = self
            .window
            .popups
            .menu
            .as_ref()
            .and_then(|menu| menu.path.as_ref())
            .filter(|path| path.hidden.is_some_and(|held| held != hidden))
            .and_then(|path| self.listed_items(&path.dir, hidden));
        let Some(menu) = &mut self.window.popups.menu else {
            return;
        };
        if let Some(paths) = relist {
            menu.set_paths(paths, hidden);
        }
        menu.version = version;
        menu.refilter(query, &word);
        if !menu.is_empty() {
            self.highlight_menu();
            self.refresh_doc();
        } else if menu.path.is_some() {
            self.window.popups.drop_menu();
        } else {
            self.window.popups.close_completion();
        }
    }

    /// How the document's menu shows its items: by its server's rules
    /// when the settings color them.
    fn menu_style(&self, document: DocumentId) -> Style {
        Style {
            on: self.window.popups.settings.syntax,
            rules: self
                .features(document)
                .map_or(Rules::Kinds, |(features, _)| {
                    Rules::for_server(&features.server)
                }),
        }
    }

    /// The menu's shown rows highlighted by its document's grammar.
    pub(super) fn highlight_menu(&mut self) {
        let rows = self.window.popups.menu_rows();
        let Some(document) = self.window.popups.menu.as_ref().map(|menu| menu.document) else {
            return;
        };
        let grammar = self
            .documents
            .get(&document)
            .and_then(Document::syntax)
            .map(glyph_syntax::Syntax::grammar);
        if let Some(menu) = &mut self.window.popups.menu {
            menu.highlight_rows(grammar, rows);
        }
    }

    pub(super) fn refresh_doc(&mut self) {
        let languages = &self.languages;
        if let Some(menu) = &mut self.window.popups.menu {
            menu.doc = menu.item(menu.selected).and_then(|item| {
                match item.source {
                    Source::Server => {}
                    Source::Snippet => {
                        let language = self
                            .documents
                            .get(&menu.document)
                            .and_then(Document::language);
                        return Some(snippet_doc(item, language, languages));
                    }
                    Source::Command => {
                        let about = item.documentation.as_ref();
                        return about.map(|doc| doc.markup(languages));
                    }
                    Source::Path | Source::Words | Source::Choice => return None,
                }
                let mut markup = Markup::default();
                if let Some(detail) = item.detail.as_deref().filter(|d| !d.is_empty()) {
                    markup.push_paragraph(vec![(detail.to_owned(), Role::Code)]);
                }
                if let Some(doc) = &item.documentation {
                    markup.append(doc.markup(languages));
                }
                (!markup.is_empty()).then_some(markup)
            });
        }
    }

    pub(super) fn selected_changed(&mut self, now: Instant) {
        self.refresh_doc();
        self.window.popups.resolving = None;
        let Some(menu) = &self.window.popups.menu else {
            return;
        };
        let resolves = self
            .features(menu.document)
            .is_some_and(|(features, _)| features.resolve);
        let undocumented = menu
            .item(menu.selected)
            .is_some_and(|item| item.source == Source::Server && item.documentation.is_none());
        self.window.popups.resolve_due = (resolves && undocumented).then_some(now + RESOLVE_DELAY);
    }

    pub(super) fn ask_resolve(&mut self) {
        let Some(menu) = &self.window.popups.menu else {
            return;
        };
        let Some(&item) = menu.ranked.get(menu.selected) else {
            return;
        };
        let (document, list) = (menu.document, menu.seq);
        let seq = self.next_popup_seq();
        self.window.popups.resolving = Some((seq, list, item));
        self.requests.push(Request::Lsp(LspRequest::Resolve {
            document,
            seq,
            list,
            item,
        }));
    }

    /// The answer to `LspRequest::Resolve`: the item's detail and
    /// documentation, where given. True when taken.
    pub(crate) fn resolve_result_here(
        &mut self,
        document: DocumentId,
        seq: u64,
        detail: Option<String>,
        documentation: Option<Doc>,
    ) -> bool {
        let Some((asked, list, index)) = self.window.popups.resolving else {
            return false;
        };
        let Some(menu) = &mut self.window.popups.menu else {
            return false;
        };
        if asked != seq || menu.seq != list || menu.document != document {
            return false;
        }
        self.window.popups.resolving = None;
        if let Some(item) = menu.items.get_mut(index) {
            let restyle = detail.is_some() && detail != item.detail;
            if detail.is_some() {
                item.detail = detail;
            }
            if documentation.is_some() {
                item.documentation = documentation;
            }
            if restyle && let Some(shown) = menu.shown.get_mut(index) {
                *shown = Shown::new(item, menu.style);
                menu.measure();
            }
        }
        self.highlight_menu();
        self.refresh_doc();
        true
    }

    /// Inserts the selected item at the primary cursor and at every other
    /// cursor with the same text before it, with its additional edits, in
    /// the insert's undo step.
    pub(super) fn accept_completion(&mut self, now: Instant) -> Result<(), EditorError> {
        let Some(menu) = self.window.popups.menu.take() else {
            return Ok(());
        };
        self.window.popups.close_completion();
        let Some(item) = menu.item(menu.selected).cloned() else {
            return Ok(());
        };
        if item.source == Source::Choice {
            return self.accept_choice(&item.label, now);
        }
        let view = self.window.focused;
        let document = self.focused_view().document();
        let snippets = item.snippet && (item.source == Source::Snippet || self.snippets_on());
        let text = self.focused_document().text().clone();
        let slice = text.slice(..);
        let selection = self.focused_view().selection().clone();
        let primary = cursor::cursor_position(slice, selection.primary());
        let start = item
            .edit
            .as_ref()
            .map_or(menu.start, |edit| {
                menu.since.map_pos(edit.start, Assoc::Before)
            })
            .min(primary);
        let (new_text, offset) = if item.snippet && !snippets {
            completion::plain_snippet(item.new_text())
        } else {
            (item.new_text().to_owned(), None)
        };
        let offset = offset.unwrap_or_else(|| new_text.chars().count());
        let additional = menu.additional(&item);
        let cursors: Vec<usize> = selection
            .iter()
            .map(|&range| cursor::cursor_position(slice, range))
            .collect();
        let (mut edits, mains) =
            completion::accept_edits(slice, start, primary, &cursors, &new_text, &additional);
        let copies = if snippets {
            self.snippet_copies(document, item.new_text(), &mut edits, &mains)
        } else {
            Vec::new()
        };
        let landing: Vec<(usize, usize, usize)> = mains
            .iter()
            .enumerate()
            .filter_map(|(k, &n)| {
                let offset = copies
                    .get(k)
                    .map_or(offset, |(_, snippet)| snippet.final_pos());
                edits.get(n).map(|edit| (edit.from, edit.to, offset))
            })
            .collect();
        let changes = ChangeSet::from_edits(text.len_chars(), edits)
            .map_err(glyph_core::HistoryError::from)?;
        let after = selection.transform(|range| {
            let pos = cursor::cursor_position(slice, range);
            match landing.iter().find(|&&(_, to, _)| to == pos) {
                Some(&(from, _, offset)) => {
                    Range::point(changes.map_pos(from, Assoc::Before) + offset)
                }
                None => Range::point(changes.map_pos(pos, Assoc::After)),
            }
        });
        let copies: Vec<_> = copies
            .into_iter()
            .map(|(from, snippet)| (changes.map_pos(from, Assoc::Before), snippet))
            .collect();
        let tx = Transaction::new(changes).with_selection(after);
        self.apply(view, &tx, now)?;
        let settled = commands::settle(
            self.focused_document().text().slice(..),
            self.focused_view().selection(),
            self.window.mode,
            snap_to_grapheme_next,
        );
        if let Some(selection) = settled {
            self.set_selection(view, selection)?;
        }
        if snippets {
            self.start_snippet(view, document, &copies)?;
        }
        if path_complete::is_folder(&item)
            && let Some(token) = self.path_token_here()
        {
            self.list_path(&token);
        }
        Ok(())
    }
}

/// The snippet's description, then the text it inserts as code of
/// `language`.
fn snippet_doc(item: &CompletionItem, language: Option<&str>, languages: &Languages) -> Markup {
    let mut markup = Markup::default();
    if let Some(description) = &item.documentation {
        markup.append(description.markup(languages));
    }
    let (text, _) = completion::plain_snippet(item.new_text());
    let text = text.replace('\t', "    ");
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let language = language.unwrap_or_default();
    let code = format!("{fence}{language}\n{text}\n{fence}\n");
    markup.append(Markup::markdown(&code, languages));
    markup
}

/// The texts the server's items insert or show, which no word item
/// repeats.
fn taken_texts(server: &[CompletionItem]) -> HashSet<&str> {
    server
        .iter()
        .flat_map(|item| [item.label.as_str(), item.new_text()])
        .collect()
}

#[cfg(test)]
mod tests {
    use glyph_core::Rope;

    use super::*;
    use crate::popup::CompletionSettings;
    use crate::popup::tests::{file, inserting, move_to, path_seq};

    fn labels(editor: &Editor) -> Vec<&str> {
        editor.popups().menu().map_or_else(Vec::new, |menu| {
            (0..menu.len())
                .filter_map(|n| menu.item(n).map(|item| item.label.as_str()))
                .collect()
        })
    }

    #[test]
    fn a_listing_is_for_its_view_document_and_directory() {
        let now = Instant::now();
        let (mut editor, doc) = inserting("./\n", 2);
        editor.ask_completion(CompletionTrigger::Invoked);
        let seq = path_seq(&editor);
        assert!(editor.path_dir_result(seq, vec![file("b.rs")], now));
        let listed =
            |editor: &Editor, dir: &str| editor.listed_items(Path::new(dir), false).is_some();
        assert!(listed(&editor, "/w"));
        assert!(!listed(&editor, "/w/src"));
        let first = editor.focused();
        let second = editor.open_view(doc);
        assert!(second.is_ok(), "{second:?}");
        assert!(!listed(&editor, "/w"), "another view");
        assert_eq!(editor.focus(first), Ok(()));
        assert!(listed(&editor, "/w"));
        let other = editor.open_document(Rope::from_str("./\n"), None);
        assert_eq!(editor.show_document(other), Ok(()));
        assert_eq!(editor.focused(), first);
        assert!(!listed(&editor, "/w"), "another document");
    }

    #[test]
    fn a_listing_opens_a_new_menu_at_another_path_of_its_directory() {
        let now = Instant::now();
        let (mut editor, _) = inserting("./ ./\n", 2);
        editor.ask_completion(CompletionTrigger::Invoked);
        let seq = path_seq(&editor);
        assert!(editor.path_dir_result(seq, vec![file("b.rs")], now));
        let anchor = |editor: &Editor| editor.popups().menu().map(Menu::anchor);
        assert_eq!(anchor(&editor), Some(2));
        move_to(&mut editor, 5);
        editor.show_path_items();
        assert_eq!(anchor(&editor), Some(5));
        assert_eq!(labels(&editor), ["b.rs"]);
    }

    #[test]
    fn words_are_kept_from_a_menu_of_the_same_place_and_a_shorter_word_only() {
        let now = Instant::now();
        let word = |label: &str| CompletionItem::word(label.to_owned(), None);
        let after = |change: &dyn Fn(&mut Menu), query: &str| {
            let (mut editor, doc) = inserting("gamma ga\n", 8);
            editor.set_completion_settings(CompletionSettings {
                words: true,
                ..CompletionSettings::default()
            });
            editor.ask_completion(CompletionTrigger::Invoked);
            let seq = editor.window.popups.asking.as_ref().map(|ask| ask.seq);
            let items = vec![CompletionItem {
                label: "gap".to_owned(),
                ..CompletionItem::default()
            }];
            assert!(editor.completion_result(doc, seq.unwrap_or(0), true, items.clone(), now));
            editor.ask_completion(CompletionTrigger::Incomplete);
            if let Some(menu) = &mut editor.window.popups.menu {
                menu.set_words(query.to_owned(), vec![word("gate")]);
                change(menu);
            }
            let seq = editor.window.popups.asking.as_ref().map(|ask| ask.seq);
            assert!(editor.completion_result(doc, seq.unwrap_or(0), false, items, now));
            let labels: Vec<String> = labels(&editor).into_iter().map(str::to_owned).collect();
            labels
        };
        assert_eq!(after(&|_| {}, "g"), ["gap", "gate"]);
        assert_eq!(after(&|_| {}, "gam"), ["gap", "gamma"]);
        assert_eq!(
            after(&|menu| menu.view = ViewId(u32::MAX), "g"),
            ["gap", "gamma"]
        );
        assert_eq!(
            after(&|menu| menu.document = DocumentId(u32::MAX), "g"),
            ["gap", "gamma"]
        );
    }

    #[test]
    fn a_path_menu_of_another_directory_is_made_again() {
        let now = Instant::now();
        let (mut editor, _) = inserting("./\n", 2);
        editor.ask_completion(CompletionTrigger::Invoked);
        let seq = path_seq(&editor);
        assert!(editor.path_dir_result(seq, vec![file("b.rs")], now));
        if let Some(path) = editor
            .window
            .popups
            .menu
            .as_mut()
            .and_then(|menu| menu.path.as_mut())
        {
            path.dir = "/w/src".into();
        }
        let token = editor.path_token_here();
        editor.list_path(&token.unwrap_or_else(|| panic!("no path")));
        let menu = editor.window.popups.menu.as_ref();
        let dir = menu
            .and_then(|menu| menu.path.as_ref())
            .map(|path| &*path.dir);
        assert_eq!(dir, Some(Path::new("/w")));
    }

    #[test]
    fn a_snippet_with_backticks_stays_in_its_code_block() {
        let snippet = CompletionItem {
            label: "fence".to_owned(),
            insert_text: Some("````\nx".to_owned()),
            ..CompletionItem::default()
        };
        let markup = snippet_doc(&snippet, None, &Languages::default());
        let rows: Vec<String> = markup.rows(20).iter().map(|row| row.text.clone()).collect();
        assert_eq!(rows, ["````", "x"]);
    }
}
