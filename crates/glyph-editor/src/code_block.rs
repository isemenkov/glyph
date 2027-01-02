//! Code blocks: the multi-line blocks around a view's lines, from the
//! grammar's `blocks.scm` or, without one, from indentation, each with
//! its nesting depth and the indentation of its first line. Those of a
//! conversation with an agent come from what it says and does, of one line
//! too, and from the grammar only inside its prose.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use glyph_core::{ChangeSet, Operation, Rope, RopeSlice};
use glyph_syntax::{Grammar, Syntax, Tree};

use crate::agent::Given;
use crate::agent::look::{AgentBox, Boxed};
use crate::cursor::cursor_position;
use crate::document::{Document, DocumentId};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::view::{View, ViewId};

/// The blocks a view was given last, for frames over the same lines of
/// the same text and tree.
#[derive(Debug)]
pub(crate) struct Blocked {
    document: DocumentId,
    version: u64,
    grammar: Option<Grammar>,
    tree: Option<u64>,
    given: Option<(u64, u64, usize)>,
    lines: Range<usize>,
    tab_width: usize,
    /// The cursor's line when it is outside `lines`, with its block.
    away: Option<(usize, Option<CodeBlock>)>,
    blocks: Arc<[CodeBlock]>,
}

/// A block of two or more lines, in a conversation of one or more.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeBlock {
    pub lines: RangeInclusive<usize>,
    /// 1 for the outermost; blocks on the same lines are one level.
    pub depth: usize,
    /// The first line's leading whitespace in cells, tabs expanded; 0 for
    /// a box of a conversation.
    pub indent: usize,
    /// What a box of a conversation is around; `None` for one of code.
    pub of: Option<AgentBox>,
}

impl CodeBlock {
    #[must_use]
    pub fn contains(&self, line: usize) -> bool {
        self.lines.contains(&line)
    }
}

/// The blocks a view draws and the one holding its primary cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeBlocks {
    /// The blocks overlapping the asked lines, sorted by first line, the
    /// longer first on one line.
    pub blocks: Arc<[CodeBlock]>,
    /// The innermost block holding the cursor's line; on a line that
    /// closes one block and opens another, the one it opens.
    pub cursor: Option<CodeBlock>,
}

impl Editor {
    /// Whether document views tint their blocks; off drops the edges
    /// documents keep for them.
    pub fn set_code_blocks(&mut self, on: bool) {
        if self.settings.code_blocks() == on {
            return;
        }
        let wrapped = self.reflows(|v| self.wrap_of(v).is_some());
        if !on {
            self.drop_block_edges();
        }
        self.settings.set_code_blocks(on);
        self.reflowed(wrapped);
    }

    #[must_use]
    pub const fn code_blocks_on(&self) -> bool {
        self.settings.code_blocks()
    }

    /// The cells between tab stops, for the indent of blocks.
    pub fn set_tab_width(&mut self, cells: u16) {
        let cells = usize::from(cells.max(1));
        if cells == self.settings.tab_width() {
            return;
        }
        let wrapped = self.reflows(|v| self.wraps_in_blocks(v));
        self.drop_block_edges();
        self.settings.set_tab_width(cells);
        self.reflowed(wrapped);
    }

    fn drop_block_edges(&mut self) {
        for doc in self.documents.values_mut() {
            doc.block_edges.get_mut().clear();
        }
    }

    /// The blocks of the view's document overlapping `lines` and the
    /// block holding its primary cursor; none with code blocks off, in
    /// the git log or before a grammar's first tree. Each view's last
    /// blocks are kept while its document, version, tree and lines stay
    /// the same, so moving the cursor on screen finds them again; a
    /// cursor off `lines` looks its block up on its own line.
    #[must_use]
    pub fn code_blocks(&self, view: ViewId, lines: Range<usize>) -> CodeBlocks {
        let Some((v, doc)) = self
            .views
            .get(&view)
            .and_then(|v| self.documents.get(&v.document).map(|doc| (v, doc)))
        else {
            return CodeBlocks::default();
        };
        let Some(edges) = self.block_edges(v) else {
            return CodeBlocks::default();
        };
        let text = &doc.rope;
        let line = text.char_to_line(cursor_position(text.slice(..), v.selection.primary()));
        let away = (!lines.contains(&line)).then_some(line);
        let syntax = doc.syntax.as_ref();
        let grammar = syntax.map(Syntax::grammar);
        let tree = syntax.and_then(|syntax| syntax.tree().map(Tree::id));
        let given = edges.given.map(Given::state);
        let mut blocked = self.caches.blocked().borrow_mut();
        let kept = blocked.get(&view).filter(|last| {
            last.document == v.document
                && last.version == doc.version
                && last.grammar == grammar
                && last.tree == tree
                && last.given == given
                && last.lines == lines
                && last.tab_width == self.settings.tab_width()
                && last.away.as_ref().map(|(at, _)| *at) == away
        });
        if let Some(last) = kept {
            let cursor = match &last.away {
                Some((_, block)) => block.clone(),
                None => innermost(last.blocks.iter(), line).cloned(),
            };
            return CodeBlocks {
                blocks: Arc::clone(&last.blocks),
                cursor,
            };
        }
        let blocks: Arc<[CodeBlock]> = edges.blocks(lines.clone()).into();
        let away = away.map(|at| (at, innermost(&edges.blocks(at..at + 1), at).cloned()));
        let cursor = match &away {
            Some((_, block)) => block.clone(),
            None => innermost(blocks.iter(), line).cloned(),
        };
        blocked.retain(|id, _| self.views.contains_key(id));
        blocked.insert(
            view,
            Blocked {
                document: v.document,
                version: doc.version,
                grammar,
                tree,
                given,
                lines,
                tab_width: self.settings.tab_width(),
                away,
                blocks: Arc::clone(&blocks),
            },
        );
        CodeBlocks { blocks, cursor }
    }

