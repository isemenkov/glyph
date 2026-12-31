use std::ops::Range;
use std::sync::Arc;

use glyph_core::Rope;
use glyph_syntax::{CellAlign, Table};
use unicode_width::UnicodeWidthStr;

use crate::line_map::StandIn;

/// A table with more rows shows as written: an edit in it measures every
/// row again.
pub(super) const TABLE_ROWS: usize = 1000;

/// A table's rows drawn with their columns padded to one width.
#[derive(Debug)]
pub(super) struct TableLayout {
    /// The stand-ins of each row, for the lines from the table's first on.
    pub(super) rows: Vec<Arc<[StandIn]>>,
    /// The cells of the widest row with what stands before it.
    pub(super) width: usize,
}

/// One cell: its chars from the line's start and its width as drawn.
struct Cell {
    chars: Range<usize>,
    width: usize,
}

/// `text` with `stand_ins` in place of their chars, over `chars` of it.
fn drawn(line: &str, stand_ins: &[StandIn], chars: &Range<usize>) -> String {
    let mut out = String::new();
    let mut at = chars.start;
    let push = |range: Range<usize>| -> String {
        line.chars().skip(range.start).take(range.len()).collect()
    };
    for stand_in in stand_ins
        .iter()
        .filter(|stand_in| chars.start <= stand_in.chars.start && stand_in.chars.end <= chars.end)
    {
        out.push_str(&push(at..stand_in.chars.start));
        out.push_str(&stand_in.text);
        at = stand_in.chars.end;
    }
    out.push_str(&push(at..chars.end));
    out
}

/// The blanks before and after a cell `width` wide in a column of `room`.
const fn pads(align: CellAlign, width: usize, room: usize) -> (usize, usize) {
    let free = room.saturating_sub(width);
    match align {
        CellAlign::Left => (0, free),
        CellAlign::Right => (free, 0),
        CellAlign::Center => (free / 2, free - free / 2),
    }
}

/// `table` of `text` with its columns padded, `marks` giving the stand-ins
/// of each of its lines without the table's own; `None` for one whose rows
/// are not on lines of their own.
pub(super) fn layout(
    table: &Table,
    text: &Rope,
    marks: impl Fn(usize) -> Arc<[StandIn]>,
) -> Option<TableLayout> {
    let first = text.byte_to_line(table.rows.first()?.bytes.start);
    let mut rows = Vec::with_capacity(table.rows.len());
    for (n, row) in table.rows.iter().enumerate() {
        let line = first + n;
        let start = text.line_to_byte(line);
        if text.byte_to_line(row.bytes.start) != line {
            return None;
        }
        let from = text.line_to_char(line);
        let chars = |bytes: &Range<usize>| {
            debug_assert!(bytes.start >= start);
            text.byte_to_char(bytes.start) - from..text.byte_to_char(bytes.end) - from
        };
        let source = String::from(text.line(line));
        let marks = marks(line);
        let whole = chars(&row.bytes);
        let before = drawn(&source, &marks, &(0..whole.start)).width();
        let cells: Vec<Cell> = row
            .cells
            .iter()
            .map(|cell| {
                let chars = chars(cell);
                let width = drawn(&source, &marks, &chars).width();
                Cell { chars, width }
            })
            .collect();
        rows.push((source, marks, whole, before, cells, row.delimiter));
    }
    let mut widths: Vec<usize> = Vec::new();
    for (_, _, _, _, cells, delimiter) in &rows {
        widths.resize(widths.len().max(cells.len()), 1);
        if !delimiter {
            for (width, cell) in widths.iter_mut().zip(cells) {
                *width = cell.width.max(*width);
            }
        }
    }
    let align = |column: usize| table.columns.get(column).copied().unwrap_or_default();
    let line = widths
        .iter()
        .enumerate()
        .map(|(column, width)| {
            "─".repeat(width + usize::from(column > 0) + usize::from(column + 1 < widths.len()))
        })
        .collect::<Vec<_>>()
        .join("┼");
    let own = line.width();
    let width = rows.iter().map(|row| row.3).max().unwrap_or_default() + own;
    let rows = rows
        .into_iter()
        .map(|(source, marks, whole, _, cells, delimiter)| {
            if delimiter {
                let before = marks.iter().filter(|mark| mark.chars.end <= whole.start);
                let mut out: Vec<StandIn> = before.cloned().collect();
                out.push(StandIn {
                    chars: whole,
                    text: line.clone().into(),
                });
                return out;
            }
            let mut gaps = Vec::new();
            let mut at = whole.start;
            let mut pad = String::new();
            for (column, &room) in widths.iter().enumerate() {
                let (left, right) = cells
                    .get(column)
                    .map_or((0, room), |cell| pads(align(column), cell.width, room));
                if column > 0 {
                    pad.push_str(" │ ");
                }
                pad.push_str(&" ".repeat(left));
                if let Some(cell) = cells.get(column) {
                    gaps.push((at..cell.chars.start, std::mem::take(&mut pad)));
                    at = cell.chars.end;
                }
                pad.push_str(&" ".repeat(right));
            }
            gaps.push((at..whole.end, pad.trim_end_matches(' ').to_owned()));
            merged(&source, &marks, gaps)
        })
        .map(Into::into)
        .collect();
    Some(TableLayout { rows, width })
}

/// `marks` with a stand-in for each of `gaps`. A gap without chars, before
/// the first cell of a row that opens without a `|`, goes with the first
/// char after it.
fn merged(source: &str, marks: &[StandIn], gaps: Vec<(Range<usize>, String)>) -> Vec<StandIn> {
    let mut out = marks.to_vec();
    for (chars, text) in gaps {
        if !chars.is_empty() {
            out.push(StandIn {
                chars,
                text: text.into(),
            });
        } else if !text.is_empty() {
            let at = chars.start;
            if let Some(mark) = out.iter_mut().find(|mark| mark.chars.start == at) {
                mark.text = format!("{text}{}", mark.text).into();
            } else if let Some(first) = source.chars().nth(at).filter(|c| !c.is_control()) {
                out.push(StandIn {
                    chars: at..at + 1,
                    text: format!("{text}{first}").into(),
                });
            }
        }
    }
    out.sort_by_key(|stand_in| stand_in.chars.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(at: usize) -> Range<usize> {
        at..at + 1
    }

    #[test]
    fn pads_go_by_the_alignment() {
        assert_eq!(pads(CellAlign::Left, 2, 5), (0, 3));
        assert_eq!(pads(CellAlign::Right, 2, 5), (3, 0));
        assert_eq!(pads(CellAlign::Center, 2, 5), (1, 2));
        assert_eq!(pads(CellAlign::Center, 6, 5), (0, 0));
    }

    #[test]
    fn a_gap_without_chars_goes_with_what_comes_after_it() {
        let gaps = || vec![(0..0, "  ".to_owned()), (cell(1), " │ ".to_owned())];
        let of = |marks: &[StandIn]| -> Vec<(Range<usize>, String)> {
            merged("a|b", marks, gaps())
                .into_iter()
                .map(|stand_in| (stand_in.chars, stand_in.text.into_owned()))
                .collect()
        };
        let pipe = (cell(1), " │ ".to_owned());
        assert_eq!(of(&[]), [(cell(0), "  a".to_owned()), pipe.clone()]);
        let mark = StandIn {
            chars: cell(0),
            text: "".into(),
        };
        assert_eq!(of(&[mark]), [(cell(0), "  ".to_owned()), pipe]);
    }
}
