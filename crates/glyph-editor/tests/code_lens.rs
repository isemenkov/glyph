use std::path::PathBuf;
use std::time::Instant;

use glyph_config::{Key, KeyCode, KeymapFile, Modifiers, keymap};
use glyph_core::position::Encoding;
use glyph_core::{Rope, Selection};
use glyph_editor::{
    Axis, CodeLens, DocumentId, Editor, Keymap, LspRequest, PickerKind, Request, Role,
    ServerFeatures, Top, ViewId, cursor_position,
};

use crate::common::keys;

fn features() -> ServerFeatures {
    ServerFeatures {
        code_lens: true,
        ..ServerFeatures::default()
    }
}

fn served(text: &str, features: ServerFeatures) -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let keymap = Keymap::resolve(
        &keymap::defaults(),
        &KeymapFile::default(),
        editor.registry(),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    editor.set_keymap(keymap);
    let doc = editor.open_document(Rope::from_str(text), Some(PathBuf::from("/w/a.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    let view = editor.focused();
    editor
        .set_view_size(view, 10, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .sync(doc, Encoding::Utf16)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_server_features(doc, features)
        .unwrap_or_else(|err| panic!("{err}"));
    (editor, doc)
}

#[derive(Debug, PartialEq, Eq)]
enum Sent {
    Ask,
    Resolve(Vec<usize>),
    Run(usize),
}

/// The code lens requests taken now, and the last list's number.
fn sent(editor: &mut Editor) -> (u64, Vec<Sent>) {
    let mut last = 0;
    let sent = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Lsp(LspRequest::CodeLenses { seq, .. }) => {
                last = seq;
                Some(Sent::Ask)
            }
            Request::Lsp(LspRequest::ResolveCodeLenses { seq, lenses, .. }) => {
                last = seq;
                Some(Sent::Resolve(lenses))
            }
            Request::Lsp(LspRequest::RunCodeLens { seq, index, .. }) => {
                last = seq;
                Some(Sent::Run(index))
            }
            _ => None,
        })
        .collect();
    (last, sent)
}

fn lens(pos: usize, title: Option<&str>) -> CodeLens {
    CodeLens {
        pos,
        title: title.map(str::to_owned),
    }
}

fn answered(text: &str, lenses: Vec<CodeLens>) -> (Editor, DocumentId, u64) {
    let (mut editor, doc) = served(text, features());
    let (seq, asked) = sent(&mut editor);
    assert_eq!(asked, [Sent::Ask]);
    assert!(editor.code_lenses_result(doc, seq, Some(lenses)));
    (editor, doc, seq)
}

fn rows(editor: &Editor) -> Vec<(usize, String)> {
    rows_in(editor, editor.focused())
}

fn rows_in(editor: &Editor, view: ViewId) -> Vec<(usize, String)> {
    editor
        .blocks(view)
        .unwrap_or_else(|err| panic!("{err}"))
        .iter()
        .flat_map(|block| block.rows.iter().map(|row| (block.line, row.text.clone())))
        .collect()
}

fn at(editor: &mut Editor, pos: usize) {
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(pos, pos + 1))
        .unwrap_or_else(|err| panic!("{err}"));
}

fn save(editor: &mut Editor, doc: DocumentId) {
    let revision = editor
        .document(doc)
        .map_or_else(|err| panic!("{err}"), |doc| doc.history().current());
    editor
        .mark_saved(doc, revision)
        .unwrap_or_else(|err| panic!("{err}"));
}

/// The rows from the first shown one to the cursor's.
fn cursor_offset(editor: &Editor) -> Option<usize> {
    let view = editor.focused_view();
    let text = editor.focused_document().text().slice(..);
    let rows = editor.view_rows(editor.focused()).ok()?;
    let row = rows.row_of_pos(cursor_position(text, view.selection().primary()));
    rows.distance(view.anchor(), row, 100)
}

#[test]
fn lenses_show_above_their_lines_and_move_with_edits() {
    let (mut editor, _, _) = answered(
        "a\n  fn b\nc\n",
        vec![lens(4, Some("Run test")), lens(4, Some("2 references"))],
    );
    assert_eq!(rows(&editor), [(1, "  Run test | 2 references".to_owned())]);
    let block = &editor
        .blocks(editor.focused())
        .unwrap_or_else(|err| panic!("{err}"))[0];
    assert_eq!(block.rows[0].spans.len(), 1);
    assert_eq!(block.rows[0].spans[0].role, Role::Inlay);
    at(&mut editor, 0);
    keys(&mut editor, "o x esc");
    assert_eq!(sent(&mut editor).1, []);
    assert_eq!(rows(&editor), [(2, "  Run test | 2 references".to_owned())]);
}

#[test]
fn lenses_are_asked_when_opened_after_saves_and_on_a_refresh() {
    let (mut editor, doc, first) = answered("a\nb\n", vec![lens(2, Some("one"))]);
    assert_eq!(sent(&mut editor).1, []);
    keys(&mut editor, "i x esc");
    assert_eq!(sent(&mut editor).1, [], "not while the text is edited");
    save(&mut editor, doc);
    let (second, asked) = sent(&mut editor);
    assert_eq!(asked, [Sent::Ask]);
    assert!(!editor.code_lenses_result(doc, first, Some(Vec::new())));
    assert!(!editor.code_lenses_result(doc, second, None));
    assert_eq!(
        rows(&editor),
        [(1, "one".to_owned())],
        "a failure keeps them"
    );
    editor.refresh_code_lenses(doc);
    let (third, asked) = sent(&mut editor);
    assert_eq!(asked, [Sent::Ask]);
    assert!(editor.code_lenses_result(doc, third, Some(Vec::new())));
    assert_eq!(rows(&editor), []);
}

#[test]
fn lenses_go_when_turned_off_or_unserved() {
    let (mut editor, doc, _) = answered("a\n", vec![lens(0, Some("one"))]);
    assert_eq!(rows(&editor).len(), 1);
    editor.set_code_lens(false);
    assert_eq!(rows(&editor), []);
    assert_eq!(sent(&mut editor).1, []);
    keys(&mut editor, "space A");
    assert_eq!(
        editor.message(),
        Some("code lenses are off: [lsp] code-lens")
    );
    editor.set_code_lens(true);
    let (seq, asked) = sent(&mut editor);
    assert_eq!(asked, [Sent::Ask]);
    editor.code_lenses_result(doc, seq, Some(vec![lens(0, Some("one"))]));
    editor
        .set_server_features(doc, ServerFeatures::default())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(sent(&mut editor).1, []);
    assert_eq!(rows(&editor), []);
    keys(&mut editor, "space A");
    assert_eq!(
        editor.message(),
        Some("the language server has no code lenses")
    );
}

#[test]
fn only_lenses_near_the_screen_are_resolved() {
    let text = "x\n".repeat(200);
    let (mut editor, doc, seq) = answered(&text, vec![lens(0, None), lens(300, None)]);
    assert_eq!(rows(&editor), []);
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Resolve(vec![0])]));
    assert_eq!(sent(&mut editor).1, []);
    editor.code_lens_resolved(doc, seq, 0, "3 references");
    editor.code_lens_resolved(doc, seq + 9, 1, "of another list");
    assert_eq!(rows(&editor), [(0, "3 references".to_owned())]);
    at(&mut editor, 300);
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Resolve(vec![1])]));
    editor.code_lens_resolved(doc, seq, 1, "");
    assert_eq!(rows(&editor), [(0, "3 references".to_owned())]);
}

