use std::path::PathBuf;
use std::time::Instant;

use crate::common::{file_editor, keys, state, try_keys};
use glyph_core::Rope;
use glyph_editor::{Editor, EditorError, FileText, Invocation, Mode, Place, ReadOnly};

const N: Mode = Mode::Normal;

fn check_in(mode: Mode, before: &str, typed: &str, after: &str) -> Editor {
    let mut e = file_editor(mode, before, "/a/notes.txt");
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
fn changes_the_number_under_the_cursor_and_selects_it() {
    check("a #[9|]# b", "C-a", "a #[10|]# b");
    check("a 1#[0|]# b", "C-x", "a #[9|]# b");
    check("a #[|10]# b", "5 C-a", "a #[|15]# b");
    check("x = #[-|]#1;", "C-a", "x = #[0|]#;");
    check("0x0#[f|]#", "C-a", "#[0x10|]#");
    check("#[1|]#_000", "C-x", "#[999|]#");
}

#[test]
fn finds_the_next_number_on_the_line() {
    check("#[l|]#et x = 007;\n8", "C-a", "let x = #[008|]#;\n8");
    check("#[a 1 2|]# 3", "C-a", "a #[2|]# 2 3");
    check("#[a\nb|]# 1\n2", "C-a", "a\nb #[2|]#\n2");
    check("#[a\r\n|]#1", "C-a", "#[a\r\n|]#1");
}

#[test]
fn no_number_says_so() {
    for before in ["#[a|]# b\n1", "1 #[a|]#", "#[|]#"] {
        let e = check(before, "C-a", before);
        assert_eq!(e.message(), Some("no number to change"), "{before:?}");
        assert_eq!(revisions(&e), 1, "{before:?}");
    }
}

#[test]
fn stops_at_the_limit() {
    let max = i128::MAX;
    check(
        &format!("#[{}|]#", max - 1),
        "5 C-a",
        &format!("#[{max}|]#"),
    );
    for (before, typed) in [(format!("#[{max}|]#"), "C-a"), ("#[0x00|]#".into(), "C-x")] {
        let e = check(&before, typed, &before);
        assert_eq!(e.message(), Some("the number is at its limit"));
        assert_eq!(revisions(&e), 1);
    }
}

#[test]
fn every_range_in_one_step() {
    let mut e = check(
        "#[9|]# a\n#(b|)# 99\n#(c|)#",
        "C-a",
        "#[10|]# a\nb #(100|)#\n#(c|)#",
    );
    assert_eq!(revisions(&e), 2);
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "9 a\nb 99\nc");
}

#[test]
fn ranges_sharing_a_number_change_it_once() {
    check("#[a|]# #(b|)# 1", "C-a", "a b #[2|]#");
}

#[test]
fn select_mode_stays_and_insert_mode_does_nothing() {
    check_in(Mode::Select, "#[1|]# a", "C-a", "#[2|]# a");
    let mut e = file_editor(Mode::Insert, "#[|]#1", "/a/notes.txt");
    for command in ["increment", "decrement"] {
        assert_eq!(e.run(command, Invocation::new(Instant::now())), Ok(()));
    }
    assert_eq!(state(&e), "#[|]#1");
}

#[test]
fn a_read_only_document_refuses() {
    let mut e = file_editor(N, "#[x|]#", "/a/notes.txt");
    let read_only = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("1"))
    };
    e.open_file(PathBuf::from("/ro"), read_only, Place::Focused);
    for typed in ["C-a", "C-x"] {
        assert_eq!(
            try_keys(&mut e, typed),
            Err(EditorError::ReadOnly(ReadOnly::Binary))
        );
    }
    assert_eq!(e.focused_document().text().to_string(), "1");
}

#[test]
fn repeat_adds_the_count_again() {
    check("#[1|]#", "3 C-a .", "#[7|]#");
}
