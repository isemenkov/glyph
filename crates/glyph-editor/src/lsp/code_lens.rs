use std::ops::Range;
use std::sync::Arc;

use glyph_core::{ChangeSet, Rope};

use crate::command::{Command, Context, Scope};
use crate::cursor;
use crate::document::{Document, DocumentId};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::line_blocks::replaced_lines;
use crate::line_spans::touched_lines;
use crate::lsp::inlays::{self, Affinity, Anchored};
use crate::markup::{Role, RoleSpan};
use crate::navigate::Ask;
use crate::picker::{Cell, Item, PickerKind, Target};
use crate::request::{LspRequest, Request};
use crate::rows::{Block, BlockSource, VirtualRow};
use crate::view::ViewId;

pub(crate) const BUILTIN: [Command; 1] = [Command {
    name: "code_lens",
    doc: "Run a code lens of the cursor's line or the nearest one above, picked when there are several.",
    run: code_lens,
    scope: Scope::Text,
}];

/// Lines around a view's screen whose lenses are resolved.
const NEAR: usize = 32;
const SEPARATOR: &str = " | ";

/// A code lens of a language server, in chars of the text asked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLens {
    pub pos: usize,
    /// `None` for one the server is still to resolve; one with an empty
    /// title does not show.
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Unresolved,
    Resolving,
    Ready,
}

#[derive(Debug, Clone)]
struct Lens {
    pos: usize,
    /// Its place in the server's answer.
    index: usize,
    /// Until it is resolved, the title the lens at its place had before.
    title: String,
    stage: Stage,
}

impl Anchored for Lens {
    fn anchor(&self) -> (usize, Affinity) {
        (self.pos, Affinity::After)
    }

    fn move_to(&mut self, pos: usize) {
        self.pos = pos;
    }
}

/// A request waiting for its answer.
#[derive(Debug, Clone)]
struct Asking {
    seq: u64,
    version: u64,
    /// The changes since it was made.
    since: ChangeSet,
}

/// A document's lenses, moved through edits until the server's next
/// answer.
#[derive(Debug, Clone, Default)]
pub(crate) struct LensState {
    /// Sorted by position.
    lenses: Vec<Lens>,
    /// The request the lenses answered and its version.
    list: Option<(u64, u64)>,
    /// The version asked last.
    asked: Option<u64>,
    asking: Option<Asking>,
    /// The rows of the lenses; `None` until a view needs them after what
    /// shows changed other than by an edit.
    rows: Option<LensRows>,
    /// Raised whenever the rows change.
    stamp: u64,
}

/// The row above each line with a lens that has a title, for one tab
/// width.
#[derive(Debug, Clone)]
struct LensRows {
    tab_width: usize,
    blocks: Vec<Block>,
}

/// Which lens rows a view was last given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LensKey {
    document: DocumentId,
    stamp: u64,
    tab_width: usize,
}

/// What `code_lens` finds for the cursor's line.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// These lenses of the line are to be resolved first.
    Unresolved(Vec<usize>),
    /// They are being resolved, or the document's lenses were just asked.
    Waiting,
    /// The text changed since the lenses were asked, so they cannot be
    /// resolved.
    Outdated,
    /// The lenses to choose from, by index, with their titles.
    Ready(Vec<(usize, String)>),
    Nothing,
}

