use std::time::{Duration, Instant};

use glyph_editor::{Editor, EditorError, FileText, Mode, Place, ReadOnly};

use crate::common::{file_editor, keys, run, setup, state};

const N: Mode = Mode::Normal;
const MINUTE: Duration = Duration::from_secs(60);

fn text(editor: &Editor) -> String {
    editor.focused_document().text().to_string()
}

fn message(editor: &Editor) -> &str {
    editor.message().unwrap_or_default()
}

fn typed(editor: &mut Editor, line: &str, now: Instant) {
    editor
        .run_typed(line, now)
        .unwrap_or_else(|err| panic!("{line}: {err}"));
}

/// `abcd` with a char deleted at 0, 20 and 40 minutes after the time
/// given back.
fn timed() -> (Editor, Instant) {
    let start = Instant::now();
    let mut editor = setup(N, "#[a|]#bcd");
    for n in 0..3 {
        run(&mut editor, "delete_selection", 1, start + MINUTE * 20 * n);
    }
    assert_eq!(text(&editor), "d");
    (editor, start)
}

#[test]
fn earlier_reaches_a_branch_undo_cannot() {
    let mut e = file_editor(N, "#[x|]#y", "/a/notes.txt");
    keys(&mut e, "i a b c esc u");
    assert_eq!(state(&e), "#[x|]#y");
    keys(&mut e, "d");
    assert_eq!(text(&e), "y");
    keys(&mut e, "u u U");
    assert_eq!(text(&e), "y");
    keys(&mut e, "A-u");
    assert_eq!(state(&e), "abc#[x|]#y");
    assert_eq!(message(&e), "1 change back");
    keys(&mut e, "A-u");
    assert_eq!(state(&e), "#[x|]#y");
    keys(&mut e, "A-u");
    assert_eq!(message(&e), "already at the oldest change");
    keys(&mut e, "5 A-U");
    assert_eq!(text(&e), "y");
    assert_eq!(message(&e), "2 changes forward");
    keys(&mut e, "A-U");
    assert_eq!(message(&e), "already at the newest change");
}

#[test]
fn typed_steps_take_a_count() {
    let (mut e, now) = timed();
    typed(&mut e, "earlier 2", now);
    assert_eq!(state(&e), "#[b|]#cd");
    assert_eq!(message(&e), "2 changes back");
    typed(&mut e, "later 1", now);
    assert_eq!(text(&e), "cd");
    typed(&mut e, "ear", now);
    assert_eq!(text(&e), "bcd");
    typed(&mut e, "lat 9", now);
    assert_eq!(text(&e), "d");
}

#[test]
fn a_time_back_counts_from_now_then_from_the_change_shown() {
    let (mut e, start) = timed();
    let now = start + MINUTE * 45;
    typed(&mut e, "earlier 4m", now);
    assert_eq!(text(&e), "d");
    assert_eq!(message(&e), "no change in that time");
    typed(&mut e, "earlier 10m", now);
    assert_eq!(text(&e), "cd");
    assert!(message(&e).starts_with("at "), "{}", message(&e));
    typed(&mut e, "earlier 10m", now);
    assert_eq!(text(&e), "bcd");
    typed(&mut e, "earlier 1s", now);
    assert_eq!(text(&e), "abcd");
    assert_eq!(message(&e), "before the first change");
    typed(&mut e, "earlier 1s", now);
    assert_eq!(message(&e), "already at the oldest change");
}

#[test]
fn a_time_on_counts_from_the_change_shown() {
    let (mut e, start) = timed();
    let now = start + MINUTE * 45;
    typed(&mut e, "earlier 100000d", now);
    assert_eq!(text(&e), "abcd");
    typed(&mut e, "later 1m", now);
    assert_eq!(text(&e), "bcd");
    typed(&mut e, "later 19m", now);
    assert_eq!(text(&e), "bcd");
    assert_eq!(message(&e), "no change in that time");
    typed(&mut e, "later 20m", now);
    assert_eq!(text(&e), "cd");
    typed(&mut e, "later 18446744073709551615d", now);
    assert_eq!(text(&e), "d");
    typed(&mut e, "later 1h", now);
    assert_eq!(message(&e), "already at the newest change");
}

#[test]
fn a_document_with_no_change_stays() {
    let now = Instant::now();
    let mut e = setup(N, "#[a|]#");
    for (line, expected) in [
        ("earlier 1h", "already at the oldest change"),
        ("later 1h", "already at the newest change"),
    ] {
        typed(&mut e, line, now);
        assert_eq!(message(&e), expected);
    }
    assert!(!e.focused_document().is_modified());
}

#[test]
fn bad_distances_are_refused() {
    let (mut e, now) = timed();
    for argument in ["0", "x", "10f", "1 2"] {
        for name in ["earlier", "later"] {
            assert_eq!(
                e.run_typed(&format!("{name} {argument}"), now),
                Err(EditorError::NotAHistoryDistance(argument.to_owned()))
            );
        }
    }
    assert_eq!(text(&e), "d");
}

#[test]
fn a_read_only_document_refuses() {
    let mut e = setup(N, "#[a|]#");
    let file = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new("b".into())
    };
    e.open_file("/a/b".into(), file, Place::Focused);
    let now = Instant::now();
    assert_eq!(
        e.run_typed("earlier", now),
        Err(EditorError::ReadOnly(ReadOnly::Binary))
    );
}

#[test]
fn it_is_no_change_to_repeat() {
    let mut e = file_editor(N, "#[a|]#bcd", "/a/notes.txt");
    keys(&mut e, "d d A-u .");
    assert_eq!(text(&e), "cd");
}

#[test]
fn a_move_after_travelling_starts_a_step() {
    let mut e = file_editor(N, "#[a|]#\nb\nc\nd\n", "/a/notes.txt");
    keys(&mut e, "A-j u d A-u");
    assert_eq!(state(&e), "b\n#[a|]#\nc\nd\n");
    keys(&mut e, "A-j");
    assert_eq!(e.focused_document().history().revision_count(), 4);
    keys(&mut e, "u");
    assert_eq!(state(&e), "b\n#[a|]#\nc\nd\n");
}

#[test]
fn a_move_after_undo_and_redo_starts_a_step() {
    let mut e = file_editor(N, "#[a|]#\nb\nc\n", "/a/notes.txt");
    keys(&mut e, "A-j u U A-j");
    assert_eq!(state(&e), "b\nc\n#[a|]#\n");
    keys(&mut e, "u");
    assert_eq!(state(&e), "b\n#[a|]#\nc\n");
}
