use std::ops::Range;

use crate::line_spans::Touched;

/// Lines a block has at most before it is split, and lines the parts get.
const BLOCK_MAX: usize = 512;
const BLOCK_LINES: usize = 256;

/// Values of some lines of a text, in blocks of lines that number them
/// from their own first line, so replacing lines renumbers only the
/// blocks it reaches.
#[derive(Debug, Clone, Default)]
pub(crate) struct LineBlocks<T> {
    blocks: Vec<Block<T>>,
}

/// Consecutive lines and the rows of those with a value, sorted, by line
/// from the block's first one.
#[derive(Debug, Clone)]
struct Block<T> {
    lines: usize,
    rows: Vec<(usize, T)>,
}

/// Old lines and how many lines take their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub(crate) old: Range<usize>,
    pub(crate) new: usize,
}

impl<T> LineBlocks<T> {
    /// `rows`, sorted by line, of a text of `lines` lines.
    pub(crate) fn new(lines: usize, rows: Vec<(usize, T)>) -> Self {
        let mut blocks = Self {
            blocks: vec![Block { lines, rows }],
        };
        blocks.balance();
        blocks
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.blocks.iter().all(|block| block.rows.is_empty())
    }

    /// Puts lines without values in place of those of `runs`, which are
    /// sorted, share no line and count in the lines before any of them.
    /// The values taken out, sorted, with their old lines.
    pub(crate) fn replace(&mut self, runs: &[Replaced]) -> Vec<(usize, T)> {
        let mut taken = Vec::new();
        let mut first: usize = self.blocks.iter().map(|block| block.lines).sum();
        let mut n = self.blocks.len();
        for run in runs.iter().rev() {
            while n > 0 && (first > run.old.start || n == self.blocks.len()) {
                n -= 1;
                first -= self.blocks[n].lines;
            }
            let Some(block) = self.blocks.get_mut(n) else {
                break;
            };
            let offset = run.old.start - first;
            let cut = block.cut(offset, run.old.len());
            block.insert(offset, run.new);
            let mut line = run.old.start;
            let mut left = run.old.len();
            taken.extend(cut.rows.into_iter().map(|(at, row)| (line + at, row)));
            line += cut.lines;
            left -= cut.lines;
            for block in &mut self.blocks[n + 1..] {
                if left == 0 {
                    break;
                }
                let cut = block.cut(0, left);
                taken.extend(cut.rows.into_iter().map(|(at, row)| (line + at, row)));
                line += cut.lines;
                left -= cut.lines;
            }
        }
        self.balance();
        taken.sort_unstable_by_key(|&(line, _)| line);
        taken
    }

    /// The value of `line`, a default one made when it has none.
    pub(crate) fn row_mut(&mut self, line: usize) -> Option<&mut T>
    where
        T: Default,
    {
        let mut offset = line;
        for block in &mut self.blocks {
            if offset >= block.lines {
                offset -= block.lines;
                continue;
            }
            let at = block.at(offset);
            if block.rows.get(at).is_none_or(|&(line, _)| line != offset) {
                block.rows.insert(at, (offset, T::default()));
            }
            return block.rows.get_mut(at).map(|(_, row)| row);
        }
        None
    }

    pub(crate) fn get(&self, line: usize) -> Option<&T> {
        self.range(line..line + 1).next().map(|(_, row)| row)
    }

    /// The values of `lines` with their lines, sorted.
    pub(crate) fn range(&self, lines: Range<usize>) -> impl Iterator<Item = (usize, &T)> {
        let mut next = 0;
        self.blocks
            .iter()
            .map(move |block| {
                let first = next;
                next += block.lines;
                (first, block)
            })
            .skip_while(move |(first, block)| first + block.lines <= lines.start)
            .take_while(move |&(first, _)| first < lines.end)
            .flat_map(move |(first, block)| {
                block.rows[block.at(lines.start.saturating_sub(first))..]
                    .iter()
                    .map(move |(line, row)| (first + line, row))
                    .take_while(move |&(line, _)| line < lines.end)
            })
    }

