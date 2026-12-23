//! Ways to move items that stick to a char, as inlay hints and code
//! lenses do.

use glyph_core::{Assoc, ChangeSet, Operation};
use glyph_editor::Affinity;

pub(crate) trait Anchored {
    fn anchor(&self) -> (usize, Affinity);
    fn move_to(&mut self, pos: usize);
}

/// As the editor moves them: every item mapped.
pub(crate) fn map_all<T: Anchored>(items: &mut Vec<T>, changes: &ChangeSet) {
    if items.is_empty() || changes.is_identity() {
        return;
    }
    let len = changes.len_before();
    let mut positions: Vec<(usize, Assoc)> = Vec::with_capacity(items.len() * 2);
    for item in items.iter() {
        positions.extend(ends(item, len));
    }
    changes.map_positions(&mut positions);
    let (pairs, _) = positions.as_chunks::<2>();
    let mut kept = pairs.iter();
    items.retain_mut(|item| {
        kept.next()
            .and_then(|&[(a, _), (b, _)]| moved(item, len, a, b))
            .map(|pos| item.move_to(pos))
            .is_some()
    });
    items.sort_by_key(|item| item.anchor().0);
}

/// Items before the first edit left alone, those after the last one moved
/// by the change in length, the ones between mapped.
pub(crate) fn map_near<T: Anchored>(items: &mut Vec<T>, changes: &ChangeSet) {
    let Some((start, end, grown)) = reach(changes) else {
        return;
    };
    let first = items.partition_point(|item| item.anchor().0 + 1 < start);
    let last = items.partition_point(|item| item.anchor().0 <= end + 1);
    for item in &mut items[last..] {
        item.move_to(item.anchor().0.saturating_add_signed(grown));
    }
    if first == last {
        return;
    }
    let mut near: Vec<T> = items.drain(first..last).collect();
    map_all(&mut near, changes);
    items.splice(first..first, near);
}

/// The first char an edit touches, the last one, both in the text before,
/// and how many chars the text grew.
fn reach(changes: &ChangeSet) -> Option<(usize, usize, isize)> {
    let mut old = 0;
    let mut touched: Option<(usize, usize)> = None;
    for op in changes.ops() {
        match op {
            Operation::Retain(n) => old += n,
            Operation::Delete(n) => {
                let start = touched.map_or(old, |(start, _)| start);
                old += n;
                touched = Some((start, old));
            }
            Operation::Insert(_) => touched = Some((touched.map_or(old, |(start, _)| start), old)),
        }
    }
    let grown = changes.len_after().cast_signed() - changes.len_before().cast_signed();
    touched.map(|(start, end)| (start, end, grown))
}

fn ends<T: Anchored>(item: &T, len: usize) -> [(usize, Assoc); 2] {
    let (pos, affinity) = item.anchor();
    match affinity {
        Affinity::After if pos < len => [(pos, Assoc::After), (pos + 1, Assoc::Before)],
        Affinity::Before if pos > 0 => [(pos - 1, Assoc::After), (pos, Assoc::Before)],
        Affinity::After => [(pos, Assoc::After); 2],
        Affinity::Before => [(pos, Assoc::Before); 2],
    }
}

/// Where the item goes, `None` when the char it sticks to is gone.
fn moved<T: Anchored>(item: &T, len: usize, a: usize, b: usize) -> Option<usize> {
    match item.anchor() {
        (pos, Affinity::After) if pos < len => (b == a + 1).then_some(a),
        (pos, Affinity::Before) if pos > 0 => (b == a + 1).then_some(b),
        _ => Some(a),
    }
}