#[test]
fn one_lens_runs_at_once_and_several_open_a_picker() {
    let (mut editor, _, seq) = answered(
        "a\nb\nc\nd\n",
        vec![
            lens(2, Some("Run")),
            lens(2, Some("Debug")),
            lens(6, Some("one")),
        ],
    );
    at(&mut editor, 6);
    keys(&mut editor, "space A");
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Run(2)]));
    at(&mut editor, 4);
    keys(&mut editor, "space A");
    let picker = editor.picker().unwrap_or_else(|| panic!("no picker"));
    assert_eq!(picker.kind(), &PickerKind::CodeLenses);
    let labels: Vec<String> = (0..)
        .map_while(|n| picker.row(n).map(|(item, _)| item.label()))
        .collect();
    assert_eq!(labels, ["Run", "Debug"]);
    assert_eq!(sent(&mut editor).1, []);
    keys(&mut editor, "down ret");
    assert!(editor.picker().is_none());
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Run(1)]));
    at(&mut editor, 0);
    keys(&mut editor, "space A");
    assert_eq!(
        editor.message(),
        Some("no code lens on this line or above it")
    );
}

#[test]
fn a_lens_is_resolved_before_it_runs() {
    let text = "x\n".repeat(200);
    let (mut editor, doc, seq) = answered(
        &text,
        vec![lens(0, None), lens(2, None), lens(300, Some(""))],
    );
    at(&mut editor, 390);
    assert_eq!(sent(&mut editor).1, []);
    keys(&mut editor, "space A");
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Resolve(vec![1])]));
    editor.code_lens_resolved(doc, seq, 1, "");
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Resolve(vec![0])]));
    editor.code_lens_resolved(doc, seq, 0, "Run");
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Run(0)]));
}