    /// Splits blocks over `BLOCK_MAX` lines and drops those without any.
    fn balance(&mut self) {
        if self
            .blocks
            .iter()
            .all(|block| (1..=BLOCK_MAX).contains(&block.lines))
        {
            return;
        }
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for block in self.blocks.drain(..) {
            block.split_into(&mut blocks);
        }
        self.blocks = blocks;
    }
}

impl<T> Block<T> {
    /// The index of the first row at `line` or after it.
    fn at(&self, line: usize) -> usize {
        self.rows.partition_point(|&(at, _)| at < line)
    }

    /// Takes out up to `count` lines from `from` on, their rows numbered
    /// from there.
    fn cut(&mut self, from: usize, count: usize) -> Self {
        let lines = count.min(self.lines.saturating_sub(from));
        let (start, end) = (self.at(from), self.at(from + lines));
        let rows = self
            .rows
            .drain(start..end)
            .map(|(line, row)| (line - from, row))
            .collect();
        for (line, _) in &mut self.rows[start..] {
            *line -= lines;
        }
        self.lines -= lines;
        Self { lines, rows }
    }

    /// Puts `count` lines without rows before the line `at`.
    fn insert(&mut self, at: usize, count: usize) {
        let start = self.at(at);
        for (line, _) in &mut self.rows[start..] {
            *line += count;
        }
        self.lines += count;
    }

    fn split_into(self, blocks: &mut Vec<Self>) {
        if self.lines <= BLOCK_MAX {
            if self.lines > 0 {
                blocks.push(self);
            }
            return;
        }
        let mut rows = self.rows.into_iter().peekable();
        for first in (0..self.lines).step_by(BLOCK_LINES) {
            let lines = BLOCK_LINES.min(self.lines - first);
            let mut part = Vec::new();
            while let Some((line, row)) = rows.next_if(|&(line, _)| line < first + lines) {
                part.push((line - first, row));
            }
            blocks.push(Self { lines, rows: part });
        }
    }
}

