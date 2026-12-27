#![allow(clippy::many_single_char_names)]

use std::path::PathBuf;
use std::time::Instant;

use crate::common::{EditorBuilder, keys, try_keys};
use glyph_core::{Rope, Selection};
use glyph_editor::{
    Area, Axis, DocumentId, Editor, EditorError, FileText, Gaps, LayoutRoom, Mode, Place,
    PromptKind, ViewId,
};

const TEXT: &str = "zero\none\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";

/// One view on `TEXT` with the built-in keymap, sized as a frame would.
fn editor() -> (Editor, DocumentId, ViewId) {
    let mut editor = EditorBuilder::new().default_keymap().build();
    let scratch = editor.focused_view().document();
    let doc = editor.open_document(Rope::from_str(TEXT), Some(PathBuf::from("/t/a.txt")));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    editor
        .close_document(scratch)
        .unwrap_or_else(|err| panic!("{err}"));
    size(&mut editor, view, 4, 80);
    (editor, doc, view)
}

fn size(editor: &mut Editor, view: ViewId, rows: usize, columns: usize) {
    editor
        .set_view_size(view, rows, columns)
        .unwrap_or_else(|err| panic!("{err}"));
}

fn selection(editor: &Editor, view: ViewId) -> Selection {
    editor
        .view(view)
        .map_or_else(|err| panic!("{err}"), |view| view.selection().clone())
}

fn top(editor: &Editor, view: ViewId) -> usize {
    editor
        .view(view)
        .map_or(usize::MAX, glyph_editor::View::top)
}

fn select_line(editor: &mut Editor, view: ViewId, line: usize) {
    let at = editor.focused_document().text().line_to_char(line);
    editor
        .set_selection(view, Selection::single(at, at + 1))
        .unwrap_or_else(|err| panic!("{err}"));
}

/// `a` with `b` above `c` right of it, `c` focused.
fn three() -> (Editor, ViewId, ViewId, ViewId) {
    let (mut editor, _, a) = editor();
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    keys(&mut editor, "C-w s");
    let c = editor.focused();
    assert_eq!(editor.layout().leaves(), [a, b, c]);
    (editor, a, b, c)
}

#[test]
fn a_split_shows_the_document_again_with_the_same_place() {
    let (mut editor, doc, a) = editor();
    select_line(&mut editor, a, 8);
    let (old_top, old_selection) = (top(&editor, a), selection(&editor, a));
    assert!(old_top > 0);
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    assert_ne!(a, b);
    assert_eq!(editor.layout().leaves(), [a, b]);
    let view = editor.focused_view();
    assert_eq!(view.document(), doc);
    assert_eq!(view.selection(), &old_selection);
    assert_eq!(view.top(), old_top);
    assert_eq!((view.height(), view.width()), (4, 80));
    keys(&mut editor, "C-w C-v");
    let c = editor.focused();
    assert_eq!(editor.layout().leaves(), [a, b, c]);
    assert_eq!(editor.documents().count(), 1);
}

#[test]
fn views_of_one_document_map_edits_and_scroll_alone() {
    let (mut editor, _, a) = editor();
    select_line(&mut editor, a, 1);
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    keys(&mut editor, "g g i x y esc");
    assert_eq!(selection(&editor, a), Selection::single(7, 8));
    select_line(&mut editor, b, 9);
    assert!(top(&editor, b) > 0);
    assert_eq!(top(&editor, a), 0);
    let text = editor.focused_document().text().to_string();
    assert!(text.starts_with("xyzero"));
}

#[test]
fn focus_keys_follow_the_geometry() {
    let (mut editor, a, b, c) = three();
    keys(&mut editor, "C-w k");
    assert_eq!(editor.focused(), b);
    keys(&mut editor, "C-w h");
    assert_eq!(editor.focused(), a);
    keys(&mut editor, "C-w h C-w k C-w j");
    assert_eq!(editor.focused(), a);
    keys(&mut editor, "C-w l");
    assert_eq!(editor.focused(), b);
    keys(&mut editor, "C-w C-j");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w l C-w j");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w w");
    assert_eq!(editor.focused(), a);
    keys(&mut editor, "C-w C-w C-w w");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w C-h C-w C-l");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w C-k");
    assert_eq!(editor.focused(), b);
}

