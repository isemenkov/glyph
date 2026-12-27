//! The change from one text to another as small edits, so selections
//! and marks stay on the text they were on and undo takes back little.

use std::borrow::Cow;
use std::iter::{Map, Take};
use std::ops;
use std::time::{Duration, Instant};

use imara_diff::{InternedInput, Token, TokenSource};
use ropey::iter::{Chunks, Lines};
use similar::{Algorithm, DiffTag, TextDiff};

use crate::change::{ChangeSet, Edit};
use crate::text::{Rope, RopeSlice};

mod slide;

/// A changed run of lines longer than this, before or after, is
/// replaced whole instead of diffed by chars.
pub const CHAR_DIFF_LINES: usize = 200;

/// The time a diff may take; past it the changed runs found so far are
/// replaced whole.
pub const DIFF_DEADLINE: Duration = Duration::from_millis(500);

/// The change from `old` to `new`: lines compared first, then the chars
/// inside each changed run of at most `CHAR_DIFF_LINES` lines. Identity
/// for equal texts.
#[must_use]
pub fn diff(old: &str, new: &str) -> ChangeSet {
    let deadline = Instant::now() + DIFF_DEADLINE;
    let lines = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(deadline)
        .diff_lines(old, new);
    let (old_lines, new_lines) = (lines.old_lookup(), lines.new_lookup());
    let starts = char_starts(lines.iter_old_slices(), lines.old_len());
    let at = starts[lines.old_len()];
    let mut edits = Vec::new();
    for op in lines.ops() {
        let (tag, old_range, new_range) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        let from = starts[old_range.start];
        let to = starts[old_range.end];
        let inserted = concat(new_lines, new_range.clone());
        let short = old_range.len().max(new_range.len()) <= CHAR_DIFF_LINES;
        if tag == DiffTag::Replace && short {
            let removed = concat(old_lines, old_range);
            edits.extend(char_edits(&removed, &inserted, from, deadline));
        } else {
            edits.push(Edit::replace(from, to, inserted));
        }
    }
    ChangeSet::from_edits(at, edits).unwrap_or_else(|_| unreachable!("diff edits are in order"))
}

/// The char offset of each slice and of the end.
fn char_starts<'a>(slices: impl Iterator<Item = &'a str>, len: usize) -> Vec<usize> {
    let mut at = 0;
    let mut starts = Vec::with_capacity(len + 1);
    starts.push(0);
    for slice in slices {
        at += slice.chars().count();
        starts.push(at);
    }
    starts
}

fn concat(slices: &impl ops::Index<usize, Output = str>, range: ops::Range<usize>) -> String {
    range.map(|index| &slices[index]).collect()
}

/// Equal lines first kept around the changed part of two texts, more
/// than `SLIDE_REACH`, so a hunk that does not slide is clear of the
/// trimmed edges. Above the change this is always enough: the first
/// hunk, slid down as far as it goes, starts at the first changed line
/// or later, and placing it reads at most 120 lines above its start.
const SLIDE_CONTEXT: usize = 128;

/// How close to the trimmed edge below a hunk may land only because the
/// lines past the edge were left out. A hunk is slid down as far as the
/// lines allow, then `slide::best_end` picks one of the last 100
/// positions (`MAX_SLIDE`), scoring each by the line at it and the 20
/// lines before and after that one (`MAX_BLANKS`). A hunk aligned with
/// a removal instead lands where it would over the whole texts, since
/// no lines past the edges change.
const SLIDE_REACH: usize = 121;

/// Lines `base` of one text replaced by lines `current` of another;
/// one side may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHunk {
    pub base: ops::Range<usize>,
    pub current: ops::Range<usize>,
}

/// The lines changed from `base` to `current`, sorted, as `git diff`
/// gives them: Myers, then hunk edges slid by git's indent heuristic.
/// Lines are compared with their line breaks, so a changed ending is a
/// change. Line numbers are the rope's. Equal lines at both ends, but
/// for `SLIDE_CONTEXT`, are left out before the diff, so a few changes
/// in a large text are quick. When the last hunk lands within
/// `SLIDE_REACH` of the trimmed edge below, the texts are diffed again
/// with four times the context there, until it does not, so the hunks
/// are those of the whole texts.
#[must_use]
pub fn lines(base: &Rope, current: &Rope) -> Vec<LineHunk> {
    let (base, current) = (base.slice(..), current.slice(..));
    let (equal_head, equal_tail) = equal_ends(base, current);
    let end = line_count(base);
    let head = equal_head.saturating_sub(SLIDE_CONTEXT);
    let mut below = SLIDE_CONTEXT;
    loop {
        let tail = equal_tail.saturating_sub(below);
        let hunks = middle_hunks(base, current, head, tail);
        let near_edge = hunks
            .last()
            .is_some_and(|hunk| hunk.base.end + SLIDE_REACH > end - tail);
        if tail == 0 || !near_edge {
            return hunks;
        }
        below *= 4;
    }
}

