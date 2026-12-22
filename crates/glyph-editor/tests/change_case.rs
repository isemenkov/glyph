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
fn changes_the_case_of_a_range() {
    check("#[aBc|]#d", "~", "#[AbC|]#d");
    check("#[|aBc]#d", "~", "#[|AbC]#d");
    check("#[aB 1c|]#D", "`", "#[ab 1c|]#D");
    check("#[aB 1c|]#d", "A-`", "#[AB 1C|]#d");
    check("#[aB\r\ncD|]#\r\n", "~", "#[Ab\r\nCd|]#\r\n");
}

#[test]
fn a_cursor_changes_its_grapheme() {
    check("a#[b|]#c", "~", "a#[B|]#c");
    check("#[e\u{301}|]#a", "~", "#[E\u{301}|]#a");
    check("#[a|]#bc", "3 ~", "#[A|]#bc");
}

#[test]
fn a_range_grows_with_its_text() {
    check("#[ß|]#a", "A-`", "#[SS|]#a");
    check("#[ß|]#a", "~", "#[SS|]#a");
    check("#[|aßb]#c #(ßß|)#d", "A-`", "#[|ASSB]#c #(SSSS|)#d");
    check("#[ß|]##(ß|)#", "A-`", "#[SS|]##(SS|)#");
    check("#[İ|]#a", "`", "#[i\u{307}|]#a");
}

#[test]
fn sigma_is_final_at_the_end_of_a_word() {
    check("#[ΟΔΟΣ ΣΑΣ|]#", "`", "#[οδος σας|]#");
    check("#[ΟΔΟΣ|]#", "~", "#[οδος|]#");
    check("ΟΔΟ#[Σ|]#", "`", "ΟΔΟ#[ς|]#");
    check("Ο#[Σ|]#ΟΣ", "`", "Ο#[σ|]#ΟΣ");
    check("#[Σ|]#", "`", "#[σ|]#");
    check("#[οδος|]#", "A-`", "#[ΟΔΟΣ|]#");
    let long = "İ".repeat(40);
    check(&format!("{long}#[Σ|]#"), "`", &format!("{long}#[ς|]#"));
}

#[test]
fn a_grapheme_switches_one_way() {
    check("#[Α\u{345}|]#", "~", "#[α\u{345}|]#");
}

#[test]
fn every_range_in_one_step() {
    let mut e = check("#[ab|]# c #(De|)#", "~", "#[AB|]# c #(dE|)#");
    assert_eq!(revisions(&e), 2);
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "ab c De");
}

#[test]
fn text_already_in_the_case_adds_no_step() {
    for (before, typed) in [
        ("#[ab|]#", "`"),
        ("#[AB|]#", "A-`"),
        ("#[1 \u{4e2d}|]#", "~"),
        ("a\n#[\n|]#b", "~"),
        ("#[|]#", "~"),
    ] {
        let e = check(before, typed, before);
        assert_eq!(revisions(&e), 1, "{typed} on {before:?}");
    }
}

#[test]
fn select_mode_stays_and_insert_mode_does_nothing() {
    check_in(Mode::Select, "#[ab|]#c", "~", "#[AB|]#c");
    let mut e = file_editor(Mode::Insert, "a#[|]#b", "/a/notes.txt");
    for command in ["switch_case", "switch_to_lowercase", "switch_to_uppercase"] {
        assert_eq!(e.run(command, Invocation::new(Instant::now())), Ok(()));
    }
    assert_eq!(state(&e), "a#[|]#b");
}

#[test]
fn a_read_only_document_refuses() {
    let mut e = file_editor(N, "#[x|]#", "/a/notes.txt");
    let read_only = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("ab"))
    };
    e.open_file(PathBuf::from("/ro"), read_only, Place::Focused);
    for typed in ["~", "`", "A-`"] {
        assert_eq!(
            try_keys(&mut e, typed),
            Err(EditorError::ReadOnly(ReadOnly::Binary))
        );
    }
    assert_eq!(e.focused_document().text().to_string(), "ab");
}

#[test]
fn repeat_changes_again() {
    check("#[a|]#bc", "~ l .", "A#[B|]#c");
}