#[test]
fn going_back_returns_to_the_view_left_last() {
    let (mut editor, a, b, c) = three();
    keys(&mut editor, "C-w h C-w l");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w k C-w h C-w l");
    assert_eq!(editor.focused(), b);
    assert_eq!(editor.layout().leaves(), [a, b, c]);
}

#[test]
fn a_split_without_room_changes_nothing() {
    let (mut editor, _, a) = editor();
    size(&mut editor, a, 3, 80);
    assert_eq!(try_keys(&mut editor, "C-w s"), Err(EditorError::NoRoom));
    assert_eq!(EditorError::NoRoom.to_string(), "no room to split the view");
    keys(&mut editor, "C-w v");
    assert_eq!(editor.views().count(), 2);
    let b = editor.focused();
    size(&mut editor, b, 40, 19);
    assert_eq!(try_keys(&mut editor, "C-w v"), Err(EditorError::NoRoom));
    keys(&mut editor, "C-w s");
    assert_eq!(editor.views().count(), 3);
    let c = editor.focused();
    size(&mut editor, c, 0, 0);
    keys(&mut editor, "C-w v C-w s");
    assert_eq!(editor.views().count(), 5);
    assert_eq!(editor.layout().leaves()[..3], [a, b, c]);
}

#[test]
fn a_focus_change_seals_the_typing() {
    let (mut editor, doc, a) = editor();
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    let now = Instant::now();
    editor.set_mode(Mode::Insert);
    assert_eq!(editor.insert_text("p", now), Ok(true));
    editor.focus(a).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.insert_text("q", now), Ok(true));
    editor.set_mode(Mode::Normal);
    assert_eq!(editor.undo(a), Ok(true));
    let text = |editor: &Editor| editor.document(doc).map(|d| d.text().to_string());
    assert_eq!(text(&editor), Ok(format!("p{TEXT}")));
    assert_eq!(editor.undo(b), Ok(true));
    assert_eq!(text(&editor), Ok(TEXT.to_owned()));
}

#[test]
fn closing_focuses_the_view_taking_the_space() {
    let (mut editor, a, b, _) = three();
    keys(&mut editor, "C-w q");
    assert_eq!(editor.focused(), b);
    assert_eq!(editor.layout().leaves(), [a, b]);
    keys(&mut editor, "C-w h C-w C-q");
    assert_eq!(editor.focused(), b);
    assert_eq!(try_keys(&mut editor, "C-w q"), Err(EditorError::LastView));
    assert_eq!(
        EditorError::LastView.to_string(),
        "the last view cannot be closed"
    );
    assert_eq!(editor.layout().leaves(), [b]);
}

#[test]
fn only_keeps_the_focused_view() {
    let (mut editor, _, b, _) = three();
    keys(&mut editor, "C-w k C-w o");
    assert_eq!(editor.layout().leaves(), [b]);
    assert_eq!(editor.focused(), b);
    keys(&mut editor, "C-w C-o");
    assert_eq!(editor.layout().leaves(), [b]);
}

#[test]
fn closing_a_document_closes_its_views_in_every_split() {
    let (mut editor, a, b, c) = three();
    let other = editor.open_file(
        PathBuf::from("/t/b.txt"),
        FileText::new(Rope::from_str("b\n")),
        Place::Split {
            from: a,
            axis: Axis::Horizontal,
        },
    );
    let d = editor.focused();
    assert_eq!(editor.layout().leaves(), [a, d, b, c]);
    keys(&mut editor, "C-w l");
    assert_eq!(editor.focused(), c);
    keys(&mut editor, "C-w v");
    let e = editor.focused();
    editor
        .show_document_at(other, Place::Focused)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.layout().leaves(), [a, d, b, c, e]);
    let doc = editor.view(a).map(glyph_editor::View::document);
    editor
        .close_document(doc.unwrap_or_else(|err| panic!("{err}")))
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.layout().leaves(), [d, e]);
    let views: Vec<ViewId> = editor.views().map(|(id, _)| id).collect();
    assert_eq!(views, [d, e]);
    assert_eq!(editor.focused(), e);
}

