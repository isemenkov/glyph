//! Where the lines a comment is on are after their text changed. A place
//! is followed or lost, never guessed.

use std::ops::Range;

use glyph_core::{ChangeSet, Operation, Rope};

use super::comments::{Place, open};
use crate::cursor;
use crate::document::DocumentId;

/// Lines away from the old place a text is still looked for.
const NEAR: usize = 200;
/// The longest run of replaced lines whose lines are paired one to one.
const PAIRED: usize = 20;

/// Lines of a document or a file that are followed.
pub(super) struct Anchor<'a> {
    pub(super) place: &'a mut Place,
    /// The lines last known.
    pub(super) lines: &'a mut Range<usize>,
    /// The text at the place when the place was lost.
    pub(super) last: &'a mut Option<String>,
    /// The text they had at first.
    pub(super) quote: &'a str,
}

/// A change that made `new` of `old` in a document.
pub(super) struct Moved<'a> {
    pub(super) document: DocumentId,
    pub(super) old: &'a Rope,
    pub(super) new: &'a Rope,
    pub(super) changes: &'a ChangeSet,
    /// Whether the changes are of `old`.
    pub(super) fits: bool,
}

impl Anchor<'_> {
    /// Follows the lines through the change. Those that are gone are found
    /// again when the change brings their text into their file, which
    /// `own` says it is.
    pub(super) fn follow(self, moved: &Moved<'_>, own: bool) {
        let &Moved {
            document,
            old,
            new,
            changes,
            fits,
        } = moved;
        match self.place {
            Place::Open {
                document: at,
                chars,
                text,
            } if *at == document => {
                let found = if fits {
                    follow(old, new, changes, chars)
                } else {
                    locate(new, &lines_of(old, chars), text).map(|lines| chars_of(new, &lines))
                };
                if let Some(found) = found {
                    let lines = lines_of(new, &found);
                    *text = text_of(new, &lines);
                    *chars = found;
                    *self.lines = lines;
                } else {
                    *self.last = Some(std::mem::take(text));
                    *self.place = Place::File;
                }
            }
            Place::File if fits && own => {
                let near = self.lines.start;
                let mut texts = self.last.iter().map(String::as_str).chain([self.quote]);
                if let Some(lines) = texts.find_map(|text| arrived(new, changes, text, near)) {
                    *self.place = open(document, new, &lines);
                    *self.lines = lines;
                }
            }
            _ => {}
        }
    }

    /// The file whose lines these are is open as `document`.
    pub(super) fn reopen(self, document: DocumentId, text: &Rope) {
        let Place::Closed(place) = &*self.place else {
            return;
        };
        *self.place = match locate(text, &place.lines, &place.text) {
            Some(lines) => {
                *self.lines = lines.clone();
                open(document, text, &lines)
            }
            None => Place::File,
        };
    }
}

/// What a change replaced: chars of the old text and what stands there in
/// the new one.
struct Span {
    old: Range<usize>,
    new: Range<usize>,
}

fn spans(changes: &ChangeSet) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let (mut before, mut after) = (0, 0);
    let mut touches = false;
    for op in changes.ops() {
        let (deleted, inserted) = match op {
            Operation::Retain(chars) => {
                before += chars;
                after += chars;
                touches = false;
                continue;
            }
            Operation::Delete(chars) => (chars, 0),
            Operation::Insert(text) => (0, text.chars().count()),
        };
        if !touches {
            out.push(Span {
                old: before..before,
                new: after..after,
            });
        }
        before += deleted;
        after += inserted;
        touches = true;
        if let Some(span) = out.last_mut() {
            span.old.end = before;
            span.new.end = after;
        }
    }
    out
}

/// The lines of the chars `from..to`.
pub(super) fn lines_of(text: &Rope, chars: &Range<usize>) -> Range<usize> {
    let line = |pos: usize| cursor::line_of(text.slice(..), pos.min(text.len_chars()));
    let first = line(chars.start);
    first..line(chars.end).max(first) + 1
}

