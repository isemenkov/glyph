//! Ways to keep the rows of code lenses through edits.

use std::sync::Arc;

use glyph_core::{ChangeSet, Rope};
use glyph_editor::{Affinity, Block, Role, RoleSpan, VirtualRow};

use super::anchored::{Anchored, map_all, map_near};
use super::{merged, touched_lines};

const SEPARATOR: &str = " | ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Candidate {
    /// Every lens mapped, every row built again and compared, as the
    /// editor does.
    Now,
    /// Rows built again on the touched lines only, the blocks after them
    /// renumbered.
    Touched,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lens {
    pub(crate) pos: usize,
    pub(crate) title: String,
}

impl Anchored for Lens {
    fn anchor(&self) -> (usize, Affinity) {
        (self.pos, Affinity::After)
    }

    fn move_to(&mut self, pos: usize) {
        self.pos = pos;
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Lenses {
    candidate: Candidate,
    tab_width: usize,
    list: Vec<Lens>,
    blocks: Vec<Block>,
}

impl Lenses {
    /// `lenses` of `text`, sorted.
    pub(crate) fn new(
        candidate: Candidate,
        tab_width: usize,
        text: &Rope,
        lenses: Vec<Lens>,
    ) -> Self {
        Self {
            candidate,
            tab_width,
            blocks: blocks(&lenses, text, tab_width),
            list: lenses,
        }
    }

    pub(crate) fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: &Rope, after: &Rope) {
        if self.candidate == Candidate::Now {
            map_all(&mut self.list, changes);
            let blocks = blocks(&self.list, after, self.tab_width);
            if self.blocks != blocks {
                self.blocks = blocks;
            }
            return;
        }
        map_near(&mut self.list, changes);
        let mut kept = 0;
        for run in merged(&touched_lines(changes, before, after)) {
            let first = kept + self.blocks[kept..].partition_point(|b| b.line < run.new.start);
            let old_end = run.new.start + run.old.len();
            let last = first + self.blocks[first..].partition_point(|b| b.line < old_end);
            let shift = run.new.len().cast_signed() - run.old.len().cast_signed();
            if shift != 0 {
                for block in &mut self.blocks[last..] {
                    block.line = block.line.saturating_add_signed(shift);
                }
            }
            let char_of = |line: usize| {
                if line < after.len_lines() {
                    after.line_to_char(line)
                } else {
                    after.len_chars() + 1
                }
            };
            let (from, to) = (char_of(run.new.start), char_of(run.new.end));
            let start = self.list.partition_point(|lens| lens.pos < from);
            let end = self.list.partition_point(|lens| lens.pos < to);
            let built = blocks(&self.list[start..end], after, self.tab_width);
            kept = first + built.len();
            self.blocks.splice(first..last, built);
        }
    }
}

/// The row above each line with a lens that has a title.
fn blocks(lenses: &[Lens], rope: &Rope, tab_width: usize) -> Vec<Block> {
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
