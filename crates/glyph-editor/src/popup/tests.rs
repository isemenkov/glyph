use glyph_core::{Edit, Rope, Selection};

use super::*;
use crate::explorer::EntryKind;

fn changes(len: usize, edits: Vec<Edit>) -> ChangeSet {
    ChangeSet::from_edits(len, edits).unwrap_or_else(|err| panic!("{err}"))
}

#[test]
fn edits_inside_the_word_are_typing() {
    assert!(edits_within(&changes(10, vec![Edit::insert(5, "x")]), 3, 5));
    assert!(edits_within(&changes(10, vec![Edit::delete(4, 5)]), 3, 5));
    assert!(edits_within(&changes(10, vec![Edit::insert(3, "x")]), 3, 3));
    assert!(!edits_within(&changes(10, vec![Edit::delete(2, 3)]), 3, 5));
    assert!(!edits_within(&changes(10, vec![Edit::delete(2, 4)]), 3, 5));
    assert!(!edits_within(
        &changes(10, vec![Edit::insert(8, "x")]),
        3,
        5
    ));
    assert!(edits_within(
        &changes(10, vec![Edit::insert(5, "x"), Edit::insert(8, "x")]),
        3,
        5
    ));
    assert!(!edits_within(&changes(10, vec![Edit::delete(4, 7)]), 3, 5));
}

#[test]
fn an_edit_across_an_edge_is_not_typing_and_one_past_it_is_ignored() {
    let inside = |edits: Vec<Edit>| edits_within(&changes(10, edits), 3, 5);
    assert!(inside(vec![Edit::insert(4, "x"), Edit::delete(5, 7)]));
    assert!(inside(vec![Edit::delete(1, 3), Edit::insert(4, "x")]));
    assert!(!inside(vec![Edit::insert(3, "x"), Edit::delete(4, 7)]));
    assert!(!inside(vec![Edit::delete(1, 4), Edit::insert(5, "x")]));
}

#[test]
fn only_the_numbers_waited_for_are_asked() {
    let (editor, _) = inserting("a\n", 1);
    assert!(!editor.popups().asked(0));
    assert!(!editor.popups().asked(1));
}

/// `text` in insert mode at `cursor` of `/w/a.rs`, completed by a server
/// and by paths.
pub(super) fn inserting(text: &str, cursor: usize) -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let doc = editor.open_document(Rope::from_str(text), Some(PathBuf::from("/w/a.rs")));
    let features = ServerFeatures {
        completion: Some(vec![".".to_owned()]),
        ..ServerFeatures::default()
    };
    let ready = editor
        .show_document(doc)
        .and_then(|()| editor.sync(doc, PositionEncoding::Utf16))
        .and_then(|()| editor.set_server_features(doc, features));
    assert!(ready.is_ok(), "{ready:?}");
    editor.set_completion_settings(CompletionSettings {
        paths: true,
        ..CompletionSettings::default()
    });
    editor.set_popup_size(40, 6);
    move_to(&mut editor, cursor);
    editor.set_mode(Mode::Insert);
    (editor, doc)
}

pub(super) fn move_to(editor: &mut Editor, cursor: usize) {
    let view = editor.focused();
    let moved = editor.set_selection(view, Selection::point(cursor));
    assert!(moved.is_ok(), "{moved:?}");
}

pub(super) fn file(name: &str) -> DirEntry {
    DirEntry {
        name: name.to_owned(),
        kind: EntryKind::File,
        link: None,
    }
}

/// The number of the listing asked for.
pub(super) fn path_seq(editor: &Editor) -> u64 {
    editor
        .window
        .popups
        .path_ask
        .as_ref()
        .map_or_else(|| panic!("no listing asked"), |ask| ask.seq)
}

#[test]
fn an_incomplete_list_asked_again_keeps_its_start_and_whether_it_was_asked_for() {
    let now = Instant::now();
    for invoked in [true, false] {
        let trigger = if invoked {
            CompletionTrigger::Invoked
        } else {
            CompletionTrigger::Character(".".to_owned())
        };
        let (mut editor, doc) = inserting("x.ab\n", 4);
        editor.ask_completion(trigger);
        let seq = editor.window.popups.asking.as_ref().map(|ask| ask.seq);
        let item = CompletionItem {
            label: "abc".to_owned(),
            ..CompletionItem::default()
        };
        assert!(editor.completion_result(doc, seq.unwrap_or(0), true, vec![item], now));
        let again = |editor: &mut Editor| {
            editor.ask_completion(CompletionTrigger::Incomplete);
            let asking = editor.window.popups.asking.as_ref();
            asking.map(|ask| (ask.start, ask.invoked))
        };
        if let Some(menu) = &mut editor.window.popups.menu {
            menu.start = 3;
        }
        assert_eq!(again(&mut editor), Some((3, invoked)), "with a menu");
        editor.window.popups.menu = None;
        assert_eq!(again(&mut editor), Some((3, invoked)), "with an ask alone");
    }
}