    /// Where the view's code blocks start and end, for the gaps it
    /// leaves there and the blocks it tints; `None` when it draws no
    /// blocks.
    pub(crate) fn block_edges<'a>(&'a self, view: &View) -> Option<BlockEdges<'a>> {
        if !self.settings.code_blocks()
            || view.paired.is_some()
            || self.git_log_document() == Some(view.document)
        {
            return None;
        }
        let doc = self.documents.get(&view.document)?;
        self.edges_of(view.document, doc, &doc.block_edges)
    }

    /// `None` before a grammar's first tree, but for a conversation.
    fn edges_of<'a>(
        &'a self,
        id: DocumentId,
        doc: &'a Document,
        edges: &'a RefCell<Edges>,
    ) -> Option<BlockEdges<'a>> {
        let syntax = doc.syntax.as_ref();
        let given = doc.agent.and_then(|_| self.given_boxes(id));
        if given.is_none()
            && syntax.is_some_and(|syntax| syntax.grammar().has_blocks() && syntax.tree().is_none())
        {
            return None;
        }
        Some(BlockEdges {
            edges,
            syntax,
            given,
            text: &doc.rope,
            tab_width: self.settings.tab_width(),
            version: doc.version,
        })
    }

    /// The innermost block holding each of `lines` of the document, drawn
    /// or not.
    ///
    /// # Errors
    ///
    /// `SyntaxNotReady` before a grammar's first tree.
    pub(crate) fn blocks_at(
        &self,
        document: DocumentId,
        lines: &[usize],
    ) -> Result<Vec<Option<CodeBlock>>, EditorError> {
        let doc = self
            .documents
            .get(&document)
            .ok_or(EditorError::UnknownDocument(document))?;
        let unkept = RefCell::default();
        let kept = if self.settings.code_blocks() {
            &doc.block_edges
        } else {
            &unkept
        };
        let edges = self
            .edges_of(document, doc, kept)
            .ok_or(EditorError::SyntaxNotReady)?;
        Ok(lines
            .iter()
            .map(|&line| innermost(&edges.blocks(line..line + 1), line).cloned())
            .collect())
    }
}

/// Lines a chunk of block edges covers when built, from a multiple of
/// it or the end of the chunk before.
const EDGE_CHUNK: usize = 64;

/// The chunks kept, the oldest dropped first.
const EDGE_CHUNKS_KEPT: usize = 8;

/// The most regions an edit may have for its chunks to be mapped; past
/// it, a rebuild costs no more than mapping.
const MAPPED_REGIONS: usize = 16;

/// The most lines a new tree's changed ranges may cover for its chunks
/// to be compared: the lines the chunks kept can cover. Past it the
/// comparison would cost more than the rebuild.
const COMPARED_LINES: usize = EDGE_CHUNK * EDGE_CHUNKS_KEPT;

/// What block edges are found from besides the text: grammar, tab width
/// and the state of a conversation. An edit knows nothing of that state,
/// so it drops all edges of a conversation.
type EdgesKey = (Option<Grammar>, usize, Option<(u64, u64, usize)>);

/// What the blocks of a text are found from, with the tree.
pub(crate) type BlocksState = (EdgesKey, Option<u64>);

/// A document's text, tree and tab width as its block edges read them.
#[derive(Clone, Copy)]
struct Source<'a> {
    syntax: Option<&'a Syntax>,
    given: Option<Given<'a>>,
    text: &'a Rope,
    tab_width: usize,
}

impl Source<'_> {
    /// Whether the blocks are those of a tree, not of indentation.
    fn by_tree(self) -> bool {
        self.given.is_some()
            || self
                .syntax
                .is_some_and(|syntax| syntax.grammar().has_blocks())
    }

    fn key(self) -> EdgesKey {
        (
            self.syntax.map(Syntax::grammar),
            self.tab_width,
            self.given.map(Given::state),
        )
    }

    /// The tree the blocks come from; `None` by indentation.
    fn tree(self) -> Option<u64> {
        self.syntax
            .filter(|_| self.by_tree())
            .and_then(|syntax| syntax.tree().map(Tree::id))
    }
}

/// The first and last lines of a document's blocks, found a chunk of
/// lines at a time and kept across edits: each edit maps the chunks
/// through it and drops those it may change, and each new tree drops
/// those it changed. For each chunk, the sorted first lines of the
/// blocks overlapping it and their sorted last drawn lines. A block
/// whose last line is the first line of a block no deeper (`} else {`)
/// is drawn down to the line above, as that row is the later block's;
/// one whose last line is a deeper block's first is left out, its end
/// hidden under that block. Documents blocked by indentation also keep
/// what the scan reads of each line.
#[derive(Debug, Clone, Default)]
pub(crate) struct Edges {
    key: Option<EdgesKey>,
    /// The document version the chunks are for.
    version: u64,
    /// Whether the chunks follow an edit whose version is not raised
    /// yet: the editor maps an edit, then moves its views (reading
    /// the edges), then raises the version, so both versions are the
    /// edited text's.
    raised: bool,
    tree: Option<u64>,
    /// Oldest first, apart; a frame and its scrolling touch a few.
    chunks: Vec<Chunk>,
    sigs: Option<Sigs>,
    #[cfg(test)]
    built: usize,
}

/// The blocks overlapping a chunk's lines and the line before them:
/// their line ranges, sorted first lines, sorted last drawn lines, and
/// the sorted lines where the outermost block ending above and the
/// outermost one starting there have one depth.
#[derive(Debug, Clone, Default)]
struct Chunk {
    lines: Range<usize>,
    ranges: Vec<RangeInclusive<usize>>,
    starts: Vec<usize>,
    ends: Vec<usize>,
    siblings: Vec<usize>,
    /// The blocks each of `lines` is drawn in.
    within: Vec<usize>,
    /// Of those the ones that are drawn on the line above too.
    within_above: Vec<usize>,
}

