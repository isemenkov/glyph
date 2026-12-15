use std::path::PathBuf;
use std::time::Instant;

use crate::common::{file_editor, keys, state, try_keys};
use glyph_core::Rope;
use glyph_editor::{Editor, EditorError, FileText, Invocation, Mode, Place, ReadOnly};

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
    assert!(e.pending().is_empty(), "{typed} on {before:?}");
    e
}

fn check(before: &str, typed: &str, after: &str) -> Editor {
    check_in(N, before, typed, after)
}

fn revisions(e: &Editor) -> usize {
    e.focused_document().history().revision_count()
}

fn replaced_with(before: &str, c: char) -> String {
    let mut e = editor(N, before);
    let mut invocation = Invocation::new(Instant::now());
    invocation.char = Some(c);
    assert_eq!(e.run("replace_char", invocation), Ok(()));
    state(&e)
}

#[test]
fn replaces_every_grapheme_of_a_range() {
    check("a#[b|]#c", "r x", "a#[x|]#c");
    check("#[abc|]#d", "r x", "#[xxx|]#d");
    check("#[|abc]#d", "r x", "#[|xxx]#d");
    check("#[e\u{301}|]#a", "r x", "#[x|]#a");
    check("a#[\u{1f1fa}\u{1f1e6}b|]#", "r -", "a#[--|]#");
    check("#[ab|]#", "r tab", "#[\t\t|]#");
}

#[test]
fn line_breaks_stay() {
    check("#[ab\ncd|]#\n", "r x", "#[xx\nxx|]#\n");
    check("#[a\r\nb|]#\r\n", "r x", "#[x\r\nx|]#\r\n");
    check("#[a\rb|]#", "r x", "#[x\rx|]#");
    let e = check("a\n#[\n|]#b", "r x", "a\n#[\n|]#b");
    assert_eq!(revisions(&e), 1);
}

#[test]
fn every_range_in_one_step() {
    let mut e = check("#[ab|]# c #(de|)#", "r x", "#[xx|]# c #(xx|)#");
    assert_eq!(revisions(&e), 2);
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "ab c de");
}

#[test]
fn select_mode_stays() {
    check_in(S, "#[ab|]#c", "r x", "#[xx|]#c");
    check_in(S, "a#[b\nc|]#d", "r y", "a#[y\ny|]#d");
}

#[test]
fn a_wide_character_replaces_narrow_ones() {
    assert_eq!(
        replaced_with("#[ab|]#c", '\u{4e2d}'),
        "#[\u{4e2d}\u{4e2d}|]#c"
    );
    assert_eq!(replaced_with("#[\u{4e2d}a|]#", 'x'), "#[xx|]#");
}

#[test]
fn the_wait_shows_and_cancels() {
    let mut e = editor(N, "#[ab|]#");
    keys(&mut e, "r");
    assert_eq!(e.pending().to_string(), "r");
    keys(&mut e, "esc");
    assert!(e.pending().is_empty());
    assert_eq!(state(&e), "#[ab|]#");
    assert_eq!(revisions(&e), 1);

    check("#[ab|]#", "r C-x", "#[ab|]#");
    check("#[ab|]#", "r ret", "#[ab|]#");
}

#[test]
fn a_count_is_ignored() {
    check("#[a|]#bc", "3 r x", "#[x|]#bc");
}

#[test]
fn a_read_only_document_refuses() {
    let mut e = editor(N, "#[x|]#");
    let read_only = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("ab"))
    };
    e.open_file(PathBuf::from("/ro"), read_only, Place::Focused);
    assert_eq!(
        try_keys(&mut e, "r"),
        Err(EditorError::ReadOnly(ReadOnly::Binary))
    );
    assert!(e.pending().is_empty());
    assert_eq!(e.focused_document().text().to_string(), "ab");
}

#[test]
fn repeat_replaces_again() {
    check("#[a|]#bc", "r x l .", "x#[x|]#c");
}
