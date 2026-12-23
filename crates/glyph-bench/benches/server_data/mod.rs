//! Bench-only stand-ins for the candidates of change 304: ways to move
//! what a language server gave through an edit; none of this is product
//! code.

pub(crate) mod anchored;
pub(crate) mod lenses;
pub(crate) mod tokens;

use std::ops::Range;

use glyph_core::{ChangeSet, Operation, Rope};

/// Old lines and the new lines in their place.
struct Replaced {
    old: Range<usize>,
    new: Range<usize>,
}

/// `touched` with the runs that share lines made one.
fn merged(touched: &[Touched]) -> Vec<Replaced> {
    let mut runs: Vec<(Range<usize>, isize, isize)> = Vec::new();
    let mut before = 0;
    for run in touched {
        match runs.last_mut() {
            Some((old, _, shift)) if run.old.start < old.end => {
                old.end = old.end.max(run.old.end);
                *shift = run.shift;
            }
            _ => runs.push((run.old.clone(), before, run.shift)),
        }
        before = run.shift;
    }
    runs.into_iter()
        .map(|(old, before, shift)| Replaced {
            new: old.start.saturating_add_signed(before)..old.end.saturating_add_signed(shift),
            old,
        })
        .collect()
}

/// As the editor's: the old lines one run of edits touched, and how far
/// the lines after it move.
#[derive(Debug, PartialEq, Eq)]
struct Touched {
    old: Range<usize>,
    shift: isize,
}

fn touched_lines(changes: &ChangeSet, before: &Rope, after: &Rope) -> Vec<Touched> {
    let mut touched = Vec::new();
    let (mut old, mut new) = (0, 0);
    let mut run: Option<usize> = None;
    let mut flush = |run: Option<usize>, old_end: usize, new_end: usize| {
        if let Some(old_start) = run {
            let last = before.char_to_line(old_end);
            touched.push(Touched {
                old: line_at(before, old_start)..last + 1,
                shift: after.char_to_line(new_end).cast_signed() - last.cast_signed(),
            });
        }
    };
    for op in changes.ops() {
        match op {
            Operation::Retain(n) => {
                flush(run.take(), old, new);
                old += n;
                new += n;
            }
            Operation::Delete(n) => {
                run.get_or_insert(old);
                old += n;
            }
            Operation::Insert(text) => {
                run.get_or_insert(old);
                new += text.chars().count();
            }
        }
    }
    flush(run, old, new);
    touched
}

fn line_at(text: &Rope, pos: usize) -> usize {
    let line = text.char_to_line(pos);
    if line > 0 && pos == text.line_to_char(line) && text.char(pos - 1) == '\r' {
        line - 1
    } else {
        line
    }
}
