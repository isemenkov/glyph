//! Where a hunk that can slide over equal lines goes: the rules of
//! git's indent heuristic, so hunks land where `git diff` puts them.
//! `imara-diff` 0.2 has the heuristic too, but miscounts blank lines at
//! the end of a text.

use std::cmp::Ordering;
use std::ops::{Add, Range};

use imara_diff::Token;

/// A hunk moves up at most this many lines from its lowest position,
/// and at most one more than it has itself.
const MAX_SLIDE: u32 = 100;

/// Blank lines counted on each side of a split; after this many the
/// next line counts as not indented, whatever it is.
const MAX_BLANKS: i32 = 20;

const MAX_INDENT: u8 = 200;
const TAB_WIDTH: u8 = 8;

const START_OF_TEXT: i32 = 1;
const END_OF_TEXT: i32 = 21;
const BLANK: i32 = -30;
const BLANK_AFTER: i32 = 6;
const INDENT: i32 = -4;
const INDENT_WITH_BLANK: i32 = 10;
const OUTDENT: i32 = 24;
const OUTDENT_WITH_BLANK: i32 = 17;
const DEDENT: i32 = 23;
const DEDENT_WITH_BLANK: i32 = 17;

/// What a difference in indent weighs against the penalties.
const INDENT_WEIGHT: i32 = 60;

/// The columns a line is indented by, `None` for a blank line. Only
/// the bytes git takes for whitespace count as such: a form feed is
/// text.
pub(super) fn indent(line: &str) -> Option<u8> {
    let mut columns = 0;
    for byte in line.bytes() {
        match byte {
            b' ' => columns += 1,
            b'\t' => columns += TAB_WIDTH - columns % TAB_WIDTH,
            b'\r' | b'\n' => {}
            _ => return Some(columns),
        }
        if columns >= MAX_INDENT {
            return Some(MAX_INDENT);
        }
    }
    None
}

/// The end of `hunk`, given at its lowest position, where its edges
/// fit the indents around them best; the lowest of equally good ones.
/// `earliest_end` is its end at the highest position.
pub(super) fn best_end(
    lines: &[Token],
    hunk: Range<u32>,
    earliest_end: u32,
    indent: impl Fn(Token) -> Option<u8>,
) -> u32 {
    let len = hunk.end - hunk.start;
    let first = earliest_end
        .max(hunk.start.saturating_sub(1))
        .max(hunk.end.saturating_sub(MAX_SLIDE));
    let score = |end: u32| {
        Split::at(lines, (end - len) as usize, &indent).score()
            + Split::at(lines, end as usize, &indent).score()
    };
    let mut best = (first, score(first));
    for end in first + 1..=hunk.end {
        let score = score(end);
        if score.cost_over(best.1) <= 0 {
            best = (end, score);
        }
    }
    best.0
}

/// The blank lines on one side of a split and the indent of the line
/// past them, `None` when the text ends first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Side {
    blanks: i32,
    indent: Option<u8>,
}

impl Side {
    fn of(indents: impl Iterator<Item = Option<u8>>) -> Self {
        let mut blanks = 0;
        for indent in indents {
            if indent.is_some() {
                return Self { blanks, indent };
            }
            blanks += 1;
            if blanks == MAX_BLANKS {
                return Self {
                    blanks,
                    indent: Some(0),
                };
            }
        }
        Self {
            blanks,
            indent: None,
        }
    }
}

/// The surroundings of the place before one line, or of the end of the
/// text. `after` starts past that line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Split {
    at_end: bool,
    indent: Option<u8>,
    before: Side,
    after: Side,
}

impl Split {
    fn at(lines: &[Token], line: usize, indent: impl Fn(Token) -> Option<u8>) -> Self {
        let (above, below) = lines.split_at(line);
        let mut below = below.iter().map(|&line| indent(line));
        let own = below.next();
        Self {
            at_end: own.is_none(),
            indent: own.flatten(),
            before: Side::of(above.iter().rev().map(|&line| indent(line))),
            after: Side::of(below),
        }
    }

