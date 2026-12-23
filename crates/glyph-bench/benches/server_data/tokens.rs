//! Ways to keep semantic tokens per line through edits.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use glyph_core::{Assoc, ChangeSet, Rope};
use glyph_editor::{SemanticToken, TokenKind};

use super::{Touched, merged, touched_lines};

/// Lines a block has at most before it is split, and lines the parts get.
const BLOCK_MAX: usize = 512;
const BLOCK_LINES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Candidate {
    /// Every line from the first touched one on taken out and put back,
    /// as the editor does.
    Now,
    /// Only the touched lines when the line count stays, else as `Now`.
    Touched,
    /// Line numbers relative to blocks of lines.
    Blocks,
}

/// A token in chars from its line's start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineToken {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: Arc<TokenKind>,
}

type Row = (usize, Vec<LineToken>);

#[derive(Debug, Clone)]
pub(crate) enum Tokens {
    Map {
        lines: BTreeMap<usize, Vec<LineToken>>,
        shortcut: bool,
    },
    Blocks(Vec<Block>),
}

/// Consecutive lines of the text and the rows of those with tokens, by
/// line from the block's first one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Block {
    lines: usize,
    rows: Vec<Row>,
}

impl Tokens {
    /// `tokens`, sorted and each inside one line of `text`.
    pub(crate) fn new(candidate: Candidate, text: &Rope, tokens: &[SemanticToken]) -> Self {
        let mut lines: BTreeMap<usize, Vec<LineToken>> = BTreeMap::new();
        for token in tokens {
            let line = text.char_to_line(token.start);
            let at = text.line_to_char(line);
            lines.entry(line).or_default().push(LineToken {
                start: token.start - at,
                end: token.end - at,
                kind: Arc::clone(&token.kind),
            });
        }
        if candidate != Candidate::Blocks {
            return Self::Map {
                lines,
                shortcut: candidate == Candidate::Touched,
            };
        }
        let mut blocks = vec![Block {
            lines: text.len_lines(),
            rows: lines.into_iter().collect(),
        }];
        split(&mut blocks, 0);
        Self::Blocks(blocks)
    }

    /// The rows of the lines with tokens, sorted.
    pub(crate) fn rows(&self) -> Vec<Row> {
        match self {
            Self::Map { lines, .. } => lines
                .iter()
                .map(|(&line, row)| (line, row.clone()))
                .collect(),
            Self::Blocks(blocks) => {
                let mut first = 0;
                let mut rows = Vec::new();
                for block in blocks {
                    rows.extend(
                        block
                            .rows
                            .iter()
                            .map(|(line, row)| (first + line, row.clone())),
                    );
                    first += block.lines;
                }
                rows
            }
        }
    }

    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: &Rope, after: &Rope) {
        let touched = touched_lines(changes, before, after);
        if touched.is_empty() {
            return;
        }
        let taken = match self {
            Self::Map { lines, shortcut } => {
                if *shortcut && touched.iter().all(|run| run.shift == 0) {
                    take_touched(lines, &touched)
                } else {
                    renumber(lines, &touched)
                }
            }
            Self::Blocks(blocks) => {
                let mut taken = Vec::new();
                for run in merged(&touched).into_iter().rev() {
                    replace(blocks, run.old, run.new.len(), &mut taken);
                }
                taken.sort_unstable_by_key(|&(line, _)| line);
                taken
            }
        };
        self.put_back(taken, changes, before, after);
    }

    /// Maps the tokens of the touched lines and keeps those still inside
    /// one line.
    fn put_back(&mut self, taken: Vec<Row>, changes: &ChangeSet, before: &Rope, after: &Rope) {
        let mut positions: Vec<(usize, Assoc)> = Vec::new();
        let mut kinds: Vec<Arc<TokenKind>> = Vec::new();
        for (line, tokens) in taken {
            let at = before.line_to_char(line);
            for token in tokens {
                positions.push((at + token.start, Assoc::After));
                positions.push((at + token.end, Assoc::Before));
                kinds.push(token.kind);
            }
        }
        changes.map_positions(&mut positions);
        let (pairs, _) = positions.as_chunks::<2>();
        for (&[(start, _), (end, _)], kind) in pairs.iter().zip(kinds) {
            if start >= end {
                continue;
            }
            let line = after.char_to_line(start);
            if end > content_end(after, line) {
                continue;
            }
            let at = after.line_to_char(line);
            let row = self.row(line);
            row.push(LineToken {
                start: start - at,
                end: end - at,
                kind,
            });
            row.sort_by_key(|token| token.start);
        }
    }

    /// The row of `line`, an empty one made when it has none.
    fn row(&mut self, line: usize) -> &mut Vec<LineToken> {
        match self {
            Self::Map { lines, .. } => lines.entry(line).or_default(),
            Self::Blocks(blocks) => {
                let (n, offset) = locate(blocks, line);
                let rows = &mut blocks[n].rows;
                let at = match rows.binary_search_by_key(&offset, |&(line, _)| line) {
                    Ok(at) => at,
                    Err(at) => {
                        rows.insert(at, (offset, Vec::new()));
                        at
                    }
                };
                &mut rows[at].1
            }
        }
    }
}

