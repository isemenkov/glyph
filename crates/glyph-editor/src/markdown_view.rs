//! The rendered view of a Markdown document: which chars of a line it
//! draws as another text, or not at all. The text, its offsets and what
//! is copied stay those of the source.

mod table;

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use glyph_core::grapheme::prev_grapheme_boundary;
use glyph_core::{ChangeSet, Rope, RopeSlice, Selection};
use glyph_syntax::{
    Conceal, ConcealKind, HIGHLIGHT_LINE_LIMIT, Syntax, Tree, conceals, link_definitions, table_at,
};

use crate::agent::AgentPart;
use crate::agent::conversation::Transcript;
use crate::code_block::{BlockEdges, BlocksState};
use crate::command::{Command, Context, Scope};
use crate::cursor;
use crate::document::{Document, DocumentId};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::conflict::{Conflict, conflicts_in};
use crate::line_map::{StandIn, is_drawn, stand_in_at};
use crate::line_spans::{LineStore, touched_lines};
use crate::mode::Mode;
use crate::rows::Top;
use crate::view::{View, ViewId};
use crate::wrap::{Measure, line_width};
use table::{TABLE_ROWS, TableLayout};

const BULLET: &str = "•";
/// Before the row of a call, in the color of its state.
const CALL: &str = "●";
const UNCHECKED: &str = "□";
const CHECKED: &str = "✓";
const QUOTE: &str = "│";
const LINE: &str = "─";

/// Lines read from the tree at a time.
const CHUNK: usize = 32;
/// Lines kept before the cache starts over.
const KEPT_LINES: usize = 4096;
/// The most ranges whose lines are worth finding ahead.
const FEW_RANGES: usize = 16;
/// The fewest cells a thematic break draws.
const LEAST_RULE: usize = 3;

pub(crate) const BUILTIN: [Command; 1] = [Command {
    name: "toggle_markdown_view",
    doc: "Show Markdown rendered in the view, or as it is written; from the prompt to an agent, in the conversation above.",
    run: toggle_markdown_view,
    scope: Scope::Text,
}];

/// What a rendered view of a document draws otherwise, per line, for its
/// text and its tree. Edits move it as `LineSpans`; a new tree drops the
/// lines it may have changed.
#[derive(Debug, Clone, Default)]
pub(crate) struct ConcealCache {
    store: LineStore<LineView>,
    /// Whether link targets stay in view.
    targets: bool,
    /// The labels links may name; `None` until a line has such a link.
    definitions: Option<HashSet<Box<str>>>,
    /// Whether text that may be a definition changed since they were read.
    stale: bool,
}

#[derive(Debug, Clone)]
struct LineView {
    stand_ins: Arc<[StandIn]>,
    /// Which of them is a thematic break, drawn as wide as the view.
    rule: Option<usize>,
    /// The table the line is a row of, and the row.
    table: Option<(Arc<TableLayout>, usize)>,
    /// Read from a tree older than the text.
    early: bool,
}

impl ConcealCache {
    pub(crate) fn clear(&mut self) {
        self.store.known.clear();
        self.definitions = None;
        self.stale = false;
    }