impl Chunk {
    fn new(lines: Range<usize>, mut ranges: Vec<RangeInclusive<usize>>) -> Self {
        sort_ranges(&mut ranges);
        let depths = depths(&ranges);
        let mut opening: Vec<(usize, usize)> = ranges
            .iter()
            .zip(&depths)
            .map(|(lines, &depth)| (*lines.start(), depth))
            .collect();
        opening.sort_unstable();
        let starts: Vec<usize> = opening.iter().map(|&(line, _)| line).collect();
        let outermost = |line: usize| {
            let at = opening.partition_point(|&(start, _)| start < line);
            opening
                .get(at)
                .filter(|&&(start, _)| start == line)
                .map(|&(_, depth)| depth)
        };
        let on_last: Vec<Option<usize>> =
            ranges.iter().map(|range| outermost(*range.end())).collect();
        // One that is on this line alone lies in the blocks ending on it.
        let reaches_on = |line: usize| {
            let at = ranges.partition_point(|range| *range.start() < line);
            ranges
                .get(at)
                .is_some_and(|range| *range.start() == line && *range.end() > line)
        };
        let mut closing: Vec<(usize, usize)> = ranges
            .iter()
            .zip(&depths)
            .zip(&on_last)
            .filter_map(|((lines, &depth), on_last)| {
                let starting = on_last.filter(|_| reaches_on(*lines.end()));
                drawn_end(lines, depth, starting).map(|end| (end, depth))
            })
            .collect();
        closing.sort_unstable();
        let ends: Vec<usize> = closing.iter().map(|&(line, _)| line).collect();
        let mut within = vec![0; lines.len()];
        let mut within_above = within.clone();
        // Later ranges lie deeper where they meet earlier ones.
        for ((range, &depth), on_last) in ranges.iter().zip(&depths).zip(&on_last) {
            let (start, end) = (*range.start(), *range.end());
            let shared = start < end && on_last.is_some_and(|other| other <= depth);
            let end = (if shared { end } else { end + 1 }).min(lines.end);
            for (rows, from) in [(&mut within, start), (&mut within_above, start + 1)] {
                let from = from.max(lines.start);
                if from < end {
                    rows[from - lines.start..end - lines.start].fill(depth);
                }
            }
        }
        let siblings: Vec<usize> = closing
            .chunk_by(|a, b| a.0 == b.0)
            .filter_map(|run| {
                let (end, depth) = run[0];
                (outermost(end + 1) == Some(depth)).then_some(end + 1)
            })
            .collect();
        Self {
            lines,
            ranges,
            starts,
            ends,
            siblings,
            within,
            within_above,
        }
    }

    /// Whether `lines` meet the lines the chunk read: its own and the
    /// one above.
    fn reads(&self, lines: &RangeInclusive<usize>) -> bool {
        self.lines.start.saturating_sub(1) <= *lines.end() && *lines.start() < self.lines.end
    }

    /// Whether one of its blocks starts or ends on one of `lines`.
    fn ends_in(&self, lines: &RangeInclusive<usize>) -> bool {
        self.ranges
            .iter()
            .any(|range| lines.contains(range.start()) || lines.contains(range.end()))
    }
}

/// Where a view's code blocks start and end, from the edges its
/// document keeps.
#[derive(Debug, Clone, Copy)]
pub struct BlockEdges<'a> {
    pub(crate) edges: &'a RefCell<Edges>,
    pub(crate) syntax: Option<&'a Syntax>,
    /// The conversation the text is, which has the blocks then.
    pub(crate) given: Option<Given<'a>>,
    pub(crate) text: &'a Rope,
    pub(crate) tab_width: usize,
    pub(crate) version: u64,
}

impl<'a> BlockEdges<'a> {
    const fn source(&self) -> Source<'a> {
        Source {
            syntax: self.syntax,
            given: self.given,
            text: self.text,
            tab_width: self.tab_width,
        }
    }

    fn edges(&self) -> RefMut<'a, Edges> {
        let source = self.source();
        let mut edges = self.edges.borrow_mut();
        edges.follow(source.key(), self.version, source.tree());
        edges
    }

    /// The blocks whose last drawn line is the one before `line`, those
    /// whose first line is `line`, and whether the outermost of each
    /// have one depth: siblings.
    pub(crate) fn at(&self, line: usize) -> (usize, bool, usize) {
        self.edges().at(self.source(), line)
    }

    /// The blocks `line` is drawn in, one in the other.
    pub(crate) fn depth(&self, line: usize) -> usize {
        self.edges().within(self.source(), line).0
    }

    /// The blocks the virtual rows above `line` are drawn in.
    pub(crate) fn depth_above(&self, line: usize) -> usize {
        self.edges().within(self.source(), line).1
    }

    /// What the blocks depend on besides the text, for what is kept by
    /// them.
    pub(crate) fn state(&self) -> BlocksState {
        let source = self.source();
        (source.key(), source.tree())
    }

    /// The blocks overlapping `lines` with their depths and indents, as
    /// `Editor::code_blocks` gives them: from the chunks with a tree, as
    /// those do not depend on the lines asked, from a scan of the lines
    /// by indentation.
    pub(crate) fn blocks(&self, lines: Range<usize>) -> Vec<CodeBlock> {
        let mut blocks = self.edges().blocks(self.source(), lines.clone());
        if let Some(given) = self.given {
            let boxes = given.shape_in(self.text, &lines).boxes;
            for block in &mut blocks {
                let same = |boxed: &&Boxed| block.lines == inclusive(&boxed.lines);
                if let Some(boxed) = boxes.iter().find(same) {
                    // What a command gave may have no indent at all, so its
                    // edge is as near to that of the text as it can be.
                    block.indent = 0;
                    block.of = Some(boxed.of);
                }
            }
        }
        blocks
    }
}

impl Edges {
    /// Starts over when what the chunks were found from changed; the
    /// line signatures stay with a new tree.
    fn follow(&mut self, key: EdgesKey, version: u64, tree: Option<u64>) {
        if self.key != Some(key) || !self.is_for(version) {
            self.chunks.clear();
            self.sigs = None;
        } else if self.tree != tree {
            self.chunks.clear();
        }
        self.key = Some(key);
        self.raised &= version == self.version;
        self.version = version;
        self.tree = tree;
    }

