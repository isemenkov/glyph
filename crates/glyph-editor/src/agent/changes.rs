//! What a call changed in files as the conversation shows it: a few lines
//! without being asked, all of them in its details.

use std::fmt::Write as _;
use std::path::Path;

use glyph_agent::{ChangedFile, ChangedLine, Changes, Fate};

use super::conversation::{cut, shown_path, unbroken};
use crate::git::diff::DiffMark;

/// Lines shown of the changes of a call without asking.
const LINES: usize = 24;
/// Those of a file the agent wrote.
const WRITTEN: usize = 10;
/// Files shown by their names only.
const NAMES: usize = 5;
/// Chars shown of such a line.
const CHARS: usize = 400;

/// Text of a call, the lines of a diff in it marked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marked {
    pub(crate) text: String,
    /// By the line in the text, in order.
    pub(crate) marks: Vec<(usize, DiffMark)>,
    lines: usize,
}

impl Marked {
    /// Adds `text` below what there is.
    pub(super) fn add(&mut self, text: &str) {
        if self.lines > 0 {
            self.text.push('\n');
        }
        self.text.push_str(text);
        self.lines += text.matches('\n').count() + 1;
    }

    /// Adds `below`, `prefix` before each of its lines.
    pub(super) fn add_all(&mut self, below: &Self, prefix: &str) {
        if below.lines == 0 {
            return;
        }
        let first = self.lines;
        self.add(&super::conversation::prefixed(&below.text, prefix));
        let marks = below.marks.iter().map(|&(line, mark)| (first + line, mark));
        self.marks.extend(marks);
    }

    fn add_row(&mut self, row: &Row) {
        self.marks.extend(row.mark.map(|mark| (self.lines, mark)));
        self.add(&row.text);
    }
}

struct Row {
    text: String,
    mark: Option<DiffMark>,
    /// A line of the file, not what stands between its lines.
    line: bool,
}

/// The lines added and removed in `file`.
fn counts_of(file: &ChangedFile) -> (usize, usize) {
    let lines = file.pieces.iter().flat_map(|piece| &piece.lines);
    lines.fold((0, 0), |(added, removed), line| match line {
        ChangedLine::Added(_) => (added + 1, removed),
        ChangedLine::Removed(_) => (added, removed + 1),
        ChangedLine::Same(_) | ChangedLine::NoBreak => (added, removed),
    })
}

/// The lines added and removed in all files.
pub(super) fn counts(changes: &Changes) -> (usize, usize) {
    let files = changes.files.iter().map(counts_of);
    files.fold((0, 0), |sum, (added, removed)| {
        (sum.0 + added, sum.1 + removed)
    })
}