    /// After `changes` turned `before` into `after`: drops the lines the
    /// changes touched and the tables with one of them, and moves the
    /// others.
    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: &Rope, after: &Rope) {
        let tables = self.store.known.values().any(|line| line.table.is_some());
        let touched = if tables || self.definitions.is_some() {
            touched_lines(changes, before, after)
        } else {
            Vec::new()
        };
        if self.definitions.is_some() && !self.stale {
            let mut shift = 0;
            self.stale = touched.iter().any(|run| {
                let start = run.old.start.saturating_add_signed(shift);
                shift = run.shift;
                let end = run.old.end.saturating_add_signed(shift);
                may_define(before, run.old.clone()) || may_define(after, start..end)
            });
        }
        if tables {
            self.store.known.retain(|&line, view| {
                view.table.as_ref().is_none_or(|(table, row)| {
                    let start = line.saturating_sub(*row);
                    let end = start + table.rows.len();
                    let next = touched.partition_point(|run| run.old.end <= start);
                    touched.get(next).is_none_or(|run| run.old.start >= end)
                })
            });
        }
        self.store.edited(changes, before, after);
    }

    /// After a new tree that differs from the old one in `changed`: drops
    /// those bytes' lines with the lines up to the next blank ones, as
    /// marks pair within a paragraph, and the lines read before it. All
    /// without `changed`.
    pub(crate) fn reparsed(&mut self, text: &Rope, changed: Option<&[Range<usize>]>) {
        let Some(changed) = changed else {
            self.store.known.clear();
            self.stale = true;
            return;
        };
        if self.definitions.is_some() && !self.stale {
            self.stale = changed.iter().any(|range| {
                let start = range.start.min(text.len_bytes());
                let end = range.end.clamp(start, text.len_bytes());
                may_define(text, text.byte_to_line(start)..text.byte_to_line(end) + 1)
            });
        }
        self.store.known.retain(|_, line| !line.early);
        for range in changed {
            let (Some((&low, _)), Some((&high, _))) = (
                self.store.known.first_key_value(),
                self.store.known.last_key_value(),
            ) else {
                return;
            };
            let start = range.start.min(text.len_bytes());
            let end = range.end.clamp(start, text.len_bytes());
            let mut first = text.byte_to_line(start);
            let mut last = text.byte_to_line(end.saturating_sub(1).max(start));
            if first > high || last < low {
                first = first.min(high + 1);
                last = last.max(low.saturating_sub(1));
            }
            while first > low && !is_blank(text, first - 1) {
                first -= 1;
            }
            while last < high && last + 1 < text.len_lines() && !is_blank(text, last + 1) {
                last += 1;
            }
            self.store.remove(first..last + 1);
        }
    }

    /// Reads the labels links may name when they are not known, or may be
    /// others in a tree that is up to date; drops all lines when they
    /// changed.
    fn define(&mut self, syntax: &Syntax, text: &Rope) {
        if self.definitions.is_some() && (!self.stale || syntax.needs_parse()) {
            return;
        }
        let labels = link_definitions(syntax, text);
        if self.definitions.as_ref().is_some_and(|old| *old != labels) {
            self.store.known.clear();
        }
        self.definitions = Some(labels);
        self.stale = syntax.needs_parse();
    }

    /// The line's view, read with those around it when not known yet.
    fn line(
        &mut self,
        syntax: &Syntax,
        text: &Rope,
        line: usize,
        (targets, rendered): (bool, &dyn Fn(usize) -> bool),
    ) -> Option<LineView> {
        self.store.fit(text);
        if self.targets != targets {
            self.store.known.clear();
            self.targets = targets;
        }
        if self.definitions.is_some() {
            self.define(syntax, text);
        }
        if let Some(view) = self.store.known.get(&line) {
            return Some(view.clone());
        }
        if self.store.known.len() >= KEPT_LINES {
            self.store.known.clear();
        }
        let first = line - line % CHUNK;
        self.read(syntax, text, first..first + CHUNK, rendered);
        self.store.known.get(&line).cloned()
    }

    /// Reads the lines of `lines` not known yet, consecutive ones in one
    /// query. Lines over `HIGHLIGHT_LINE_LIMIT` show as written.
    fn read(
        &mut self,
        syntax: &Syntax,
        text: &Rope,
        lines: Range<usize>,
        rendered: &dyn Fn(usize) -> bool,
    ) {
        let early = syntax.needs_parse();
        let end = lines.end.min(text.len_lines());
        let mut at = lines.start;
        while at < end {
            if self.store.known.contains_key(&at) {
                at += 1;
                continue;
            }
            let from = at;
            while at < end
                && !self.store.known.contains_key(&at)
                && text.line(at).len_bytes() <= HIGHLIGHT_LINE_LIMIT
            {
                at += 1;
            }
            if at == from {
                self.store.known.insert(
                    at,
                    LineView {
                        stand_ins: Arc::default(),
                        rule: None,
                        table: None,
                        early,
                    },
                );
                at += 1;
                continue;
            }
            let tables = self.read_run(syntax, text, from..at, early);
            for table in tables {
                self.lay_out(syntax, text, &table, rendered);
            }
        }
    }

    /// Reads `lines` in one query; the tables found in them.
    fn read_run(
        &mut self,
        syntax: &Syntax,
        text: &Rope,
        lines: Range<usize>,
        early: bool,
    ) -> Vec<Range<usize>> {
        let bytes = text.line_to_byte(lines.start)..text.line_to_byte(lines.end);
        let found = conceals(syntax, text, bytes);
        if self.definitions.is_none() && found.items.iter().any(|item| item.reference.is_some()) {
            self.define(syntax, text);
        }
        for (line, (stand_ins, rule)) in
            lines.clone().zip(self.stand_ins(text, lines, &found.items))
        {
            self.store.known.insert(
                line,
                LineView {
                    stand_ins: stand_ins.into(),
                    rule,
                    table: None,
                    early,
                },
            );
        }
        found.tables
    }

    /// The stand-ins `items` make on each of `lines`, and which of a
    /// line's is a thematic break.
    fn stand_ins(
        &self,
        text: &Rope,
        lines: Range<usize>,
        items: &[Conceal],
    ) -> Vec<(Vec<StandIn>, Option<usize>)> {
        let mut out = vec![(Vec::new(), None); lines.len()];
        for item in items {
            let Some((bytes, shown)) = self.shown(item) else {
                continue;
            };
            let line = text.byte_to_line(bytes.start);
            let start = text.line_to_char(line);
            let Some((stand_ins, rule)) = line
                .checked_sub(lines.start)
                .and_then(|line| out.get_mut(line))
            else {
                continue;
            };
            let chars =
                text.byte_to_char(bytes.start) - start..text.byte_to_char(bytes.end) - start;
            if item.kind == ConcealKind::Rule {
                *rule = Some(stand_ins.len());
            }
            let shown = if item.kind == ConcealKind::Underline {
                LINE.repeat(chars.len()).into()
            } else {
                shown.into()
            };
            stand_ins.push(StandIn { chars, text: shown });
        }
        out
    }

    /// The bytes of `item` drawn otherwise and what stands there; `None`
    /// when it shows as written.
    fn shown(&self, item: &Conceal) -> Option<(Range<usize>, &'static str)> {
        if let Some(reference) = &item.reference {
            let known = self
                .definitions
                .as_ref()
                .is_some_and(|labels| labels.contains(&reference.label));
            if !known || (self.targets && !reference.named) {
                return None;
            }
        }
        let shown = match item.kind {
            ConcealKind::TargetEnd if self.targets => return None,
            ConcealKind::Target { .. } if self.targets => {
                return Some((item.bytes.start..item.bytes.start + 1, " "));
            }
            ConcealKind::Target { titled: true } => " ",
            ConcealKind::Mark | ConcealKind::TargetEnd | ConcealKind::Target { .. } => "",
            ConcealKind::Bullet => BULLET,
            ConcealKind::Unchecked => UNCHECKED,
            ConcealKind::Checked => CHECKED,
            ConcealKind::Quote => QUOTE,
            ConcealKind::Rule | ConcealKind::Underline => LINE,
        };
        Some((item.bytes.clone(), shown))
    }

    /// Lays out the table on `bytes` and gives its known lines their rows.
    fn lay_out(
        &mut self,
        syntax: &Syntax,
        text: &Rope,
        bytes: &Range<usize>,
        rendered: &dyn Fn(usize) -> bool,
    ) {
        let first = text.byte_to_line(bytes.start.min(text.len_bytes()));
        if self
            .store
            .known
            .get(&first)
            .is_some_and(|line| line.table.is_some())
        {
            return;
        }
        let Some(table) = table_at(syntax, text, bytes.start) else {
            return;
        };
        let lines = first..first + table.rows.len();
        if table.rows.len() > TABLE_ROWS
            || lines.end > text.len_lines()
            || !lines.clone().all(rendered)
        {
            return;
        }
        let whole = text.line_to_byte(lines.start)..text.line_to_byte(lines.end);
        if self.definitions.is_none() {
            self.define(syntax, text);
        }
        let found = conceals(syntax, text, whole);
        let marks: Vec<Arc<[StandIn]>> = self
            .stand_ins(text, lines.clone(), &found.items)
            .into_iter()
            .map(|(stand_ins, _)| stand_ins.into())
            .collect();
        let Some(layout) = table::layout(&table, text, |line| Arc::clone(&marks[line - first]))
        else {
            return;
        };
        let layout = Arc::new(layout);
        for (row, line) in lines.enumerate() {
            if let Some(view) = self.store.known.get_mut(&line) {
                view.table = Some((Arc::clone(&layout), row));
            }
        }
    }
}