impl LensState {
    /// After `changes` turned `before` into `after`: moves the lenses,
    /// builds the rows of the touched lines again and renumbers those
    /// after them. Without `before` every row is built again.
    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: Option<&Rope>, after: &Rope) {
        let held = !self.lenses.is_empty();
        inlays::move_anchored(&mut self.lenses, changes);
        if let Some(asking) = &mut self.asking {
            match asking.since.compose(changes) {
                Ok(composed) => asking.since = composed,
                Err(_) => self.asking = None,
            }
        }
        if !held || changes.is_identity() {
            return;
        }
        let Some(before) = before else {
            self.outdate_rows();
            return;
        };
        if let Some(rows) = &mut self.rows
            && rows.edited(&self.lenses, changes, before, after)
        {
            self.stamp += 1;
        }
    }

    /// Has the rows built again when a view needs them.
    fn outdate_rows(&mut self) {
        self.rows = None;
        self.stamp += 1;
    }

    /// The rows on `rope`, built when they are outdated or of another tab
    /// width.
    fn blocks(&mut self, rope: &Rope, tab_width: usize) -> &[Block] {
        let kept = self.rows.take().filter(|rows| rows.tab_width == tab_width);
        let rows = kept.unwrap_or_else(|| LensRows {
            tab_width,
            blocks: build_blocks(&self.lenses, rope, tab_width),
        });
        &self.rows.insert(rows).blocks
    }

    /// Asks for the document's lenses again at the next requests, the
    /// ones shown kept until the answer.
    pub(crate) const fn ask_again(&mut self) {
        self.asked = None;
    }

    const fn holds(&self) -> bool {
        !self.lenses.is_empty() || self.list.is_some() || self.asked.is_some()
    }

    fn clear(&mut self) {
        *self = Self {
            stamp: self.stamp + 1,
            ..Self::default()
        };
    }

    /// Replaces the lenses with `found`, the answer to `asking`, moved
    /// through the edits made since. One not resolved yet keeps the title
    /// shown at its place, so rows do not vanish for a moment.
    fn replace(&mut self, asking: &Asking, found: Vec<CodeLens>) {
        let mut lenses: Vec<Lens> = found
            .into_iter()
            .enumerate()
            .map(|(index, lens)| Lens {
                pos: lens.pos,
                index,
                stage: if lens.title.is_some() {
                    Stage::Ready
                } else {
                    Stage::Unresolved
                },
                title: lens.title.as_deref().map_or_default(on_one_line),
            })
            .collect();
        lenses.sort_by_key(|lens| lens.pos);
        inlays::move_anchored(&mut lenses, &asking.since);
        let mut old = std::mem::take(&mut self.lenses).into_iter().peekable();
        let mut before: Option<usize> = None;
        for lens in &mut lenses {
            if before != Some(lens.pos) {
                while old.next_if(|old| old.pos < lens.pos).is_some() {}
                before = Some(lens.pos);
            }
            if let Some(old) = old.next_if(|old| old.pos == lens.pos)
                && lens.stage == Stage::Unresolved
            {
                lens.title = old.title;
            }
        }
        self.lenses = lenses;
        self.list = Some((asking.seq, asking.version));
        self.outdate_rows();
    }

    /// Whether the lenses are of the text at `version`.
    fn is_of(&self, version: u64) -> bool {
        self.list.is_some_and(|(_, at)| at == version)
    }

    /// The lenses on `lines` still to be resolved, marked as being so.
    fn resolve_on(&mut self, rope: &Rope, lines: &[Range<usize>]) -> Vec<usize> {
        self.lenses
            .iter_mut()
            .filter(|lens| {
                let line = rope.char_to_line(lens.pos);
                lens.stage == Stage::Unresolved && lines.iter().any(|lines| lines.contains(&line))
            })
            .map(|lens| {
                lens.stage = Stage::Resolving;
                lens.index
            })
            .collect()
    }

    /// The lenses to run from `line` in the text at `version`: those of
    /// the last line up to it that has one with a title or one that may
    /// get a title.
    fn found(&self, rope: &Rope, version: u64, line: usize) -> Found {
        if self.list.is_none() && self.asking.is_some() {
            return Found::Waiting;
        }
        let current = self.is_of(version);
        let mut group: Vec<&Lens> = Vec::new();
        let mut group_line = None;
        for lens in self.lenses.iter().rev() {
            let at = rope.char_to_line(lens.pos);
            if at > line {
                continue;
            }
            if group_line.is_some_and(|group| group != at) {
                break;
            }
            let runs = match lens.stage {
                Stage::Ready => !lens.title.is_empty(),
                Stage::Unresolved => current || !lens.title.is_empty(),
                Stage::Resolving => true,
            };
            if runs {
                group_line = Some(at);
                group.push(lens);
            }
        }
        group.reverse();
        let unresolved: Vec<usize> = group
            .iter()
            .filter(|lens| lens.stage == Stage::Unresolved)
            .map(|lens| lens.index)
            .collect();
        if group.is_empty() {
            Found::Nothing
        } else if !unresolved.is_empty() {
            if current {
                Found::Unresolved(unresolved)
            } else {
                Found::Outdated
            }
        } else if group.iter().any(|lens| lens.stage == Stage::Resolving) {
            Found::Waiting
        } else {
            Found::Ready(
                group
                    .into_iter()
                    .map(|lens| (lens.index, lens.title.clone()))
                    .collect(),
            )
        }
    }
}

