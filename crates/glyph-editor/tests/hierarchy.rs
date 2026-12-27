use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_config::{KeymapFile, keymap};
use glyph_core::position::Encoding;
use glyph_core::{Rope, Selection};
use glyph_editor::{
    DocumentId, Editor, HierarchyItem, HierarchyKind, HierarchyRow, HierarchyView, Invocation,
    Keymap, Location, LspRequest, Mode, PickerKind, Request, ServerFeatures, ServerId,
};

use crate::common::keys;

const TEXT: &str = "fn a() {}\nfn b() { a(); a(); }\nfn c() { b(); }\n";

fn served(features: ServerFeatures) -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let keymap = Keymap::resolve(
        &keymap::defaults(),
        &KeymapFile::default(),
        editor.registry(),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    editor.set_keymap(keymap);
    let doc = editor.open_document(Rope::from_str(TEXT), Some(PathBuf::from("/w/a.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .sync(doc, Encoding::Utf16)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_server_features(doc, features)
        .unwrap_or_else(|err| panic!("{err}"));
    at(&mut editor, 3);
    editor.take_requests();
    (editor, doc)
}

fn both() -> ServerFeatures {
    ServerFeatures {
        call_hierarchy: true,
        type_hierarchy: true,
        ..ServerFeatures::default()
    }
}

fn at(editor: &mut Editor, pos: usize) {
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(pos, pos + 1))
        .unwrap_or_else(|err| panic!("{err}"));
}

fn row(name: &str, line: usize, column: usize, calls: usize) -> HierarchyRow {
    let start = Rope::from_str(TEXT).line_to_char(line) + column;
    HierarchyRow {
        name: name.to_owned(),
        kind: 12,
        deprecated: false,
        detail: None,
        location: Location {
            path: PathBuf::from("/w/a.rs"),
            document: None,
            range: Some((start, start + 1)),
            line,
            column,
            text: None,
        },
        calls,
        item: HierarchyItem {
            server: ServerId(1),
            raw: Arc::from(name),
        },
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Roots(HierarchyKind),
    Level(HierarchyView, String),
}

/// The hierarchy requests taken now.
fn sent(editor: &mut Editor) -> Vec<(u64, Asked)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Lsp(LspRequest::PrepareHierarchy { seq, kind, .. }) => {
                Some((seq, Asked::Roots(kind)))
            }
            Request::Lsp(LspRequest::HierarchyLevel {
                seq, view, item, ..
            }) => Some((seq, Asked::Level(view, item.raw.to_string()))),
            _ => None,
        })
        .collect()
}

