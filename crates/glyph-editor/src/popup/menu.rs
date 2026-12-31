use glyph_core::{Assoc, ChangeSet};

use super::{MENU_CELLS, Menu};
use crate::document::DocumentId;
use crate::lsp::completion::{self, CompletionItem, Source};
use crate::lsp::completion_style::{Shown, Style};
use crate::markup::Markup;
use crate::view::ViewId;

impl Menu {
    pub(super) fn new(
        view: ViewId,
        document: DocumentId,
        seq: u64,
        start: usize,
        since: ChangeSet,
        items: Vec<CompletionItem>,
        style: Style,
    ) -> Self {
        Self {
            view,
            document,
            seq,
            start,
            since,
            order: completion::sort_order(&items),
            shown: items.iter().map(|item| Shown::new(item, style)).collect(),
            style,
            items,
            words_query: None,
            incomplete: false,
            invoked: false,
            ranked: Vec::new(),
            query: String::new(),
            selected: 0,
            chosen: false,
            scroll: 0,
            width: 0,
            doc: None,
            version: u64::MAX,
            path: None,
        }
    }

    #[must_use]
    pub const fn view(&self) -> ViewId {
        self.view
    }

    /// The char the menu's left edge is at: the start of the word.
    #[must_use]
    pub const fn anchor(&self) -> usize {
        self.start
    }

    /// The matching items.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ranked.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranked.is_empty()
    }

    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    #[must_use]
    pub const fn scroll(&self) -> usize {
        self.scroll
    }

    /// The text the items are filtered with.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The `n`th matching item.
    #[must_use]
    pub fn item(&self, n: usize) -> Option<&CompletionItem> {
        self.ranked.get(n).and_then(|&i| self.items.get(i))
    }

    /// What the `n`th matching item's row shows.
    #[must_use]
    pub fn shown(&self, n: usize) -> Option<&Shown> {
        self.ranked.get(n).and_then(|&i| self.shown.get(i))
    }

    /// Cells of the widest row: kind, shown text and detail, at most
    /// `MENU_CELLS`.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// The selected item's detail and documentation.
    #[must_use]
    pub const fn doc(&self) -> Option<&Markup> {
        self.doc.as_ref()
    }

    /// Where the filter starts: on a path its query, else the first
    /// item's edit, else the word.
    pub(super) fn query_start(&self) -> usize {
        if self.path.is_some() {
            return self.start;
        }
        self.items
            .first()
            .and_then(|item| item.edit.as_ref())
            .map_or(self.start, |edit| {
                self.since.map_pos(edit.start, Assoc::Before)
            })
    }

    /// The item's additional edits mapped to the text now.
    pub(super) fn additional(&self, item: &CompletionItem) -> Vec<completion::TextEdit> {
        item.additional
            .iter()
            .map(|edit| {
                let start = self.since.map_pos(edit.start, Assoc::Before);
                let end = if edit.end == edit.start {
                    start
                } else {
                    self.since.map_pos(edit.end, Assoc::After)
                };
                completion::TextEdit {
                    start,
                    end,
                    text: edit.text.clone(),
                }
            })
            .collect()
    }

    /// Whether it shows the commands of an agent.
    pub(super) fn is_commands(&self) -> bool {
        self.items
            .first()
            .is_some_and(|item| item.source == Source::Command)
    }

    fn count(&self, source: Source) -> usize {
        self.items
            .iter()
            .filter(|item| item.source == source)
            .count()
    }

    pub(super) fn server_items(&self) -> &[CompletionItem] {
        let from = self.count(Source::Path);
        &self.items[from..from + self.count(Source::Server)]
    }

    pub(super) fn word_items(&self) -> &[CompletionItem] {
        let before = self
            .items
            .iter()
            .take_while(|item| {
                matches!(item.source, Source::Path | Source::Server | Source::Snippet)
            })
            .count();
        &self.items[before..]
    }

    /// The path and server items and the snippets followed by `words`.
    pub(super) fn set_words(&mut self, query: String, words: Vec<CompletionItem>) {
        let kept = self.items.len() - self.word_items().len();
        self.items.truncate(kept);
        self.shown.truncate(kept);
        self.shown
            .extend(words.iter().map(|item| Shown::new(item, self.style)));
        self.items.extend(words);
        self.order = completion::sort_order(&self.items);
        self.words_query = Some(query);
    }

    /// `paths` in place of the path items, listed with hidden entries
    /// when `hidden`.
    pub(super) fn set_paths(&mut self, paths: Vec<CompletionItem>, hidden: bool) {
        let old = self.count(Source::Path);
        let shown: Vec<Shown> = paths
            .iter()
            .map(|item| Shown::new(item, self.style))
            .collect();
        self.shown.splice(0..old, shown);
        self.items.splice(0..old, paths);
        self.order = completion::sort_order(&self.items);
        if let Some(path) = &mut self.path {
            path.hidden = Some(hidden);
        }
    }

    /// The items matching `query`, the snippets by `word`, the word before
    /// the cursor; with no word they show only in a menu asked for.
    pub(super) fn refilter(&mut self, query: String, word: &str) {
        let word = (self.invoked || !word.is_empty()).then_some(word);
        self.ranked = completion::rank(&self.items, &self.order, &query, word);
        self.query = query;
        self.selected = 0;
        self.scroll = 0;
        self.chosen = false;
        self.measure();
    }

    pub(super) fn measure(&mut self) {
        self.width = self
            .ranked
            .iter()
            .filter_map(|&n| self.shown.get(n))
            .map(|shown| 3 + shown.cells())
            .max()
            .unwrap_or(0)
            .min(MENU_CELLS);
    }

    /// Highlights the code of the rows shown, `rows` from the scroll,
    /// that are not yet.
    pub(super) fn highlight_rows(&mut self, grammar: Option<glyph_syntax::Grammar>, rows: usize) {
        let end = self.scroll.saturating_add(rows).min(self.ranked.len());
        for &n in &self.ranked[self.scroll.min(end)..end] {
            if let Some(shown) = self.shown.get_mut(n) {
                shown.highlight(grammar);
            }
        }
    }

    pub(super) fn step(&mut self, forward: bool, rows: usize) {
        let len = self.ranked.len();
        if len == 0 {
            return;
        }
        self.selected = if forward {
            (self.selected + 1) % len
        } else {
            (self.selected + len - 1) % len
        };
        self.chosen = true;
        let rows = rows.max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + rows {
            self.scroll = self.selected + 1 - rows;
        }
    }
}