    /// Whether the chunks are for the text at `version`.
    const fn is_for(&self, version: u64) -> bool {
        version == self.version || (self.raised && version == self.version + 1)
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether there is anything to keep across an edit.
    pub(crate) fn holds(&self) -> bool {
        !self.chunks.is_empty() || self.sigs.is_some()
    }

    fn reader<'s>(&'s mut self, source: Source<'s>) -> Reader<'s> {
        let sigs = if source.by_tree() {
            None
        } else {
            let len = source.text.len_lines();
            if self.sigs.as_ref().is_none_or(|sigs| sigs.len() != len) {
                self.sigs = Some(Sigs::new(len));
            }
            self.sigs.as_mut()
        };
        Reader {
            text: source.text.slice(..),
            tab_width: source.tab_width,
            sigs,
        }
    }

    fn at(&mut self, source: Source<'_>, line: usize) -> (usize, bool, usize) {
        let count = |sorted: &[usize], at: usize| {
            sorted.partition_point(|&n| n <= at) - sorted.partition_point(|&n| n < at)
        };
        let found = self.chunk(source, line);
        let chunk = &self.chunks[found];
        let ends = line
            .checked_sub(1)
            .map_or(0, |above| count(&chunk.ends, above));
        let siblings = chunk.siblings.binary_search(&line).is_ok();
        (ends, siblings, count(&chunk.starts, line))
    }

    fn within(&mut self, source: Source<'_>, line: usize) -> (usize, usize) {
        let found = self.chunk(source, line);
        let chunk = &self.chunks[found];
        let at = line - chunk.lines.start;
        let of = |rows: &[usize]| rows.get(at).copied().unwrap_or_default();
        (of(&chunk.within), of(&chunk.within_above))
    }

    fn blocks(&mut self, source: Source<'_>, lines: Range<usize>) -> Vec<CodeBlock> {
        let ranges = if source.by_tree() {
            self.ranges(source, lines)
        } else {
            scan(source, &mut self.reader(source), lines)
        };
        levels(ranges, &mut self.reader(source))
    }

    fn ranges(&mut self, source: Source<'_>, lines: Range<usize>) -> Vec<RangeInclusive<usize>> {
        let end = lines.end.min(source.text.len_lines());
        let mut out: Vec<RangeInclusive<usize>> = Vec::new();
        let mut line = lines.start;
        while line < end {
            let found = self.chunk(source, line);
            let chunk = &self.chunks[found];
            out.extend(
                chunk
                    .ranges
                    .iter()
                    .filter(|range| *range.start() < end && *range.end() >= lines.start)
                    .cloned(),
            );
            line = chunk.lines.end;
        }
        sort_ranges(&mut out);
        out
    }

    /// The chunk holding `line`, built over the lines between its
    /// neighbours, at most [`EDGE_CHUNK`] from a multiple of it, when
    /// missing.
    fn chunk(&mut self, source: Source<'_>, line: usize) -> usize {
        if let Some(found) = self
            .chunks
            .iter()
            .position(|chunk| chunk.lines.contains(&line))
        {
            return found;
        }
        let grid = line - line % EDGE_CHUNK;
        let start = self
            .chunks
            .iter()
            .map(|chunk| chunk.lines.end)
            .filter(|&end| end <= line)
            .max()
            .map_or(grid, |end| end.max(grid));
        let end = self
            .chunks
            .iter()
            .map(|chunk| chunk.lines.start)
            .filter(|&start| start > line)
            .min()
            .map_or(grid + EDGE_CHUNK, |start| start.min(grid + EDGE_CHUNK));
        let ranges = scan(
            source,
            &mut self.reader(source),
            start.saturating_sub(1)..end,
        );
        if self.chunks.len() >= EDGE_CHUNKS_KEPT {
            self.chunks.remove(0);
        }
        #[cfg(test)]
        {
            self.built += 1;
        }
        self.chunks.push(Chunk::new(start..end, ranges));
        self.chunks.len() - 1
    }

    /// Follows `changes`, which turned `before` into `after`: `version`
    /// and `tree` are the document's before them, `syntax` its tree
    /// edited by them. Several regions are mapped one at a time from the
    /// last, so each one's lines stay those of the text it was made to.
    pub(crate) fn edited(
        &mut self,
        before: &Rope,
        after: &Rope,
        changes: &ChangeSet,
        syntax: Option<&Syntax>,
        version: u64,
        tree: Option<u64>,
    ) {
        if changes.is_identity() || !self.holds() {
            return;
        }
        let Some(key) = self.key else {
            return;
        };
        let source = Source {
            syntax,
            given: None,
            text: after,
            tab_width: key.1,
        };
        let by_tree = source.by_tree();
        if key != source.key() || !self.is_for(version) || (by_tree && self.tree != tree) {
            self.clear();
            return;
        }
        self.version = version;
        self.raised = true;
        self.tree = source.tree();
        let regions = regions(changes);
        if regions.len() > MAPPED_REGIONS {
            self.chunks.clear();
            self.sigs = None;
            return;
        }
        let mut current = before.clone();
        for region in regions.iter().rev() {
            let previous = current.clone();
            if regions.len() == 1 {
                current = after.clone();
            } else {
                current.remove(region.from..region.to);
                current.insert(region.from, &region.text);
            }
            let Some(lines) = Lines::of(region, &previous, &current) else {
                self.chunks.clear();
                self.sigs = None;
                return;
            };
            if by_tree {
                self.edit_by_tree(lines);
            } else {
                self.edit_by_indent(&previous, &current, lines, key.1);
            }
        }
    }

    /// Drops the chunks that read an edited line or have a block
    /// starting or ending on one; moves the ones after the edit and the
    /// blocks ending after it.
    fn edit_by_tree(&mut self, lines: Lines) {
        let edited = lines.start..=lines.old_end;
        let delta = lines.delta();
        let chunks = std::mem::take(&mut self.chunks);
        for chunk in chunks {
            if chunk.reads(&edited) || chunk.ends_in(&edited) {
                continue;
            }
            if delta == 0 {
                self.chunks.push(chunk);
                continue;
            }
            let at = lines.moved(chunk.lines.start)..lines.moved(chunk.lines.end);
            let ranges = chunk
                .ranges
                .iter()
                .map(|range| lines.moved(*range.start())..=lines.moved(*range.end()))
                .collect();
            self.chunks.push(Chunk::new(at, ranges));
        }
    }

    /// Follows one region in a document blocked by indentation: the
    /// chunks mapped, all of them dropped when the region may change
    /// blocks no chunk shows it touching, and the line signatures
    /// spliced.
    fn edit_by_indent(&mut self, before: &Rope, after: &Rope, lines: Lines, tab_width: usize) {
        let new: Vec<Sig> = (lines.start..=lines.new_end)
            .map(|line| Sig::of(after.slice(..), line, tab_width))
            .collect();
        if self
            .sigs
            .as_ref()
            .is_some_and(|sigs| sigs.len() != before.len_lines())
        {
            self.sigs = None;
        }
        let keep = self.map_by_indent(before, lines, &new, tab_width);
        if let Some(sigs) = &mut self.sigs {
            let packed: Vec<u32> = new.iter().map(|sig| sig.packed()).collect();
            if !sigs.splice(lines.start..=lines.old_end, &packed) {
                self.sigs = None;
            }
        }
        if !keep {
            self.chunks.clear();
        }
    }

    /// Chunks mapped through a region of a document blocked by
    /// indentation, `new` the signatures of its lines after it; false
    /// when the region may change blocks no chunk shows it touching, and
    /// every chunk must go. An edit that keeps its lines' indents and
    /// closings keeps every chunk.
    fn map_by_indent(
        &mut self,
        before: &Rope,
        lines: Lines,
        new: &[Sig],
        tab_width: usize,
    ) -> bool {
        let old_text = before.slice(..);
        let old_sig = |line: usize| match self.sigs.as_ref().and_then(|sigs| sigs.get(line)) {
            Some(packed) if packed != UNKNOWN => Sig::unpacked(packed),
            _ => Sig::of(old_text, line, tab_width),
        };
        let old: Vec<Sig> = (lines.start..=lines.old_end).map(old_sig).collect();
        if old == new {
            return true;
        }
        let low = (0..lines.start)
            .rev()
            .find(|&line| old_sig(line).indent.is_some())
            .unwrap_or(0);
        let high = (lines.old_end + 1..before.len_lines())
            .find(|&line| old_sig(line).indent.is_some())
            .unwrap_or(before.len_lines());
        let after = (high < before.len_lines())
            .then(|| old_sig(high).indent)
            .flatten();
        let least = |sigs: &[Sig]| sigs.iter().filter_map(|sig| sig.indent).min();
        let (old_least, new_least) = (least(&old), least(new));
        if after.is_some_and(|after| {
            old_least.is_some_and(|least| least < after)
                || new_least.is_some_and(|least| least < after)
        }) {
            return false;
        }
        let Some(floor) = [old_least, new_least, after].into_iter().flatten().min() else {
            return false;
        };
        // Deeper lines in the region can make `low` open a block, so a
        // chunk reading `low` changes though it reads no edited line.
        let read = low.min(lines.start)..=lines.old_end;
        let delta = lines.delta();
        let chunks = std::mem::take(&mut self.chunks);
        'chunks: for chunk in chunks {
            if chunk.reads(&read) {
                continue;
            }
            let mut ranges = Vec::with_capacity(chunk.ranges.len());
            for range in &chunk.ranges {
                let (start, end) = (*range.start(), *range.end());
                if end < low {
                    ranges.push(range.clone());
                } else if start > high {
                    ranges.push(lines.shift(start)..=lines.shift(end));
                } else if start < low
                    && end > high
                    && old_sig(start).indent.is_some_and(|indent| indent < floor)
                {
                    ranges.push(start..=lines.shift(end));
                } else {
                    continue 'chunks;
                }
            }
            self.chunks.push(if delta == 0 {
                chunk
            } else {
                Chunk::new(
                    lines.moved(chunk.lines.start)..lines.moved(chunk.lines.end),
                    ranges,
                )
            });
        }
        true
    }

