//! Toggling comments on the lines of each selection: line comments where
//! the language at the selection has a marker, else one block comment
//! around its lines.

use glyph_core::{Assoc, ChangeSet, Edit, Range, RopeSlice, Selection, Transaction};
use glyph_syntax::Grammar;

use crate::command::Context;
use crate::cursor;
use crate::edit::move_text;
use crate::error::EditorError;

/// How one group of lines is commented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Markers {
    /// Line comment markers; the first one is added.
    Line(&'static [&'static str]),
    /// Block comment open and close markers.
    Block(&'static str, &'static str),
}

impl Markers {
    pub(crate) const fn of(grammar: Grammar) -> Option<Self> {
        let line = grammar.line_comments();
        if !line.is_empty() {
            return Some(Self::Line(line));
        }
        match grammar.block_comment() {
            Some((open, close)) => Some(Self::Block(open, close)),
            None => None,
        }
    }
}

/// The lines one selection, or several sharing a line, touch, from its
/// first non-blank line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) markers: Markers,
}

/// Comments out the non-blank lines of each selection, or uncomments them
/// when every one of them is a comment already.
pub(crate) fn toggle_comments(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.check_writable()?;
    let text = ctx.text().slice(..);
    let selection = ctx.selection().clone();
    let syntax = ctx.document().syntax();
    let mut groups = Vec::new();
    for (first, last) in spans(text, &selection) {
        let Some(first) = (first..=last).find(|&line| !move_text::is_blank(text, line)) else {
            continue;
        };
        let at = text_start(text, first);
        let bytes = text.char_to_byte(at)..text.char_to_byte(at + 1);
        let markers = syntax
            .map(|syntax| syntax.grammar_at(&bytes))
            .and_then(Markers::of)
            .ok_or(EditorError::NoCommentMarker)?;
        groups.push(Group {
            first,
            last,
            markers,
        });
    }
    let edits = toggle(text, &groups);
    if edits.is_empty() {
        return Ok(());
    }
    let changes = ChangeSet::from_edits(text.len_chars(), edits)?;
    let after = kept_selection(ctx, &selection, &changes)?;
    ctx.apply(&Transaction::new(changes).with_selection(after))
}

