//! The text of a box in the document: its rows, its cursor and the keys that
//! move there.

use std::ops::Range;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::RopeSlice;
use glyph_core::grapheme::graphemes;
use unicode_width::UnicodeWidthStr;

use crate::editor::Editor;
use crate::markup::{Role, RoleSpan};
use crate::prompt::Prompt;
use crate::rows::{Guide, RowGuide, VirtualRow};
use crate::view::ViewId;

/// Cells of the bar and the space before a row's text.
pub(super) const BAR: usize = 2;
/// The fewest and the most cells of a row and of a box.
const CELLS: (usize, usize) = (24, 100);
/// Rows of a box around its text.
pub(super) const FRAME: usize = 2;

/// The text of a box as it shows.
pub(super) struct Laid {
    pub(super) rows: Vec<String>,
    /// The row of `rows` and the char in it the cursor is before.
    pub(super) caret: (usize, usize),
}

/// The prompt's text in the box of a view `width` wide, `most` rows of it
/// with the cursor among them.
pub(super) fn laid(prompt: &Prompt, width: usize, most: usize) -> Laid {
    let text = prompt.input();
    let rows = wrapped(text, room(width));
    let cursor = byte_of(text, prompt.cursor());
    let (row, _) = row_of(text, &rows, cursor);
    let first = (row + 1).saturating_sub(most);
    Laid {
        caret: (row - first, text[rows[row].start..cursor].chars().count()),
        rows: rows
            .into_iter()
            .skip(first)
            .take(most)
            .map(|row| text[row].to_owned())
            .collect(),
    }
}

/// `text` in rows of at most `room` cells as byte ranges, broken after
/// spaces, longer words by grapheme.
pub(super) fn wrapped(text: &str, room: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        let (mut row, mut at, mut cells) = (start, start, 0);
        let mut space = None;
        for grapheme in graphemes(RopeSlice::from(line)) {
            let width = grapheme.width();
            let blank = grapheme == " ";
            while cells + width > room && at > row && !blank {
                let next = space.filter(|&after| after > row).unwrap_or(at);
                rows.push(row..next);
                row = next;
                cells = text[row..at].width();
            }
            cells += width;
            at += grapheme.len();
            if blank {
                space = Some(at);
            }
        }
        rows.push(row..end);
        start = end + 1;
    }
    rows
}