/// The chars of `lines` without the last one's break, cut to the text.
pub(super) fn chars_of(text: &Rope, lines: &Range<usize>) -> Range<usize> {
    let last = text.len_lines() - 1;
    let first = lines.start.min(last);
    let end = lines.end.saturating_sub(1).clamp(first, last);
    text.line_to_char(first)..cursor::line_content_end(text.slice(..), end)
}

/// `lines` as text, one `\n` between two.
pub(super) fn text_of(text: &Rope, lines: &Range<usize>) -> String {
    let lines: Vec<String> = lines
        .clone()
        .take_while(|&line| line < text.len_lines())
        .map(|line| {
            let end = cursor::line_content_end(text.slice(..), line);
            text.slice(text.line_to_char(line)..end).to_string()
        })
        .collect();
    lines.join("\n")
}

/// Whether the text tells its lines apart from others: a lone brace is
/// everywhere.
fn tells(quote: &str) -> bool {
    quote.chars().any(char::is_alphanumeric)
}

/// The first lines in `within`, at most `NEAR` from `near`, that hold
/// `quote`; two at most.
fn matches(text: &Rope, quote: &str, near: usize, within: &Range<usize>) -> Vec<usize> {
    let wanted: Vec<&str> = quote.split('\n').collect();
    let from = near.saturating_sub(NEAR).max(within.start);
    let to = (near + NEAR + 1).min((within.end + 1).saturating_sub(wanted.len()));
    (from..to)
        .filter(|&first| {
            wanted.iter().enumerate().all(|(n, wanted)| {
                let line = first + n;
                line < text.len_lines() && {
                    let end = cursor::line_content_end(text.slice(..), line);
                    text.slice(text.line_to_char(line)..end) == *wanted
                }
            })
        })
        .take(2)
        .collect()
}

/// Whether `quote` stands in the text more than once.
pub(super) fn is_repeated(text: &Rope, quote: &str) -> bool {
    let whole = text.to_string();
    let quote = if quote.contains('\n') && whole.contains("\r\n") {
        quote.replace('\n', "\r\n")
    } else {
        quote.to_owned()
    };
    !quote.trim().is_empty() && whole.match_indices(&quote).nth(1).is_some()
}

/// The lines holding `quote`: `lines` as they are, else the only ones
/// near them; `None` for none or several.
pub(super) fn locate(text: &Rope, lines: &Range<usize>, quote: &str) -> Option<Range<usize>> {
    if lines.end <= text.len_lines() && text_of(text, lines) == quote {
        return Some(lines.clone());
    }
    if !tells(quote) {
        return None;
    }
    match matches(text, quote, lines.start, &(0..text.len_lines())).as_slice() {
        [first] => Some(*first..first + lines.len()),
        _ => None,
    }
}

/// The lines that came with the change and hold `quote`, when there is
/// one such place near line `near`. Lines that were there before are not
/// looked at: they are others with the same text.
pub(super) fn arrived(
    new: &Rope,
    changes: &ChangeSet,
    quote: &str,
    near: usize,
) -> Option<Range<usize>> {
    arrivals(new, &spans(changes), quote, near)
        .filter(|found| found.len() == 1)
        .map(|found| found[0]..found[0] + quote.split('\n').count())
}

/// `None` when the text tells nothing.
fn arrivals(new: &Rope, spans: &[Span], quote: &str, near: usize) -> Option<Vec<usize>> {
    tells(quote).then(|| {
        spans
            .iter()
            .filter(|span| !span.new.is_empty())
            .flat_map(|span| {
                let first = cursor::line_of(new.slice(..), span.new.start);
                let first = first + usize::from(new.line_to_char(first) < span.new.start);
                let last = cursor::line_of(new.slice(..), span.new.end);
                let whole = cursor::line_content_end(new.slice(..), last) <= span.new.end;
                matches(new, quote, near, &(first..last + usize::from(whole)))
            })
            .collect()
    })
}

/// Where the lines at the chars `at` of `old` are in `new`, which
/// `changes` made of it; `None` once they are gone.
pub(super) fn follow(
    old: &Rope,
    new: &Rope,
    changes: &ChangeSet,
    at: &Range<usize>,
) -> Option<Range<usize>> {
    let spans = spans(changes);
    let wiped = spans.iter().find(|span| wipes(old, span, at));
    if let Some(span) = wiped {
        return replaced(old, new, &spans, span, at).map(|lines| chars_of(new, &lines));
    }
    let start = start_of(new, &spans, at);
    let end = end_of(new, &spans, at).max(start);
    Some(chars_of(new, &lines_of(new, &(start..end))))
}