/// The change from `old` to `new` as one replace per run of changed
/// lines, each without the chars its two sides share at their start and
/// end, so a cursor outside a changed run stays on its text.
#[must_use]
pub fn replace_lines(old: &Rope, new: &Rope) -> ChangeSet {
    let chars = |text: &Rope, lines: ops::Range<usize>| {
        text.line_to_char(lines.start)..text.line_to_char(lines.end)
    };
    let edits = lines(old, new)
        .into_iter()
        .filter_map(|hunk| replace(old, chars(old, hunk.base), new, chars(new, hunk.current)));
    ChangeSet::from_edits(old.len_chars(), edits)
        .unwrap_or_else(|_| unreachable!("hunks are in order"))
}

/// The change from `old` to `new` as one replace of everything between
/// their common start and common end.
#[must_use]
pub fn replace_middle(old: &Rope, new: &Rope) -> ChangeSet {
    let edit = replace(old, 0..old.len_chars(), new, 0..new.len_chars());
    ChangeSet::from_edits(old.len_chars(), edit)
        .unwrap_or_else(|_| unreachable!("one edit inside the text"))
}

/// The edit turning the chars `from` of `old` into the chars `to` of
/// `new`, without what they share at both ends; `None` when equal.
fn replace(old: &Rope, from: ops::Range<usize>, new: &Rope, to: ops::Range<usize>) -> Option<Edit> {
    let start = from.start;
    let (before, after) = (old.slice(from), new.slice(to));
    let prefix = common(before.chunks(), after.chunks(), true);
    let longest = before.len_bytes().min(after.len_bytes()) - prefix;
    let suffix = common(ends(before), ends(after), false).min(longest);
    let head = before.byte_to_char(prefix);
    let before_end = ceil_char(before, before.len_bytes() - suffix);
    let after_end = ceil_char(after, after.len_bytes() - suffix);
    if head == before_end && head == after_end {
        return None;
    }
    let text = after.slice(head..after_end).to_string();
    Some(Edit::replace(start + head, start + before_end, text))
}

/// The char index at or after `byte`.
fn ceil_char(text: RopeSlice<'_>, byte: usize) -> usize {
    let char = text.byte_to_char(byte);
    if text.char_to_byte(char) == byte {
        char
    } else {
        char + 1
    }
}

/// The lines equal at the start and at the end of two texts.
fn equal_ends(base: RopeSlice<'_>, current: RopeSlice<'_>) -> (usize, usize) {
    let prefix = common(base.chunks(), current.chunks(), true);
    let head = base.byte_to_line(prefix).min(current.byte_to_line(prefix));
    let rest = base.len_bytes().min(current.len_bytes()) - prefix;
    let suffix = common(ends(base), ends(current), false).min(rest);
    let tail_of = |text: RopeSlice<'_>| {
        line_count(text).saturating_sub(text.byte_to_line(text.len_bytes() - suffix) + 1)
    };
    (head, tail_of(base).min(tail_of(current)))
}

/// The hunks of two texts without their first `head` and last `tail`
/// lines, in lines of the whole texts.
fn middle_hunks(
    base: RopeSlice<'_>,
    current: RopeSlice<'_>,
    head: usize,
    tail: usize,
) -> Vec<LineHunk> {
    let inner = |text: RopeSlice<'_>| -> (usize, usize) {
        (
            text.line_to_char(head),
            text.line_to_char(line_count(text) - tail),
        )
    };
    let (from, to) = inner(base);
    let base_middle = base.slice(from..to);
    let (from, to) = inner(current);
    let current_middle = current.slice(from..to);
    let input = InternedInput::new(TextLines(base_middle), TextLines(current_middle));
    let mut diff = imara_diff::Diff::compute(imara_diff::Algorithm::Myers, &input);
    diff.postprocess_with(
        &input.before,
        &input.after,
        |lines: &[Token], hunk: ops::Range<u32>, earliest_end: u32| {
            slide::best_end(lines, hunk, earliest_end, |line| {
                slide::indent(&input.interner[line])
            })
        },
    );
    let at = |range: ops::Range<u32>| head + range.start as usize..head + range.end as usize;
    diff.hunks()
        .map(|hunk| LineHunk {
            base: at(hunk.before),
            current: at(hunk.after),
        })
        .collect()
}

/// The chunks of a text, last first.
fn ends(text: RopeSlice<'_>) -> Chunks<'_> {
    text.chunks_at_byte(text.len_bytes()).0.reversed()
}

/// The bytes the chunks of two texts share from their start, or from
/// their end when not `forward` (the chunks then come last first).
fn common<'a>(
    mut a: impl Iterator<Item = &'a str>,
    mut b: impl Iterator<Item = &'a str>,
    forward: bool,
) -> usize {
    let (mut x, mut y): (&[u8], &[u8]) = (&[], &[]);
    let mut same = 0;
    loop {
        if x.is_empty() {
            match a.next() {
                Some(chunk) => x = chunk.as_bytes(),
                None => return same,
            }
            continue;
        }
        if y.is_empty() {
            match b.next() {
                Some(chunk) => y = chunk.as_bytes(),
                None => return same,
            }
            continue;
        }
        let len = x.len().min(y.len());
        let (xs, ys) = if forward {
            (&x[..len], &y[..len])
        } else {
            (&x[x.len() - len..], &y[y.len() - len..])
        };
        if xs != ys {
            let pairs = xs.iter().zip(ys);
            return same
                + if forward {
                    pairs.take_while(|(p, q)| p == q).count()
                } else {
                    pairs.rev().take_while(|(p, q)| p == q).count()
                };
        }
        same += len;
        if forward {
            (x, y) = (&x[len..], &y[len..]);
        } else {
            (x, y) = (&x[..x.len() - len], &y[..y.len() - len]);
        }
    }
}