    fn score(self) -> Score {
        let blanks_after = if self.indent.is_none() {
            self.after.blanks + 1
        } else {
            0
        };
        let blanks = self.before.blanks + blanks_after;
        let mut penalty = BLANK * blanks + BLANK_AFTER * blanks_after;
        if self.at_end {
            penalty += END_OF_TEXT;
        }
        if self.before.blanks == 0 && self.before.indent.is_none() {
            penalty += START_OF_TEXT;
        }
        let indent = self.indent.or(self.after.indent);
        if let (Some(indent), Some(before)) = (indent, self.before.indent) {
            let (plain, with_blank) = match indent.cmp(&before) {
                Ordering::Greater => (INDENT, INDENT_WITH_BLANK),
                Ordering::Equal => (0, 0),
                Ordering::Less if self.after.indent > Some(indent) => (OUTDENT, OUTDENT_WITH_BLANK),
                Ordering::Less => (DEDENT, DEDENT_WITH_BLANK),
            };
            penalty += if blanks == 0 { plain } else { with_blank };
        }
        Score {
            indent: indent.map_or(-1, i32::from),
            penalty,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Score {
    indent: i32,
    penalty: i32,
}

impl Score {
    /// Negative when this score is better than `other`.
    fn cost_over(self, other: Self) -> i32 {
        INDENT_WEIGHT * (self.indent - other.indent).signum() + self.penalty - other.penalty
    }
}

impl Add for Score {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            indent: self.indent + other.indent,
            penalty: self.penalty + other.penalty,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(count: usize) -> Vec<Token> {
        (0..u32::try_from(count).unwrap()).map(Token).collect()
    }

    fn score(lines: &[&str], at: usize) -> (i32, i32) {
        let score = Split::at(&tokens(lines.len()), at, |line| {
            indent(lines[line.0 as usize])
        })
        .score();
        (score.indent, score.penalty)
    }

    #[test]
    fn indents_count_columns_as_git_does() {
        let almost = " ".repeat(199);
        for (line, columns) in [
            ("", None),
            ("\r\n", None),
            (" \t \n", None),
            ("a", Some(0)),
            ("  a", Some(2)),
            ("\ta", Some(8)),
            ("   \ta", Some(8)),
            ("\t  a", Some(10)),
            (" \r a", Some(2)),
            ("\u{b}", Some(0)),
            (" \u{c}\n", Some(1)),
            (&almost, None),
            (&format!("{almost}a"), Some(199)),
            (&format!("{almost}  "), Some(200)),
            (&format!("{almost}\t\ta"), Some(200)),
        ] {
            assert_eq!(indent(line), columns, "{line:?}");
        }
    }

    #[test]
    fn a_side_stops_at_text_or_after_twenty_blank_lines() {
        let side = |blanks: usize, next: Option<u8>| {
            let next = next.map(Some);
            let side = Side::of(std::iter::repeat_n(None, blanks).chain(next));
            (side.blanks, side.indent)
        };
        assert_eq!(side(0, None), (0, None));
        assert_eq!(side(0, Some(4)), (0, Some(4)));
        assert_eq!(side(19, None), (19, None));
        assert_eq!(side(19, Some(4)), (19, Some(4)));
        assert_eq!(side(20, None), (20, Some(0)));
        assert_eq!(side(20, Some(4)), (20, Some(0)));
        assert_eq!(side(300, None), (20, Some(0)));
    }

    #[test]
    fn each_rule_of_the_score_has_gits_weight() {
        for (lines, at, expected) in [
            (&["a", "a"][..], 1, (0, 0)),
            (&["a"], 0, (0, 1)),
            (&["a"], 1, (-1, 21 - 24)),
            (&[], 0, (-1, 1 + 21 - 24)),
            (&["a", "", "a"], 2, (0, -30)),
            (&["a", "", "a"], 1, (0, -24)),
            (&["a", "", "", "a"], 2, (0, -30 - 24)),
            (&["a", "", ""], 1, (-1, -48)),
            (&["", "a"], 1, (0, -30)),
            (&["a", "  a"], 1, (2, -4)),
            (&["a", "", "  a"], 2, (2, -30 + 10)),
            (&["a", "", "  a"], 1, (2, -24 + 10)),
            (&["  a", "a", "  a"], 1, (0, 24)),
            (&["  a", "", "a", "  a"], 2, (0, -30 + 17)),
            (&["  a", "a", "a"], 1, (0, 23)),
            (&["  a", "a"], 1, (0, 23)),
            (&["  a", "a", "", ""], 1, (0, 23)),
            (&["  a", "", "a", "a"], 2, (0, -30 + 17)),
            (&["  a", "", "a"], 1, (0, -24 + 17)),
        ] {
            assert_eq!(score(lines, at), expected, "{lines:?} at {at}");
        }
    }

    #[test]
    fn less_indent_outweighs_sixty_points_of_penalty() {
        let score = |indent, penalty| Score { indent, penalty };
        assert_eq!(score(2, 5).cost_over(score(2, 3)), 2);
        assert_eq!(score(1, 60).cost_over(score(9, 0)), 0);
        assert_eq!(score(9, 0).cost_over(score(1, 60)), 0);
        assert_eq!(score(-1, 61).cost_over(score(0, 0)), 1);
    }

    /// `best_end` in lines indented by 4 but for `outer`, which a hunk
    /// best starts or ends before.
    fn end_near(outer: &[u32], hunk: Range<u32>, earliest_end: u32) -> u32 {
        best_end(&tokens(400), hunk, earliest_end, |line| {
            Some(if outer.contains(&line.0) { 0 } else { 4 })
        })
    }

    #[test]
    fn the_lowest_of_equally_good_positions_wins() {
        assert_eq!(end_near(&[], 150..300, 250), 300);
        assert_eq!(end_near(&[260, 270], 150..300, 250), 270);
    }

    #[test]
    fn a_hunk_moves_up_to_its_earliest_end() {
        assert_eq!(end_near(&[250], 150..300, 250), 250);
        assert_eq!(end_near(&[249], 150..300, 249), 249);
        assert_eq!(end_near(&[249], 150..300, 250), 250);
    }

    #[test]
    fn a_hunk_moves_up_at_most_a_hundred_lines() {
        assert_eq!(end_near(&[200], 150..300, 10), 200);
        assert_eq!(end_near(&[199], 150..300, 10), 200);
    }

    #[test]
    fn a_hunk_moves_up_at_most_one_line_past_its_start() {
        assert_eq!(end_near(&[9, 19], 20..30, 12), 19);
        assert_eq!(end_near(&[8, 18], 20..30, 12), 28);
    }
}