/// Whether `lines` hold what every link definition has.
fn may_define(text: &Rope, lines: Range<usize>) -> bool {
    let end = text.line_to_char(lines.end.min(text.len_lines()));
    let start = text.line_to_char(lines.start.min(text.len_lines()));
    let mut last = ' ';
    text.slice(start.min(end)..end)
        .chars()
        .any(|c| std::mem::replace(&mut last, c) == ']' && c == ':')
}

fn is_blank(text: &Rope, line: usize) -> bool {
    text.line(line).chars().all(char::is_whitespace)
}

/// Which lines of a document may be rendered.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Within<'a> {
    All,
    /// What the agent says and what the user sent it; questions, calls
    /// and outputs show all a yes allows, as written.
    Conversation(&'a Transcript),
    /// The lines before this one: a plan without what comes with it.
    /// Its link targets stay in view, as a yes accepts them.
    Plan(usize),
}

impl Within<'_> {
    fn holds(&self, text: &Rope, line: usize) -> bool {
        match self {
            Self::All => true,
            Self::Conversation(transcript) => transcript.is_said(text.line_to_char(line)),
            Self::Plan(end) => line < *end,
        }
    }
}

/// What a view's lines are rendered from, but for its selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct State {
    document: DocumentId,
    version: u64,
    tree: Option<u64>,
    conflicts: u64,
    cells: Option<usize>,
    /// The lines of a plan before what comes with it.
    plan: Option<usize>,
    /// What the code blocks its tables and rules are fitted to come from.
    blocks: Option<BlocksState>,
}