#[test]
fn a_pattern_preview_on_a_closed_view_is_dropped() {
    let (mut editor, doc, a) = editor();
    select_line(&mut editor, a, 2);
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    let other = editor.open_document(Rope::from_str("x\n"), None);
    editor
        .show_document_at(other, Place::Focused)
        .unwrap_or_else(|err| panic!("{err}"));
    let before = selection(&editor, a);
    keys(&mut editor, "/");
    editor
        .insert_text("x", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .close_document(other)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.view(b).is_err());
    assert_eq!(editor.focused(), a);
    assert!(matches!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::Search(_))
    ));
    keys(&mut editor, "esc");
    assert!(editor.prompt().is_none());
    assert_eq!(selection(&editor, a), before);
    assert!(editor.document(doc).is_ok());
}

#[test]
fn an_opened_file_splits_off_its_view_or_the_focused_one() {
    let (mut editor, doc, a) = editor();
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    let file = |text: &str| FileText::new(Rope::from_str(text));
    let first = editor.open_file(
        PathBuf::from("/t/b.txt"),
        file("b\n"),
        Place::Split {
            from: a,
            axis: Axis::Vertical,
        },
    );
    let c = editor.focused();
    assert_eq!(editor.layout().leaves(), [a, c, b]);
    assert_eq!(editor.focused_view().document(), first);
    assert_eq!(editor.view(a).map(glyph_editor::View::document), Ok(doc));
    editor.close_view(c).unwrap_or_else(|err| panic!("{err}"));
    editor.focus(b).unwrap_or_else(|err| panic!("{err}"));
    editor.open_file(
        PathBuf::from("/t/c.txt"),
        file("c\n"),
        Place::Split {
            from: c,
            axis: Axis::Horizontal,
        },
    );
    let d = editor.focused();
    assert_eq!(editor.layout().leaves(), [a, b, d]);
    assert!(editor.document(first).is_ok());
}

#[test]
fn an_opened_file_without_room_stays_open_in_no_view() {
    let (mut editor, _, a) = editor();
    size(&mut editor, a, 3, 80);
    let doc = editor.open_file(
        PathBuf::from("/t/b.txt"),
        FileText::new(Rope::from_str("b\n")),
        Place::Split {
            from: a,
            axis: Axis::Horizontal,
        },
    );
    assert_eq!(editor.layout().leaves(), [a]);
    assert!(editor.document(doc).is_ok());
    assert_eq!(editor.message(), Some("no room to split the view"));
}

/// 100 by 100 units with cells of 1 by 1 and nothing around the texts.
fn with_room(editor: &mut Editor) {
    editor.set_layout_room(LayoutRoom {
        area: Area::new(0, 0, 100, 100),
        cell: (1.0, 1.0),
        ..LayoutRoom::default()
    });
}

fn sizes(editor: &Editor) -> Vec<(u32, u32)> {
    editor
        .layout()
        .areas(Area::new(0, 0, 100, 100), Gaps::default())
        .into_iter()
        .map(|(_, area)| (area.width, area.height))
        .collect()
}

#[test]
fn views_are_resized_by_the_split_on_the_axis() {
    let (mut editor, _, _, c) = three();
    keys(&mut editor, "C-w A-l");
    assert_eq!(sizes(&editor), [(50, 100), (50, 50), (50, 50)]);
    with_room(&mut editor);
    keys(&mut editor, "C-w A-l");
    assert_eq!(sizes(&editor), [(48, 100), (52, 50), (52, 50)]);
    keys(&mut editor, "1 0 C-w A-h");
    assert_eq!(sizes(&editor), [(58, 100), (42, 50), (42, 50)]);
    keys(&mut editor, "C-w A-j");
    assert_eq!(sizes(&editor), [(58, 100), (42, 49), (42, 51)]);
    keys(&mut editor, "C-w k 5 C-w A-k");
    assert_eq!(sizes(&editor), [(58, 100), (42, 44), (42, 56)]);
    keys(&mut editor, "C-w h C-w A-j C-w A-k");
    assert_eq!(sizes(&editor), [(58, 100), (42, 44), (42, 56)]);
    keys(&mut editor, "9 9 9 C-w A-l");
    assert_eq!(sizes(&editor)[0], (90, 100));
    keys(&mut editor, "C-w =");
    assert_eq!(sizes(&editor), [(50, 100), (50, 50), (50, 50)]);
    assert!(editor.view(c).is_ok());
}