    /// Follows a new tree in `syntax`, `changed` its byte ranges in
    /// `text` that differ from the tree before, `tree`; `None` drops
    /// every chunk. The chunks the changed ranges meet are dropped.
    /// Tree-sitter's changed ranges can leave out a block whose end
    /// moved, so the blocks over each changed range are compared too,
    /// old against new, and the ends of the ones that differ count as
    /// changed.
    pub(crate) fn reparsed(
        &mut self,
        syntax: &Syntax,
        text: &Rope,
        tab_width: usize,
        version: u64,
        tree: Option<u64>,
        changed: Option<&[Range<usize>]>,
    ) {
        let source = Source {
            syntax: Some(syntax),
            given: None,
            text,
            tab_width,
        };
        if !source.by_tree() {
            return;
        }
        let current = self.key == Some(source.key())
            && self.is_for(version)
            && tree.is_some()
            && self.tree == tree;
        match changed {
            Some(changed) if current && !self.chunks.is_empty() => {
                self.drop_changed(source, changed);
            }
            _ => self.chunks.clear(),
        }
        self.tree = source.tree();
    }

    fn drop_changed(&mut self, source: Source<'_>, changed: &[Range<usize>]) {
        let text = source.text;
        let mut changed: Vec<RangeInclusive<usize>> = changed
            .iter()
            .map(|bytes| {
                let start = bytes.start.min(text.len_bytes());
                let end = bytes.end.min(text.len_bytes());
                text.byte_to_line(start)..=text.byte_to_line(end.saturating_sub(1).max(start))
            })
            .collect();
        changed.sort_unstable_by_key(|lines| *lines.start());
        let mut merged: Vec<RangeInclusive<usize>> = Vec::with_capacity(changed.len());
        for lines in changed {
            match merged.last_mut() {
                Some(last) if *lines.start() <= last.end() + 1 => {
                    *last = *last.start()..=*last.end().max(lines.end());
                }
                _ => merged.push(lines),
            }
        }
        let covered: usize = merged
            .iter()
            .map(|lines| lines.end() - lines.start() + 1)
            .sum();
        if covered > COMPARED_LINES {
            self.chunks.clear();
            return;
        }
        let mut dirty = merged.clone();
        for lines in &merged {
            let window = *lines.start()..lines.end() + 1;
            let mut new = scan(
                source,
                &mut Reader::plain(text.slice(..), source.tab_width),
                window,
            );
            sort_ranges(&mut new);
            let mut old: Vec<RangeInclusive<usize>> = self
                .chunks
                .iter()
                .flat_map(|chunk| chunk.ranges.iter())
                .filter(|range| range.start() <= lines.end() && range.end() >= lines.start())
                .cloned()
                .collect();
            sort_ranges(&mut old);
            for range in old
                .iter()
                .filter(|range| !new.contains(range))
                .chain(new.iter().filter(|range| !old.contains(range)))
            {
                dirty.push(*range.start()..=*range.start());
                dirty.push(*range.end()..=*range.end());
            }
        }
        self.chunks.retain(|chunk| {
            dirty
                .iter()
                .all(|lines| !chunk.reads(lines) && !chunk.ends_in(lines))
        });
    }
}