/// The lines of a text with their breaks, without the empty line the
/// rope counts after a final break.
#[must_use]
pub fn line_count(text: RopeSlice<'_>) -> usize {
    let lines = text.len_lines();
    if text.line(lines - 1).len_chars() == 0 {
        lines - 1
    } else {
        lines
    }
}

/// A line as a token: borrowed when it is in one chunk.
fn token(line: RopeSlice<'_>) -> Cow<'_, str> {
    line.as_str()
        .map_or_else(|| Cow::Owned(line.to_string()), Cow::Borrowed)
}

struct TextLines<'a>(RopeSlice<'a>);

impl<'a> TokenSource for TextLines<'a> {
    type Token = Cow<'a, str>;
    type Tokenizer = Map<Take<Lines<'a>>, fn(RopeSlice<'a>) -> Cow<'a, str>>;

    fn tokenize(&self) -> Self::Tokenizer {
        self.0
            .lines()
            .take(line_count(self.0))
            .map(token as fn(RopeSlice<'a>) -> Cow<'a, str>)
    }

    fn estimate_tokens(&self) -> u32 {
        u32::try_from(self.0.len_lines()).unwrap_or(u32::MAX)
    }
}

/// The edits turning `old`, which starts at char `offset`, into `new`.
fn char_edits(old: &str, new: &str, offset: usize, deadline: Instant) -> Vec<Edit> {
    let chars = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(deadline)
        .diff_chars(old, new);
    let new_chars = chars.new_lookup();
    chars
        .ops()
        .iter()
        .filter_map(|op| {
            let (tag, old_range, new_range) = op.as_tag_tuple();
            (tag != DiffTag::Equal).then(|| {
                Edit::replace(
                    offset + old_range.start,
                    offset + old_range.end,
                    concat(new_chars, new_range),
                )
            })
        })
        .collect()
}

/// The changed words of two lines: runs of chars of `old` and of `new`
/// that the word diff (words and whitespace runs as tokens) removed and
/// inserted, sorted, adjacent runs joined. Past `deadline` the diff
/// gives what it found.
#[must_use]
pub fn words(
    old: &str,
    new: &str,
    deadline: Instant,
) -> (Vec<ops::Range<usize>>, Vec<ops::Range<usize>>) {
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(deadline)
        .diff_words(old, new);
    let old_at = char_starts(diff.iter_old_slices(), diff.old_len());
    let new_at = char_starts(diff.iter_new_slices(), diff.new_len());
    let (mut removed, mut inserted) = (Vec::new(), Vec::new());
    for op in diff.ops() {
        let (tag, old_range, new_range) = op.as_tag_tuple();
        if matches!(tag, DiffTag::Delete | DiffTag::Replace) {
            join(&mut removed, old_at[old_range.start]..old_at[old_range.end]);
        }
        if matches!(tag, DiffTag::Insert | DiffTag::Replace) {
            join(
                &mut inserted,
                new_at[new_range.start]..new_at[new_range.end],
            );
        }
    }
    (removed, inserted)
}