impl LensRows {
    /// Brings the rows up to date with `lenses`, already moved through
    /// `changes`. Whether any changed.
    fn edited(
        &mut self,
        lenses: &[Lens],
        changes: &ChangeSet,
        before: &Rope,
        after: &Rope,
    ) -> bool {
        let first_lens = |line: usize| {
            if line < after.len_lines() {
                let start = after.line_to_char(line);
                lenses.partition_point(|lens| lens.pos < start)
            } else {
                lenses.len()
            }
        };
        let mut differs = false;
        let mut shift = 0;
        let mut old = std::mem::take(&mut self.blocks).into_iter().peekable();
        let mut blocks = Vec::with_capacity(old.len());
        for run in replaced_lines(&touched_lines(changes, before, after)) {
            while let Some(block) = old.next_if(|block| block.line < run.old.start) {
                differs |= shift != 0;
                blocks.push(moved(block, shift));
            }
            let mut touched = Vec::new();
            while let Some(block) = old.next_if(|block| block.line < run.old.end) {
                touched.push(block);
            }
            let first = run.old.start.saturating_add_signed(shift);
            let lenses = &lenses[first_lens(first)..first_lens(first + run.new)];
            let built = build_blocks(lenses, after, self.tab_width);
            differs |= built != touched;
            blocks.extend(built);
            shift += run.new.cast_signed() - run.old.len().cast_signed();
        }
        differs |= shift != 0 && old.peek().is_some();
        blocks.extend(old.map(|block| moved(block, shift)));
        self.blocks = blocks;
        differs
    }
}

fn moved(block: Block, lines: isize) -> Block {
    Block {
        line: block.line.saturating_add_signed(lines),
        ..block
    }
}

/// The row above each line with one of `lenses` that has a title.
fn build_blocks(lenses: &[Lens], rope: &Rope, tab_width: usize) -> Vec<Block> {
    let mut rows: Vec<(usize, String)> = Vec::new();
    for lens in lenses.iter().filter(|lens| !lens.title.is_empty()) {
        let line = rope.char_to_line(lens.pos);
        match rows.last_mut() {
            Some((last, text)) if *last == line => {
                text.push_str(SEPARATOR);
                text.push_str(&lens.title);
            }
            _ => rows.push((line, lens.title.clone())),
        }
    }
    rows.into_iter()
        .map(|(line, titles)| {
            let indent = indent_cells(rope, line, tab_width);
            let text = format!("{}{titles}", " ".repeat(indent));
            Block {
                line,
                rows: Arc::new([VirtualRow {
                    spans: vec![RoleSpan {
                        bytes: indent..text.len(),
                        role: Role::Inlay,
                    }],
                    text,
                    ..VirtualRow::default()
                }]),
            }
        })
        .collect()
}

