use std::path::PathBuf;

use proptest::prelude::*;

use super::*;
use crate::git::tree::{ChangeFile, ChangeGroup};
use crate::layout::Axis;

fn files(labels: &[&str]) -> Items {
    labels
        .iter()
        .map(|label| {
            Item::new(
                [Cell::matched(*label)],
                Target::Path(PathBuf::from("/r").join(label)),
            )
        })
        .collect()
}

fn paths() -> PickerKind {
    PickerKind::Files {
        root: PathBuf::from("/r"),
    }
}

fn picker(labels: &[&str]) -> Picker {
    Picker::new(PickerId(1), paths(), files(labels), false)
}

fn key(picker: &mut Picker, text: &str) -> KeyResult {
    let key = Key::parse(text).unwrap_or_else(|err| panic!("{err}"));
    picker.key(key)
}

fn shown(p: &Picker) -> Vec<String> {
    (0..p.len())
        .filter_map(|n| p.row(n))
        .map(|(item, _)| item.label())
        .collect()
}

fn marked(p: &Picker) -> Vec<String> {
    (0..p.items().len())
        .filter(|&n| p.is_marked(n))
        .filter_map(|n| p.items().get(n))
        .map(Item::label)
        .collect()
}

#[test]
fn steps_wrap_and_pages_stop_at_the_ends() {
    let mut p = Picker::new(
        PickerId(1),
        PickerKind::Commands {
            count: None,
            register: None,
        },
        files(&["a", "b", "c", "d", "e"]),
        false,
    );
    p.set_height(2);
    assert_eq!(p.selected(), Some(0));
    key(&mut p, "up");
    assert_eq!((p.selected(), p.scroll()), (Some(4), 3));
    key(&mut p, "tab");
    assert_eq!((p.selected(), p.scroll()), (Some(0), 0));
    key(&mut p, "pagedown");
    key(&mut p, "pagedown");
    assert_eq!((p.selected(), p.scroll()), (Some(4), 3));
    key(&mut p, "pagedown");
    assert_eq!(p.selected(), Some(4));
    key(&mut p, "pageup");
    assert_eq!((p.selected(), p.scroll()), (Some(2), 2));
    key(&mut p, "S-tab");
    key(&mut p, "C-p");
    key(&mut p, "C-n");
    assert_eq!((p.selected(), p.scroll()), (Some(1), 0));
    p.set_height(1);
    assert_eq!(p.scroll(), 1);
    p.set_height(10);
    assert_eq!(p.scroll(), 0);
    assert_eq!(p.marked_count(), 0);
    let mut empty = picker(&[]);
    key(&mut empty, "down");
    key(&mut empty, "pageup");
    key(&mut empty, "tab");
    assert_eq!(empty.selected(), None);
}

#[test]
fn rankings_are_taken_newest_first_and_keep_the_selection() {
    let mut p = picker(&["ab", "b", "abc"]);
    key(&mut p, "down");
    key(&mut p, "down");
    assert_eq!(p.wanted_ranking(), None);
    p.insert("a");
    p.insert("b");
    assert_eq!(p.wanted_ranking(), Some((2, "ab".to_owned())));
    assert_eq!(p.wanted_ranking(), None);
    assert!(p.is_stale());
    let old = rank(p.items(), "a", p.kind(), RANK_CAP);
    let new = rank(p.items(), "ab", p.kind(), RANK_CAP);
    assert!(!p.take_ranking(3, new.clone()));
    assert!(p.take_ranking(2, new));
    assert!(!p.take_ranking(1, old));
    assert!(!p.is_stale());
    assert_eq!(p.matched(), 2);
    assert_eq!(
        p.row(1).map(|(item, _)| item.label()).as_deref(),
        Some("abc")
    );
    assert_eq!(p.selected(), Some(1));
    key(&mut p, "C-u");
    assert_eq!(p.selected(), Some(2));
    assert_eq!(p.len(), 3);
}

