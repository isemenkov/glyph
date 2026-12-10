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
