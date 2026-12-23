//! Bench-only candidate of change 305 for the check each edit makes on
//! line breaks; not product code.

use glyph_core::{ChangeSet, Operation, Rope};

/// Whether `changes` puts a `\n` right after a
/// lone `\r` it did not belong to, so that `keep_breaks` has to change
/// something, without the text after the edit.
pub(crate) fn joins_breaks(text: &Rope, changes: &ChangeSet) -> bool {
    let old = |pos: usize| (pos < text.len_chars()).then(|| text.char(pos));
    let mut pos = 0;
    let mut ops = changes.ops().peekable();
    while let Some(op) = ops.next() {
        if let Operation::Retain(n) = op {
            pos += n;
            continue;
        }
        let from = pos;
        let mut inserted = "";
        let mut current = Some(op);
        while let Some(op) = current {
            match op {
                Operation::Delete(n) => pos += n,
                Operation::Insert(text) => inserted = text,
                Operation::Retain(_) => {}
            }
            current = ops.next_if(|op| !matches!(op, Operation::Retain(_)));
        }
        let first = inserted.chars().next();
        let last = inserted.chars().next_back();
        let before = (first.is_none() || first == Some('\n'))
            && from > 0
            && old(from - 1) == Some('\r')
            && old(from) != Some('\n');
        let after = (last.is_none() || last == Some('\r'))
            && old(pos) == Some('\n')
            && (pos == 0 || old(pos - 1) != Some('\r'));
        let joins = if inserted.is_empty() {
            before && after
        } else {
            before || after
        };
        if joins {
            return true;
        }
    }
    false
}