#[test]
fn line_keys_edit_the_query() {
    let mut p = picker(&[]);
    p.insert("ab cd");
    for k in [
        "C-w",
        "left",
        "backspace",
        "home",
        "del",
        "C-e",
        "end",
        "right",
        "C-a",
    ] {
        assert_eq!(key(&mut p, k), KeyResult::Done, "{k}");
    }
    assert_eq!((p.query(), p.cursor()), (" ", 0));
    assert_eq!(key(&mut p, "ret"), KeyResult::Action(ActionId::Accept));
    assert_eq!(
        key(&mut p, "C-v"),
        KeyResult::Action(ActionId::Split(Axis::Vertical))
    );
    assert_eq!(
        key(&mut p, "C-s"),
        KeyResult::Action(ActionId::Split(Axis::Horizontal))
    );
    assert_eq!(key(&mut p, "esc"), KeyResult::Close);
    assert_eq!(key(&mut p, "C-c"), KeyResult::Close);
    assert_eq!(key(&mut p, "A-p"), KeyResult::TogglePreview);
    assert_eq!(key(&mut p, "S-down"), KeyResult::PreviewLines(1));
    assert_eq!(key(&mut p, "S-up"), KeyResult::PreviewLines(-1));
    assert_eq!(key(&mut p, "S-pagedown"), KeyResult::PreviewPages(1));
    assert_eq!(key(&mut p, "S-pageup"), KeyResult::PreviewPages(-1));
    assert_eq!(key(&mut p, "C-up"), KeyResult::History(true));
    assert_eq!(key(&mut p, "C-down"), KeyResult::History(false));
    assert_eq!(key(&mut p, "x"), KeyResult::Other);
    assert_eq!(key(&mut p, "A-x"), KeyResult::Other);
    assert_eq!(key(&mut p, "A-d"), KeyResult::Other);
}

#[test]
fn items_arriving_with_a_query_make_the_ranking_stale() {
    let mut p = Picker::new(PickerId(1), paths(), Items::default(), true);
    assert_eq!(p.append(files(&["a"]).iter().cloned().collect(), false), 0);
    assert_eq!(p.wanted_ranking(), None);
    p.insert("a");
    assert_eq!(p.wanted_ranking(), Some((1, "a".to_owned())));
    assert_eq!(p.append(files(&["b"]).iter().cloned().collect(), true), 1);
    assert!(!p.walking());
    assert_eq!(p.wanted_ranking(), Some((2, "a".to_owned())));
    p.append(Vec::new(), true);
    assert_eq!(p.wanted_ranking(), None);
}

#[test]
fn tab_marks_and_moves_and_marks_stay_through_queries() {
    let mut p = picker(&["a", "b", "c"]);
    key(&mut p, "tab");
    assert_eq!((marked(&p), p.selected()), (vec!["a".to_owned()], Some(1)));
    key(&mut p, "S-tab");
    assert_eq!(
        (marked(&p), p.selected()),
        (vec!["a".to_owned(), "b".to_owned()], Some(0))
    );
    key(&mut p, "tab");
    assert_eq!(marked(&p), ["b"]);
    p.insert("c");
    let ranked = rank(p.items(), "c", p.kind(), RANK_CAP);
    assert!(p.take_ranking(1, ranked));
    key(&mut p, "A-a");
    assert_eq!(marked(&p), ["b", "c"]);
    key(&mut p, "A-a");
    assert_eq!(marked(&p), ["b"]);
    key(&mut p, "C-u");
    key(&mut p, "A-a");
    assert_eq!(p.marked_count(), 3);
    key(&mut p, "A-a");
    assert_eq!(p.marked_count(), 0);
}

#[test]
fn the_front_comes_first_and_the_last_last() {
    let mut p = picker(&["a", "b", "c", "d", "e"]);
    p.add_front(3, 2.0);
    p.add_front(1, 5.0);
    p.add_front(4, 2.0);
    p.set_last(0);
    assert_eq!(shown(&p), ["b", "d", "e", "c", "a"]);
    p.add_front(0, 9.0);
    assert_eq!(shown(&p), ["b", "d", "e", "c", "a"]);
    p.set_last(1);
    assert_eq!(shown(&p), ["d", "e", "a", "c", "b"]);
    for n in 0..5 {
        let item = p.item_of(n).unwrap_or(99);
        assert_eq!(p.order.row(item, 5), Some(n), "{n}");
    }
    assert_eq!(p.item_of(5), None);
    p.set_front(vec![2, 2, 5, 9]);
    assert_eq!(shown(&p), ["c", "a", "d", "e", "b"]);
}