/// One region of an edit: chars `from..to` of the text it was made to
/// replaced by `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Region {
    from: usize,
    to: usize,
    text: String,
}

/// The regions of `changes`, in order.
fn regions(changes: &ChangeSet) -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    let mut pos = 0;
    let mut open = false;
    for op in changes.ops() {
        if !open && !matches!(op, Operation::Retain(_)) {
            out.push(Region {
                from: pos,
                to: pos,
                text: String::new(),
            });
            open = true;
        }
        match op {
            Operation::Retain(n) => {
                open = false;
                pos += n;
            }
            Operation::Delete(n) => {
                pos += n;
                if let Some(region) = out.last_mut() {
                    region.to = pos;
                }
            }
            Operation::Insert(text) => {
                if let Some(region) = out.last_mut() {
                    region.text.push_str(text);
                }
            }
        }
    }
    out
}

/// The lines one region replaced: `start..=old_end` before it,
/// `start..=new_end` after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lines {
    start: usize,
    old_end: usize,
    new_end: usize,
}

impl Lines {
    /// The lines of `region`, which turned `before` into `after`; a line
    /// break joined with one beside the region (`\r` and `\n`) counts
    /// its line as edited. `None` when the lines after the region do not
    /// match up.
    fn of(region: &Region, before: &Rope, after: &Rope) -> Option<Self> {
        let inserted = region.text.chars().count();
        let start = before
            .char_to_line(region.from)
            .min(after.char_to_line(region.from));
        let old_end = before.char_to_line(region.to);
        let new_end = after.char_to_line(region.from + inserted);
        (before.len_lines() - old_end == after.len_lines() - new_end).then_some(Self {
            start,
            old_end,
            new_end,
        })
    }

    const fn delta(self) -> isize {
        self.new_end.cast_signed() - self.old_end.cast_signed()
    }

    const fn shift(self, line: usize) -> usize {
        line.saturating_add_signed(self.delta())
    }

    /// `line` before the region after it, for a line outside it.
    const fn moved(self, line: usize) -> usize {
        if line > self.old_end {
            self.shift(line)
        } else {
            line
        }
    }
}

/// What the indentation scan reads of a line: its indent, `None` when
/// blank, and whether it closes a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sig {
    indent: Option<usize>,
    closes: bool,
}

/// A line not measured yet.
const UNKNOWN: u32 = u32::MAX;
const BLANK: u32 = u32::MAX - 1;

impl Sig {
    fn of(text: RopeSlice<'_>, line: usize, tab_width: usize) -> Self {
        let indent = indent_width(text, line, tab_width);
        Self {
            indent,
            closes: indent.is_some() && closes(text, line),
        }
    }

    /// The indent shifted up one bit, the closing in the lowest; a
    /// width past `u32` saturates.
    fn packed(self) -> u32 {
        self.indent.map_or(BLANK, |indent| {
            u32::try_from(indent << 1).unwrap_or(BLANK - 1) | u32::from(self.closes)
        })
    }

    fn unpacked(packed: u32) -> Self {
        if packed == BLANK {
            return Self {
                indent: None,
                closes: false,
            };
        }
        Self {
            indent: Some((packed >> 1) as usize),
            closes: packed & 1 == 1,
        }
    }
}

/// The lines a leaf of line signatures holds at most.
const SIG_LEAF: usize = 1024;

/// The lines between the scan states a document keeps.
const HELD_EVERY: usize = 256;

/// Each line's packed [`Sig`], in leaves so an edit that adds or
/// removes lines moves one leaf, not every line after it, and what the
/// indentation scan holds before every [`HELD_EVERY`]th line it passed,
/// so a scan resumes there instead of at the last line at indent zero.
#[derive(Debug, Clone)]
struct Sigs {
    leaves: Vec<Vec<u32>>,
    /// The first line of each leaf.
    starts: Vec<usize>,
    len: usize,
    held: BTreeMap<usize, Held>,
}

/// What the indentation scan holds before a line: the lines still open
/// and the last non-blank line above.
#[derive(Debug, Clone)]
struct Held {
    open: Vec<Open>,
    previous: usize,
}

impl Sigs {
    fn new(len: usize) -> Self {
        let leaves = (0..len)
            .step_by(SIG_LEAF)
            .map(|start| vec![UNKNOWN; (len - start).min(SIG_LEAF)])
            .collect();
        let mut sigs = Self {
            leaves,
            starts: Vec::new(),
            len,
            held: BTreeMap::new(),
        };
        sigs.restart();
        sigs
    }

    fn restart(&mut self) {
        self.starts.clear();
        let mut at = 0;
        for leaf in &self.leaves {
            self.starts.push(at);
            at += leaf.len();
        }
        self.len = at;
    }

    const fn len(&self) -> usize {
        self.len
    }

    fn find(&self, line: usize) -> Option<(usize, usize)> {
        (line < self.len).then(|| {
            let leaf = self.starts.partition_point(|&start| start <= line) - 1;
            (leaf, line - self.starts[leaf])
        })
    }

    fn get(&self, line: usize) -> Option<u32> {
        let (leaf, at) = self.find(line)?;
        Some(self.leaves[leaf][at])
    }

    fn set(&mut self, line: usize, packed: u32) {
        if let Some((leaf, at)) = self.find(line) {
            self.leaves[leaf][at] = packed;
        }
    }

