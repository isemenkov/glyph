use std::cmp::Ordering;

use super::rows::first_name;
use super::*;

fn entry(name: &str, kind: EntryKind) -> DirEntry {
    DirEntry {
        name: name.to_owned(),
        kind,
        link: None,
    }
}

#[test]
fn names_sort_with_numbers_as_numbers_and_case_folded() {
    assert_eq!(natural_cmp("a2", "a10"), Ordering::Less);
    assert_eq!(natural_cmp("a10", "a2"), Ordering::Greater);
    assert_eq!(natural_cmp("B", "a"), Ordering::Greater);
    assert_eq!(natural_cmp("a", "B"), Ordering::Less);
    assert_eq!(natural_cmp("a02", "a2"), Ordering::Less);
    assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
    assert_eq!(natural_cmp("x9y", "x10"), Ordering::Less);
    assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
    assert_eq!(natural_cmp("A", "a"), Ordering::Less);
    assert_eq!(natural_cmp("a1", "ab"), Ordering::Less);
    assert_eq!(natural_cmp("ab", "a1"), Ordering::Greater);
}

#[test]
fn directories_come_first() {
    let mut entries = vec![
        entry("b.txt", EntryKind::File),
        entry("src", EntryKind::Dir),
        entry("a10", EntryKind::File),
        entry("A2", EntryKind::Dir),
        entry("a2", EntryKind::File),
        entry("gone", EntryKind::Other),
    ];
    sort_entries(&mut entries);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["A2", "src", "a2", "a10", "b.txt", "gone"]);
}

#[test]
fn first_names_are_under_the_directory() {
    let dir = Path::new("/w");
    assert_eq!(
        first_name(dir, Path::new("/w/src/a.rs")).as_deref(),
        Some("src")
    );
    assert_eq!(
        first_name(dir, Path::new("/w/a.rs")).as_deref(),
        Some("a.rs")
    );
    assert_eq!(first_name(dir, Path::new("/x/a.rs")), None);
    assert_eq!(first_name(dir, Path::new("/w")), None);
}

fn listed(names: &[&str]) -> Editor {
    let mut editor = Editor::with_builtin_commands();
    editor.open_explorer(PathBuf::from("/w"), None);
    let id = opened(&mut editor).id;
    let entries = names
        .iter()
        .map(|name| entry(name, EntryKind::File))
        .collect();
    assert!(editor.explorer_listed_here(id, 1, entries, true));
    editor
}

fn opened(editor: &mut Editor) -> &mut Explorer {
    editor
        .window
        .explorer
        .as_mut()
        .unwrap_or_else(|| panic!("no explorer"))
}

#[test]
fn one_past_the_last_row_is_no_row() {
    let mut editor = listed(&["a", "b"]);
    let explorer = opened(&mut editor);
    assert_eq!(explorer.row_of(1), Some(1));
    assert_eq!(explorer.row_of(2), None);
    explorer.select(1);
    assert_eq!(explorer.selected(), Some(1));
    explorer.select(2);
    assert_eq!(explorer.selected(), Some(1));
}

#[test]
fn answers_for_another_explorer_are_dropped() {
    let mut editor = listed(&["a"]);
    let id = opened(&mut editor).id;
    let other = PickerId(id.0 + 1);
    let ranked = || Ranked {
        total: 7,
        ..Ranked::default()
    };
    opened(&mut editor).generation = 1;
    assert!(!editor.explorer_ranked(other, 1, ranked()));
    assert!(editor.explorer_ranked(id, 1, ranked()));
    assert!(!editor.explorer_list_failed_here(other, 1, "gone"));
    assert_eq!(opened(&mut editor).error(), None);
    assert!(editor.explorer_list_failed_here(id, 1, "gone"));
}

#[test]
fn text_goes_nowhere_without_an_explorer() {
    let mut editor = Editor::with_builtin_commands();
    assert!(!editor.explorer_text("a"));
}

#[test]
fn only_rankings_newer_than_the_shown_up_to_the_last_asked_are_taken() {
    let mut editor = listed(&["a"]);
    let explorer = opened(&mut editor);
    explorer.generation = 3;
    for (generation, taken) in [(4, false), (2, true), (2, false), (1, false), (3, true)] {
        assert_eq!(
            explorer.take_ranking(generation, Ranked::default()),
            taken,
            "{generation}"
        );
    }
}

#[test]
fn a_ranking_not_taken_is_asked_for_again() {
    let mut editor = listed(&["a"]);
    let explorer = opened(&mut editor);
    explorer.mode = ExplorerMode::Filter;
    explorer.filter = Some(LineInput::default());
    explorer.insert("a");
    let wanted = explorer.wanted_ranking();
    assert_eq!(wanted.as_ref().map(|(_, query)| query.as_str()), Some("a"));
    assert_eq!(explorer.wanted_ranking(), None);
    explorer.ask_again();
    assert_eq!(explorer.wanted_ranking(), wanted);
}

#[test]
fn a_placed_explorer_lists_only_what_it_still_waits_for() {
    let lists = |editor: &mut Editor| {
        editor.take_requests();
        editor.list_placed_explorer();
        editor
            .take_requests()
            .iter()
            .filter(|request| matches!(request, Request::File(FileRequest::ListDir { .. })))
            .count()
    };
    assert_eq!(lists(&mut listed(&["a"])), 0);
    let mut waiting = Editor::with_builtin_commands();
    waiting.open_explorer(PathBuf::from("/w"), None);
    assert_eq!(lists(&mut waiting), 1);
}

#[test]
fn text_goes_to_the_filter_or_the_name_typed_and_not_to_the_rows() {
    let mut editor = listed(&["a"]);
    assert!(!editor.explorer_text("b"));
    let explorer = opened(&mut editor);
    explorer.mode = ExplorerMode::Filter;
    explorer.filter = Some(LineInput::default());
    assert!(editor.explorer_text("b"));
    assert!(!editor.explorer_text("\u{7}"));
    assert_eq!(opened(&mut editor).filter(), Some("b"));
    opened(&mut editor).clear_filter();
    assert_eq!(editor.explorer_step(Step::Create), Ok(()));
    assert!(editor.explorer_text("c"));
    let typed = opened(&mut editor)
        .edit_row()
        .map(|edit| edit.text.to_owned());
    assert_eq!(typed.as_deref(), Some("c"));
}