/// The stand-ins of a view's lines without its cursors, kept from frame
/// to frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct RenderedLines {
    state: Option<State>,
    lines: BTreeMap<usize, Arc<[StandIn]>>,
}

/// How a view renders its document, for its rows.
#[derive(Debug, Clone)]
pub(crate) struct Rendered<'a> {
    doc: &'a Document,
    syntax: &'a Syntax,
    within: Within<'a>,
    selection: &'a Selection,
    /// The cells of the text's width; `None` until it is known.
    cells: Option<usize>,
    /// The text's width in pixels and the measure, when there is one.
    measured: Option<(f32, &'a Measure)>,
    /// The code blocks lines lie in, when the view draws them.
    edges: Option<BlockEdges<'a>>,
    state: State,
    kept: &'a RefCell<RenderedLines>,
    /// The lines each range of a selection of few reaches.
    reached: OnceCell<Option<Vec<Range<usize>>>>,
}

impl Rendered<'_> {
    /// Whether cursors step over hidden chars rather than having their
    /// lines drawn as written.
    pub(crate) const fn steps_over(&self) -> bool {
        self.doc.read_only.is_some()
    }

    /// What the view draws otherwise on `line`; nothing on a line it
    /// draws as written.
    pub(crate) fn stand_ins(&self, line: usize) -> Arc<[StandIn]> {
        let made = self.without_cursors(line);
        let as_written = !made.is_empty()
            && self.is_reached(line)
            && (!self.steps_over() || self.holds_hidden_cursor(line, &made));
        if as_written { Arc::default() } else { made }
    }

    fn without_cursors(&self, line: usize) -> Arc<[StandIn]> {
        if let Some(made) = self.kept.borrow().lines.get(&line) {
            return Arc::clone(made);
        }
        let made = self.make(line).unwrap_or_default();
        let lines = &mut self.kept.borrow_mut().lines;
        if lines.len() >= KEPT_LINES {
            lines.clear();
        }
        lines.insert(line, Arc::clone(&made));
        made
    }

    /// The cells a row of `line` may take: fewer in a code block.
    fn cells_of(&self, line: usize) -> Option<usize> {
        let depth = self.edges.map_or(0, |edges| edges.depth(line));
        if depth == 0 {
            return self.cells;
        }
        match self.measured {
            Some((width, measure)) => measure.cells_in(line_width(width, depth, measure.cell())),
            None => self.cells.map(|cells| cells.saturating_sub(depth + 1)),
        }
    }

    fn make(&self, line: usize) -> Option<Arc<[StandIn]>> {
        let text = &self.doc.rope;
        if line >= text.len_lines() {
            return None;
        }
        if let Within::Conversation(transcript) = self.within
            && let Some(at) = transcript.dot(text.line_to_char(line))
        {
            let chars = at..at + 1;
            let text = CALL.into();
            return Some([StandIn { chars, text }].into());
        }
        let rendered = |line: usize| self.within.holds(text, line);
        let marker = conflicts_in(self.doc.git_conflicts(), line..line + 1)
            .iter()
            .flat_map(Conflict::markers)
            .any(|(at, _)| at == line);
        if marker || !rendered(line) {
            return None;
        }
        let targets = matches!(self.within, Within::Plan(_));
        let view =
            self.doc
                .conceals
                .borrow_mut()
                .line(self.syntax, text, line, (targets, &rendered))?;
        let table = view
            .table
            .as_ref()
            .filter(|(table, _)| self.cells_of(line).is_none_or(|cells| table.width < cells))
            .and_then(|(table, row)| table.rows.get(*row));
        Some(match (table, view.rule) {
            (Some(row), _) => Arc::clone(row),
            (None, Some(rule)) => self.ruled(line, &view.stand_ins, rule),
            (None, None) => view.stand_ins,
        })
    }

    /// `stand_ins` with the thematic break `rule` as wide as the room
    /// after the chars before it.
    fn ruled(&self, line: usize, stand_ins: &[StandIn], rule: usize) -> Arc<[StandIn]> {
        let mut stand_ins = stand_ins.to_vec();
        let start = stand_ins[rule].chars.start;
        let slice = self.doc.rope.line(line);
        let room = self
            .cells_of(line)
            .unwrap_or_default()
            .saturating_sub(start.min(slice.len_chars()) + 1);
        stand_ins[rule].text = LINE.repeat(room.max(LEAST_RULE)).into();
        stand_ins.into()
    }

    /// What all lines' stand-ins depend on besides the text, as one
    /// number, never 0.
    pub(crate) fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.state.hash(&mut hasher);
        self.selection.ranges().hash(&mut hasher);
        hasher.finish().max(1)
    }

    /// The lines `range` reaches: from its first char's to its last's, a
    /// gap's own.
    fn lines_of(&self, range: glyph_core::Range) -> Range<usize> {
        let text = &self.doc.rope;
        let line = |pos: usize| text.char_to_line(pos.min(text.len_chars()));
        let (from, to) = (range.from(), range.to());
        let last = if to > from { to - 1 } else { from };
        line(from)..line(last) + 1
    }

    /// Whether a range of the selection reaches the line.
    fn is_reached(&self, line: usize) -> bool {
        let ranges = self.selection.ranges();
        let few = self.reached.get_or_init(|| {
            (ranges.len() <= FEW_RANGES)
                .then(|| ranges.iter().map(|&range| self.lines_of(range)).collect())
        });
        match few {
            Some(few) => few.iter().any(|lines| lines.contains(&line)),
            None => self.is_touched(line),
        }
    }

    /// The chars of `line` with its break; one more for the end of the
    /// text on the last line.
    fn chars(&self, line: usize) -> Range<usize> {
        let text = &self.doc.rope;
        let start = text.line_to_char(line);
        if line + 1 < text.len_lines() {
            start..text.line_to_char(line + 1)
        } else {
            start..text.len_chars() + 1
        }
    }

    /// `is_reached`, found among many ranges.
    fn is_touched(&self, line: usize) -> bool {
        let chars = self.chars(line);
        let ranges = self.selection.ranges();
        let next = ranges.partition_point(|range| {
            range.to() < chars.start || (range.to() == chars.start && range.from() < chars.start)
        });
        ranges
            .get(next)
            .is_some_and(|range| range.from() < chars.end)
    }

    /// Whether a cursor is on a char of `line` that `stand_ins` hide; not
    /// on a line that shows nothing.
    fn holds_hidden_cursor(&self, line: usize, stand_ins: &[StandIn]) -> bool {
        let text = self.doc.rope.slice(..);
        let chars = self.chars(line);
        let ranges = self.selection.ranges();
        let next = ranges.partition_point(|range| range.to() < chars.start);
        ranges[next..]
            .iter()
            .take_while(|range| range.from() < chars.end)
            .map(|&range| cursor::cursor_position(text, range))
            .any(|pos| chars.contains(&pos) && !is_drawn(stand_ins, pos - chars.start))
            && shows(text, line, stand_ins)
    }

    /// Where a cursor of a motion from `from` to `pos` stands: on `pos`,
    /// or when that char is hidden on the next one in the motion's
    /// direction that shows on the line, else on the last one the other
    /// way. `pos` too where cursors do not step over hidden chars.
    pub(crate) fn landing(&self, from: usize, pos: usize) -> usize {
        self.land(pos, Some(from))
    }

    /// Where a cursor put at `pos` without a direction stands: at the
    /// start of the text drawn there.
    pub(crate) fn nearest(&self, pos: usize) -> usize {
        self.land(pos, None)
    }

    fn land(&self, pos: usize, from: Option<usize>) -> usize {
        let text = self.doc.rope.slice(..);
        if !self.steps_over() || pos >= text.len_chars() {
            return pos;
        }
        let line = text.char_to_line(pos);
        let stand_ins = self.stand_ins(line);
        let start = text.line_to_char(line);
        let at = pos - start;
        let Some(held) = stand_in_at(&stand_ins, at) else {
            return pos;
        };
        if is_drawn(&stand_ins, at) {
            return pos;
        }
        let shown = !held.text.is_empty();
        let first = start + held.chars.start;
        if shown
            && from.is_none_or(|from| {
                if pos >= from {
                    first > from
                } else {
                    first < from
                }
            })
        {
            return first;
        }
        let after = || {
            let end = cursor::line_content_end(text, line) - start;
            let mut at = held.chars.end;
            while at < end && !is_drawn(&stand_ins, at) {
                at = stand_in_at(&stand_ins, at).map_or(at + 1, |stand_in| stand_in.chars.end);
            }
            (at < end).then_some(start + at)
        };
        let before = || {
            let mut at = held.chars.start;
            while at > 0 {
                at = prev_grapheme_boundary(text, start + at).max(start) - start;
                match stand_in_at(&stand_ins, at) {
                    None => return Some(start + at),
                    Some(held) if !held.text.is_empty() => return Some(start + held.chars.start),
                    Some(held) => at = held.chars.start,
                }
            }
            None
        };
        let found = if from.is_none_or(|from| pos >= from) {
            after().or_else(before)
        } else {
            before().or_else(after)
        };
        found.unwrap_or(pos)
    }

    /// The visible char `n` steps right of `pos` on its line, left
    /// without `right`; the last one that way past the line's.
    pub(crate) fn step(&self, pos: usize, n: usize, right: bool, mode: Mode) -> usize {
        let text = self.doc.rope.slice(..);
        let mut pos = cursor::clamp(text, pos, mode);
        for _ in 0..n {
            let to = if right {
                cursor::char_right(text, pos, 1, mode)
            } else {
                cursor::char_left(text, pos, 1, mode)
            };
            let landed = self.landing(pos, to);
            if to == pos || (landed > pos) != right || landed == pos {
                break;
            }
            pos = landed;
        }
        pos
    }

    /// Whether the char at `pos` shows, or has no line with any that does.
    pub(crate) fn is_shown(&self, pos: usize) -> bool {
        let text = self.doc.rope.slice(..);
        if pos >= text.len_chars() {
            return true;
        }
        let line = text.char_to_line(pos);
        is_drawn(&self.stand_ins(line), pos - text.line_to_char(line))
    }
}