/// How much changed, for the row of a call that does not name the file.
pub(super) fn summary(changes: &Changes) -> String {
    let files = match changes.files.len() + changes.more {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    let (added, removed) = counts(changes);
    if changes.more > 0 || added + removed == 0 {
        files
    } else if changes.files.len() == 1 {
        format!("+{added} -{removed}")
    } else {
        format!("{files} +{added} -{removed}")
    }
}

/// The bytes of the lines.
pub(super) fn weight(changes: &Changes) -> usize {
    let pieces = changes.files.iter().flat_map(|file| &file.pieces);
    pieces
        .flat_map(|piece| &piece.lines)
        .map(|line| match line {
            ChangedLine::Same(text) | ChangedLine::Added(text) | ChangedLine::Removed(text) => {
                text.len()
            }
            ChangedLine::NoBreak => 0,
        })
        .sum()
}

/// What is shown without asking; `named` when the row names the one file.
pub(super) fn short(changes: &Changes, root: &Path, named: bool) -> Marked {
    let mut out = Marked::default();
    let (mut free, mut bare, mut left) = (LINES, 0, changes.more);
    for file in &changes.files {
        let lines = lines_of(file);
        let most = if named && file.fate == Fate::Created {
            WRITTEN
        } else {
            free
        };
        let shown = lines.min(most);
        if shown == 0 {
            if bare == NAMES {
                left += 1;
                continue;
            }
            bare += 1;
        }
        free -= shown;
        if !named {
            out.add(&head(file, root, changes.shown));
        }
        out.add_all(&first(file, shown, lines), if named { "" } else { "  " });
    }
    add_left(&mut out, left);
    out
}

/// The first `shown` of the `lines` of `file`, and how many follow.
fn first(file: &ChangedFile, shown: usize, lines: usize) -> Marked {
    let mut out = Marked::default();
    if shown == 0 {
        return out;
    }
    let mut so_far = 0;
    for row in rows(file, CHARS) {
        // What stands after the last line shown belongs to the next one.
        if so_far == shown && (row.line || shown < lines) {
            break;
        }
        so_far += usize::from(row.line);
        out.add_row(&row);
    }
    match lines - shown {
        0 => {}
        1 => out.add("… 1 more line, ret shows all"),
        more => out.add(&format!("… {more} more lines, ret shows all")),
    }
    out
}

/// All of it.
pub(super) fn whole(changes: &Changes, root: &Path, named: bool) -> Marked {
    let mut out = Marked::default();
    for file in &changes.files {
        if !named {
            out.add(&head(file, root, changes.shown));
        }
        let mut all = Marked::default();
        for row in rows(file, usize::MAX) {
            all.add_row(&row);
        }
        out.add_all(&all, if named { "" } else { "  " });
    }
    add_left(&mut out, changes.more);
    if !changes.shown {
        out.add("The agent does not let the lines be shown.");
    }
    out
}

fn add_left(out: &mut Marked, left: usize) {
    match left {
        0 => {}
        1 => out.add("… 1 more file"),
        left => out.add(&format!("… {left} more files")),
    }
}

/// The name of `file`, the counts only with its lines known.
fn head(file: &ChangedFile, root: &Path, known: bool) -> String {
    let mut head = unbroken(&shown_path(&file.path, root));
    let (added, removed) = counts_of(file);
    if known && added + removed > 0 {
        let _ = write!(head, " +{added} -{removed}");
    }
    match file.fate {
        Fate::Changed => {}
        Fate::Created => head.push_str(" · created"),
        Fate::Deleted => head.push_str(" · deleted"),
    }
    head
}

fn lines_of(file: &ChangedFile) -> usize {
    let lines = file.pieces.iter().flat_map(|piece| &piece.lines);
    lines
        .filter(|line| !matches!(line, ChangedLine::NoBreak))
        .count()
}

/// The lines of `file` with their numbers, each cut to `chars`: the number
/// after the change, or before it for a line that is gone.
fn rows(file: &ChangedFile, chars: usize) -> impl Iterator<Item = Row> {
    let last = file.pieces.iter().map(|piece| {
        let of = |removed: bool| {
            let lines = piece.lines.iter();
            lines
                .filter(|line| match line {
                    ChangedLine::Same(_) => true,
                    ChangedLine::Added(_) => !removed,
                    ChangedLine::Removed(_) => removed,
                    ChangedLine::NoBreak => false,
                })
                .count()
        };
        let (old, new) = (of(true), of(false));
        let old = piece.old.saturating_add(old);
        let new = piece.new.saturating_add(new);
        old.max(new).saturating_sub(1)
    });
    let width = last.max().unwrap_or(0).to_string().len();
    let between = move |text: &str| Row {
        text: format!("{text:>width$}"),
        mark: None,
        line: false,
    };
    file.pieces.iter().enumerate().flat_map(move |(n, piece)| {
        let gap = (n > 0).then(|| between("⋯"));
        let (mut old, mut new) = (piece.old, piece.new);
        let lines = piece.lines.iter().map(move |line| {
            let (number, sign, text, mark) = match line {
                ChangedLine::Same(text) => (new, ' ', text, None),
                ChangedLine::Added(text) => (new, '+', text, Some(DiffMark::New)),
                ChangedLine::Removed(text) => (old, '-', text, Some(DiffMark::Old)),
                ChangedLine::NoBreak => {
                    return Row {
                        text: format!("{:width$} (no line break at the end)", ""),
                        mark: None,
                        line: false,
                    };
                }
            };
            if mark != Some(DiffMark::New) {
                old = old.saturating_add(1);
            }
            if mark != Some(DiffMark::Old) {
                new = new.saturating_add(1);
            }
            let text = format!("{number:>width$} {sign}{}", cut(text, chars, unbroken));
            Row {
                text: text.trim_end_matches(' ').to_owned(),
                mark,
                line: true,
            }
        });
        gap.into_iter().chain(lines)
    })
}

#[cfg(test)]
mod tests;
