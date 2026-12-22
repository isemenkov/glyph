//! Joining the lines of each selection into one, a single space where
//! each line break and the indentation after it were.

use glyph_core::{ChangeSet, Edit, Range, RopeSlice, Selection, Transaction};

use crate::command::Context;
use crate::commands::{fit_selection, snap_out};
use crate::cursor;
use crate::edit::move_text;
use crate::error::EditorError;
use crate::mode::Mode;

/// Joins the lines each range touches, or `count` lines below the line of
/// a range on one line; ranges keep their text.
pub(crate) fn join_selections(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    join(ctx, false)
}

/// As `join_selections`, the ranges then each selecting an inserted space;
/// insert mode keeps its gaps.
pub(crate) fn join_selections_space(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    join(ctx, true)
}

fn join(ctx: &mut Context<'_>, select_spaces: bool) -> Result<(), EditorError> {
    ctx.check_writable()?;
    let text = ctx.text().slice(..);
    let selection = ctx.selection().clone();
    let breaks = breaks(text, &selection, ctx.count());
    let edits = edits(text, &breaks);
    if edits.is_empty() {
        return Ok(());
    }
    let spaces = spaces_after(&edits);
    let changes = ChangeSet::from_edits(text.len_chars(), edits)?;
    let mapped = selection.map(&changes);
    let after = if !select_spaces || spaces.is_empty() || ctx.mode() == Mode::Insert {
        mapped
    } else {
        let head = mapped.primary().head;
        let primary = spaces
            .iter()
            .position(|&at| at >= head)
            .unwrap_or(spaces.len() - 1);
        let ranges = spaces.iter().map(|&at| Range::new(at, at + 1)).collect();
        Selection::new(ranges, primary).unwrap_or(mapped)
    };
    ctx.apply(&Transaction::new(changes).with_selection(after))?;
    let (text, mode) = (ctx.text().slice(..), ctx.mode());
    let snapped = ctx
        .selection()
        .transform(|range| snap_out(text, range, mode));
    ctx.set_selection(snapped)?;
    fit_selection(ctx)
}

/// The lines whose break goes, sorted and unique: every line a range
/// touches but its last, or for a range on one line that line and the
/// `count - 1` after it. The last line has no break to join.
fn breaks(text: RopeSlice<'_>, selection: &Selection, count: usize) -> Vec<usize> {
    let lines = move_text::real_lines(text);
    let mut breaks: Vec<usize> = selection
        .iter()
        .filter_map(|&range| move_text::line_span(text, range, lines))
        .flat_map(|(first, last)| {
            let last = if first == last {
                first.saturating_add(count)
            } else {
                last
            };
            first..last.min(lines - 1)
        })
        .collect();
    breaks.sort_unstable();
    breaks.dedup();
    breaks
}

/// One edit per break: the line's trailing whitespace, its break and the
/// next line's indentation become a space, or nothing when the next line
/// is blank or starts with a closing bracket or the joined line has no
/// text yet.
fn edits(text: RopeSlice<'_>, breaks: &[usize]) -> Vec<Edit> {
    let mut edits: Vec<Edit> = Vec::with_capacity(breaks.len());
    let mut joined_text = false;
    let mut prev_line: Option<usize> = None;
    for &line in breaks {
        let continues = prev_line.is_some_and(|prev| prev + 1 == line);
        let start = cursor::line_start(text, line);
        let content_start = if continues {
            start + move_text::leading_whitespace(text, line)
        } else {
            joined_text = false;
            start
        };
        let mut from = cursor::line_content_end(text, line);
        while from > start && matches!(text.char(from - 1), ' ' | '\t') {
            from -= 1;
        }
        if let Some(prev) = edits.last().filter(|_| continues) {
            from = from.max(prev.to);
        }
        joined_text |= from > content_start;
        let next = line + 1;
        let to = cursor::line_start(text, next) + move_text::leading_whitespace(text, next);
        let next_blank = to == cursor::line_content_end(text, next);
        let closes = matches!(text.get_char(to), Some(')' | ']' | '}'));
        let space = joined_text && !next_blank && !closes;
        edits.push(Edit::replace(from, to, if space { " " } else { "" }));
        prev_line = Some(line);
    }
    edits
}

/// Where each inserted space sits once all `edits`, sorted and apart,
/// are applied.
fn spaces_after(edits: &[Edit]) -> Vec<usize> {
    let mut removed = 0;
    let mut added = 0;
    let mut spaces = Vec::new();
    for edit in edits {
        let len = edit.text.as_deref().map_or(0, |t| t.chars().count());
        if len == 1 {
            spaces.push(edit.from - removed + added);
        }
        removed += edit.to - edit.from;
        added += len;
    }
    spaces
}