/// The line spans of the ranges, sorted, those sharing a line merged.
fn spans(text: RopeSlice<'_>, selection: &Selection) -> Vec<(usize, usize)> {
    let lines = move_text::real_lines(text);
    let mut spans: Vec<(usize, usize)> = selection
        .iter()
        .filter_map(|&range| move_text::line_span(text, range, lines))
        .collect();
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    for (first, last) in spans {
        match merged.last_mut() {
            Some(prev) if first <= prev.1 => prev.1 = prev.1.max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

/// The edits that uncomment every group when all of them are comments,
/// else comment them; a block group already wrapped is not wrapped again.
/// Groups are sorted and share no line.
pub(crate) fn toggle(text: RopeSlice<'_>, groups: &[Group]) -> Vec<Edit> {
    let commented = groups.iter().all(|group| is_commented(text, group));
    let mut edits = Vec::new();
    for group in groups {
        let lines = || (group.first..=group.last).filter(|&line| !move_text::is_blank(text, line));
        match (group.markers, commented) {
            (Markers::Line(markers), false) => {
                let indent = lines()
                    .map(|line| move_text::leading_whitespace(text, line))
                    .min()
                    .unwrap_or_default();
                let marker = format!("{} ", markers.first().copied().unwrap_or_default());
                edits.extend(lines().map(|line| {
                    Edit::insert(cursor::line_start(text, line) + indent, marker.clone())
                }));
            }
            (Markers::Line(markers), true) => {
                edits.extend(lines().filter_map(|line| {
                    let at = text_start(text, line);
                    let marker = markers.iter().find(|m| starts_with(text, at, m))?;
                    let end = at + marker.chars().count();
                    Some(Edit::delete(
                        at,
                        end + usize::from(char_at(text, end) == Some(' ')),
                    ))
                }));
            }
            (Markers::Block(open, close), false) => {
                if is_commented(text, group) {
                    continue;
                }
                let last = last_counted(text, group).unwrap_or(group.first);
                edits.push(Edit::insert(
                    text_start(text, group.first),
                    format!("{open} "),
                ));
                edits.push(Edit::insert(text_end(text, last), format!(" {close}")));
            }
            (Markers::Block(open, close), true) => {
                let Some((open_end, close_start)) = wrapped(text, group, open, close) else {
                    continue;
                };
                let start = text_start(text, group.first);
                let after_open = if open_end < close_start && char_at(text, open_end) == Some(' ') {
                    open_end + 1
                } else {
                    open_end
                };
                let before_close = if close_start > after_open
                    && close_start > 0
                    && char_at(text, close_start - 1) == Some(' ')
                {
                    close_start - 1
                } else {
                    close_start
                };
                let last = last_counted(text, group).unwrap_or(group.first);
                edits.push(Edit::delete(start, after_open));
                edits.push(Edit::delete(before_close, text_end(text, last)));
            }
        }
    }
    edits
}

fn is_commented(text: RopeSlice<'_>, group: &Group) -> bool {
    match group.markers {
        Markers::Line(markers) => (group.first..=group.last)
            .filter(|&line| !move_text::is_blank(text, line))
            .all(|line| {
                let at = text_start(text, line);
                markers.iter().any(|marker| starts_with(text, at, marker))
            }),
        Markers::Block(open, close) => wrapped(text, group, open, close).is_some(),
    }
}

/// Where the open marker ends and the close marker starts when the
/// group's text starts with one and ends with the other.
fn wrapped(text: RopeSlice<'_>, group: &Group, open: &str, close: &str) -> Option<(usize, usize)> {
    let last = last_counted(text, group)?;
    let start = text_start(text, group.first);
    let close_start = text_end(text, last).checked_sub(close.chars().count())?;
    let open_end = start + open.chars().count();
    (open_end <= close_start
        && starts_with(text, start, open)
        && starts_with(text, close_start, close))
    .then_some((open_end, close_start))
}

/// The group's last non-blank line.
fn last_counted(text: RopeSlice<'_>, group: &Group) -> Option<usize> {
    (group.first..=group.last)
        .rev()
        .find(|&line| !move_text::is_blank(text, line))
}

/// The first char of `line` after its indentation.
fn text_start(text: RopeSlice<'_>, line: usize) -> usize {
    cursor::line_start(text, line) + move_text::leading_whitespace(text, line)
}

/// The end of `line`'s text before trailing whitespace.
fn text_end(text: RopeSlice<'_>, line: usize) -> usize {
    let start = cursor::line_start(text, line);
    let mut end = cursor::line_content_end(text, line);
    while end > start && matches!(text.char(end - 1), ' ' | '\t') {
        end -= 1;
    }
    end
}

fn starts_with(text: RopeSlice<'_>, at: usize, prefix: &str) -> bool {
    let len = prefix.chars().count();
    at + len <= text.len_chars() && text.slice(at..at + len).chars().eq(prefix.chars())
}

fn char_at(text: RopeSlice<'_>, at: usize) -> Option<char> {
    (at < text.len_chars()).then(|| text.char(at))
}

/// The ranges mapped through `changes`, covering the same text: a range
/// holding whole lines keeps the marker of its first line, and no range
/// takes in what is added at its end.
fn kept_selection(
    ctx: &Context<'_>,
    selection: &Selection,
    changes: &ChangeSet,
) -> Result<Selection, EditorError> {
    let mode = ctx.mode();
    let text = ctx.text().slice(..);
    let new = move_text::changed(text, changes)?;
    let at_line_start = |pos: usize| pos == cursor::line_start(text, cursor::line_of(text, pos));
    Ok(selection.transform(|range| {
        let holds_break = range.to() > range.from()
            && text
                .slice(range.from()..range.to())
                .chars()
                .any(|c| matches!(c, '\n' | '\r'));
        let assoc = |pos: usize| {
            let whole_lines = pos == range.from() && holds_break && at_line_start(pos);
            if whole_lines || (pos == range.to() && pos > range.from()) {
                Assoc::Before
            } else {
                Assoc::After
            }
        };
        let mapped = Range::new(
            changes.map_pos(range.anchor, assoc(range.anchor)),
            changes.map_pos(range.head, assoc(range.head)),
        );
        move_text::kept(text, new.slice(..), range, mapped, mode)
    }))
}

#[cfg(test)]
mod tests {
    use glyph_core::Rope;

    use super::*;

    const SLASHES: Markers = Markers::Line(&["//"]);
    const HASH: Markers = Markers::Line(&["#"]);
    const PHP: Markers = Markers::Line(&["//", "#"]);
    const CSS: Markers = Markers::Block("/*", "*/");
    const HTML: Markers = Markers::Block("<!--", "-->");

    fn group(first: usize, last: usize, markers: Markers) -> Group {
        Group {
            first,
            last,
            markers,
        }
    }

    fn run(before: &str, groups: &[Group]) -> String {
        let mut rope = Rope::from_str(before);
        let edits = toggle(rope.slice(..), groups);
        if let Ok(changes) = ChangeSet::from_edits(rope.len_chars(), edits) {
            let _ = changes.apply(&mut rope);
        }
        rope.to_string()
    }

    #[test]
    fn line_comments_go_at_the_smallest_indentation() {
        let before = "fn a() {\n    let x = 1;\n        y();\n}\n";
        assert_eq!(
            run(before, &[group(1, 2, SLASHES)]),
            "fn a() {\n    // let x = 1;\n    //     y();\n}\n"
        );
        assert_eq!(run("a\n", &[group(0, 0, HASH)]), "# a\n");
    }

    #[test]
    fn uncommenting_takes_the_marker_and_one_space() {
        assert_eq!(
            run("    // a\n    //   b\n//c\n", &[group(0, 2, SLASHES)]),
            "    a\n      b\nc\n"
        );
        assert_eq!(run("-- x\n", &[group(0, 0, Markers::Line(&["--"]))]), "x\n");
    }

    #[test]
    fn comment_then_uncomment_restores_the_text() {
        let before = "if a:\n    b()\n\n    c()\n";
        let groups = [group(0, 3, HASH)];
        let commented = run(before, &groups);
        assert_eq!(commented, "# if a:\n#     b()\n\n#     c()\n");
        assert_eq!(run(&commented, &groups), before);
    }

    #[test]
    fn blank_lines_are_left_alone() {
        assert_eq!(
            run("a\n\n  \nb\n", &[group(0, 3, SLASHES)]),
            "// a\n\n  \n// b\n"
        );
        assert_eq!(
            run("// a\n   \n// b\n", &[group(0, 2, SLASHES)]),
            "a\n   \nb\n"
        );
    }

    #[test]
    fn a_mixed_set_is_commented() {
        assert_eq!(run("// a\nb\n", &[group(0, 1, SLASHES)]), "// // a\n// b\n");
        assert_eq!(
            run("// a\nb\n", &[group(0, 0, SLASHES), group(1, 1, SLASHES)]),
            "// // a\n// b\n"
        );
    }

    #[test]
    fn any_marker_of_the_language_uncomments() {
        assert_eq!(run("# a\n// b\n", &[group(0, 1, PHP)]), "a\nb\n");
        assert_eq!(run("a\n", &[group(0, 0, PHP)]), "// a\n");
    }

    #[test]
    fn block_comments_wrap_the_lines_and_unwrap_them() {
        let before = "  a {\n    color: red;\n  }  \n";
        let groups = [group(0, 2, CSS)];
        let commented = run(before, &groups);
        assert_eq!(commented, "  /* a {\n    color: red;\n  } */  \n");
        assert_eq!(run(&commented, &groups), before);
        assert_eq!(
            run("<p>a</p>\n", &[group(0, 0, HTML)]),
            "<!-- <p>a</p> -->\n"
        );
        assert_eq!(run("<!--<p>a</p>-->\n", &[group(0, 0, HTML)]), "<p>a</p>\n");
    }

    #[test]
    fn a_wrapped_block_is_not_wrapped_again_in_a_mixed_set() {
        assert_eq!(
            run("/* a */\nb\n", &[group(0, 0, CSS), group(1, 1, CSS)]),
            "/* a */\n/* b */\n"
        );
    }

    #[test]
    fn overlapping_markers_do_not_count_as_wrapped() {
        assert_eq!(run("/*/\n", &[group(0, 0, CSS)]), "/* /*/ */\n");
        assert_eq!(run("/**/\n", &[group(0, 0, CSS)]), "\n");
        assert_eq!(run("/* */\n", &[group(0, 0, CSS)]), "\n");
    }

    #[test]
    fn markers_follow_the_grammar() {
        assert_eq!(Markers::of(Grammar::Rust), Some(SLASHES));
        assert_eq!(Markers::of(Grammar::Css), Some(CSS));
        assert_eq!(Markers::of(Grammar::Markdown), Some(HTML));
        assert_eq!(Markers::of(Grammar::Python), Some(HASH));
    }

    #[test]
    fn a_marker_ending_the_text_is_removed() {
        assert_eq!(run("//", &[group(0, 0, SLASHES)]), "");
    }
}