fn level(editor: &mut Editor, view: HierarchyView, name: &str) -> u64 {
    let sent = sent(editor);
    let [(seq, asked)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(*asked, Asked::Level(view, name.to_owned()));
    *seq
}

fn answer(editor: &mut Editor, seq: u64, rows: Vec<HierarchyRow>) {
    assert!(editor.hierarchy_result(seq, Ok(rows), Instant::now()));
}

/// The incoming calls of `a` with `b` under it.
fn opened() -> Editor {
    let (mut editor, _) = served(both());
    keys(&mut editor, "space C");
    let asked = sent(&mut editor);
    let [(seq, Asked::Roots(HierarchyKind::Calls))] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    answer(&mut editor, *seq, vec![row("a", 0, 3, 0)]);
    let seq = level(&mut editor, HierarchyView::Incoming, "a");
    assert_eq!(rows(&editor), ["*▸ fn a a.rs:1"]);
    answer(&mut editor, seq, vec![row("b", 1, 9, 2)]);
    editor
}

fn rows(editor: &Editor) -> Vec<String> {
    let Some(picker) = editor.picker() else {
        return Vec::new();
    };
    (0..picker.len())
        .filter_map(|n| {
            let (item, _) = picker.row(n)?;
            let mark = if picker.selected() == Some(n) {
                "*"
            } else {
                ""
            };
            let cells: Vec<_> = item.cells.iter().map(|cell| cell.sketch()).collect();
            let lead = cells[..5].concat();
            let rest: Vec<&str> = cells[5..]
                .iter()
                .map(|cell| cell.trim())
                .filter(|cell| !cell.is_empty())
                .collect();
            let place = rest.join(" ");
            let place = place
                .rsplit_once('/')
                .map_or(place.as_str(), |(_, file)| file);
            Some(format!("{mark}{} {place}", lead.trim_end()))
        })
        .collect()
}

fn primary(editor: &Editor) -> usize {
    editor.focused_view().selection().primary().from()
}

#[test]
fn the_calls_into_a_symbol_load_one_level_at_a_time() {
    let mut editor = opened();
    assert_eq!(rows(&editor).len(), 2, "{:?}", rows(&editor));
    assert!(rows(&editor)[0].starts_with("*▾ fn a"));
    assert!(rows(&editor)[1].contains("▸ fn b"), "{:?}", rows(&editor));
    assert_eq!(sent(&mut editor), []);
    keys(&mut editor, "down A-l");
    let seq = level(&mut editor, HierarchyView::Incoming, "b");
    keys(&mut editor, "A-l A-L");
    assert_eq!(sent(&mut editor), []);
    answer(
        &mut editor,
        seq,
        vec![row("c", 2, 9, 1), row("b", 1, 14, 1)],
    );
    assert_eq!(rows(&editor).len(), 4);
    assert!(!editor.hierarchy_result(seq, Ok(Vec::new()), Instant::now()));
    keys(&mut editor, "A-h");
    assert_eq!(rows(&editor).len(), 2);
    keys(&mut editor, "A-l");
    assert_eq!(rows(&editor).len(), 4);
    assert_eq!(sent(&mut editor), []);
}

#[test]
fn several_calls_of_one_caller_are_counted() {
    let editor = opened();
    let item = editor.picker().and_then(|picker| picker.row(1));
    let count = item.map(|(item, _)| item.cells[6].text.to_string());
    assert_eq!(count.as_deref(), Some("×2"));
}

#[test]
fn ret_goes_to_the_call_and_pushes_a_jump() {
    let mut editor = opened();
    keys(&mut editor, "down ret");
    assert!(editor.picker().is_none());
    assert_eq!(primary(&editor), 19);
    keys(&mut editor, "C-o");
    assert_eq!(primary(&editor), 3);
}

#[test]
fn a_o_starts_again_from_the_root_the_other_way() {
    let mut editor = opened();
    keys(&mut editor, "A-o");
    assert_eq!(rows(&editor).len(), 1);
    assert_eq!(
        editor.picker().map(|picker| picker.kind().clone()),
        Some(PickerKind::Hierarchy {
            view: HierarchyView::Outgoing
        })
    );
    let seq = level(&mut editor, HierarchyView::Outgoing, "a");
    keys(&mut editor, "A-o");
    let back = level(&mut editor, HierarchyView::Incoming, "a");
    assert!(!editor.hierarchy_result(seq, Ok(vec![row("x", 0, 0, 1)]), Instant::now()));
    answer(&mut editor, back, Vec::new());
    assert_eq!(rows(&editor).len(), 1);
    assert_eq!(editor.message(), Some("no incoming calls"));
}

#[test]
fn types_open_with_supertypes_and_switch_to_subtypes() {
    let (mut editor, _) = served(both());
    keys(&mut editor, "space T");
    let asked = sent(&mut editor);
    let [(seq, Asked::Roots(HierarchyKind::Types))] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    answer(&mut editor, *seq, vec![row("a", 0, 3, 0)]);
    level(&mut editor, HierarchyView::Supertypes, "a");
    keys(&mut editor, "A-o");
    level(&mut editor, HierarchyView::Subtypes, "a");
}

#[test]
fn a_query_matches_the_rows_loaded_and_loads_none() {
    let mut editor = opened();
    keys(&mut editor, "b");
    assert_eq!(
        editor
            .picker()
            .map(|picker| (picker.matched(), picker.total())),
        Some((1, 2))
    );
    let names: Vec<(String, bool)> = (0..2)
        .filter_map(|n| editor.picker()?.row(n))
        .map(|(item, _)| (item.cells[3].text.to_string(), item.cells[3].matched))
        .collect();
    assert_eq!(names, [("a".to_owned(), false), ("b".to_owned(), true)]);
    keys(&mut editor, "A-l");
    assert_eq!(sent(&mut editor), []);
    keys(&mut editor, "backspace @ n o p e");
    assert_eq!(editor.picker().and_then(|p| p.unknown_kind()), Some("nope"));
}

#[test]
fn a_failed_level_can_be_asked_again() {
    let mut editor = opened();
    keys(&mut editor, "down A-l");
    let seq = level(&mut editor, HierarchyView::Incoming, "b");
    assert!(editor.hierarchy_result(seq, Err("it broke".to_owned().into()), Instant::now()));
    assert_eq!(rows(&editor).len(), 2);
    keys(&mut editor, "A-l");
    level(&mut editor, HierarchyView::Incoming, "b");
}

#[test]
fn resume_opens_the_rows_loaded_before() {
    let mut editor = opened();
    keys(&mut editor, "down A-l");
    level(&mut editor, HierarchyView::Incoming, "b");
    keys(&mut editor, "esc");
    keys(&mut editor, "space .");
    assert_eq!(rows(&editor).len(), 2);
    assert!(rows(&editor)[1].starts_with('*'), "{:?}", rows(&editor));
    assert_eq!(sent(&mut editor), []);
    keys(&mut editor, "A-l");
    level(&mut editor, HierarchyView::Incoming, "b");
}

#[test]
fn a_server_without_hierarchies_says_so() {
    let (mut editor, _) = served(ServerFeatures::default());
    keys(&mut editor, "space C");
    assert_eq!(
        editor.message(),
        Some("the language server has no call hierarchy")
    );
    keys(&mut editor, "space T");
    assert_eq!(
        editor.message(),
        Some("the language server has no type hierarchy")
    );
    assert_eq!(sent(&mut editor), []);
}

#[test]
fn no_symbol_at_the_cursor_or_a_moved_cursor_opens_nothing() {
    let (mut editor, _) = served(both());
    keys(&mut editor, "space C");
    let seq = sent(&mut editor)[0].0;
    answer(&mut editor, seq, Vec::new());
    assert_eq!(editor.message(), Some("no call hierarchy here"));
    keys(&mut editor, "space C");
    let seq = sent(&mut editor)[0].0;
    at(&mut editor, 0);
    assert!(!editor.hierarchy_result(seq, Ok(vec![row("a", 0, 3, 0)]), Instant::now()));
    assert!(editor.picker().is_none());
    editor.set_mode(Mode::Insert);
    editor
        .run("call_hierarchy", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(sent(&mut editor), []);
}

#[test]
fn every_view_has_its_title() {
    let titles = [
        HierarchyView::Incoming,
        HierarchyView::Outgoing,
        HierarchyView::Supertypes,
        HierarchyView::Subtypes,
    ]
    .map(HierarchyView::title);
    assert_eq!(
        titles,
        ["Incoming calls", "Outgoing calls", "Supertypes", "Subtypes"]
    );
}

#[test]
fn every_root_is_loaded_and_the_spinner_stops_with_the_last() {
    let (mut editor, _) = served(both());
    keys(&mut editor, "space C");
    let seq = sent(&mut editor)[0].0;
    answer(&mut editor, seq, vec![row("a", 0, 3, 0), row("b", 1, 3, 0)]);
    let asked = sent(&mut editor);
    let [(first, Asked::Level(_, a)), (second, Asked::Level(_, b))] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((a.as_str(), b.as_str()), ("a", "b"));
    let walking = |editor: &Editor| editor.picker().map(glyph_editor::Picker::walking);
    let selected = |editor: &Editor| editor.picker().and_then(glyph_editor::Picker::selected);
    assert_eq!(walking(&editor), Some(true));
    keys(&mut editor, "down");
    assert_eq!(selected(&editor), Some(1));
    let calls = vec![row("b", 1, 9, 1), row("c", 2, 9, 1)];
    answer(&mut editor, *first, calls);
    assert_eq!(selected(&editor), Some(3), "the row selected moved down");
    assert_eq!(walking(&editor), Some(true));
    answer(&mut editor, *second, vec![row("c", 2, 9, 1)]);
    assert_eq!(walking(&editor), Some(false));
    let count = editor.picker().and_then(|picker| picker.row(1));
    let count = count.map(|(item, _)| item.cells[6].text.to_string());
    assert_eq!(count.as_deref(), Some(""), "one call is not counted");
}

#[test]
fn a_late_answer_after_the_cursor_moved_opens_nothing_and_says_so() {
    let (mut editor, _) = served(both());
    keys(&mut editor, "space C");
    let seq = sent(&mut editor)[0].0;
    at(&mut editor, 0);
    let late = Instant::now() + Duration::from_secs(1);
    assert!(editor.hierarchy_result(seq, Ok(vec![row("a", 0, 3, 0)]), late));
    assert!(editor.picker().is_none());
    assert_eq!(
        editor.message(),
        Some("the call hierarchy came after the cursor moved")
    );
}