#[test]
fn a_lens_waited_for_does_not_run_once_the_cursor_moved() {
    let (mut editor, doc) = served("a\nb\n", features());
    let (seq, _) = sent(&mut editor);
    keys(&mut editor, "space A");
    assert_eq!(sent(&mut editor).1, []);
    at(&mut editor, 2);
    editor.code_lenses_result(doc, seq, Some(vec![lens(0, Some("Run"))]));
    assert_eq!(sent(&mut editor).1, []);
    keys(&mut editor, "space A");
    assert_eq!(sent(&mut editor), (seq, vec![Sent::Run(0)]));
}

#[test]
fn the_cursors_row_stays_when_lens_rows_come_and_go() {
    let text = "x\n".repeat(100);
    let (mut editor, doc) = served(&text, features());
    let (seq, _) = sent(&mut editor);
    at(&mut editor, 80);
    let before = cursor_offset(&editor);
    assert!(before.is_some_and(|rows| rows > 3), "{before:?}");
    let above = vec![lens(74, Some("one")), lens(76, Some("two"))];
    editor.code_lenses_result(doc, seq, Some(above));
    assert_eq!(rows(&editor).len(), 2);
    assert_eq!(cursor_offset(&editor), before);
    editor.refresh_code_lenses(doc);
    let (seq, _) = sent(&mut editor);
    editor.code_lenses_result(doc, seq, Some(Vec::new()));
    assert_eq!(cursor_offset(&editor), before);
}

#[test]
fn a_document_shown_again_has_its_lenses() {
    let (mut editor, doc, _) = answered("a\nb\n", vec![lens(0, Some("run file"))]);
    let other = editor.open_document(Rope::from_str("z\n"), None);
    for (id, count) in [(other, 0), (doc, 1)] {
        editor
            .show_document(id)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(sent(&mut editor).1, []);
        assert_eq!(rows(&editor).len(), count);
        assert_eq!(editor.focused_view().anchor(), Top::default());
    }
}