/// Whether the change took the lines at `at` with one of their breaks. An
/// empty line stays when only the lines before it go.
fn wipes(old: &Rope, span: &Span, at: &Range<usize>) -> bool {
    let gone = &span.old;
    if gone.start > at.start || gone.end < at.end {
        return false;
    }
    if gone.end > at.end {
        return true;
    }
    gone.start < at.start
        && (!at.is_empty()
            || at.end == old.len_chars()
                && old.line_to_char(old.char_to_line(gone.start)) != gone.start)
}

/// Where the start of lines that did not go whole is.
fn start_of(new: &Rope, spans: &[Span], at: &Range<usize>) -> usize {
    let Some(span) = spans.iter().rfind(|span| span.old.start <= at.start) else {
        return at.start;
    };
    if at.start > span.old.end {
        return span.new.end + (at.start - span.old.end);
    }
    if !span.old.is_empty() {
        return if span.old.start == at.start {
            span.new.start
        } else {
            span.new.end
        };
    }
    let inserted = new.slice(span.new.clone());
    if at.is_empty() && inserted.chars().next().is_some_and(is_break) {
        return span.new.start;
    }
    let past = inserted
        .chars()
        .enumerate()
        .filter(|&(_, c)| is_break(c))
        .last();
    span.new.start + past.map_or(0, |(n, _)| n + 1)
}

/// Where the end of lines that did not go whole is.
fn end_of(new: &Rope, spans: &[Span], at: &Range<usize>) -> usize {
    let Some(span) = spans.iter().rfind(|span| span.old.start <= at.end) else {
        return at.end;
    };
    if at.end > span.old.end {
        return span.new.end + (at.end - span.old.end);
    }
    if !span.old.is_empty() {
        return if span.old.end == at.end {
            span.new.end
        } else {
            span.new.start
        };
    }
    let inserted = new.slice(span.new.clone());
    let first = inserted.chars().position(is_break);
    if at.is_empty() && first.is_some_and(|first| first > 0) {
        return span.new.end;
    }
    span.new.start + first.unwrap_or(span.new.len())
}

const fn is_break(c: char) -> bool {
    matches!(c, '\n' | '\r')
}

/// The lines in place of those at `at`, which `span` replaced whole: the
/// same text where it came back, else the line that took its place.
fn replaced(
    old: &Rope,
    new: &Rope,
    spans: &[Span],
    span: &Span,
    at: &Range<usize>,
) -> Option<Range<usize>> {
    let lines = lines_of(old, at);
    let quote = text_of(old, &lines);
    let near = cursor::line_of(new.slice(..), span.new.start);
    match arrivals(new, spans, &quote, near).as_deref() {
        Some([first]) => return Some(*first..first + lines.len()),
        Some([]) | None => {}
        Some(_) => return None,
    }
    let first = cursor::line_of(old.slice(..), span.old.start);
    if old.line_to_char(first) != span.old.start || span.new.is_empty() {
        return None;
    }
    let gone = line_count(&old.slice(span.old.clone()).to_string());
    let came = line_count(&new.slice(span.new.clone()).to_string());
    if gone == came && gone <= PAIRED {
        let start = near + lines.start - first;
        return Some(start..start + lines.len());
    }
    (gone == lines.len()).then_some(near..near + came)
}

fn line_count(text: &str) -> usize {
    text.lines().count()
}

#[cfg(test)]
mod tests {
    use glyph_core::{Edit, diff};
    use proptest::prelude::*;

    use super::*;

    /// The lines `lines` of `old` are on after it became `new` by line
    /// diff, as a file read again does.
    fn reloaded(old: &str, new: &str, lines: Range<usize>) -> Option<Range<usize>> {
        let (old, new) = (Rope::from_str(old), Rope::from_str(new));
        let changes = diff::replace_lines(&old, &new);
        follow(&old, &new, &changes, &chars_of(&old, &lines)).map(|at| lines_of(&new, &at))
    }