    /// Replaces the signatures of `lines` with `new`, dropping the scan
    /// states after the first line unless every signature stays; false
    /// when the lines are not all there.
    fn splice(&mut self, lines: RangeInclusive<usize>, new: &[u32]) -> bool {
        let (start, end) = (*lines.start(), *lines.end());
        let (Some((mut first, from)), Some((mut last, to))) = (self.find(start), self.find(end))
        else {
            return false;
        };
        let kept = end + 1 - start == new.len()
            && (start..)
                .zip(new)
                .all(|(line, &packed)| packed != UNKNOWN && self.get(line) == Some(packed));
        if !kept {
            self.held.split_off(&(start + 1));
        }
        if end + 1 - start == new.len() {
            for (line, &packed) in (start..).zip(new) {
                self.set(line, packed);
            }
            return true;
        }
        let mut merged = Vec::with_capacity(from + new.len() + self.leaves[last].len() - to);
        merged.extend_from_slice(&self.leaves[first][..from]);
        merged.extend_from_slice(new);
        merged.extend_from_slice(&self.leaves[last][to + 1..]);
        if merged.len() < SIG_LEAF / 2 {
            if last + 1 < self.leaves.len() {
                last += 1;
                merged.extend_from_slice(&self.leaves[last]);
            } else if first > 0 {
                first -= 1;
                merged.splice(0..0, self.leaves[first].iter().copied());
            }
        }
        let pieces = merged.len().div_ceil(SIG_LEAF).max(1);
        let size = merged.len().div_ceil(pieces).max(1);
        let leaves: Vec<Vec<u32>> = merged.chunks(size).map(<[u32]>::to_vec).collect();
        self.leaves.splice(first..=last, leaves);
        self.restart();
        true
    }
}

/// Reads lines for the indentation scan: from the text, or from a
/// document's kept signatures, measuring and keeping the unknown ones.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    text: RopeSlice<'a>,
    tab_width: usize,
    sigs: Option<&'a mut Sigs>,
}

impl<'a> Reader<'a> {
    /// A reader of the text alone.
    pub(crate) const fn plain(text: RopeSlice<'a>, tab_width: usize) -> Self {
        Self {
            text,
            tab_width,
            sigs: None,
        }
    }

    /// The scan state kept nearest above or at `line`, with its line.
    fn held(&self, line: usize) -> Option<(usize, Held)> {
        self.sigs
            .as_deref()?
            .held
            .range(..=line)
            .next_back()
            .map(|(&at, held)| (at, held.clone()))
    }

    fn hold(&mut self, line: usize, open: &[Open], previous: usize) {
        if let Some(sigs) = self.sigs.as_deref_mut() {
            sigs.held.entry(line).or_insert_with(|| Held {
                open: open.to_vec(),
                previous,
            });
        }
    }

    fn sig(&mut self, line: usize) -> Sig {
        let Some(sigs) = self.sigs.as_deref_mut() else {
            return Sig::of(self.text, line, self.tab_width);
        };
        match sigs.get(line) {
            Some(packed) if packed != UNKNOWN => Sig::unpacked(packed),
            _ => {
                let sig = Sig::of(self.text, line, self.tab_width);
                sigs.set(line, sig.packed());
                sig
            }
        }
    }
}

const fn inclusive(lines: &Range<usize>) -> RangeInclusive<usize> {
    lines.start..=lines.end.saturating_sub(1)
}

/// The line ranges of the blocks of `syntax` overlapping `window`.
fn blocks_of_tree(
    syntax: &Syntax,
    text: &Rope,
    window: &Range<usize>,
) -> Vec<RangeInclusive<usize>> {
    let bytes = text.line_to_byte(window.start)..text.line_to_byte(window.end);
    let mut lines: Vec<RangeInclusive<usize>> = glyph_syntax::code_blocks(syntax, text, bytes)
        .into_iter()
        .map(|range| text.byte_to_line(range.start)..=text.byte_to_line(range.end - 1))
        .collect();
    lines.dedup();
    lines
}

/// The line ranges of the boxes of a conversation overlapping `window`, and
/// of the blocks inside its prose. The grammar takes the whole for one
/// text, so a block that runs out of a prompt or an answer is cut there,
/// and one that runs into it leaves it without blocks: no output opens or
/// closes one.
fn scan_given(
    given: Given<'_>,
    syntax: Option<&Syntax>,
    text: &Rope,
    window: &Range<usize>,
) -> Vec<RangeInclusive<usize>> {
    let shape = given.shape_in(text, window);
    let mut out: Vec<RangeInclusive<usize>> = shape
        .boxes
        .iter()
        .map(|boxed| inclusive(&boxed.lines))
        .collect();
    let Some(syntax) = syntax.filter(|_| !shape.said.is_empty()) else {
        return out;
    };
    let blocks = blocks_of_tree(syntax, text, window);
    for said in &shape.said {
        let first = said.start..said.start + 1;
        let runs_in = blocks_of_tree(syntax, text, &first)
            .iter()
            .any(|lines| *lines.start() < said.start);
        if runs_in {
            continue;
        }
        let inside = blocks.iter().filter(|lines| said.contains(lines.start()));
        out.extend(
            inside
                .map(|lines| *lines.start()..=*lines.end().min(&(said.end - 1)))
                .filter(|lines| lines.start() < lines.end()),
        );
    }
    out
}

/// The line ranges of the blocks overlapping `window`: those of a
/// conversation, else from the tree when the grammar has a blocks query,
/// else from indentation.
fn scan(
    source: Source<'_>,
    reader: &mut Reader<'_>,
    window: Range<usize>,
) -> Vec<RangeInclusive<usize>> {
    let text = source.text;
    let end = window.end.min(text.len_lines());
    let window = window.start.min(end)..end;
    if let Some(given) = source.given {
        return scan_given(given, source.syntax, text, &window);
    }
    match source.syntax {
        Some(syntax) if syntax.grammar().has_blocks() => blocks_of_tree(syntax, text, &window),
        _ => indent_blocks(reader, window),
    }
}

/// Sorted by first line, the longer first, without duplicates.
fn sort_ranges(ranges: &mut Vec<RangeInclusive<usize>>) {
    ranges.sort_unstable_by(|a, b| a.start().cmp(b.start()).then(b.end().cmp(a.end())));
    ranges.dedup();
}