#[test]
fn rebuilt_items_keep_marks_and_selection_by_target() {
    let mut p = picker(&["a", "b", "c", "d"]);
    key(&mut p, "tab");
    key(&mut p, "down");
    key(&mut p, "tab");
    key(&mut p, "tab");
    assert_eq!(p.selected(), Some(0));
    key(&mut p, "down");
    key(&mut p, "down");
    key(&mut p, "down");
    p.replace_items(files(&["d", "a", "x"]));
    assert_eq!(marked(&p), ["d", "a"]);
    assert_eq!(p.selected_item().map(Item::label).as_deref(), Some("d"));
    p.replace_items(files(&["y"]));
    assert_eq!((p.marked_count(), p.selected()), (0, Some(0)));
}

#[test]
fn a_resumed_file_list_is_replaced_by_the_first_chunk() {
    let mut p = Picker::new(PickerId(1), paths(), files(&["a", "b", "c"]), true);
    p.replace_on_next_chunk();
    let c = Target::Path(PathBuf::from("/r/c"));
    let a = Target::Path(PathBuf::from("/r/a"));
    p.restore(
        Some(c),
        vec![a.clone(), Target::Path(PathBuf::from("/r/gone"))],
    );
    assert_eq!(p.selected(), Some(2));
    assert_eq!(marked(&p), ["a"]);
    p.append(files(&["b"]).iter().cloned().collect(), false);
    assert_eq!(shown(&p), ["b"]);
    assert_eq!(p.marked_count(), 0);
    p.append(files(&["c", "a"]).iter().cloned().collect(), true);
    assert_eq!(shown(&p), ["b", "c", "a"]);
    assert_eq!(marked(&p), ["a"]);
    assert_eq!(p.selected(), Some(1));
}

#[test]
fn moving_before_the_item_arrives_keeps_the_move() {
    let mut p = Picker::new(PickerId(1), paths(), Items::default(), true);
    p.restore(Some(Target::Path(PathBuf::from("/r/c"))), Vec::new());
    p.append(files(&["a", "b"]).iter().cloned().collect(), false);
    key(&mut p, "down");
    p.append(files(&["c"]).iter().cloned().collect(), true);
    assert_eq!(p.selected(), Some(1));
}