#[test]
fn another_ask_forgets_how_the_one_before_was_asked() {
    let (mut editor, _) = inserting("x.\n", 2);
    editor.ask_completion(CompletionTrigger::Invoked);
    editor.ask_completion(CompletionTrigger::Character(".".to_owned()));
    let asking = editor.window.popups.asking.as_ref();
    assert_eq!(asking.map(|ask| ask.invoked), Some(false));
}

#[test]
fn a_listing_that_comes_off_its_path_is_not_kept() {
    let now = Instant::now();
    let (mut editor, _) = inserting("./ word\n", 2);
    editor.ask_completion(CompletionTrigger::Invoked);
    let seq = path_seq(&editor);
    move_to(&mut editor, 7);
    assert!(editor.path_dir_result(seq, vec![file("b.rs")], now));
    assert!(editor.window.popups.listing.is_none());
    assert!(editor.popups().menu().is_none());
}

#[test]
fn a_deletion_moves_where_the_next_edit_is() {
    let deletions = |second: (usize, usize)| {
        changes(
            10,
            vec![Edit::delete(4, 5), Edit::delete(second.0, second.1)],
        )
    };
    assert!(!edits_within(&deletions((6, 8)), 3, 7));
    assert!(edits_within(&deletions((6, 7)), 3, 7));
}

#[test]
fn a_new_ask_starts_at_the_word_and_by_its_own_trigger() {
    let now = Instant::now();
    for menu_open in [true, false] {
        let (mut editor, doc) = inserting("x.ab\n", 4);
        editor.ask_completion(CompletionTrigger::Invoked);
        let seq = editor.window.popups.asking.as_ref().map(|ask| ask.seq);
        let item = CompletionItem {
            label: "abc".to_owned(),
            ..CompletionItem::default()
        };
        assert!(editor.completion_result(doc, seq.unwrap_or(0), true, vec![item], now));
        editor.ask_completion(CompletionTrigger::Incomplete);
        if let Some(menu) = &mut editor.window.popups.menu {
            menu.start = 3;
        }
        if let Some(asking) = &mut editor.window.popups.asking {
            asking.start = 3;
        }
        if !menu_open {
            editor.window.popups.menu = None;
        }
        editor.ask_completion(CompletionTrigger::Character(".".to_owned()));
        let asking = editor.window.popups.asking.as_ref();
        assert_eq!(
            asking.map(|ask| (ask.start, ask.invoked)),
            Some((2, false)),
            "a menu open: {menu_open}"
        );
    }
}

#[test]
fn details_for_another_request_list_or_document_are_refused() {
    let now = Instant::now();
    let (mut editor, doc) = inserting("ab\n", 2);
    let other = editor.open_document(Rope::from_str("ab\n"), None);
    editor.ask_completion(CompletionTrigger::Invoked);
    let list = editor.window.popups.asking.as_ref().map(|ask| ask.seq);
    let list = list.unwrap_or(0);
    let item = CompletionItem {
        label: "abc".to_owned(),
        ..CompletionItem::default()
    };
    assert!(editor.completion_result(doc, list, false, vec![item], now));
    editor.ask_resolve();
    let resolving = editor.window.popups.resolving;
    let (seq, _, _) = resolving.unwrap_or_else(|| panic!("not asked"));
    let answer = |editor: &mut Editor, document: DocumentId, seq: u64| {
        editor.resolve_result_here(document, seq, Some("fn()".to_owned()), None)
    };
    assert!(!answer(&mut editor, doc, seq + 1));
    assert!(!answer(&mut editor, other, seq));
    editor.window.popups.resolving = Some((seq, list + 1, 0));
    assert!(!answer(&mut editor, doc, seq));
    editor.window.popups.resolving = resolving;
    assert!(answer(&mut editor, doc, seq));
}