    fn edited(old: &str, edits: Vec<Edit>, line: usize) -> Option<String> {
        let old = Rope::from_str(old);
        let changes = ChangeSet::from_edits(old.len_chars(), edits).unwrap();
        let mut new = old.clone();
        changes.apply(&mut new).unwrap();
        follow(&old, &new, &changes, &chars_of(&old, &(line..line + 1)))
            .map(|at| text_of(&new, &lines_of(&new, &at)))
    }

    #[test]
    fn lines_added_or_removed_elsewhere_move_it() {
        assert_eq!(reloaded("a\nb\nc\n", "x\ny\na\nb\nc\n", 1..2), Some(3..4));
        assert_eq!(reloaded("a\nb\nc\n", "b\nc\n", 1..2), Some(0..1));
        assert_eq!(reloaded("a\nb\nc\n", "a\nb\nx\nc\n", 1..2), Some(1..2));
        assert_eq!(reloaded("a\nb\nc\n", "x\na\nb\nc\n", 0..3), Some(1..4));
    }

    #[test]
    fn a_line_changed_in_place_keeps_it() {
        assert_eq!(reloaded("a\nb\nc\n", "a\nB\nc\n", 1..2), Some(1..2));
        assert_eq!(reloaded("a\nb\nc\n", "a\nx\ny\nz\nc\n", 1..2), Some(1..4));
        assert_eq!(reloaded("a\nb\nc\nd\n", "a\nB\nC\nd\n", 2..3), Some(2..3));
        assert_eq!(reloaded("a\nb", "a\nB", 1..2), Some(1..2));
    }

    #[test]
    fn a_line_deleted_or_not_told_apart_is_gone() {
        assert_eq!(reloaded("a\nb\nc\n", "a\nc\n", 1..2), None);
        assert_eq!(reloaded("a\nb\nc\nd\n", "a\nX\nY\nZ\nd\n", 1..2), None);
        let twice = "a\nfoo();\nb\nfoo();\nc\n";
        assert_eq!(reloaded(twice, "a\nb\nfoo();\nc\n", 1..2), None);
        assert_eq!(
            reloaded("a\nfoo();\nb\n", "a\nb\nfoo();\nfoo();\n", 1..2),
            None
        );
    }

    #[test]
    fn a_line_moved_is_found_by_its_text() {
        assert_eq!(
            reloaded("a\nfoo();\nb\nc\nd\n", "a\nb\nc\nfoo();\nd\n", 1..2),
            Some(3..4)
        );
    }

    #[test]
    fn typing_on_and_around_a_line_keeps_it() {
        let text = "one\ntwo\nthree\n";
        let on = |edit| edited(text, vec![edit], 1);
        assert_eq!(on(Edit::insert(4, "x")), Some("xtwo".to_owned()));
        assert_eq!(on(Edit::insert(7, "x")), Some("twox".to_owned()));
        assert_eq!(on(Edit::insert(7, "\nnew")), Some("two".to_owned()));
        assert_eq!(on(Edit::insert(4, "new\n")), Some("two".to_owned()));
        assert_eq!(on(Edit::insert(4, "\n")), Some("two".to_owned()));
        assert_eq!(on(Edit::delete(4, 7)), Some(String::new()));
        assert_eq!(on(Edit::replace(4, 7, "2")), Some("2".to_owned()));
        assert_eq!(on(Edit::delete(3, 4)), Some("onetwo".to_owned()));
        assert_eq!(on(Edit::delete(0, 4)), Some("two".to_owned()));
        assert_eq!(on(Edit::delete(4, 8)), None);
        assert_eq!(on(Edit::delete(3, 7)), None);
        assert_eq!(on(Edit::delete(0, 14)), None);
    }

    #[test]
    fn a_line_emptied_and_typed_again_keeps_it() {
        let text = "one\n\nthree\n";
        let on = |edit| edited(text, vec![edit], 1);
        assert_eq!(on(Edit::insert(4, "two")), Some("two".to_owned()));
        assert_eq!(on(Edit::insert(4, "new\n")), Some(String::new()));
    }