#[test]
fn history_steps_through_queries_with_the_typed_prefix() {
    let history: VecDeque<String> = ["main", "lib", "mod"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let mut p = picker(&[]);
    p.insert("m");
    p.browse(&history, true);
    assert_eq!(p.query(), "mod");
    p.browse(&history, true);
    assert_eq!(p.query(), "main");
    p.browse(&history, true);
    assert_eq!(p.query(), "main");
    p.browse(&history, false);
    assert_eq!(p.query(), "mod");
    p.browse(&history, false);
    assert_eq!(p.query(), "m");
    p.browse(&history, true);
    key(&mut p, "backspace");
    assert_eq!(p.query(), "mo");
    p.browse(&history, true);
    assert_eq!(p.query(), "mod");
}

#[test]
fn preview_scroll_belongs_to_the_selected_item() {
    let mut p = picker(&["a", "b"]);
    p.set_preview_scroll(4);
    assert_eq!(p.preview_scroll(), 4);
    key(&mut p, "down");
    assert_eq!(p.preview_scroll(), 0);
    key(&mut p, "up");
    assert_eq!(p.preview_scroll(), 4);
}

#[test]
fn clicks_select_and_the_wheel_scrolls() {
    let mut p = picker(&["a", "b", "c", "d", "e"]);
    p.set_height(2);
    p.select(3);
    assert_eq!((p.selected(), p.scroll()), (Some(3), 2));
    for past in [5, 9] {
        p.select(past);
        assert_eq!(p.selected(), Some(3));
    }
    p.scroll_by(-5);
    assert_eq!((p.selected(), p.scroll()), (Some(1), 0));
    p.scroll_by(10);
    assert_eq!((p.selected(), p.scroll()), (Some(3), 3));
}

fn op() -> impl Strategy<Value = u8> {
    0u8..9
}

proptest! {
    #[test]
    fn marks_and_selection_stay_on_items_that_exist(ops in prop::collection::vec(op(), 0..40)) {
        let names = ["a", "ab", "b", "bc", "c"];
        let mut p = picker(&names);
        p.set_height(2);
        let mut kept = names.len();
        for op in ops {
            match op {
                0 => { key(&mut p, "tab"); }
                1 => { key(&mut p, "S-tab"); }
                2 => { key(&mut p, "A-a"); }
                3 => { key(&mut p, "down"); }
                4 => p.insert("b"),
                5 => { key(&mut p, "C-u"); }
                6 => {
                    let query = p.query().to_owned();
                    let ranked = rank(p.items(), &query, p.kind(), RANK_CAP);
                    let generation = p.generation;
                    p.take_ranking(generation, ranked);
                }
                7 => {
                    kept = kept.saturating_sub(1).max(1);
                    p.replace_items(files(&names[..kept]));
                }
                _ => p.replace_items(files(&names)),
            }
            prop_assert!(p.marked.iter().all(|&n| n < p.items().len()));
            prop_assert!(p.selected().is_some() || p.is_empty());
            prop_assert!(p.scroll() <= p.len().saturating_sub(1));
        }
    }
}

fn grep_kind() -> PickerKind {
    PickerKind::Grep {
        root: PathBuf::from("/r"),
        options: GrepOptions::default(),
        frozen: None,
    }
}

#[test]
fn a_live_picker_shows_its_rows_in_order_and_ranks_none() {
    let mut p = Picker::new(PickerId(1), grep_kind(), Items::default(), false);
    p.insert("zz");
    let search = p.search_text("zz");
    assert!(p.walking());
    p.append(files(&["b", "a", "c"]).iter().cloned().collect(), false);
    assert_eq!(shown(&p), ["b", "a", "c"]);
    assert_eq!(p.wanted_ranking(), None);
    key(&mut p, "tab");
    assert_eq!((p.selected(), p.marked_count()), (Some(1), 1));
    key(&mut p, "tab");
    key(&mut p, "tab");
    assert_eq!((p.selected(), p.marked_count()), (Some(0), 3));
    assert_eq!(p.search(), search);
    p.stop_search();
    assert!(!p.walking());
    assert!(p.search() > search);
}

#[test]
fn backspace_at_the_start_drops_the_prefix() {
    let mut p = picker(&["a"]);
    p.set_prefix(Some(Prefix::Grep));
    p.insert("x");
    assert_eq!(key(&mut p, "backspace"), KeyResult::Done);
    assert_eq!(key(&mut p, "backspace"), KeyResult::DropPrefix);
    p.set_prefix(None);
    assert_eq!(key(&mut p, "backspace"), KeyResult::Done);
}

#[test]
fn grep_keys_toggle_options_and_freeze() {
    let mut p = Picker::new(PickerId(1), grep_kind(), Items::default(), false);
    assert_eq!(key(&mut p, "A-r"), KeyResult::Grep(GrepKey::Regex));
    assert_eq!(key(&mut p, "A-c"), KeyResult::Grep(GrepKey::Case));
    assert_eq!(key(&mut p, "A-w"), KeyResult::Grep(GrepKey::Word));
    assert_eq!(key(&mut p, "A-f"), KeyResult::Grep(GrepKey::Freeze));
    p.set_kind(PickerKind::Grep {
        root: PathBuf::from("/r"),
        options: GrepOptions::default(),
        frozen: Some("x".to_owned()),
    });
    assert_eq!(key(&mut p, "A-r"), KeyResult::Other);
    assert_eq!(key(&mut p, "A-f"), KeyResult::Grep(GrepKey::Freeze));
    let mut files = picker(&["a"]);
    assert_eq!(key(&mut files, "A-f"), KeyResult::Other);
}

#[test]
fn an_id_shows_as_its_number() {
    assert_eq!(PickerId(27).to_string(), "27");
}

#[test]
fn symbol_pickers_opened_by_a_prefix_are_titled() {
    let titled = |kind, prefix| {
        let mut p = Picker::new(PickerId(1), kind, Items::default(), false);
        assert_eq!(p.title(), None);
        p.set_prefix(Some(prefix));
        p.title()
            .unwrap_or_default()
            .into_iter()
            .map(|part| part.text)
            .collect::<Vec<_>>()
    };
    let document = DocumentId(1);
    assert_eq!(
        titled(PickerKind::Symbols { document }, Prefix::Outline),
        ["Outline"]
    );
    assert_eq!(
        titled(
            PickerKind::WorkspaceSymbols { document },
            Prefix::WorkspaceSymbols
        ),
        ["Workspace symbols"]
    );
}

#[test]
fn widths_are_those_of_the_widest_cells() {
    let item = |path: &str| {
        Item::new(
            [Cell::matched("r"), Cell::matched(path)],
            Target::Path(PathBuf::from(path)),
        )
    };
    let items = [item("abc"), item("abcde"), item("a")];
    let p = Picker::new(PickerId(1), paths(), items.into_iter().collect(), false);
    assert_eq!(p.widths(), [1, 5]);
}

#[test]
fn an_item_moved_last_takes_its_score_along() {
    let mut p = picker(&["a", "b", "c", "d", "e"]);
    p.add_front(3, 2.0);
    p.add_front(1, 5.0);
    p.set_last(1);
    p.add_front(0, 3.0);
    assert_eq!(shown(&p), ["a", "d", "c", "e", "b"]);
}

#[test]
fn a_new_kind_or_new_rows_are_ranked_again() {
    let mut p = picker(&["a", "b"]);
    p.insert("a");
    assert_eq!(p.wanted_ranking(), Some((1, "a".to_owned())));
    p.set_kind(paths());
    assert_eq!(p.wanted_ranking(), Some((2, "a".to_owned())));
    p.replace_on_next_chunk();
    p.append(Vec::new(), true);
    assert_eq!(p.wanted_ranking(), Some((3, "a".to_owned())));
}

#[test]
fn marks_to_restore_wait_for_the_chunk_that_has_them() {
    let mut p = Picker::new(PickerId(1), paths(), Items::default(), true);
    p.restore(None, vec![Target::Path(PathBuf::from("/r/b"))]);
    p.append(files(&["a"]).iter().cloned().collect(), false);
    assert_eq!(p.marked_count(), 0);
    p.append(files(&["b"]).iter().cloned().collect(), true);
    assert_eq!(marked(&p), ["b"]);
}

#[test]
fn a_query_set_has_its_caret_where_asked() {
    let mut p = picker(&["a"]);
    for cursor in 0..=3 {
        p.set_query("abc", cursor);
        assert_eq!((p.query(), p.cursor()), ("abc", cursor));
    }
}

#[test]
fn walking_can_start_again() {
    let mut p = picker(&["a"]);
    assert!(!p.walking());
    p.start_walking();
    assert!(p.walking());
    p.stop_walking();
    assert!(!p.walking());
}

/// The header of `Changes`, the folder `src` with `b.rs`, then `a.rs`.
fn changes() -> Picker {
    let file = |path: &str| ChangeFile {
        group: ChangeGroup::Changes,
        path: PathBuf::from(path),
        letter: "M".to_owned(),
        old: None,
    };
    let tree = ChangeTree::new(PathBuf::from("/r"), BTreeSet::new());
    let kind = PickerKind::GitStatus {
        root: PathBuf::from("/r"),
    };
    let mut p = Picker::with_changes(PickerId(1), kind, tree);
    p.change_changes(|tree| {
        tree.set_files(&[file("a.rs"), file("src/b.rs")]);
        None
    });
    p.set_height(10);
    p
}

#[test]
fn a_mark_folded_away_and_restored_counts_once() {
    let mut p = changes();
    p.select(2);
    key(&mut p, "tab");
    let marks = p.marked_targets();
    assert_eq!(marks.len(), 1);
    p.select(2);
    key(&mut p, "A-h");
    assert_eq!((p.len(), p.marked_count()), (3, 1));
    p.restore(None, marks.clone());
    assert_eq!(p.marked_count(), 1);
    key(&mut p, "A-l");
    assert_eq!((p.len(), p.marked_targets()), (4, marks));
}

/// What a key does: its result, the query and caret, the row selected and
/// the rows marked.
type Did = (KeyResult, &'static str, usize, usize, usize);

/// The query `ab cde` with the caret before `e`, the third row selected.
const START: (&str, usize, usize, usize) = ("ab cde", 5, 2, 0);

const fn tells(result: KeyResult) -> Did {
    (result, START.0, START.1, START.2, START.3)
}

const fn edits(query: &'static str, cursor: usize) -> Did {
    (KeyResult::Done, query, cursor, START.2, START.3)
}

const fn moves(row: usize, marked: usize) -> Did {
    (KeyResult::Done, START.0, START.1, row, marked)
}

/// The keys of every picker.
const KEYS: &[(&str, Did)] = &[
    ("esc", tells(KeyResult::Close)),
    ("C-c", tells(KeyResult::Close)),
    ("ret", tells(KeyResult::Action(ActionId::Accept))),
    ("A-p", tells(KeyResult::TogglePreview)),
    ("S-up", tells(KeyResult::PreviewLines(-1))),
    ("S-down", tells(KeyResult::PreviewLines(1))),
    ("S-pageup", tells(KeyResult::PreviewPages(-1))),
    ("S-pagedown", tells(KeyResult::PreviewPages(1))),
    ("C-up", tells(KeyResult::History(true))),
    ("C-down", tells(KeyResult::History(false))),
    ("tab", moves(3, 1)),
    ("S-tab", moves(1, 1)),
    ("A-a", moves(2, 5)),
    ("down", moves(3, 0)),
    ("C-n", moves(3, 0)),
    ("up", moves(1, 0)),
    ("C-p", moves(1, 0)),
    ("pagedown", moves(4, 0)),
    ("pageup", moves(0, 0)),
    ("backspace", edits("ab ce", 4)),
    ("del", edits("ab cd", 5)),
    ("left", edits("ab cde", 4)),
    ("right", edits("ab cde", 6)),
    ("home", edits("ab cde", 0)),
    ("C-a", edits("ab cde", 0)),
    ("end", edits("ab cde", 6)),
    ("C-e", edits("ab cde", 6)),
    ("C-u", edits("e", 0)),
    ("C-w", edits("ab e", 3)),
];

const FILES_KEYS: &[(&str, Did)] = &[
    (
        "C-v",
        tells(KeyResult::Action(ActionId::Split(Axis::Vertical))),
    ),
    (
        "C-s",
        tells(KeyResult::Action(ActionId::Split(Axis::Horizontal))),
    ),
];

const FROZEN_KEYS: &[(&str, Did)] = &[
    (
        "C-v",
        tells(KeyResult::Action(ActionId::Split(Axis::Vertical))),
    ),
    (
        "C-s",
        tells(KeyResult::Action(ActionId::Split(Axis::Horizontal))),
    ),
    ("C-q", tells(KeyResult::Action(ActionId::SendToList))),
    ("A-R", tells(KeyResult::Action(ActionId::Replace))),
    ("A-J", tells(KeyResult::File(true))),
    ("A-K", tells(KeyResult::File(false))),
    ("A-f", tells(KeyResult::Grep(GrepKey::Freeze))),
];

const OPTION_KEYS: &[(&str, Did)] = &[
    ("A-r", tells(KeyResult::Grep(GrepKey::Regex))),
    ("A-c", tells(KeyResult::Grep(GrepKey::Case))),
    ("A-w", tells(KeyResult::Grep(GrepKey::Word))),
];

/// Presses every key with and without each modifier: `tables` say what
/// each does, and one in none of them is not the picker's.
fn takes_only(kind: &PickerKind, tables: &[&[(&str, Did)]]) {
    let named = [
        "esc",
        "ret",
        "tab",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "backspace",
        "del",
    ];
    let chars = [
        "a", "c", "e", "f", "h", "j", "k", "l", "n", "p", "q", "r", "s", "u", "v", "w", "H", "J",
        "K", "L", "R",
    ];
    let pressed = named
        .iter()
        .flat_map(|key| ["", "C-", "A-", "S-"].map(|mods| format!("{mods}{key}")))
        .chain(
            chars
                .iter()
                .flat_map(|key| ["", "C-", "A-"].map(|mods| format!("{mods}{key}"))),
        );
    let mut seen = 0;
    for text in pressed {
        let mut p = Picker::new(
            PickerId(1),
            kind.clone(),
            files(&["a", "b", "c", "d", "e"]),
            false,
        );
        p.set_height(2);
        p.set_query("ab cde", 5);
        p.select(2);
        let wanted = tables
            .iter()
            .flat_map(|table| table.iter())
            .find(|(key, _)| *key == text)
            .map(|(_, did)| *did);
        seen += usize::from(wanted.is_some());
        let result = key(&mut p, &text);
        assert_eq!(
            (
                result,
                p.query(),
                p.cursor(),
                p.selected().unwrap_or(99),
                p.marked_count()
            ),
            wanted.unwrap_or_else(|| tells(KeyResult::Other)),
            "{text}"
        );
    }
    assert_eq!(seen, tables.iter().map(|table| table.len()).sum::<usize>());
}

#[test]
fn keys_take_their_modifier_only() {
    takes_only(&paths(), &[KEYS, FILES_KEYS]);
}

#[test]
fn grep_keys_take_their_modifier_only_and_frozen_grep_no_option() {
    takes_only(&grep_kind(), &[KEYS, FROZEN_KEYS, OPTION_KEYS]);
    let frozen = PickerKind::Grep {
        root: PathBuf::from("/r"),
        options: GrepOptions::default(),
        frozen: Some("x".to_owned()),
    };
    takes_only(&frozen, &[KEYS, FROZEN_KEYS]);
}

#[test]
fn group_and_file_keys_need_alt() {
    let mut p = changes();
    let start = p.selected();
    for text in ["j", "k", "J", "K", "C-j", "C-k"] {
        assert_eq!(key(&mut p, text), KeyResult::Other, "{text}");
        assert_eq!(p.selected(), start, "{text}");
    }
    for (text, row) in [("A-J", 2), ("A-J", 3), ("A-K", 2), ("A-j", 0), ("A-k", 0)] {
        assert_eq!(key(&mut p, text), KeyResult::Done, "{text}");
        assert_eq!(p.selected(), Some(row), "{text}");
    }
}

#[test]
fn only_a_file_picker_without_a_root_takes_one() {
    let files = |root: &str| {
        let kind = PickerKind::Files {
            root: PathBuf::from(root),
        };
        Picker::new(PickerId(1), kind, Items::default(), true)
    };
    for (root, taken, kept) in [("", true, "/new"), ("/r", false, "/r")] {
        let mut p = files(root);
        assert_eq!(p.set_files_root(Path::new("/new")), taken, "{root:?}");
        assert_eq!(p.kind(), files(kept).kind());
    }
}

#[test]
fn the_height_is_the_one_set() {
    let mut p = picker(&["a"]);
    p.set_height(7);
    assert_eq!(p.height(), 7);
}

#[test]
fn marks_that_never_came_are_forgotten_when_the_items_are_done() {
    let mut p = Picker::new(PickerId(1), paths(), Items::default(), true);
    p.restore(None, vec![Target::Path(PathBuf::from("/r/b"))]);
    p.append(files(&["a"]).iter().cloned().collect(), true);
    p.append(files(&["b"]).iter().cloned().collect(), true);
    assert_eq!(p.marked_count(), 0);
}

#[test]
fn items_in_a_new_order_are_ranked_again() {
    let mut p = picker(&["a", "ab"]);
    p.insert("a");
    assert_eq!(p.wanted_ranking(), Some((1, "a".to_owned())));
    p.reorder_items(files(&["ab", "a"]));
    assert_eq!(p.wanted_ranking(), Some((2, "a".to_owned())));
}

/// The header of `Changes`, then the folders `a` and `b`, a file `x` in
/// each, with the query `x`: only the files are no context rows.
fn two_matches() -> Picker {
    let file = |path: &str| ChangeFile {
        group: ChangeGroup::Changes,
        path: PathBuf::from(path),
        letter: "M".to_owned(),
        old: None,
    };
    let mut p = changes();
    p.change_changes(|tree| {
        tree.set_files(&[file("a/x"), file("b/x")]);
        None
    });
    p.insert("x");
    let context: Vec<bool> = (0..p.len()).map(|n| p.is_context(n)).collect();
    assert_eq!(context, [true, true, false, true, false]);
    p
}

#[test]
fn a_step_up_onto_a_context_row_goes_on_to_the_row_above_it() {
    let mut p = two_matches();
    p.select(4);
    key(&mut p, "up");
    assert_eq!(p.selected(), Some(2));
    key(&mut p, "up");
    assert_eq!(p.selected(), Some(4));
}

#[test]
fn scrolling_onto_a_context_row_goes_on_the_way_it_scrolls() {
    let mut p = two_matches();
    p.set_height(3);
    p.select(4);
    p.scroll_by(-1);
    assert_eq!((p.selected(), p.scroll()), (Some(2), 1));
    p.scroll_by(1);
    assert_eq!((p.selected(), p.scroll()), (Some(4), 2));
}