/// `touched` as lines replaced, the runs that share a line made one.
pub(crate) fn replaced_lines(touched: &[Touched]) -> Vec<Replaced> {
    let mut runs: Vec<Replaced> = Vec::new();
    let mut before = 0;
    for run in touched {
        let grown = run.shift - before;
        before = run.shift;
        match runs.last_mut() {
            Some(last) if run.old.start < last.old.end => {
                let end = last.old.end.max(run.old.end);
                last.new = (last.new + end - last.old.end).saturating_add_signed(grown);
                last.old.end = end;
            }
            _ => runs.push(Replaced {
                new: run.old.len().saturating_add_signed(grown),
                old: run.old.clone(),
            }),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use super::*;

    fn rows(blocks: &LineBlocks<usize>) -> Vec<(usize, usize)> {
        blocks
            .range(0..usize::MAX)
            .map(|(line, &row)| (line, row))
            .collect()
    }

    fn lines(blocks: &LineBlocks<usize>) -> Vec<usize> {
        blocks.blocks.iter().map(|block| block.lines).collect()
    }

    fn every_line(count: usize) -> LineBlocks<usize> {
        LineBlocks::new(count, (0..count).map(|line| (line, line)).collect())
    }

    /// The rows left and those taken, every line after a run renumbered.
    fn renumbered(
        rows: BTreeMap<usize, usize>,
        runs: &[Replaced],
    ) -> (BTreeMap<usize, usize>, Vec<(usize, usize)>) {
        let mut kept = BTreeMap::new();
        let mut taken = Vec::new();
        for (line, row) in rows {
            if runs.iter().any(|run| run.old.contains(&line)) {
                taken.push((line, row));
                continue;
            }
            let passed = runs.iter().filter(|run| run.old.end <= line);
            let (old, new) = passed.fold((0, 0), |(old, new), run| {
                (old + run.old.len(), new + run.new)
            });
            kept.insert(line - old + new, row);
        }
        (kept, taken)
    }

    #[test]
    fn long_blocks_are_split_and_emptied_ones_go() {
        let mut blocks = every_line(600);
        assert_eq!(lines(&blocks), [256, 256, 88]);
        let taken = blocks.replace(&[Replaced {
            old: 200..520,
            new: 0,
        }]);
        assert_eq!(taken.len(), 320);
        assert_eq!(lines(&blocks), [200, 80]);
        assert_eq!(blocks.get(199), Some(&199));
        assert_eq!(blocks.get(200), Some(&520));
        blocks.replace(&[Replaced {
            old: 10..11,
            new: 400,
        }]);
        assert_eq!(lines(&blocks), [256, 256, 87, 80]);
        assert_eq!(blocks.get(10), None);
        assert_eq!(blocks.get(410), Some(&11));
        assert_eq!(blocks.range(5..412).count(), 7);
    }

    #[test]
    fn lines_put_where_a_block_starts_go_into_that_block() {
        let mut blocks = every_line(600);
        let taken = blocks.replace(&[Replaced {
            old: 256..257,
            new: 3,
        }]);
        assert_eq!(taken, [(256, 256)]);
        assert_eq!(lines(&blocks), [256, 258, 88]);
    }

    #[test]
    fn a_text_without_lines_left_has_none_to_replace() {
        let mut blocks = every_line(3);
        assert_eq!(blocks.replace(&[Replaced { old: 0..3, new: 0 }]).len(), 3);
        assert_eq!(lines(&blocks), Vec::<usize>::new());
        assert_eq!(blocks.replace(&[Replaced { old: 0..0, new: 2 }]), []);
        assert!(blocks.is_empty());
    }

    #[test]
    fn a_line_past_the_last_one_has_no_row() {
        let mut blocks = every_line(3);
        assert_eq!(blocks.row_mut(2), Some(&mut 2));
        assert_eq!(blocks.row_mut(3), None);
        assert_eq!(blocks.get(3), None);
        assert!(!blocks.is_empty());
        assert!(LineBlocks::<usize>::default().is_empty());
        assert!(LineBlocks::<usize>::new(5, Vec::new()).is_empty());
    }

    #[test]
    fn runs_that_share_a_line_are_made_one() {
        let run = |old, shift| Touched { old, shift };
        let replaced = |old, new| Replaced { old, new };
        assert_eq!(
            replaced_lines(&[run(0..1, 1), run(0..3, 0), run(3..4, 2), run(8..9, 2)]),
            [replaced(0..3, 3), replaced(3..4, 3), replaced(8..9, 1)]
        );
    }

    proptest! {
        #[test]
        fn replaced_lines_leave_the_rows_a_renumbered_map_has(
            count in 1usize..1500,
            every in 1usize..4,
            steps in proptest::collection::vec(
                proptest::collection::vec(
                    (0usize..400, prop_oneof![4 => 0usize..4, 1 => 0usize..700], prop_oneof![4 => 0usize..4, 1 => 0usize..1200]),
                    1..5,
                ),
                1..8,
            ),
        ) {
            let mut map: BTreeMap<usize, usize> =
                (0..count).step_by(every).map(|line| (line, line)).collect();
            let mut blocks = LineBlocks::new(count, map.clone().into_iter().collect());
            let mut total = count;
            for (step, runs) in steps.into_iter().enumerate() {
                let mut from = 0;
                let mut replaced = Vec::new();
                for (skip, old, new) in runs {
                    let start = from + skip;
                    if start >= total {
                        break;
                    }
                    let end = (start + old).min(total);
                    replaced.push(Replaced { old: start..end, new });
                    from = end + 1;
                }
                let taken = blocks.replace(&replaced);
                let (kept, expected) = renumbered(map, &replaced);
                prop_assert_eq!(taken, expected);
                map = kept;
                for run in &replaced {
                    total = total - run.old.len() + run.new;
                }
                if total > 0 {
                    let line = step * 97 % total;
                    let row = blocks.row_mut(line);
                    prop_assert!(row.is_some());
                    if let Some(row) = row {
                        *row = step;
                    }
                    map.insert(line, step);
                }
                prop_assert_eq!(rows(&blocks), map.clone().into_iter().collect::<Vec<_>>());
                prop_assert_eq!(lines(&blocks).into_iter().sum::<usize>(), total);
                prop_assert!(lines(&blocks).iter().all(|lines| (1..=BLOCK_MAX).contains(lines)));
                let part = total / 3..total / 2 + 1;
                prop_assert!(blocks.range(part.clone()).map(|(line, &row)| (line, row))
                    .eq(map.range(part).map(|(&line, &row)| (line, row))));
            }
        }
    }
}