fn on_one_line(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The cells of the white space `line` starts with.
fn indent_cells(rope: &Rope, line: usize, tab_width: usize) -> usize {
    let tab = tab_width.max(1);
    rope.line(line)
        .chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .fold(0, |cells, c| {
            if c == '\t' {
                (cells / tab + 1) * tab
            } else {
                cells + 1
            }
        })
}

impl Editor {
    /// Whether the language servers' code lenses show, `[lsp] code-lens`.
    #[must_use]
    pub const fn code_lens(&self) -> bool {
        self.settings.code_lens()
    }

    pub fn set_code_lens(&mut self, on: bool) {
        self.settings.set_code_lens(on);
        self.clear_unserved_lenses();
    }

    fn shows_lenses(&self, doc: &Document) -> bool {
        self.code_lens()
            && doc.generated.is_none()
            && doc
                .features
                .as_ref()
                .is_some_and(|features| features.code_lens)
    }

    /// Drops the lenses of every document that is to show none.
    fn clear_unserved_lenses(&mut self) {
        let ids: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| doc.lenses.holds() && !self.shows_lenses(doc))
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.change_lenses(id, LensState::clear);
        }
    }

    /// Changes the document's lenses, the rows moved by edits brought up
    /// to date first so the cursor's row is kept from where it shows.
    fn change_lenses(&mut self, document: DocumentId, change: impl FnOnce(&mut LensState)) {
        let views: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, v)| v.document == document)
            .map(|(&id, _)| id)
            .collect();
        for &view in &views {
            self.sync_view_lenses(view, false);
        }
        if let Some(doc) = self.documents.get_mut(&document) {
            change(&mut doc.lenses);
        }
        for view in views {
            self.sync_view_lenses(view, true);
        }
    }

    /// Gives each view the rows of its document's lenses when they
    /// changed.
    pub(crate) fn sync_lens_blocks(&mut self) {
        let ids: Vec<ViewId> = self.views.keys().copied().collect();
        for view in ids {
            self.sync_view_lenses(view, false);
        }
    }

    /// `hold`, as the first rows of a view do, keeps the cursor's row
    /// where it is on screen rather than the first one.
    fn sync_view_lenses(&mut self, view: ViewId, hold: bool) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(doc) = self.documents.get_mut(&v.document) else {
            return;
        };
        let tab_width = self.settings.tab_width();
        let key = (!doc.lenses.lenses.is_empty()).then_some(LensKey {
            document: v.document,
            stamp: doc.lenses.stamp,
            tab_width,
        });
        if v.lens_key == key {
            return;
        }
        let blocks = doc.lenses.blocks(&doc.rope, tab_width);
        let hold = hold || v.lens_key.is_none();
        let blocks = (v.rows.of(BlockSource::Lenses) != blocks).then(|| blocks.to_vec());
        if let Some(v) = self.views.get_mut(&view) {
            v.lens_key = key;
        }
        let Some(blocks) = blocks else {
            return;
        };
        let _ = if hold {
            self.set_blocks_holding_cursor(view, BlockSource::Lenses, blocks)
        } else {
            self.set_blocks(view, BlockSource::Lenses, blocks)
        };
    }

    /// Asks the language servers for the lenses of each document in a
    /// view: one never asked, saved since or whose text is the file's
    /// again, and to resolve the lenses near its views' screens.
    pub(crate) fn queue_code_lenses(&mut self) {
        self.clear_unserved_lenses();
        let mut ids: Vec<DocumentId> = self.views.values().map(|v| v.document).collect();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let Some(doc) = self.documents.get(&id) else {
                continue;
            };
            if !self.shows_lenses(doc) {
                continue;
            }
            let due = doc
                .lenses
                .asked
                .is_none_or(|asked| asked != doc.version && !doc.is_modified());
            if due {
                self.ask_lenses(id);
            } else if doc.lenses.asking.is_none() && doc.lenses.is_of(doc.version) {
                let near = self.shown_lines(id, doc.rope.len_lines(), NEAR);
                self.resolve_lenses(id, &near);
            }
        }
    }

    fn ask_lenses(&mut self, document: DocumentId) {
        self.flush_changes(document);
        let seq = self.serials.next_lenses();
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let text = doc.rope.clone();
        doc.lenses.asked = Some(doc.version);
        doc.lenses.asking = Some(Asking {
            seq,
            version: doc.version,
            since: ChangeSet::identity(text.len_chars()),
        });
        self.requests.push(Request::Lsp(LspRequest::CodeLenses {
            document,
            seq,
            text,
        }));
    }

    fn resolve_lenses(&mut self, document: DocumentId, lines: &[Range<usize>]) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let Some((seq, _)) = doc.lenses.list else {
            return;
        };
        let lenses = doc.lenses.resolve_on(&doc.rope, lines);
        if !lenses.is_empty() {
            self.requests
                .push(Request::Lsp(LspRequest::ResolveCodeLenses {
                    document,
                    seq,
                    lenses,
                }));
        }
    }

    /// The servers' lenses changed: the document's are asked again.
    pub fn refresh_code_lenses(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.lenses.ask_again();
        }
    }

    /// The answer to `LspRequest::CodeLenses` `seq`, `None` when it
    /// failed, which keeps the lenses shown. True when they are the
    /// document's lenses now; an answer to an older request is dropped.
    pub fn code_lenses_result(
        &mut self,
        document: DocumentId,
        seq: u64,
        lenses: Option<Vec<CodeLens>>,
    ) -> bool {
        let Some(asking) = self
            .documents
            .get_mut(&document)
            .and_then(|doc| doc.lenses.asking.take_if(|asking| asking.seq == seq))
        else {
            return false;
        };
        let taken = lenses.is_some();
        if let Some(lenses) = lenses {
            self.change_lenses(document, |state| state.replace(&asking, lenses));
        }
        self.go_on_with_lens(document);
        taken
    }

    /// Lens `index` of the answer `seq` resolved to `title`, empty when it
    /// has no command or could not be resolved.
    pub fn code_lens_resolved(
        &mut self,
        document: DocumentId,
        seq: u64,
        index: usize,
        title: &str,
    ) {
        let listed = self
            .documents
            .get(&document)
            .and_then(|doc| doc.lenses.list)
            .is_some_and(|(list, _)| list == seq);
        if !listed {
            return;
        }
        let title = on_one_line(title);
        self.change_lenses(document, |state| {
            if let Some(lens) = state.lenses.iter_mut().find(|lens| lens.index == index) {
                lens.stage = Stage::Ready;
                lens.title = title;
                state.outdate_rows();
            }
        });
        self.go_on_with_lens(document);
    }

    fn ask_code_lens(&mut self) {
        self.asks.lens = None;
        let (document, features) = match self.served() {
            Ok((document, _, features)) => (document, features),
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        if !features.code_lens {
            self.set_message("the language server has no code lenses");
            return;
        }
        if !self.code_lens() {
            self.set_message("code lenses are off: [lsp] code-lens");
            return;
        }
        let ask = self.new_ask(document);
        self.run_lens_at(ask);
    }

    /// Runs the lens `code_lens` waits for, now that lenses of its
    /// document came.
    fn go_on_with_lens(&mut self, document: DocumentId) {
        let Some(ask) = self.asks.lens.take_if(|ask| ask.document == document) else {
            return;
        };
        if self.still_at(&ask) {
            self.run_lens_at(ask);
        }
    }

    fn run_lens_at(&mut self, ask: Ask) {
        let Some(doc) = self.documents.get(&ask.document) else {
            return;
        };
        let text = doc.rope.slice(..);
        let line = text.char_to_line(cursor::cursor_position(text, ask.range));
        let seq = doc.lenses.list.map_or(0, |(seq, _)| seq);
        match doc.lenses.found(&doc.rope, doc.version, line) {
            Found::Nothing => self.set_message("no code lens on this line or above it"),
            Found::Outdated => {
                self.set_message("the text changed: save the file to update its code lenses");
            }
            Found::Waiting => self.asks.lens = Some(ask),
            Found::Unresolved(lenses) => {
                let document = ask.document;
                if let Some(doc) = self.documents.get_mut(&document) {
                    for lens in &mut doc.lenses.lenses {
                        if lenses.contains(&lens.index) {
                            lens.stage = Stage::Resolving;
                        }
                    }
                }
                self.requests
                    .push(Request::Lsp(LspRequest::ResolveCodeLenses {
                        document,
                        seq,
                        lenses,
                    }));
                self.asks.lens = Some(ask);
            }
            Found::Ready(lenses) => {
                if let [(index, _)] = lenses.as_slice() {
                    self.run_lens(ask.document, seq, *index);
                    return;
                }
                let items = lenses
                    .into_iter()
                    .map(|(index, title)| {
                        Item::new(
                            [Cell::matched(title)],
                            Target::Lens {
                                document: ask.document,
                                seq,
                                index,
                            },
                        )
                    })
                    .collect();
                self.open_picker(PickerKind::CodeLenses, items, false);
            }
        }
    }

    /// Runs lens `index` of the answer `seq`.
    pub(crate) fn run_lens(&mut self, document: DocumentId, seq: u64, index: usize) {
        self.requests.push(Request::Lsp(LspRequest::RunCodeLens {
            document,
            seq,
            index,
        }));
    }
}

