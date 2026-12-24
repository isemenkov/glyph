use std::time::Instant;

use glyph_editor::{Editor, EditorError, Mode};

use crate::common::{keys, setup_keys, state, try_keys};

const N: Mode = Mode::Normal;
const TEXT: &str = "#[o|]#ne two three four five six seven eight nine\nfoo bar foo baz foo\n";

fn after(marked: &str, typed: &str) -> String {
    let mut editor = setup_keys(N, marked);
    keys(&mut editor, typed);
    state(&editor)
}

fn register(editor: &Editor, name: char) -> Option<String> {
    editor
        .registers()
        .get(name)
        .and_then(|values| values.first())
        .map(ToString::to_string)
}

fn text(editor: &Editor) -> String {
    editor.focused_document().text().to_string()
}

#[test]
fn a_count_replays_that_many_times() {
    assert_eq!(after(TEXT, "Q w d Q 3 q"), after(TEXT, "w d w d w d w d"));
}

#[test]
fn keys_are_stored_as_notation_in_the_default_register() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "Q w d i f o o space esc Q");
    assert_eq!(
        register(&editor, '@').as_deref(),
        Some("w d i f o o space esc")
    );
    assert_eq!(editor.recording_macro(), None);
}

#[test]
fn typed_text_and_esc_replay() {
    assert_eq!(
        after(TEXT, "Q i f o o esc w Q q"),
        after(TEXT, "i f o o esc w i f o o esc w")
    );
}

#[test]
fn a_command_waiting_for_a_character_replays() {
    assert_eq!(after(TEXT, "Q f e d Q q"), after(TEXT, "f e d f e d"));
}

#[test]
fn a_prompt_replays() {
    assert_eq!(
        after(TEXT, "Q / f o o ret d Q q"),
        after(TEXT, "/ f o o ret d / f o o ret d")
    );
}

#[test]
fn a_named_register_records_and_pastes_its_keys() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "\" a Q w d Q");
    assert_eq!(editor.recording_macro(), None);
    assert_eq!(register(&editor, 'a').as_deref(), Some("w d"));
    assert_eq!(register(&editor, '@'), None);
    keys(&mut editor, "\" a p");
    assert!(text(&editor).contains("w d"), "{}", text(&editor));
}

#[test]
fn the_register_shows_while_recording() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "\" b Q");
    assert_eq!(editor.recording_macro(), Some('b'));
    keys(&mut editor, "Q");
    assert_eq!(editor.recording_macro(), None);
}

#[test]
fn keys_naming_the_stop_are_not_recorded() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "Q w 2 \" c Q");
    assert_eq!(register(&editor, '@').as_deref(), Some("w"));
    assert_eq!(register(&editor, 'c'), None);
}

#[test]
fn edited_and_yanked_keys_replay() {
    let marked = "#[l d|]#\nabcdef\n";
    let mut editor = setup_keys(N, marked);
    keys(&mut editor, "\" a y j \" a q");
    let mut by_hand = setup_keys(N, marked);
    keys(&mut by_hand, "\" a y j l d");
    assert_eq!(state(&editor), state(&by_hand));
}

#[test]
fn a_failing_key_stops_the_replay_and_undo_takes_it_back() {
    let marked = "#[d \" z p d|]#\nabcdef\n";
    let mut editor = setup_keys(N, marked);
    keys(&mut editor, "\" a y j");
    let before = text(&editor);
    let result = try_keys(&mut editor, "\" a q");
    assert_eq!(result, Err(EditorError::EmptyRegister('z')));
    let mut by_hand = setup_keys(N, marked);
    keys(&mut by_hand, "\" a y j d");
    assert_eq!(text(&editor), text(&by_hand));
    keys(&mut editor, "u");
    assert_eq!(text(&editor), before);
}

#[test]
fn undo_takes_back_one_replay() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "Q w d w d Q 2 q u");
    assert_eq!(text(&editor), text_after(TEXT, "w d w d w d w d"));
    keys(&mut editor, "u");
    assert_eq!(text(&editor), text_after(TEXT, "w d w d"));
}

fn text_after(marked: &str, typed: &str) -> String {
    let mut editor = setup_keys(N, marked);
    keys(&mut editor, typed);
    text(&editor)
}

#[test]
fn a_macro_replaying_itself_stops() {
    let mut editor = setup_keys(N, TEXT);
    assert_eq!(
        try_keys(&mut editor, "\" a Q \" a q"),
        Err(EditorError::EmptyRegister('a'))
    );
    keys(&mut editor, "Q");
    assert_eq!(register(&editor, 'a').as_deref(), Some("\" a q"));
    assert_eq!(
        try_keys(&mut editor, "\" a q"),
        Err(EditorError::MacroReplaysItself('a'))
    );
}

#[test]
fn keys_a_replay_feeds_are_not_recorded() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "Q w d Q \" b Q 2 q Q");
    assert_eq!(register(&editor, 'b').as_deref(), Some("2 q"));
}

#[test]
fn a_register_holding_no_keys_is_refused() {
    let mut editor = setup_keys(N, "#[foo x|]#\n");
    keys(&mut editor, "\" a y");
    assert!(matches!(
        try_keys(&mut editor, "\" a q"),
        Err(EditorError::NotAMacro { register: 'a', .. })
    ));
    assert_eq!(
        try_keys(&mut editor, "\" b q"),
        Err(EditorError::EmptyRegister('b'))
    );
}

#[test]
fn text_refused_while_recording_is_not_recorded() {
    let mut editor = setup_keys(N, TEXT);
    keys(&mut editor, "Q");
    assert_eq!(editor.insert_text("x", Instant::now()), Ok(false));
    keys(&mut editor, "w Q");
    assert_eq!(register(&editor, '@').as_deref(), Some("w"));
}