/// The last line a block of `lines` and `depth` is drawn on, given the
/// depth of the outermost block starting on its last line: the line
/// above when that one is no deeper, as the row is the later block's;
/// `None` when it is deeper and covers the end.
fn drawn_end(
    lines: &RangeInclusive<usize>,
    depth: usize,
    starting: Option<usize>,
) -> Option<usize> {
    match starting {
        _ if lines.start() == lines.end() => Some(*lines.end()),
        Some(other) if other <= depth => Some(lines.end() - 1),
        Some(_) => None,
        None => Some(*lines.end()),
    }
}

/// The depth of each of `ranges`, sorted by first line, the longer
/// first, without duplicates.
fn depths(ranges: &[RangeInclusive<usize>]) -> Vec<usize> {
    let mut open: Vec<&RangeInclusive<usize>> = Vec::new();
    ranges
        .iter()
        .map(|lines| {
            while open
                .last()
                .is_some_and(|outer| outer.end() < lines.end() || outer.start() > lines.start())
            {
                open.pop();
            }
            open.push(lines);
            open.len()
        })
        .collect()
}

/// The blocks of `ranges` with their depths and indents, sorted by first
/// line, the longer first, one per line range.
pub(crate) fn levels(
    mut ranges: Vec<RangeInclusive<usize>>,
    reader: &mut Reader<'_>,
) -> Vec<CodeBlock> {
    sort_ranges(&mut ranges);
    let depths = depths(&ranges);
    ranges
        .into_iter()
        .zip(depths)
        .map(|(lines, depth)| CodeBlock {
            indent: reader.sig(*lines.start()).indent.unwrap_or(0),
            depth,
            lines,
            of: None,
        })
        .collect()
}

/// The innermost of `blocks` holding `line`, the later one on a tie.
pub(crate) fn innermost<'a>(
    blocks: impl IntoIterator<Item = &'a CodeBlock>,
    line: usize,
) -> Option<&'a CodeBlock> {
    blocks
        .into_iter()
        .filter(|block| block.contains(line))
        .max_by_key(|block| (block.depth, *block.lines.start()))
}

/// The width in cells of the spaces and tabs `line` starts with, a tab
/// reaching the next multiple of `tab_width`; `None` for a line of
/// whitespace alone.
pub(crate) fn indent_width(text: RopeSlice<'_>, line: usize, tab_width: usize) -> Option<usize> {
    if line >= text.len_lines() {
        return None;
    }
    let tab_width = tab_width.max(1);
    let mut width = 0;
    for c in text.line(line).chars() {
        match c {
            ' ' => width += 1,
            '\t' => width = (width / tab_width + 1) * tab_width,
            '\n' | '\r' => return None,
            _ => return Some(width),
        }
    }
    None
}

/// Whether `line` starts, after its indentation, with a closing bracket
/// or the word `end`.
pub(crate) fn closes(text: RopeSlice<'_>, line: usize) -> bool {
    let mut chars = text
        .line(line)
        .chars()
        .skip_while(|&c| matches!(c, ' ' | '\t'));
    match chars.next() {
        Some('}' | ')' | ']') => true,
        Some('e') => {
            chars.next() == Some('n')
                && chars.next() == Some('d')
                && chars
                    .next()
                    .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        }
        _ => false,
    }
}

/// A line that may open a block, with its indent.
#[derive(Debug, Clone, Copy)]
struct Open {
    line: usize,
    indent: usize,
}

/// The blocks by indentation overlapping `window`: a line, the lines
/// after it indented deeper (blank lines among them count) and the next
/// line when it has the first one's indent and starts with a closing
/// bracket or `end`. Widths are compared with tabs expanded to the
/// reader's tab width. A block still open past the window ends at the
/// first non-blank line after it.
pub(crate) fn indent_blocks(
    reader: &mut Reader<'_>,
    window: Range<usize>,
) -> Vec<RangeInclusive<usize>> {
    let len = reader.text.len_lines();
    if window.start >= len {
        return Vec::new();
    }
    let (start, mut open, mut previous) = resume(reader, window.start);
    let mut blocks = Vec::new();
    let emit = |block: Open, last: usize, blocks: &mut Vec<RangeInclusive<usize>>| {
        if last > block.line && last >= window.start {
            blocks.push(block.line..=last);
        }
    };
    let mut line = start;
    while line < len {
        if line > start && line.is_multiple_of(HELD_EVERY) {
            reader.hold(line, &open, previous);
        }
        let sig = reader.sig(line);
        let Some(indent) = sig.indent else {
            line += 1;
            continue;
        };
        while open.last().is_some_and(|top| top.indent > indent) {
            if let Some(top) = open.pop() {
                emit(top, previous, &mut blocks);
            }
        }
        if open.last().is_some_and(|top| top.indent == indent)
            && let Some(top) = open.pop()
        {
            let last = if previous > top.line && sig.closes {
                line
            } else {
                previous
            };
            emit(top, last, &mut blocks);
        }
        if line >= window.end {
            for top in open.drain(..).rev() {
                emit(top, line, &mut blocks);
            }
            return blocks;
        }
        open.push(Open { line, indent });
        previous = line;
        line += 1;
    }
    for top in open.drain(..).rev() {
        emit(top, previous, &mut blocks);
    }
    blocks
}

/// Where the scan for blocks over `line` starts, with the lines open
/// and the last non-blank line there: the last line at or above it at
/// indent zero that does not close a block, as no block starting above
/// that line reaches below it, unless a state the reader kept is nearer;
/// the first line without either.
fn resume(reader: &mut Reader<'_>, line: usize) -> (usize, Vec<Open>, usize) {
    let held = reader.held(line);
    let floor = held.as_ref().map_or(0, |&(at, _)| at);
    let anchor = (floor..=line).rev().find(|&at| {
        let sig = reader.sig(at);
        sig.indent == Some(0) && !sig.closes
    });
    match (anchor, held) {
        (Some(at), _) => (at, Vec::new(), at),
        (None, Some((at, held))) => (at, held.open, held.previous),
        (None, None) => (0, Vec::new(), 0),
    }
}

#[cfg(test)]
mod tests;