fn take_touched(lines: &mut BTreeMap<usize, Vec<LineToken>>, touched: &[Touched]) -> Vec<Row> {
    let mut taken = Vec::new();
    for run in touched {
        while let Some((&line, _)) = lines.range(run.old.clone()).next() {
            taken.extend(lines.remove(&line).map(|row| (line, row)));
        }
    }
    taken
}

/// The rows of the touched lines, those after them given their new
/// numbers.
fn renumber(lines: &mut BTreeMap<usize, Vec<LineToken>>, touched: &[Touched]) -> Vec<Row> {
    let Some(first) = touched.first() else {
        return Vec::new();
    };
    let tail = lines.split_off(&first.old.start);
    let mut runs = touched.iter().peekable();
    let mut shift = 0;
    let mut taken = Vec::new();
    let mut kept: Vec<Row> = Vec::new();
    for (line, tokens) in tail {
        while let Some(run) = runs.peek()
            && run.old.end <= line
        {
            shift = run.shift;
            runs.next();
        }
        if runs.peek().is_some_and(|run| run.old.start <= line) {
            taken.push((line, tokens));
        } else if let Some(line) = line.checked_add_signed(shift) {
            kept.push((line, tokens));
        }
    }
    lines.extend(kept);
    taken
}

/// The block holding `line` and the line in it; past the last line, the
/// end of the last block.
fn locate(blocks: &[Block], line: usize) -> (usize, usize) {
    let mut offset = line;
    for (n, block) in blocks.iter().enumerate() {
        if offset < block.lines {
            return (n, offset);
        }
        offset -= block.lines;
    }
    let last = blocks.len() - 1;
    (last, blocks[last].lines + offset)
}

/// Puts `new` lines without tokens in place of the lines `old`, whose
/// rows go to `taken`.
fn replace(blocks: &mut Vec<Block>, old: Range<usize>, new: usize, taken: &mut Vec<Row>) {
    let (first, offset) = locate(blocks, old.start);
    let mut left = old.len();
    let mut line = old.start;
    let mut n = first;
    let mut from = offset;
    while left > 0 && n < blocks.len() {
        let block = &mut blocks[n];
        let count = left.min(block.lines - from);
        let start = block.rows.partition_point(|&(line, _)| line < from);
        let end = block.rows.partition_point(|&(line, _)| line < from + count);
        taken.extend(
            block
                .rows
                .drain(start..end)
                .map(|(at, row)| (line + at - from, row)),
        );
        for (at, _) in &mut block.rows[start..] {
            *at -= count;
        }
        block.lines -= count;
        left -= count;
        line += count;
        n += 1;
        from = 0;
    }
    let block = &mut blocks[first];
    let start = block.rows.partition_point(|&(line, _)| line < offset);
    for (at, _) in &mut block.rows[start..] {
        *at += new;
    }
    block.lines += new;
    split(blocks, first);
    if blocks.iter().any(|block| block.lines == 0) {
        blocks.retain(|block| block.lines > 0);
        if blocks.is_empty() {
            blocks.push(Block::default());
        }
    }
}

/// Splits block `n` when it has over `BLOCK_MAX` lines.
fn split(blocks: &mut Vec<Block>, n: usize) {
    if blocks[n].lines <= BLOCK_MAX {
        return;
    }
    let Block { mut lines, rows } = std::mem::take(&mut blocks[n]);
    let mut rows = rows.into_iter().peekable();
    let mut parts = Vec::with_capacity(lines / BLOCK_LINES + 1);
    let mut first = 0;
    while lines > 0 {
        let count = lines.min(BLOCK_LINES);
        let mut part = Block {
            lines: count,
            rows: Vec::new(),
        };
        while let Some((line, row)) = rows.next_if(|&(line, _)| line < first + count) {
            part.rows.push((line - first, row));
        }
        parts.push(part);
        first += count;
        lines -= count;
    }
    blocks.splice(n..=n, parts);
}

fn content_end(rope: &Rope, line: usize) -> usize {
    if line >= rope.len_lines() {
        return rope.len_chars();
    }
    let slice = rope.line(line);
    let mut end = slice.len_chars();
    while end > 0 && slice.len_chars() - end < 2 && matches!(slice.char(end - 1), '\n' | '\r') {
        end -= 1;
    }
    rope.line_to_char(line) + end
}
