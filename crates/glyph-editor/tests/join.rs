use std::path::PathBuf;

use crate::common::{file_editor, keys, state, try_keys};
use glyph_core::Rope;
use glyph_editor::{Editor, EditorError, FileText, Mode, Place, ReadOnly};

const N: Mode = Mode::Normal;
const S: Mode = Mode::Select;

fn editor(mode: Mode, marked: &str) -> Editor {
    file_editor(mode, marked, "/a/notes.txt")
}

fn check_in(mode: Mode, before: &str, typed: &str, after: &str) -> Editor {
    let mut e = editor(mode, before);
    keys(&mut e, typed);
    assert_eq!(state(&e), after, "{typed} on {before:?}");
    assert_eq!(e.mode(), mode, "{typed} on {before:?}");
    e
}

fn check(before: &str, typed: &str, after: &str) -> Editor {
    check_in(N, before, typed, after)
}

fn revisions(e: &Editor) -> usize {
    e.focused_document().history().revision_count()
}

#[test]
fn a_cursor_joins_the_next_line() {
    check("#[a|]#\n    b", "J", "#[a|]# b");
    check("x#[a|]#\n\tb\nc", "J", "x#[a|]# b\nc");
    check("#[a|]#  \t\n  b", "J", "#[a|]# b");
    check("#[a|]#\r\n  b\r\n", "J", "#[a|]# b\r\n");
}

#[test]
fn a_selection_joins_its_lines() {
    check("#[a\n  b\n  c|]#\nd", "J", "#[a b c|]#\nd");
    check("#[a\n  b\n|]#c", "J", "#[a b\n|]#c");
    check("#[|a\n  b\n  c]#", "J", "#[|a b c]#");
    check_in(S, "#[a\n  b|]#", "J", "#[a b|]#");
}

#[test]
fn no_space_before_a_blank_line_or_a_closing_bracket() {
    check("#[a|]#\n\nb", "J", "#[a|]#\nb");
    check("#[a|]#\n   \nb", "J", "#[a|]#\nb");
    check("#[a\n   \nb|]#", "J", "#[a b|]#");
    check("#[f|]#(\n)", "J", "#[f|]#()");
    check("#[f(\n  a\n)|]#", "J", "#[f( a)|]#");
    check("#[x|]#\n  ]", "J", "#[x|]#]");
    check("#[x|]#\n}", "J", "#[x|]#}");
}

#[test]
fn an_empty_line_takes_the_next_without_a_space() {
    check("#[\n|]#  b", "J", "#[b|]#");
    check("#[\n\n|]#b", "J", "#[\n|]#b");
    check("#[  \n|]#b", "J", "#[b|]#");
}

#[test]
fn a_count_joins_that_many_lines_below() {
    check("#[a|]#\nb\nc\nd\ne", "3 J", "#[a|]# b c d\ne");
    check("#[a|]#\nb", "5 J", "#[a|]# b");
    check("#[a\nb|]#\nc\nd", "3 J", "#[a b|]#\nc\nd");
}

#[test]
fn the_last_line_joins_nothing() {
    let e = check("a\n#[b|]#", "J", "a\n#[b|]#");
    assert_eq!(revisions(&e), 1);
    let e = check("a\n#[b|]#\n", "J", "a\n#[b|]#\n");
    assert_eq!(revisions(&e), 1);
}

#[test]
fn cursors_on_adjacent_lines_join_once() {
    check("#[a|]#\n#(b|)#\nc", "J", "#[a|]# #(b|)# c");
    check("#[a\nb|]#\n#(c|)#\nd", "J", "#[a b|]#\n#(c|)# d");
}

#[test]
fn a_cursor_on_a_joined_empty_line_stays_off_the_break() {
    check("#[a|]#aa\n#(\n|)#", "J", "#[a|]#a#(a|)#\n");
    check("#[a|]#aa\r#(\r\n|)#", "J", "#[a|]#a#(a|)#\r\n");
}

#[test]
fn every_join_in_one_step() {
    let mut e = check("#[a|]#\nb\n#(c|)#\nd", "J", "#[a|]# b\n#(c|)# d");
    assert_eq!(revisions(&e), 2);
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "a\nb\nc\nd");
}

#[test]
fn space_variant_selects_the_inserted_spaces() {
    check("#[a\n  b\n  c|]#", "A-J", "a#( |)#b#[ |]#c");
    check("#[a|]#\n  b\n#(c|)#\nd", "A-J", "a#[ |]#b\nc#( |)#d");
    check("#[a|]#\nb", "2 A-J", "a#[ |]#b");
    check("#[a|]#\n\u{301}b", "A-J", "a#[ \u{301}|]#b");
    check("#[a|]#\n)", "A-J", "#[a|]#)");
}

#[test]
fn a_read_only_document_refuses() {
    let mut e = editor(N, "#[x|]#");
    let read_only = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("a\nb"))
    };
    e.open_file(PathBuf::from("/ro"), read_only, Place::Focused);
    assert_eq!(
        try_keys(&mut e, "J"),
        Err(EditorError::ReadOnly(ReadOnly::Binary))
    );
    assert_eq!(e.focused_document().text().to_string(), "a\nb");
}

#[test]
fn repeat_joins_again() {
    check("#[a|]#\nb\nc", "J .", "#[a|]# b c");
}

#[test]
fn an_empty_line_before_an_indented_one_leaves_its_text_first() {
    check("x\n#[\n    b\nc|]#", "J", "x\n#[b c|]#");
}
