use std::time::{Duration, Instant};

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_editor::{Editor, KeyPress, Mode};

use crate::common::{file_editor, keys, parse, state};

const N: Mode = Mode::Normal;

fn editor(marked: &str) -> Editor {
    file_editor(N, marked, "/a/notes.txt")
}

fn text(e: &Editor) -> String {
    e.focused_document().text().to_string()
}

/// Selects as `marked` shows, on the text the editor already has.
fn select(e: &mut Editor, marked: &str) {
    let (marked_text, selection) = parse(marked);
    assert_eq!(text(e), marked_text);
    let view = e.focused();
    e.set_selection(view, selection)
        .unwrap_or_else(|err| panic!("{err}"));
}

fn revisions(e: &Editor) -> usize {
    e.focused_document().history().revision_count()
}

#[test]
fn delete_repeats_at_the_selection() {
    let mut e = editor("#[a|]#bcd");
    keys(&mut e, "d .");
    assert_eq!(text(&e), "cd");
    keys(&mut e, ".");
    assert_eq!(text(&e), "d");
}

#[test]
fn a_count_replaces_the_recorded_one_and_stays() {
    let mut e = editor("#[a|]#\nb\nc\nd\ne\nf\ng\n");
    keys(&mut e, "A-j .");
    assert_eq!(text(&e), "b\nc\na\nd\ne\nf\ng\n");
    keys(&mut e, "2 .");
    assert_eq!(text(&e), "b\nc\nd\ne\na\nf\ng\n");
    keys(&mut e, ".");
    assert_eq!(text(&e), "b\nc\nd\ne\nf\ng\na\n");
}

#[test]
fn characters_of_the_change_are_kept() {
    let mut e = editor("x #[a|]# y");
    keys(&mut e, "m s ( .");
    assert_eq!(text(&e), "x ((a)) y");
    let mut e = editor("((#[a|]#))");
    keys(&mut e, "m r ( [ .");
    assert_eq!(text(&e), "[[a]]");
}

#[test]
fn a_change_repeats_with_the_text_typed() {
    let mut e = editor("#[one|]# two");
    keys(&mut e, "c f o o esc");
    assert_eq!(text(&e), "foo two");
    select(&mut e, "foo #[two|]#");
    keys(&mut e, ".");
    assert_eq!(text(&e), "foo foo");
    assert_eq!(e.mode(), N);
}

#[test]
fn an_opened_line_repeats_with_its_text() {
    let mut e = editor("#[a|]#\nb\n");
    keys(&mut e, "o x y esc .");
    assert_eq!(text(&e), "a\nxy\nxy\nb\n");
}

#[test]
fn an_insert_with_nothing_typed_keeps_the_change_before() {
    let mut e = editor("#[a|]#bc");
    keys(&mut e, "d i esc .");
    assert_eq!(text(&e), "c");
}

#[test]
fn backspace_and_auto_pairs_give_the_text_they_left() {
    let mut e = file_editor(N, "#[a|]#\nb\n", "/a/main.rs");
    keys(&mut e, "c ( x y backspace esc");
    assert_eq!(text(&e), "(x)\nb\n");
    select(&mut e, "(x)\n#[b|]#\n");
    keys(&mut e, ".");
    assert_eq!(text(&e), "(x)\n(x)\n");
}

#[test]
fn text_typed_after_moving_away_joins_the_text() {
    let mut e = editor("#[a|]#bc");
    keys(&mut e, "c x right y esc");
    assert_eq!(text(&e), "xbyc");
    select(&mut e, "xby#[c|]#");
    keys(&mut e, ".");
    assert_eq!(text(&e), "xbyxy");
}

#[test]
fn motions_undo_yanks_and_typed_commands_leave_it() {
    let mut e = editor("#[a|]#bcdefg");
    keys(&mut e, "d l h y u .");
    assert_eq!(text(&e), "bcdefg");
    keys(&mut e, "% : r e p l a c e / g / z / ret");
    assert_eq!(text(&e), "bcdefz");
    select(&mut e, "#[b|]#cdefz");
    keys(&mut e, ".");
    assert_eq!(text(&e), "cdefz");
}

#[test]
fn every_cursor_repeats() {
    let mut e = editor("#[a|]#1 #(b|)#2");
    keys(&mut e, "c x esc");
    assert_eq!(text(&e), "x1 x2");
    select(&mut e, "x#[1|]# x#(2|)#");
    keys(&mut e, ".");
    assert_eq!(text(&e), "xx xx");
}

#[test]
fn undo_takes_back_one_repeat_whole() {
    let mut e = editor("#[one|]# two");
    keys(&mut e, "c f o o esc");
    select(&mut e, "foo #[two|]#");
    let before = revisions(&e);
    keys(&mut e, ".");
    assert_eq!(revisions(&e), before + 1);
    keys(&mut e, "u");
    assert_eq!(text(&e), "foo two");
    let mut e = editor("#[a|]#b #(c|)#d");
    keys(&mut e, "d");
    select(&mut e, "#[b|]# #(d|)#");
    keys(&mut e, ". u");
    assert_eq!(state(&e), "#[b|]# #(d|)#");
}

#[test]
fn before_any_change_it_does_nothing() {
    let mut e = editor("#[a|]#b");
    keys(&mut e, ".");
    assert_eq!(state(&e), "#[a|]#b");
}

#[test]
fn a_repeated_change_is_made_at_the_time_of_the_repeat() {
    let mut e = editor("#[a|]#bcd");
    let start = Instant::now();
    let later = start + Duration::from_secs(60);
    for (key, now) in [('d', start), ('.', later)] {
        let key = Key::new(KeyCode::Char(key), Modifiers::NONE);
        e.key(&KeyPress::new(key), now)
            .unwrap_or_else(|err| panic!("{err}"));
    }
    assert_eq!(text(&e), "cd");
    e.run_typed("earlier 30s", later)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(text(&e), "bcd");
}