    #[test]
    fn a_text_is_looked_for_near_its_lines_only() {
        let text = Rope::from_str("a\nfoo\n}\nfoo\nbar\n}\n");
        assert_eq!(locate(&text, &(3..4), "foo"), Some(3..4));
        assert_eq!(locate(&text, &(0..1), "foo"), None);
        assert_eq!(locate(&text, &(0..1), "bar"), Some(4..5));
        assert_eq!(locate(&text, &(0..2), "foo\nbar"), Some(3..5));
        assert_eq!(locate(&text, &(0..1), "}"), None);
        assert_eq!(locate(&text, &(40..41), "none"), None);
        let far = Rope::from_str(&format!("{}bar\n", "x\n".repeat(NEAR + 1)));
        assert_eq!(locate(&far, &(0..1), "bar"), None);
    }

    #[test]
    fn a_deleted_line_that_comes_back_is_found_once() {
        let gone = Rope::from_str("a\nfoo\nc\n");
        let back = ChangeSet::from_edits(8, [Edit::insert(6, "foo\n")]).unwrap();
        let mut new = gone.clone();
        back.apply(&mut new).unwrap();
        assert_eq!(arrived(&new, &back, "foo", 2), Some(2..3));
        assert_eq!(arrived(&new, &back, "c", 2), None);
    }

    #[test]
    fn a_text_there_twice_is_repeated() {
        let text = Rope::from_str("a\r\nb\r\na\r\nb\r\n");
        assert!(is_repeated(&text, "a\nb"));
        assert!(!is_repeated(&text, "b\na"));
        assert!(!is_repeated(&text, ""));
    }

    fn unique_lines(count: usize) -> String {
        (0..count)
            .flat_map(|n| ["line ".to_owned(), n.to_string(), "\n".to_owned()])
            .collect()
    }

    proptest! {
        #[test]
        fn through_whole_line_edits_a_line_keeps_its_text_or_is_gone(
            line in 0..12_usize,
            edits in proptest::collection::vec((0..14_usize, 0..3_usize, 0..3_usize), 1..12),
        ) {
            let mut text = Rope::from_str(&unique_lines(12));
            let mut at = Some(chars_of(&text, &(line..line + 1)));
            let quote = format!("line {line}");
            for (n, (from, deleted, added)) in edits.into_iter().enumerate() {
                let lines = text.len_lines() - 1;
                let from = from.min(lines);
                let to = (from + deleted).min(lines);
                let new: String = (0..added).flat_map(|k| [format!("new {n} {k}"), "\n".to_owned()]).collect();
                let edit = Edit::replace(text.line_to_char(from), text.line_to_char(to), new);
                let changes = ChangeSet::from_edits(text.len_chars(), [edit]).unwrap();
                let old = text.clone();
                changes.apply(&mut text).unwrap();
                at = at.and_then(|at| follow(&old, &text, &changes, &at));
                let there = text.to_string().lines().any(|line| line == quote);
                if there {
                    let found = at.as_ref().map(|at| text.slice(at.clone()).to_string());
                    prop_assert_eq!(found, Some(quote.clone()));
                }
            }
        }

        #[test]
        fn through_any_edit_the_place_is_whole_lines_of_the_text(
            line in 0..6_usize,
            edits in proptest::collection::vec((0..60_usize, 0..12_usize, "[a\n]{0,4}"), 1..12),
        ) {
            let mut text = Rope::from_str(&unique_lines(6));
            let mut at = chars_of(&text, &(line..line + 1));
            for (from, deleted, new) in edits {
                let from = from.min(text.len_chars());
                let to = (from + deleted).min(text.len_chars());
                let edit = Edit::replace(from, to, new);
                let changes = ChangeSet::from_edits(text.len_chars(), [edit]).unwrap();
                let old = text.clone();
                changes.apply(&mut text).unwrap();
                let Some(moved) = follow(&old, &text, &changes, &at) else {
                    break;
                };
                prop_assert_eq!(chars_of(&text, &lines_of(&text, &moved)), moved.clone());
                at = moved;
            }
        }
    }
}