#[allow(clippy::unnecessary_wraps)]
fn code_lens(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().ask_code_lens();
    Ok(())
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use glyph_core::Edit;
    use proptest::prelude::*;

    use super::*;

    fn lens(pos: usize, title: Option<&str>) -> CodeLens {
        CodeLens {
            pos,
            title: title.map(str::to_owned),
        }
    }

    fn asking(rope: &Rope, seq: u64) -> Asking {
        Asking {
            seq,
            version: 0,
            since: ChangeSet::identity(rope.len_chars()),
        }
    }

    fn state(rope: &Rope, lenses: Vec<CodeLens>) -> LensState {
        let mut state = LensState::default();
        state.replace(&asking(rope, 1), lenses);
        state
    }

    fn rows(state: &mut LensState, rope: &Rope) -> Vec<(usize, String)> {
        state
            .blocks(rope, 4)
            .iter()
            .map(|block| (block.line, block.rows[0].text.clone()))
            .collect()
    }

    fn ready(lenses: &[(usize, &str)]) -> Found {
        Found::Ready(
            lenses
                .iter()
                .map(|&(index, title)| (index, title.to_owned()))
                .collect(),
        )
    }

    #[test]
    fn lenses_of_a_line_share_a_row_indented_like_it() {
        let rope = Rope::from_str("a\n \t b\nc");
        let mut state = state(
            &rope,
            vec![
                lens(7, Some("last")),
                lens(5, Some("Run\n test")),
                lens(5, Some("Debug")),
                lens(0, Some("")),
                lens(0, None),
            ],
        );
        assert_eq!(
            rows(&mut state, &rope),
            [
                (1, "     Run test | Debug".to_owned()),
                (2, "last".to_owned())
            ]
        );
        let blocks = state.blocks(&rope, 4);
        assert_eq!(
            blocks[0].rows[0].spans,
            [RoleSpan {
                bytes: 5..21,
                role: Role::Inlay
            }]
        );
    }

    #[test]
    fn a_late_answer_moves_through_the_edits_and_a_deleted_place_drops_its_lens() {
        let rope = Rope::from_str("ab\ncd\nef");
        let mut state = state(&rope, vec![lens(0, Some("one")), lens(3, Some("two"))]);
        state.asking = Some(asking(&rope, 2));
        let changes = ChangeSet::from_edits(8, [Edit::insert(3, "x\n")])
            .unwrap_or_else(|err| panic!("{err}"));
        let text = Rope::from_str("ab\nx\ncd\nef");
        state.edited(&changes, Some(&rope), &text);
        assert_eq!(
            rows(&mut state, &text),
            [(0, "one".to_owned()), (2, "two".to_owned())]
        );
        let late = state.asking.take().unwrap_or_else(|| panic!("asked"));
        state.replace(&late, vec![lens(6, Some("three"))]);
        assert_eq!(rows(&mut state, &text), [(3, "three".to_owned())]);
        let changes =
            ChangeSet::from_edits(10, [Edit::delete(7, 10)]).unwrap_or_else(|err| panic!("{err}"));
        state.edited(&changes, Some(&text), &Rope::from_str("ab\nx\ncd"));
        assert!(state.lenses.is_empty());
        assert_eq!(state.blocks(&text, 4), []);
    }

    #[test]
    fn a_lens_to_resolve_keeps_the_title_its_place_had() {
        let rope = Rope::from_str("ab\ncd\nef");
        let mut state = state(
            &rope,
            vec![
                lens(0, Some("run")),
                lens(3, Some("1 reference")),
                lens(3, Some("2 implementations")),
            ],
        );
        state.replace(
            &asking(&rope, 2),
            vec![lens(3, None), lens(3, None), lens(6, None)],
        );
        assert_eq!(
            rows(&mut state, &rope),
            [(1, "1 reference | 2 implementations".to_owned())]
        );
        assert_eq!(state.resolve_on(&rope, &[0..2]), [0, 1]);
        assert_eq!(state.resolve_on(&rope, &[0..2]), Vec::<usize>::new());
        assert_eq!(state.resolve_on(&rope, &[2..3]), [2]);
    }

    #[test]
    fn the_lenses_found_are_the_lines_or_the_nearest_above() {
        let rope = Rope::from_str("ab\ncd\nef\ngh");
        let state = state(
            &rope,
            vec![
                lens(0, Some("run")),
                lens(0, Some("debug")),
                lens(3, Some("")),
                lens(6, Some("one")),
            ],
        );
        assert_eq!(state.found(&rope, 0, 3), ready(&[(3, "one")]));
        assert_eq!(state.found(&rope, 0, 2), ready(&[(3, "one")]));
        assert_eq!(state.found(&rope, 0, 1), ready(&[(0, "run"), (1, "debug")]));
        assert_eq!(state.found(&rope, 9, 0), ready(&[(0, "run"), (1, "debug")]));
        assert_eq!(LensState::default().found(&rope, 0, 3), Found::Nothing);
    }

    #[test]
    fn lenses_to_resolve_are_found_until_the_text_changes() {
        let rope = Rope::from_str("ab\ncd");
        let mut state = state(&rope, vec![lens(0, Some("run")), lens(3, None)]);
        assert_eq!(state.found(&rope, 0, 1), Found::Unresolved(vec![1]));
        assert_eq!(state.found(&rope, 1, 1), ready(&[(0, "run")]));
        state.lenses[1].title = "old".to_owned();
        assert_eq!(state.found(&rope, 1, 1), Found::Outdated);
        state.resolve_on(&rope, &[1..2]);
        assert_eq!(state.found(&rope, 1, 1), Found::Waiting);
        let first = LensState {
            asking: Some(asking(&rope, 1)),
            ..LensState::default()
        };
        assert_eq!(first.found(&rope, 0, 1), Found::Waiting);
    }

    #[test]
    fn a_list_or_an_ask_alone_is_held() {
        assert!(!LensState::default().holds());
        let listed = LensState {
            list: Some((1, 0)),
            ..LensState::default()
        };
        assert!(listed.holds());
        let asked = LensState {
            asked: Some(0),
            ..LensState::default()
        };
        assert!(asked.holds());
    }

    #[test]
    fn clearing_and_replacing_lenses_raise_the_stamp_each_time() {
        let rope = Rope::from_str("a\n");
        let mut state = LensState::default();
        for stamp in 1..=2 {
            state.clear();
            assert_eq!(state.stamp, stamp);
        }
        let mut state = LensState::default();
        for stamp in 1..=2 {
            state.replace(&asking(&rope, 1), vec![lens(0, Some("one"))]);
            assert_eq!(state.stamp, stamp);
        }
    }

    fn edit(rope: &Rope, edits: Vec<Edit>) -> (ChangeSet, Rope) {
        let changes =
            ChangeSet::from_edits(rope.len_chars(), edits).unwrap_or_else(|err| panic!("{err}"));
        let mut after = rope.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        (changes, after)
    }

    #[test]
    fn the_stamp_rises_only_when_rows_change() {
        let rope = Rope::from_str("a\n  b\nc\n");
        let mut state = state(&rope, vec![lens(4, Some("one"))]);
        let mut stamp = state.stamp;
        assert_eq!(rows(&mut state, &rope), [(1, "  one".to_owned())]);
        assert_eq!(state.stamp, stamp, "building them changes none");
        let mut text = rope;
        for (at, typed, raised, shown) in [
            (0, "x", false, (1, "  one")),
            (6, "x", false, (1, "  one")),
            (8, "\n", false, (1, "  one")),
            (3, " ", true, (1, "   one")),
            (0, "\n", true, (2, "   one")),
        ] {
            let (changes, after) = edit(&text, vec![Edit::insert(at, typed)]);
            state.edited(&changes, Some(&text), &after);
            text = after;
            assert_eq!(state.stamp > stamp, raised, "{typed:?} at {at}");
            stamp = state.stamp;
            assert_eq!(rows(&mut state, &text), [(shown.0, shown.1.to_owned())]);
        }
        let (changes, after) = edit(&text, vec![Edit::insert(0, "\n")]);
        state.edited(&changes, None, &after);
        assert!(state.stamp > stamp, "without the text before");
        assert_eq!(rows(&mut state, &after), [(3, "   one".to_owned())]);
    }

    #[test]
    fn only_an_edit_with_lenses_has_the_rows_built_again() {
        let rope = Rope::from_str("a\nb\n");
        let (insert, after) = edit(&rope, vec![Edit::insert(0, "x")]);
        let mut none = LensState::default();
        none.edited(&insert, None, &after);
        assert_eq!(none.stamp, 0);
        let mut some = state(&rope, vec![lens(2, Some("one"))]);
        let stamp = some.stamp;
        some.edited(&ChangeSet::identity(4), None, &rope);
        assert_eq!(some.stamp, stamp);
        some.edited(&insert, None, &after);
        assert_eq!(some.stamp, stamp + 1);
    }

    fn piece() -> impl Strategy<Value = String> {
        prop::sample::select(vec![
            "a", "bc", " ", "\t", "é", "\n", "\r", "\r\n", "a\n b\n", "",
        ])
        .prop_map(str::to_owned)
    }

    proptest! {
        #[test]
        fn rows_after_edits_equal_rows_built_in_full(
            text in proptest::collection::vec(piece(), 0..40),
            titles in proptest::collection::vec(0usize..4, 1..8),
            steps in proptest::collection::vec(
                proptest::collection::vec((0usize..30, 0usize..6, piece()), 1..5),
                1..6,
            ),
        ) {
            let mut rope = Rope::from_str(&text.concat());
            let lenses = (0..=rope.len_chars())
                .zip(titles.iter().cycle())
                .filter_map(|(at, title)| match title {
                    0 => None,
                    1 => Some(lens(at, Some(""))),
                    _ => Some(lens(at, Some(&at.to_string()))),
                })
                .collect();
            let mut state = state(&rope, lenses);
            let mut shown = state.blocks(&rope, 4).to_vec();
            for step in steps {
                let len = rope.len_chars();
                let mut from = 0;
                let mut edits = Vec::new();
                for (skip, delete, insert) in step {
                    let start = from + skip;
                    if start > len {
                        break;
                    }
                    let end = (start + delete).min(len);
                    edits.push(Edit::replace(start, end, insert));
                    from = end + 1;
                }
                let (changes, after) = edit(&rope, edits);
                let stamp = state.stamp;
                state.edited(&changes, Some(&rope), &after);
                let full = build_blocks(&state.lenses, &after, 4);
                prop_assert_eq!(state.blocks(&after, 4), &full, "{:?} to {:?}", rope, after);
                prop_assert_eq!(state.stamp != stamp, full != shown, "{:?} to {:?}", rope, after);
                shown = full;
                rope = after;
            }
        }
    }
}