fn join(runs: &mut Vec<ops::Range<usize>>, run: ops::Range<usize>) {
    if run.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some(last) if last.end == run.start => last.end = run.end,
        _ => runs.push(run),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::change::{Assoc, Operation};

    fn applied(old: &str, new: &str) -> String {
        let mut rope = Rope::from_str(old);
        diff(old, new)
            .apply(&mut rope)
            .unwrap_or_else(|err| panic!("{err}"));
        rope.to_string()
    }

    /// The runs a change set deletes and inserts, as (position in the
    /// old text, deleted chars, inserted text).
    fn runs(old: &str, new: &str) -> Vec<(usize, usize, String)> {
        let mut out: Vec<(usize, usize, String)> = Vec::new();
        let mut pos = 0;
        let mut last_end = None;
        for op in diff(old, new).ops() {
            match op {
                Operation::Retain(n) => pos += n,
                Operation::Delete(n) => {
                    match out.last_mut() {
                        Some(run) if last_end == Some(pos) => run.1 += n,
                        _ => out.push((pos, n, String::new())),
                    }
                    pos += n;
                    last_end = Some(pos);
                }
                Operation::Insert(text) => {
                    match out.last_mut() {
                        Some(run) if last_end == Some(pos) => run.2.push_str(text),
                        _ => out.push((pos, 0, text.to_owned())),
                    }
                    last_end = Some(pos);
                }
            }
        }
        out
    }

    type Runs = Vec<(usize, usize)>;

    fn word_runs(old: &str, new: &str) -> (Runs, Runs) {
        let (removed, inserted) = words(old, new, Instant::now() + DIFF_DEADLINE);
        let pairs = |runs: Vec<ops::Range<usize>>| runs.iter().map(|r| (r.start, r.end)).collect();
        (pairs(removed), pairs(inserted))
    }

    #[test]
    fn changed_words_are_runs_of_chars_on_each_side() {
        assert_eq!(
            word_runs("let a = one(b);", "let a = two(b);"),
            (vec![(8, 15)], vec![(8, 15)])
        );
        assert_eq!(
            word_runs("fn a(x: u8)", "fn a(x: u8, y: u16)"),
            (vec![(8, 11)], vec![(8, 19)])
        );
        assert_eq!(word_runs("a b c", "a c"), (vec![(2, 4)], vec![]));
        assert_eq!(word_runs("a c", "a b c"), (vec![], vec![(2, 4)]));
        assert_eq!(word_runs("same", "same"), (vec![], vec![]));
        assert_eq!(word_runs("", "new"), (vec![], vec![(0, 3)]));
        assert_eq!(word_runs("é ü", "é ö"), (vec![(2, 3)], vec![(2, 3)]));
    }

    fn assert_contiguous(diff: &TextDiff<'_, '_, str>) -> Result<(), String> {
        let (mut old_at, mut new_at) = (0, 0);
        for op in diff.ops() {
            let (tag, old_range, new_range) = op.as_tag_tuple();
            if old_range.start != old_at || new_range.start != new_at {
                return Err(format!(
                    "{tag:?} {old_range:?} {new_range:?} after {old_at}, {new_at}"
                ));
            }
            (old_at, new_at) = (old_range.end, new_range.end);
        }
        if (old_at, new_at) == (diff.old_len(), diff.new_len()) {
            Ok(())
        } else {
            Err(format!("ops end at {old_at}, {new_at}"))
        }
    }

    fn assert_ops_contiguous(old: &str, new: &str) -> Result<(), String> {
        let mut config = TextDiff::configure();
        config.algorithm(Algorithm::Myers);
        assert_contiguous(&config.diff_lines(old, new))?;
        assert_contiguous(&config.diff_chars(old, new))?;
        assert_contiguous(&config.diff_words(old, new))
    }

    #[test]
    fn ops_start_where_the_op_before_ends() {
        for (old, new) in [
            (" \nb\n", "b\n\n\n\n\né\n \n a\né\nb\n"),
            ("é\n\n\né", "\n\n\néé"),
            ("a\naé", "\n\n"),
            ("\na ", "é\nbb\n"),
        ] {
            assert_eq!(
                assert_ops_contiguous(old, new),
                Ok(()),
                "{old:?} -> {new:?}"
            );
        }
    }

    #[test]
    fn equal_texts_give_identity() {
        assert!(diff("a\nb\n", "a\nb\n").is_identity());
        assert!(diff("", "").is_identity());
    }

    #[test]
    fn inserts_deletes_and_replaces_at_start_middle_and_end() {
        let old = "one\ntwo\nthree\n";
        for new in [
            "zero\none\ntwo\nthree\n",
            "one\ntwo\n2.5\nthree\n",
            "one\ntwo\nthree\nfour\n",
            "two\nthree\n",
            "one\nthree\n",
            "one\ntwo\n",
            "uno\ntwo\nthree\n",
            "one\ntwo\nthree",
            "",
        ] {
            assert_eq!(applied(old, new), new);
            assert_eq!(applied(new, old), old);
        }
        assert_eq!(runs(old, "one\n2\nthree\n"), [(4, 3, "2".to_owned())]);
        assert_eq!(runs("", "a\n"), [(0, 0, "a\n".to_owned())]);
        assert_eq!(runs("a\n", ""), [(0, 2, String::new())]);
    }

    #[test]
    fn a_change_inside_a_long_line_is_diffed_by_chars() {
        let old = format!("{}x{}\n", "a".repeat(500), "b".repeat(500));
        let new = format!("{}y{}\n", "a".repeat(500), "b".repeat(500));
        assert_eq!(runs(&old, &new), [(500, 1, "y".to_owned())]);
        assert_eq!(
            runs("fn a(){\n}\n", "fn a() {\n}\n"),
            [(6, 0, " ".to_owned())]
        );
    }

    #[test]
    fn crlf_lines_keep_their_breaks() {
        let old = "a = 1;\r\nb=2;\r\n";
        let new = "a = 1;\r\nb = 2;\r\n";
        assert_eq!(applied(old, new), new);
        assert_eq!(
            runs(old, new),
            [(9, 0, " ".to_owned()), (10, 0, " ".to_owned())]
        );
        assert_eq!(applied("a\r\nb\r\n", "a\nb\n"), "a\nb\n");
    }

    fn numbered(prefix: char, lines: usize) -> String {
        let mut text = String::new();
        for n in 0..lines {
            text.push(prefix);
            text.push_str(&n.to_string());
            text.push('\n');
        }
        text
    }

    #[test]
    fn a_run_over_the_line_limit_is_replaced_whole() {
        let old = numbered('x', CHAR_DIFF_LINES + 1);
        let new = numbered('y', CHAR_DIFF_LINES + 1);
        let found = runs(&old, &new);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 0);
        assert_eq!(found[0].1, old.chars().count());
        assert_eq!(applied(&old, &new), new);
        let short = numbered('x', CHAR_DIFF_LINES);
        let changed = numbered('y', CHAR_DIFF_LINES);
        assert_eq!(runs(&short, &changed).len(), CHAR_DIFF_LINES);
    }

    #[test]
    fn non_ascii_text_counts_chars() {
        let old = "é = «a»;\n😀\n";
        let new = "é = «b»;\n😀 😀\n";
        assert_eq!(applied(old, new), new);
        assert_eq!(
            runs(old, new),
            [(5, 1, "b".to_owned()), (10, 0, " 😀".to_owned())]
        );
    }

    fn hunk(base: ops::Range<usize>, current: ops::Range<usize>) -> LineHunk {
        LineHunk { base, current }
    }

    fn line_hunks(base: &str, current: &str) -> Vec<LineHunk> {
        lines(&Rope::from_str(base), &Rope::from_str(current))
    }

    #[test]
    fn line_hunks_match_git_diff() {
        let cases: [(&str, &str, Vec<LineHunk>); 9] = [
            (
                "fn a() {\n    one();\n}\n\nfn c() {\n    three();\n}\n",
                "fn a() {\n    one();\n}\n\nfn b() {\n    two();\n}\n\nfn c() {\n    three();\n}\n",
                vec![hunk(4..4, 4..8)],
            ),
            (
                "if x {\n    a();\n    if y {\n        b();\n    }\n}\n",
                "if x {\n    a();\n    if y {\n        b();\n    }\n    if z {\n        c();\n    }\n}\n",
                vec![hunk(5..5, 5..8)],
            ),
            (
                "one\ntwo\nthree\nfour\nfive\n",
                "one\n2\nthree\nfive\nsix\n",
                vec![hunk(1..2, 1..2), hunk(3..4, 3..3), hunk(5..5, 4..5)],
            ),
            ("a\nb", "a\nb\n", vec![hunk(1..2, 1..2)]),
            ("x\r\ny\r\n", "x\ny\r\n", vec![hunk(0..1, 0..1)]),
            ("", "a\nb\n", vec![hunk(0..0, 0..2)]),
            (
                "{\n    a\n}\n{\n    b\n}\n",
                "{\n    a\n}\n{\n    n\n}\n{\n    b\n}\n",
                vec![hunk(3..3, 3..6)],
            ),
            ("a\nb\n", "", vec![hunk(0..2, 0..0)]),
            ("a\nb\n", "a\nb\n", vec![]),
        ];
        for (base, current, expected) in cases {
            assert_eq!(
                line_hunks(base, current),
                expected,
                "{base:?} -> {current:?}"
            );
        }
    }

    #[test]
    fn hunks_in_blank_lines_at_the_end_match_git_diff() {
        let text = |named: usize, blanks: usize| {
            let mut lines = unique("line ", named);
            lines.extend(vec![String::new(); blanks]);
            rope_of_lines(&lines)
        };
        let cases = [
            (50, 1, 2, hunk(51..51, 51..52)),
            (50, 2, 1, hunk(51..52, 51..51)),
            (50, 3, 5, hunk(53..53, 53..55)),
            (50, 8, 9, hunk(58..58, 58..59)),
            (300, 1, 2, hunk(301..301, 301..302)),
            (300, 2, 1, hunk(301..302, 301..301)),
            (300, 3, 5, hunk(303..303, 303..305)),
            (300, 8, 9, hunk(308..308, 308..309)),
            (364, 15, 150, hunk(379..379, 379..514)),
            (0, 17, 29, hunk(9..9, 9..21)),
        ];
        for (named, before, after, expected) in cases {
            assert_eq!(
                lines(&text(named, before), &text(named, after)),
                vec![expected],
                "{before} blank lines made {after} after {named} others"
            );
        }
    }

    #[test]
    fn line_count_leaves_out_the_line_after_a_final_break() {
        for (text, count) in [
            ("", 0),
            ("a", 1),
            ("a\n", 1),
            ("a\nb", 2),
            ("\n\n", 2),
            ("a\r\n", 1),
        ] {
            assert_eq!(
                line_count(Rope::from_str(text).slice(..)),
                count,
                "{text:?}"
            );
        }
    }

    fn untrimmed(base: &Rope, current: &Rope) -> Vec<LineHunk> {
        middle_hunks(base.slice(..), current.slice(..), 0, 0)
    }

    fn rope_of_lines(lines: &[impl AsRef<str>]) -> Rope {
        let mut text = String::new();
        for line in lines {
            text.push_str(line.as_ref());
            text.push('\n');
        }
        Rope::from_str(&text)
    }

    #[test]
    fn equal_ends_that_overlap_are_trimmed_once() {
        for (base, current) in [
            ("a\n".repeat(300), "a\n".repeat(301)),
            ("a\n".repeat(301), "a\n".repeat(300)),
            (format!("{}b", "a\n".repeat(300)), "a\n".repeat(300)),
        ] {
            let (base, current) = (Rope::from_str(&base), Rope::from_str(&current));
            assert!(base.chunks().count() > 1);
            assert_eq!(lines(&base, &current), untrimmed(&base, &current));
        }
    }

    fn unique(prefix: &str, count: usize) -> Vec<String> {
        (0..count).map(|n| format!("{prefix}{n}")).collect()
    }

    #[test]
    fn a_hunk_sliding_through_a_run_past_the_trimmed_edge_lands_as_in_the_whole_diff() {
        let run = vec!["a".to_owned(); 300];
        let shorter = vec!["a".to_owned(); 299];
        let longer = vec!["a".to_owned(); 301];
        for current_run in [&shorter, &longer] {
            for run_after in [true, false] {
                let text = |changed: &str, run: &[String]| {
                    let near = unique("near ", 10);
                    let changed = [changed.to_owned()];
                    let middle: [&[String]; 3] = if run_after {
                        [&changed, &near, run]
                    } else {
                        [run, &near, &changed]
                    };
                    let mut lines = unique("head ", 150);
                    lines.extend(middle.concat());
                    lines.extend(unique("tail ", 150));
                    rope_of_lines(&lines)
                };
                let (base, current) = (text("old", &run), text("new", current_run));
                assert_eq!(
                    lines(&base, &current),
                    untrimmed(&base, &current),
                    "run of {} after the change: {run_after}",
                    current_run.len()
                );
            }
        }
    }

    #[test]
    fn a_deletion_sliding_to_the_end_of_a_run_lands_where_git_diff_puts_it() {
        let mut base = unique("head ", 150);
        base.push("old".to_owned());
        base.extend(unique("near ", 10));
        let mut current = base.clone();
        current[150] = "new".to_owned();
        base.extend(vec!["a".to_owned(); 300]);
        current.extend(vec!["a".to_owned(); 299]);
        base.extend(unique("tail ", 150));
        current.extend(unique("tail ", 150));
        assert_eq!(
            lines(&rope_of_lines(&base), &rope_of_lines(&current)),
            vec![hunk(150..151, 150..151), hunk(460..461, 460..460)]
        );
    }

    #[test]
    fn blank_lines_added_at_the_end_land_as_in_the_whole_diff() {
        let text = |blanks: usize, named: usize| {
            let mut lines = unique("line ", named);
            lines.extend(vec![String::new(); blanks]);
            rope_of_lines(&lines)
        };
        for (named, before, after) in [(364, 15, 150), (361, 154, 156), (628, 12, 145)] {
            let (base, current) = (text(before, named), text(after, named));
            assert_eq!(
                lines(&base, &current),
                untrimmed(&base, &current),
                "{before} blank lines made {after} after {named} others"
            );
        }
    }

    #[test]
    fn a_hunk_sliding_to_blank_lines_before_one_trimmed_line_lands_as_in_the_whole_diff() {
        let mut block = unique("    in ", 101);
        block[7] = "out".to_owned();
        let text = |changed: Vec<String>, copies: usize| {
            let mut lines = unique("head ", 150);
            lines.extend(changed);
            lines.push("near".to_owned());
            lines.extend(vec![block.as_slice(); copies].concat());
            lines.extend_from_slice(&block[..6]);
            lines.extend(vec![String::new(); 21]);
            lines.push("last".to_owned());
            rope_of_lines(&lines)
        };
        let base = text(vec!["old".to_owned()], 1);
        let current = text(unique("new ", 175), 2);
        assert_eq!(lines(&base, &current), untrimmed(&base, &current));
    }

    #[test]
    fn a_hunk_moved_up_all_the_way_for_lack_of_one_blank_line_is_diffed_again() {
        let mut block = vec![String::new(); 8];
        block.extend(unique("in ", 100));
        block.push("    last".to_owned());
        let text = |first: &str, copies: usize| {
            let mut lines = vec![first.to_owned()];
            lines.extend(unique("    head ", 150));
            lines.extend(vec![block.as_slice(); copies].concat());
            lines.extend_from_slice(&block[..108]);
            lines.extend(vec![String::new(); 30]);
            lines.extend(unique("tail ", 50));
            rope_of_lines(&lines)
        };
        assert_eq!(
            lines(&text("old", 0), &text("new", 1)),
            vec![hunk(0..1, 0..1), hunk(259..259, 259..368)],
            "git diff puts it before the blank lines"
        );
    }

    #[test]
    fn equal_ends_count_whole_equal_lines() {
        for (base, current, head, tail) in [
            (
                format!("{}b\n{}", "a\n".repeat(200), "a\n".repeat(200)),
                format!("{}c\n{}", "a\n".repeat(200), "a\n".repeat(200)),
                200,
                200,
            ),
            (
                format!("b\n{}", "a\n".repeat(200)),
                format!("c\n{}", "a\n".repeat(200)),
                0,
                200,
            ),
            ("a\nb".to_owned(), "a\nc".to_owned(), 1, 0),
            ("a\n".repeat(100), "b\n".repeat(100), 0, 0),
        ] {
            let (base, current) = (Rope::from_str(&base), Rope::from_str(&current));
            assert_eq!(
                equal_ends(base.slice(..), current.slice(..)),
                (head, tail),
                "{base:?}"
            );
        }
    }

    fn shared(a: &[&str], b: &[&str], forward: bool) -> usize {
        if forward {
            common(a.iter().copied(), b.iter().copied(), true)
        } else {
            common(a.iter().rev().copied(), b.iter().rev().copied(), false)
        }
    }

    #[test]
    fn common_counts_the_shared_bytes_across_chunks() {
        let cases: [(&[&str], &[&str], usize, usize); 9] = [
            (&["abc"], &["abd"], 2, 0),
            (&["xbc"], &["ybc"], 0, 2),
            (&["ab", "cd"], &["a", "bcx"], 3, 0),
            (&["ab", "cd"], &["xbc", "d"], 0, 3),
            (&["ab"], &["ab", "c"], 2, 0),
            (&["x"], &["y"], 0, 0),
            (&[], &["a"], 0, 0),
            (&["pqabcz"], &["abc"], 0, 0),
            (&["Q", "c"], &["cc"], 0, 1),
        ];
        for (a, b, prefix, suffix) in cases {
            assert_eq!(shared(a, b, true), prefix, "{a:?} {b:?}");
            assert_eq!(shared(b, a, true), prefix, "{b:?} {a:?}");
            assert_eq!(shared(a, b, false), suffix, "{a:?} {b:?} backward");
            assert_eq!(shared(b, a, false), suffix, "{b:?} {a:?} backward");
        }
    }

    #[test]
    fn adjacent_changed_words_stay_separate_runs() {
        assert_eq!(
            word_runs("a b c", "x b y"),
            (vec![(0, 1), (4, 5)], vec![(0, 1), (4, 5)])
        );
    }

    fn rope_lines(text: &str) -> Vec<String> {
        let rope = Rope::from_str(text);
        rope.lines()
            .take(line_count(rope.slice(..)))
            .map(|line| line.to_string())
            .collect()
    }

    proptest! {
        #[test]
        fn base_with_the_line_hunks_is_current(
            base in "[ab \n]{0,40}",
            current in "[ab \n]{0,40}",
        ) {
            let found = line_hunks(&base, &current);
            let base_lines = rope_lines(&base);
            let current_lines = rope_lines(&current);
            let mut rebuilt = Vec::new();
            let mut at = 0;
            let mut last_current = 0;
            for hunk in &found {
                prop_assert!(!hunk.base.is_empty() || !hunk.current.is_empty());
                prop_assert!(hunk.base.start >= at);
                prop_assert!(hunk.current.start >= last_current);
                rebuilt.extend_from_slice(&base_lines[at..hunk.base.start]);
                rebuilt.extend_from_slice(&current_lines[hunk.current.clone()]);
                at = hunk.base.end;
                last_current = hunk.current.end;
            }
            rebuilt.extend_from_slice(&base_lines[at..]);
            prop_assert_eq!(rebuilt, current_lines);
        }

    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn trimmed_line_hunks_equal_the_whole_diff(
            base in proptest::collection::vec(
                prop::sample::select(vec!["a", "b", "{", "}", "    a", "    b", ""]),
                300..360,
            ),
            edits in proptest::collection::vec((0usize..12, 0usize..3, "[ab{}]{0,2}"), 1..4),
            blanks_at_end in prop::option::of((0usize..6, 0usize..6)),
        ) {
            let mut current: Vec<String> = base.iter().map(|line| (*line).to_owned()).collect();
            let mut at = SLIDE_CONTEXT + 1;
            for (skip, removed, inserted) in edits {
                at += skip;
                let removed = removed.min(current.len().saturating_sub(SLIDE_CONTEXT + 1 + at));
                current.splice(at..at + removed, [inserted]);
                at += 1;
            }
            let mut base = base;
            if let Some((before, after)) = blanks_at_end {
                base.extend(vec![""; before]);
                current.extend(vec![String::new(); after]);
            }
            let (base, current) = (rope_of_lines(&base), rope_of_lines(&current));
            prop_assert!(base.chunks().count() > 1);
            prop_assert_eq!(lines(&base, &current), untrimmed(&base, &current));
        }

        #[test]
        fn hunks_sliding_through_long_runs_equal_the_whole_diff(
            segments in proptest::collection::vec(
                (
                    proptest::collection::vec(
                        prop::sample::select(vec!["b", "{", "}", "    b", ""]),
                        0..20,
                    ),
                    prop::sample::select(vec!["a", "    a", "", "}"]),
                    100usize..400,
                    -1isize..=1,
                    any::<bool>(),
                ),
                1..4,
            ),
            blanks_at_end in prop::option::of((0usize..200, 0usize..200)),
        ) {
            let (mut base, mut current) = (unique("head ", 150), unique("head ", 150));
            for (lead, line, len, change, edit_lead) in segments {
                let lead: Vec<String> = lead.iter().map(|line| (*line).to_owned()).collect();
                base.extend(lead.iter().cloned());
                current.extend(lead);
                if edit_lead {
                    current.push("changed".to_owned());
                }
                base.extend(std::iter::repeat_n(line.to_owned(), len));
                current.extend(std::iter::repeat_n(line.to_owned(), len.saturating_add_signed(change)));
            }
            base.extend(unique("tail ", 150));
            current.extend(unique("tail ", 150));
            if let Some((before, after)) = blanks_at_end {
                base.extend(vec![String::new(); before]);
                current.extend(vec![String::new(); after]);
            }
            let (base, current) = (rope_of_lines(&base), rope_of_lines(&current));
            prop_assert_eq!(lines(&base, &current), untrimmed(&base, &current));
        }
    }

    fn set(len: usize, edits: Vec<Edit>) -> ChangeSet {
        ChangeSet::from_edits(len, edits).unwrap_or_else(|err| panic!("{err}"))
    }

    #[test]
    fn replacing_equal_texts_is_identity() {
        for text in ["", "abc", "a\nb\n"] {
            let text = Rope::from_str(text);
            assert!(replace_lines(&text, &text).is_identity());
            assert!(replace_middle(&text, &text).is_identity());
        }
    }

    #[test]
    fn one_change_is_replaced_alike_by_line_and_whole() {
        let cases = [
            ("one two three", "one 2 three", Edit::replace(4, 7, "2")),
            ("aaa", "aa", Edit::delete(2, 3)),
            ("aé", "aè", Edit::replace(1, 2, "è")),
        ];
        for (old, new, edit) in cases {
            let (old, new) = (Rope::from_str(old), Rope::from_str(new));
            let expected = set(old.len_chars(), vec![edit]);
            assert_eq!(replace_lines(&old, &new), expected);
            assert_eq!(replace_middle(&old, &new), expected);
        }
    }

    #[test]
    fn each_changed_run_of_lines_is_replaced_alone() {
        let old = Rope::from_str("one\nkept\ntwo\nkept\nend");
        let new = Rope::from_str("onX\nkept\nkept\nmore\nend");
        assert_eq!(
            replace_lines(&old, &new),
            set(
                21,
                vec![
                    Edit::replace(2, 3, "X"),
                    Edit::delete(9, 13),
                    Edit::insert(18, "more\n"),
                ]
            )
        );
    }

    fn pieces() -> impl Strategy<Value = String> {
        let piece = prop::sample::select(vec![
            "a",
            "b",
            "\n",
            "\r\n",
            "\r",
            "é",
            "e\u{301}",
            "\u{301}",
            "中",
            "👩\u{200d}💻",
        ]);
        proptest::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
    }

    /// `text` in many chunks when `repeat`.
    fn rope_of(text: &str, repeat: bool) -> Rope {
        let mut rope = Rope::new();
        for _ in 0..if repeat { 50 } else { 1 } {
            let at = rope.len_chars();
            rope.insert(at, text);
        }
        rope
    }

    proptest! {
        #[test]
        fn replacing_turns_old_into_new(
            old in pieces(),
            new in pieces(),
            repeat in any::<bool>(),
        ) {
            let (old, new) = (rope_of(&old, repeat), rope_of(&new, repeat));
            let mut by_lines = old.clone();
            prop_assert!(replace_lines(&old, &new).apply(&mut by_lines).is_ok());
            prop_assert_eq!(&by_lines, &new);
            let whole = replace_middle(&old, &new);
            let mut applied = old.clone();
            prop_assert!(whole.apply(&mut applied).is_ok());
            prop_assert_eq!(&applied, &new);

            let old: Vec<char> = old.chars().collect();
            let new: Vec<char> = new.chars().collect();
            let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let suffix = old
                .iter()
                .rev()
                .zip(new.iter().rev())
                .take_while(|(a, b)| a == b)
                .count()
                .min(old.len().min(new.len()) - prefix);
            let (old_to, new_to) = (old.len() - suffix, new.len() - suffix);
            let expected = if prefix == old_to && prefix == new_to {
                ChangeSet::identity(old.len())
            } else {
                let text: String = new[prefix..new_to].iter().collect();
                set(old.len(), vec![Edit::replace(prefix, old_to, text)])
            };
            prop_assert_eq!(whole, expected);
        }

        #[test]
        fn lines_around_several_changed_places_are_kept(
            places in proptest::collection::vec((1usize..6, "[xyz\n]{0,8}"), 1..8),
        ) {
            let (mut old, mut new) = (String::new(), String::new());
            let mut kept = Vec::new();
            for (n, (gap, text)) in places.iter().enumerate() {
                for line in 0..*gap {
                    let line = format!("kept {n} {line}\n");
                    kept.push((old.chars().count(), line.trim_end().to_owned()));
                    old.push_str(&line);
                    new.push_str(&line);
                }
                old.push_str("old\n");
                new.push_str(text);
                new.push('\n');
            }
            let (old, new) = (Rope::from_str(&old), Rope::from_str(&new));
            let changes = replace_lines(&old, &new);
            for (at, line) in kept {
                let now = changes.map_pos(at + 1, Assoc::Before);
                let len = line.chars().count();
                prop_assert_eq!(new.slice(now - 1..now - 1 + len).to_string(), line);
            }
        }
    }

    proptest! {
        #[test]
        fn ops_of_any_texts_are_contiguous(
            old in "[ab \\n\\ré]{0,40}",
            new in "[ab \\n\\ré]{0,40}",
        ) {
            prop_assert_eq!(assert_ops_contiguous(&old, &new), Ok(()));
        }

        #[test]
        fn old_with_the_changes_is_new(
            old in "[ab\\n\\ré]{0,40}",
            new in "[ab\\n\\ré]{0,40}",
        ) {
            prop_assert_eq!(applied(&old, &new), new);
        }

        #[test]
        fn small_edits_of_a_text_round_trip(
            lines in proptest::collection::vec("[a-c ]{0,6}", 1..30),
            at in 0usize..30,
            text in "[a-d\\n]{0,8}",
        ) {
            let old = lines.join("\n");
            let cut = old.char_indices().map(|(i, _)| i).nth(at).unwrap_or(old.len());
            let new = format!("{}{text}{}", &old[..cut], &old[cut..]);
            prop_assert_eq!(applied(&old, &new), new);
        }
    }
}