#[test]
fn a_view_at_the_start_shows_the_lens_of_the_first_line() {
    let (mut editor, _, _) = answered("a\nb\n", vec![lens(0, Some("run file"))]);
    assert_eq!(editor.focused_view().anchor(), Top::default());
    assert_eq!(cursor_offset(&editor), Some(1));
    let press = glyph_editor::KeyPress::new(Key::new(KeyCode::Down, Modifiers::NONE));
    editor
        .key(&press, Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(cursor_offset(&editor), Some(2));
}

#[test]
fn both_views_of_a_document_follow_an_edit() {
    let (mut editor, _, _) = answered("a\n  b\nc\n", vec![lens(4, Some("one"))]);
    let first = editor.focused();
    let second = editor
        .split_view(Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(sent(&mut editor).1, []);
    at(&mut editor, 0);
    for (typed, row) in [
        ("o esc", (2, "  one")),
        ("down home i space esc", (2, "   one")),
    ] {
        keys(&mut editor, typed);
        assert_eq!(sent(&mut editor).1, []);
        for view in [first, second] {
            assert_eq!(
                rows_in(&editor, view),
                [(row.0, row.1.to_owned())],
                "{typed}"
            );
        }
    }
}

#[test]
fn a_new_tab_width_indents_the_rows_again() {
    let (mut editor, _, _) = answered("a\n\tb\n", vec![lens(3, Some("one"))]);
    assert_eq!(rows(&editor), [(1, "    one".to_owned())]);
    editor.set_tab_width(2);
    assert_eq!(sent(&mut editor).1, []);
    assert_eq!(rows(&editor), [(1, "  one".to_owned())]);
}

#[test]
fn a_new_window_has_the_lenses_and_keeps_its_first_row_when_some_go() {
    let text = "x\n".repeat(100);
    let lenses = vec![lens(74, Some("one")), lens(76, Some("two"))];
    let (mut editor, doc, _) = answered(&text, lenses);
    let first = editor.focused();
    at(&mut editor, 80);
    assert_eq!(editor.scroll_view_to(first, 35), Ok(true));
    let shown = editor.focused_view().anchor();
    editor.new_window();
    let second = editor
        .views()
        .map(|(id, _)| id)
        .find(|&id| id != first && editor.window_of_view(id) != editor.window_of_view(first))
        .unwrap_or_else(|| panic!("no second view"));
    assert_eq!(rows_in(&editor, second), rows_in(&editor, first));
    let changes = glyph_core::ChangeSet::from_edits(200, [glyph_core::Edit::delete(74, 76)])
        .unwrap_or_else(|err| panic!("{err}"));
    let tx = glyph_core::Transaction::new(changes);
    assert_eq!(editor.apply(first, &tx, Instant::now()), Ok(()));
    sent(&mut editor);
    assert_eq!(
        editor.document(doc).map(glyph_editor::Document::version),
        Ok(1)
    );
    assert_eq!(rows_in(&editor, second).len(), 1);
    assert_eq!(
        editor.view(second).map(glyph_editor::View::anchor),
        Ok(shown)
    );
}

#[test]
fn lenses_of_an_older_text_or_with_an_ask_out_are_not_resolved() {
    let (mut editor, doc, _) = answered("a\nb\n", vec![lens(0, None)]);
    editor.refresh_code_lenses(doc);
    assert_eq!(sent(&mut editor).1, [Sent::Ask]);
    assert_eq!(sent(&mut editor).1, []);
    let (mut editor, ..) = answered("a\nb\n", vec![lens(2, None)]);
    keys(&mut editor, "i x esc");
    assert_eq!(sent(&mut editor).1, []);
}

#[test]
fn a_split_keeps_its_first_row_when_some_lenses_go() {
    let text = "x\n".repeat(100);
    let lenses = vec![lens(74, Some("one")), lens(76, Some("two"))];
    let (mut editor, _, _) = answered(&text, lenses);
    let first = editor.focused();
    at(&mut editor, 80);
    assert_eq!(editor.scroll_view_to(first, 35), Ok(true));
    let shown = editor.focused_view().anchor();
    let second = editor
        .split_view(glyph_editor::Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(rows_in(&editor, second), rows_in(&editor, first));
    let changes = glyph_core::ChangeSet::from_edits(200, [glyph_core::Edit::delete(74, 76)])
        .unwrap_or_else(|err| panic!("{err}"));
    let tx = glyph_core::Transaction::new(changes);
    assert_eq!(editor.apply(first, &tx, Instant::now()), Ok(()));
    sent(&mut editor);
    assert_eq!(rows_in(&editor, second).len(), 1);
    assert_eq!(
        editor.view(second).map(glyph_editor::View::anchor),
        Ok(shown)
    );
}