#[test]
fn splits_stay_equal_until_one_is_resized() {
    let (mut editor, _, _) = editor();
    with_room(&mut editor);
    keys(&mut editor, "C-w v C-w v C-w v");
    assert_eq!(sizes(&editor), [(25, 100); 4]);
    keys(&mut editor, "C-w q C-w q 1 0 C-w A-l");
    assert_eq!(sizes(&editor), [(40, 100), (60, 100)]);
    keys(&mut editor, "C-w v");
    assert_eq!(sizes(&editor), [(40, 100), (30, 100), (30, 100)]);
    keys(&mut editor, "C-w q");
    assert_eq!(sizes(&editor), [(40, 100), (60, 100)]);
}

#[test]
fn a_view_moves_to_an_edge_with_its_focus() {
    let (mut editor, a, b, c) = three();
    keys(&mut editor, "C-w H");
    assert_eq!(editor.focused(), c);
    assert_eq!(editor.layout().leaves(), [c, a, b]);
    keys(&mut editor, "C-w J");
    assert_eq!(editor.layout().leaves(), [a, b, c]);
    assert_eq!(sizes(&editor), [(50, 50), (50, 50), (100, 50)]);
    keys(&mut editor, "C-w K");
    assert_eq!(editor.layout().leaves(), [c, a, b]);
    keys(&mut editor, "C-w L");
    assert_eq!(editor.layout().leaves(), [a, b, c]);
    assert_eq!(sizes(&editor)[2].1, 100);
    assert_eq!(editor.focused(), c);
}

#[test]
fn a_split_starts_at_the_same_top() {
    let (mut editor, _, view) = editor();
    assert_eq!(editor.scroll_view_to(view, 3), Ok(true));
    keys(&mut editor, "C-w v");
    assert_ne!(editor.focused(), view);
    assert_eq!(top(&editor, editor.focused()), 3);
}

#[test]
fn dragging_an_edge_says_whether_it_moved() {
    let (mut editor, ..) = three();
    with_room(&mut editor);
    let edges = editor
        .layout()
        .edges(Area::new(0, 0, 100, 100), Gaps::default());
    let edge = edges[0].0;
    assert!(editor.drag_edge(edge, 30));
    assert_eq!(sizes(&editor)[0], (30, 100));
    assert!(!editor.drag_edge(edge, 30));
}

#[test]
fn another_document_in_a_view_keeps_its_width_and_its_turn() {
    let (mut editor, a, b, _) = three();
    keys(&mut editor, "C-w k");
    assert_eq!(editor.focused(), b);
    size(&mut editor, b, 20, 90);
    let other = editor.open_document(Rope::from_str("x\n"), None);
    editor
        .show_document(other)
        .unwrap_or_else(|err| panic!("{err}"));
    let view = editor.focused_view();
    assert_eq!((view.height(), view.width()), (20, 90));
    keys(&mut editor, "C-w h");
    assert_eq!(editor.focused(), a);
    keys(&mut editor, "C-w l");
    assert_eq!(editor.focused(), b);
}

#[test]
fn closing_another_view_keeps_the_preview() {
    let (mut editor, _, a) = editor();
    select_line(&mut editor, a, 2);
    keys(&mut editor, "C-w v");
    let b = editor.focused();
    let before = selection(&editor, b);
    keys(&mut editor, "/ s i x");
    assert_ne!(selection(&editor, b), before);
    assert_eq!(editor.close_view(a), Ok(()));
    keys(&mut editor, "esc");
    assert_eq!(selection(&editor, b), before);
}