/// Whether `line` draws anything with `stand_ins`.
fn shows(text: RopeSlice<'_>, line: usize, stand_ins: &[StandIn]) -> bool {
    let start = text.line_to_char(line);
    let end = cursor::line_content_end(text, line) - start;
    let mut at = 0;
    for stand_in in stand_ins {
        if at < stand_in.chars.start || !stand_in.text.is_empty() {
            return true;
        }
        at = stand_in.chars.end;
    }
    at < end
}

/// A view whose rows are about to change.
pub(crate) struct Reflow {
    view: ViewId,
    held: Option<Held>,
    /// Whether it is a conversation that stays at its end.
    along: bool,
}

/// Where a view's cursor row was on screen before its rows changed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held {
    pub(crate) at_start: bool,
    /// The units from the first shown row to the cursor's, while that was
    /// on screen.
    pub(crate) above: Option<usize>,
}

impl Editor {
    /// Whether the view shows its document rendered rather than as
    /// written.
    #[must_use]
    pub fn markdown_rendered(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|v| self.rendered_of(v).is_some())
    }

    /// Whether `v` is switched to show its document rendered, by its key
    /// or as conversations and plans are from the start.
    fn wants_rendered(&self, v: &View) -> bool {
        v.markdown.get(&v.document).copied().unwrap_or_else(|| {
            self.documents.get(&v.document).is_some_and(|doc| {
                matches!(
                    doc.agent,
                    Some(AgentPart::Conversation | AgentPart::Plan(_))
                )
            })
        })
    }

    /// How `v` renders its document, when it does: not while it shows
    /// changes, whose old lines and marked words are those of the source.
    pub(crate) fn rendered_of<'a>(&'a self, v: &'a View) -> Option<Rendered<'a>> {
        let doc = self.documents.get(&v.document)?;
        let syntax = doc
            .syntax
            .as_ref()
            .filter(|syntax| syntax.grammar().is_rendered() && syntax.tree().is_some())?;
        if !self.wants_rendered(v) || v.paired.is_some() || v.changes_shown() {
            return None;
        }
        let within = match doc.agent {
            None => Within::All,
            Some(AgentPart::Conversation) => Within::Conversation(self.transcript_of(v.document)?),
            Some(AgentPart::Plan(_)) => Within::Plan(self.plan_lines(v.document)?),
            Some(AgentPart::Prompt(_) | AgentPart::Usage | AgentPart::Board) => return None,
        };
        let measured = self
            .caches
            .measure()
            .filter(|_| v.text_width > 0.0)
            .map(|(measure, _)| (v.text_width, measure));
        let cells = measured
            .and_then(|(width, measure)| measure.cells_in(width))
            .or_else(|| (v.width > 0).then_some(v.width));
        let edges = self.block_edges(v);
        let state = State {
            document: v.document,
            version: doc.version,
            tree: syntax.tree().map(Tree::id),
            conflicts: doc.git_conflicts_serial(),
            cells,
            plan: match within {
                Within::Plan(lines) => Some(lines),
                Within::All | Within::Conversation(_) => None,
            },
            blocks: edges.map(|edges| edges.state()),
        };
        let mut kept = v.rendered_lines.borrow_mut();
        if kept.state != Some(state) {
            kept.state = Some(state);
            kept.lines.clear();
        }
        drop(kept);
        Some(Rendered {
            doc,
            syntax,
            within,
            selection: &v.selection,
            cells,
            measured,
            edges,
            state,
            kept: &v.rendered_lines,
            reached: OnceCell::new(),
        })
    }

    /// What the rendered lines the view shows depend on, as one number
    /// that is another one when they changed; 0 while the view shows its
    /// document as written.
    #[must_use]
    pub fn rendered_generation(&self, view: ViewId) -> u64 {
        let Some((v, rendered)) = self
            .views
            .get(&view)
            .and_then(|v| Some((v, self.rendered_of(v)?)))
        else {
            return 0;
        };
        let mut hasher = DefaultHasher::new();
        rendered.state.hash(&mut hasher);
        for line in v.top.line..=v.top.line + v.height {
            if rendered.is_reached(line) {
                (line, rendered.stand_ins(line).is_empty()).hash(&mut hasher);
            }
        }
        hasher.finish().max(1)
    }

    /// Shows the document of `view` rendered, or as written when it is;
    /// whether it is rendered now, `None` for one that is no Markdown.
    fn toggle_markdown(&mut self, view: ViewId) -> Option<bool> {
        let v = self.views.get(&view)?;
        let doc = self.documents.get(&v.document)?;
        let markdown = doc
            .syntax
            .as_ref()
            .is_some_and(|syntax| syntax.grammar().is_rendered());
        let written = matches!(
            doc.agent,
            Some(AgentPart::Usage | AgentPart::Board | AgentPart::Prompt(_))
        );
        if !markdown || written {
            return None;
        }
        let document = v.document;
        let on = !self.wants_rendered(v);
        let held = self.held(view);
        if let Some(v) = self.views.get_mut(&view) {
            v.markdown.insert(document, on);
        }
        self.rendered_again(view, held);
        Some(on)
    }

    /// Where the view's cursor row is on screen.
    pub(crate) fn held(&self, view: ViewId) -> Option<Held> {
        let v = self.views.get(&view)?;
        let above = self
            .cursor_line_shown(v)
            .then(|| {
                let layout = self.layout_of(v)?;
                Some(layout.units_between(v.top, self.cursor_row(v, &layout)?))
            })
            .flatten();
        Some(Held {
            at_start: v.top == Top::default(),
            above,
        })
    }

    /// Puts the view's cursor row back where it was on screen; a view at
    /// the start of its text stays there while its cursor shows.
    pub(crate) fn hold(&mut self, view: ViewId, held: Held) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let top = if held.at_start {
            Some(Top::default())
        } else {
            held.above.and_then(|above| {
                let layout = self.layout_of(v)?;
                Some(layout.backward_units(self.cursor_row(v, &layout)?, above))
            })
        };
        let follow = v.follow;
        if let Some(top) = top
            && let Some(v) = self.views.get_mut(&view)
        {
            v.top = top;
            if held.at_start && held.above.is_some() {
                self.scroll_to_cursor_keeping(view, false);
                if let Some(v) = self.views.get_mut(&view) {
                    v.follow = follow;
                }
            }
        }
    }

    /// After the view's lines were rendered anew: a cursor that now stands
    /// on a hidden char moves to one that shows, and its row stays where
    /// it was on screen.
    fn rendered_again(&mut self, view: ViewId, held: Option<Held>) {
        self.leave_hidden(view);
        self.sync_view_diagnostics(view);
        if let Some(held) = held {
            self.hold(view, held);
        }
    }

    /// Moves the lone cursor of a read-only rendered view off a hidden
    /// char.
    pub(crate) fn leave_hidden(&mut self, view: ViewId) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(doc) = self.documents.get(&v.document) else {
            return;
        };
        let text = doc.rope.slice(..);
        let range = v.selection.primary();
        let lone =
            v.selection.len() == 1 && cursor::block_at(text, range.from()).to() >= range.to();
        if !lone || doc.read_only.is_none() {
            return;
        }
        let pos = range.from();
        // Made for a selection elsewhere, or the cursor's own line would
        // show as written.
        let away = Selection::point(text.len_chars());
        let Some(rendered) = self.rendered_of(v).map(|rendered| Rendered {
            selection: &away,
            reached: OnceCell::new(),
            ..rendered
        }) else {
            return;
        };
        let to = rendered.nearest(pos);
        if to == pos {
            return;
        }
        let range = cursor::place(text, to, self.window.mode);
        if let Some(v) = self.views.get_mut(&view) {
            v.selection = Selection::single(range.anchor, range.head);
        }
    }

    /// The views showing `document` whose rows its tree makes, rendered or
    /// wrapped in code blocks, for `reflowed` after its tree changed.
    pub(crate) fn before_reparse(&self, document: DocumentId) -> Vec<Reflow> {
        let Some(syntax) = self
            .documents
            .get(&document)
            .and_then(|doc| doc.syntax.as_ref())
        else {
            return Vec::new();
        };
        let (rendered, blocks) = (
            syntax.grammar().is_rendered(),
            syntax.grammar().has_blocks(),
        );
        self.reflows(|v| {
            v.document == document
                && (rendered && self.wants_rendered(v) || blocks && self.wraps_in_blocks(v))
        })
    }

    /// Whether the code blocks around a line decide how `v` wraps it.
    pub(crate) fn wraps_in_blocks(&self, v: &View) -> bool {
        self.settings.code_blocks() && v.paired.is_none() && self.wrap_of(v).is_some()
    }

    /// The views that `of` holds for and where their cursors are on screen,
    /// before their rows change.
    pub(crate) fn reflows(&self, of: impl Fn(&View) -> bool) -> Vec<Reflow> {
        self.views
            .iter()
            .filter(|(_, v)| of(v))
            .map(|(&view, _)| Reflow {
                view,
                held: self.held(view),
                along: self.conversation_goes_along(view),
            })
            .collect()
    }

    /// Puts the cursor rows of the views back where they were on screen
    /// after their rows changed; a conversation at its end stays there.
    pub(crate) fn reflowed(&mut self, before: Vec<Reflow>) {
        for Reflow { view, held, along } in before {
            self.rendered_again(view, held);
            if along {
                self.keep_at_end(view);
            }
        }
    }
}

#[allow(clippy::unnecessary_wraps)]
fn toggle_markdown_view(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let view = match ctx.document().agent {
        Some(AgentPart::Prompt(conversation)) => ctx
            .editor()
            .view_above_prompt(conversation)
            .unwrap_or_else(|| ctx.view_id()),
        _ => ctx.view_id(),
    };
    let editor = ctx.editor_mut();
    let message = match editor.toggle_markdown(view) {
        Some(true) => "Markdown rendered",
        Some(false) => "Markdown as written",
        None => "not a Markdown document",
    };
    editor.set_message(message);
    Ok(())
}