/// `text` in one row of at most `cells`, `…` for what does not fit.
pub(super) fn cut(text: &str, cells: usize) -> String {
    let rows = wrapped(text, cells.max(1));
    if rows.len() == 1 {
        return text.to_owned();
    }
    let kept = wrapped(text, cells.saturating_sub(1).max(1));
    format!("{}…", text[kept[0].clone()].trim_end())
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

/// The row the byte is in and its place in the row's cells.
fn row_of(text: &str, rows: &[Range<usize>], byte: usize) -> (usize, usize) {
    let row = rows.partition_point(|row| row.start <= byte).max(1) - 1;
    (row, text[rows[row].start..byte].width())
}

/// The cells of a box's text in a view `width` wide.
pub(super) fn room(width: usize) -> usize {
    width.clamp(CELLS.0, CELLS.1) - 2 * BAR
}

/// A row beside a bar, as those of comments are.
pub(super) fn bar(text: String, spans: Vec<RoleSpan>) -> VirtualRow {
    VirtualRow {
        text,
        spans,
        guides: vec![RowGuide {
            byte: 0,
            guide: Guide::Through,
            role: Role::Inlay,
        }],
        ..VirtualRow::default()
    }
}

pub(super) const fn plain(code: KeyCode) -> Key {
    Key {
        code,
        mods: Modifiers::NONE,
    }
}

impl Editor {
    /// The keys of the text of every box; `None` for others.
    pub(super) fn box_text_key(&mut self, key: Key, view: ViewId) -> Option<()> {
        let prompt = self.window.prompt.as_mut()?;
        let ctrl = |c| Key {
            code: KeyCode::Char(c),
            mods: Modifiers::CTRL,
        };
        match key.code {
            KeyCode::Enter if key.mods == Modifiers::ALT => prompt.insert("\n"),
            KeyCode::Backspace if key.mods.is_empty() && prompt.input().is_empty() => {}
            KeyCode::Up if key.mods.is_empty() => {
                self.move_in_box(view, |row, cell| Some((row.checked_sub(1)?, cell)));
            }
            KeyCode::Down if key.mods.is_empty() => {
                self.move_in_box(view, |row, cell| Some((row + 1, cell)));
            }
            _ if key == plain(KeyCode::Home) || key == ctrl('a') => {
                self.move_in_box(view, |row, _| Some((row, 0)));
            }
            _ if key == plain(KeyCode::End) || key == ctrl('e') => {
                self.move_in_box(view, |row, _| Some((row, usize::MAX)));
            }
            _ if key == ctrl('u') => {
                let input = prompt.input();
                let before = &input[..byte_of(input, prompt.cursor())];
                let line = before.rsplit('\n').next().unwrap_or_default();
                let start = prompt.cursor() - line.chars().count();
                while prompt.cursor() > start {
                    prompt.backspace();
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// Moves the cursor to the row and the cell `to` makes of its own.
    fn move_in_box(
        &mut self,
        view: ViewId,
        to: impl FnOnce(usize, usize) -> Option<(usize, usize)>,
    ) {
        let width = self.views.get(&view).map_or(0, |view| view.width);
        let Some(prompt) = &mut self.window.prompt else {
            return;
        };
        let text = prompt.input();
        let rows = wrapped(text, room(width));
        let (row, cell) = row_of(text, &rows, byte_of(text, prompt.cursor()));
        let Some((row, cell)) = to(row, cell) else {
            return;
        };
        let Some(row) = rows.get(row) else {
            return;
        };
        let mut byte = row.start;
        let mut cells = 0;
        for grapheme in graphemes(RopeSlice::from(&text[row.clone()])) {
            cells += grapheme.width();
            if cells > cell {
                break;
            }
            byte += grapheme.len();
        }
        let next_row = rows.iter().any(|next| next.start == row.end);
        if next_row && byte == row.end && byte > row.start {
            let last = graphemes(RopeSlice::from(&text[row.clone()])).last();
            byte -= last.map_or(0, |last| last.len());
        }
        let chars = text[..byte].chars().count();
        prompt.set_cursor(chars);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn rows(text: &str, room: usize) -> Vec<&str> {
        wrapped(text, room)
            .into_iter()
            .map(|row| &text[row])
            .collect()
    }

    #[test]
    fn text_breaks_after_spaces_and_long_words_anywhere() {
        assert_eq!(rows("", 8), [""]);
        assert_eq!(rows("one two three", 8), ["one two ", "three"]);
        assert_eq!(rows("one\n\ntwo", 8), ["one", "", "two"]);
        assert_eq!(rows("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(rows("ab 漢字漢字", 5), ["ab ", "漢字", "漢字"]);
        assert_eq!(rows("one two  ", 7), ["one two  "]);
    }

    proptest! {
        #[test]
        fn rows_hold_the_whole_text_in_their_room(
            text in "[a-c \n漢]{0,60}",
            room in 2..12_usize,
        ) {
            let rows = wrapped(&text, room);
            let joined: String = rows.iter().map(|row| &text[row.clone()]).collect();
            prop_assert_eq!(joined, text.replace('\n', ""));
            for row in &rows {
                prop_assert!(text[row.clone()].trim_end().width() <= room);
            }
            for byte in text.char_indices().map(|(byte, _)| byte) {
                let (row, _) = row_of(&text, &rows, byte);
                prop_assert!(rows[row].start <= byte && byte <= rows[row].end);
            }
        }
    }
}
