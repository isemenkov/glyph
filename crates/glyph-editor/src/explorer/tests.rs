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
