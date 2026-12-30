use glyph_core::Edit;
use std::hash::{DefaultHasher, Hash, Hasher};

use proptest::prelude::*;

use super::*;
use crate::git::{GitState, ObjectId, Side};

/// The same id for the same text, as git's.
fn oid_of(text: &str) -> ObjectId {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    ObjectId::parse(&format!("{:040x}", hasher.finish())).unwrap_or_else(|| panic!("bad id"))
}

fn oid() -> ObjectId {
    oid_of("")
}

fn side(text: &str) -> Side {
    Side {
        oid: oid_of(text),
        text: Some(Rope::from_str(text)),
    }
}

fn base(head: Option<&str>, index: Option<&str>) -> Base {
    Base {
        head: head.map(side),
        index: index.map(side),
    }
}

fn compute(head: Option<&str>, index: Option<&str>, text: &str) -> Changes {
    Changes::compute(&base(head, index), &Rope::from_str(text), 0)
        .unwrap_or_else(|| panic!("no changes"))
}

fn stages(changes: &Changes) -> Vec<(HunkKind, Stage)> {
    changes
        .hunks
        .iter()
        .map(|hunk| (hunk.kind, hunk.stage))
        .collect()
}

const HEAD: &str = "a\nb\nc\nd\ne\nf\n";

#[test]
fn all_staged_all_unstaged_and_partly() {
    let text = "a\nB\nc\nd\nE\nf\n";
    let staged = compute(Some(HEAD), Some(text), text);
    assert_eq!(
        stages(&staged),
        [
            (HunkKind::Changed, Stage::Staged),
            (HunkKind::Changed, Stage::Staged)
        ]
    );
    assert_eq!(staged.unstaged.len(), 0);
    let unstaged = compute(Some(HEAD), Some(HEAD), text);
    assert_eq!(
        stages(&unstaged),
        [
            (HunkKind::Changed, Stage::Unstaged),
            (HunkKind::Changed, Stage::Unstaged)
        ]
    );
    assert_eq!(unstaged.unstaged.len(), 2);
    let other_blob = Base {
        head: Some(side(HEAD)),
        index: Some(Side {
            oid: oid(),
            text: Some(Rope::from_str(HEAD)),
        }),
    };
    assert_eq!(
        Changes::compute(&other_blob, &Rope::from_str(text), 0),
        Some(unstaged)
    );
    let one = compute(Some(HEAD), Some("a\nB\nc\nd\ne\nf\n"), text);
    assert_eq!(
        stages(&one),
        [
            (HunkKind::Changed, Stage::Staged),
            (HunkKind::Changed, Stage::Unstaged)
        ]
    );
}

#[test]
fn hunks_in_lines_take_deletions_on_both_boundaries() {
    let changes = compute(Some(HEAD), Some(HEAD), "x\na\nB\nc\ne\nf\n");
    let currents = |lines: Range<usize>| -> Vec<(usize, usize)> {
        changes
            .hunks_in(lines)
            .iter()
            .map(|hunk| (hunk.current.start, hunk.current.end))
            .collect()
    };
    assert_eq!(currents(0..6), [(0, 1), (2, 3), (4, 4)]);
    assert_eq!(currents(1..2), []);
    assert_eq!(currents(1..3), [(2, 3)]);
    assert_eq!(currents(3..4), [(4, 4)]);
    assert_eq!(currents(4..5), [(4, 4)]);
    assert_eq!(currents(5..6), []);
    assert_eq!(currents(0..1), [(0, 1)]);
    assert_eq!(currents(1..1), []);
}

#[test]
fn half_a_hunk_staged_is_partly() {
    let text = "a\nB\nC\nd\ne\nf\n";
    let changes = compute(Some(HEAD), Some("a\nB\nc\nd\ne\nf\n"), text);
    assert_eq!(stages(&changes), [(HunkKind::Changed, Stage::Partly)]);
    assert_eq!(changes.hunks[0].current, 1..3);
    let other = compute(Some(HEAD), Some("a\nX\nc\nd\ne\nf\n"), "a\nY\nc\nd\ne\nf\n");
    assert_eq!(stages(&other), [(HunkKind::Changed, Stage::Partly)]);
}

#[test]
fn an_edit_the_diffs_align_differently_keeps_its_stage() {
    let changes = compute(
        Some("a\na\nb\na\nc\n"),
        Some("a\na\nb\na\n"),
        "b\na\nb\nb\na\n",
    );
    assert_eq!(
        stages(&changes),
        [
            (HunkKind::Changed, Stage::Unstaged),
            (HunkKind::Added, Stage::Unstaged),
            (HunkKind::Deleted, Stage::Staged)
        ]
    );
}

#[test]
fn deletions_and_additions() {
    let text = "a\nc\nd\ne\nf\n";
    let staged = compute(Some(HEAD), Some(text), text);
    assert_eq!(stages(&staged), [(HunkKind::Deleted, Stage::Staged)]);
    assert_eq!(
        (
            staged.hunks[0].base.clone(),
            staged.hunks[0].current.clone()
        ),
        (1..2, 1..1)
    );
    let unstaged = compute(Some(HEAD), Some(HEAD), text);
    assert_eq!(stages(&unstaged), [(HunkKind::Deleted, Stage::Unstaged)]);
    let added = compute(Some(HEAD), Some(HEAD), "a\nb\nc\nx\nd\ne\nf\n");
    assert_eq!(stages(&added), [(HunkKind::Added, Stage::Unstaged)]);
    assert_eq!(added.hunks[0].current, 3..4);
}

#[test]
fn a_new_file_in_the_index_is_one_added_hunk() {
    let staged = compute(None, Some("a\nb\n"), "a\nb\n");
    assert_eq!(stages(&staged), [(HunkKind::Added, Stage::Staged)]);
    assert_eq!(staged.hunks[0].current, 0..2);
    let partly = compute(None, Some("a\nb\n"), "a\nb\nc\n");
    assert_eq!(stages(&partly), [(HunkKind::Added, Stage::Partly)]);
    assert_eq!(compute(None, Some(""), "").hunks.len(), 0);
}

#[test]
fn a_new_file_staged_then_edited_has_its_edits_against_the_index() {
    let changes = compute(None, Some("a\nb\nc\n"), "a\nB\nc\nx\n");
    assert_eq!(stages(&changes), [(HunkKind::Added, Stage::Partly)]);
    assert_eq!(
        spans(&changes.unstaged),
        [
            (1..2, 1..2, HunkKind::Changed),
            (3..3, 3..4, HunkKind::Added)
        ]
    );
    assert!(
        changes
            .unstaged
            .iter()
            .all(|hunk| hunk.stage == Stage::Unstaged)
    );
    assert!(changes.unstaged[0].words.is_some());
    assert_eq!(changes.shown(ChangesBase::Index), changes.unstaged);
    assert_eq!(changes.shown(ChangesBase::Head), changes.hunks);
    assert_eq!(
        spans(changes.shown_in(ChangesBase::Index, 3..4)),
        [(3..3, 3..4, HunkKind::Added)]
    );
}

#[test]
fn with_the_index_at_head_the_hunks_against_it_are_the_hunks() {
    let changes = compute(Some(HEAD), Some(HEAD), "a\nB\nc\nd\nf\n");
    assert_eq!(changes.unstaged, changes.hunks);
}

fn mapped_unstaged(index: &str, text: &str, (from, to, insert): (usize, usize, &str)) -> Vec<Hunk> {
    let mut changes = compute(Some(HEAD), Some(index), text);
    assert_ne!(changes.unstaged, changes.hunks);
    let (before, after, set) = edited(text, from, to, insert);
    changes.map(&set, &before, &after);
    changes.unstaged
}

#[test]
fn an_edit_inside_a_hunk_against_the_index_keeps_it_without_words() {
    let index = "a\nb\nc\nd\ne\nF\n";
    let text = "a\nb\nc\nD\ne\nF\n";
    assert!(
        compute(Some(HEAD), Some(index), text).unstaged[0]
            .words
            .is_some()
    );
    let hunks = mapped_unstaged(index, text, (6, 7, "DD"));
    assert_eq!(spans(&hunks), [(3..4, 3..4, HunkKind::Changed)]);
    assert_eq!(hunks[0].words, None);
}

#[test]
fn an_edit_joining_two_hunks_against_the_index_makes_one() {
    let index = "a\nb\nc\nd\ne\nF\n";
    let text = "a\nB\nc\nD\ne\nF\n";
    assert_eq!(
        spans(&mapped_unstaged(index, text, (4, 5, "C"))),
        [(1..4, 1..4, HunkKind::Changed)]
    );
}

#[test]
fn a_conflict_is_all_unstaged() {
    let changes = compute(Some(HEAD), None, "a\nB\nc\nd\ne\nf\n");
    assert_eq!(stages(&changes), [(HunkKind::Changed, Stage::Unstaged)]);
    assert_eq!(changes.unstaged.len(), 0);
}

#[test]
fn a_side_that_is_not_text_gives_none() {
    let binary = Some(Side {
        oid: oid(),
        text: None,
    });
    let text = Rope::from_str("a\n");
    let head_binary = Base {
        head: binary.clone(),
        index: Some(side("a\n")),
    };
    assert!(Changes::compute(&head_binary, &text, 0).is_none());
    let index_binary = Base {
        head: None,
        index: binary,
    };
    assert!(Changes::compute(&index_binary, &text, 0).is_none());
    let only_head = Base {
        head: Some(side("a\n")),
        index: Some(Side {
            oid: oid(),
            text: None,
        }),
    };
    assert!(Changes::compute(&only_head, &text, 0).is_some());
}

fn edited(text: &str, from: usize, to: usize, insert: &str) -> (Rope, Rope, ChangeSet) {
    let before = Rope::from_str(text);
    let changes = ChangeSet::from_edits(
        before.len_chars(),
        vec![Edit::replace(from, to, insert.to_owned())],
    )
    .unwrap_or_else(|err| panic!("{err}"));
    let mut after = before.clone();
    changes
        .apply(&mut after)
        .unwrap_or_else(|err| panic!("{err}"));
    (before, after, changes)
}

fn mapped(head: &str, text: &str, from: usize, to: usize, insert: &str) -> Vec<Hunk> {
    let mut changes = compute(Some(head), Some(head), text);
    let (before, after, set) = edited(text, from, to, insert);
    changes.map(&set, &before, &after);
    changes.hunks
}

fn spans(hunks: &[Hunk]) -> Vec<(Range<usize>, Range<usize>, HunkKind)> {
    hunks
        .iter()
        .map(|hunk| (hunk.base.clone(), hunk.current.clone(), hunk.kind))
        .collect()
}

#[test]
fn lines_inserted_or_removed_before_a_hunk_shift_it_and_next_to_it_join_it() {
    let text = "a\nb\nc\nD\ne\nf\n";
    assert_eq!(
        spans(&mapped(HEAD, text, 0, 0, "x\ny\n")),
        [
            (0..0, 0..2, HunkKind::Added),
            (3..4, 5..6, HunkKind::Changed)
        ]
    );
    assert_eq!(
        spans(&mapped(HEAD, text, 2, 4, "")),
        [
            (1..2, 1..1, HunkKind::Deleted),
            (3..4, 2..3, HunkKind::Changed)
        ]
    );
    let next = mapped(HEAD, text, 8, 8, "z");
    assert_eq!(spans(&next), [(3..5, 3..5, HunkKind::Changed)]);
    assert_eq!(next[0].stage, Stage::Unstaged);
    assert_eq!(
        spans(&mapped(HEAD, text, 12, 12, "z")),
        [
            (3..4, 3..4, HunkKind::Changed),
            (6..6, 6..7, HunkKind::Added)
        ]
    );
}

#[test]
fn an_edit_inside_a_hunk_keeps_it_and_one_after_leaves_it() {
    let text = "a\nb\nc\nD\ne\nf\n";
    assert_eq!(
        spans(&mapped(HEAD, text, 6, 7, "DD")),
        [(3..4, 3..4, HunkKind::Changed)]
    );
    assert_eq!(
        spans(&mapped(HEAD, text, 10, 11, "F")),
        [
            (3..4, 3..4, HunkKind::Changed),
            (5..6, 5..6, HunkKind::Changed)
        ]
    );
    let added = mapped(HEAD, "a\nb\nc\nx\nd\ne\nf\n", 6, 7, "xy");
    assert_eq!(spans(&added), [(3..3, 3..4, HunkKind::Added)]);
}

#[test]
fn an_edit_joining_two_hunks_makes_one() {
    let text = "a\nB\nc\nD\ne\nf\n";
    assert_eq!(
        spans(&mapped(HEAD, text, 4, 5, "C")),
        [(1..4, 1..4, HunkKind::Changed)]
    );
    assert_eq!(
        spans(&mapped(HEAD, text, 2, 6, "")),
        [(1..4, 1..2, HunkKind::Changed)]
    );
}

fn git_lines(text: &Rope) -> Vec<String> {
    text.lines()
        .take(diff::line_count(text.slice(..)))
        .map(|line| line.to_string())
        .collect()
}

proptest! {
    #[test]
    fn lines_outside_the_mapped_hunks_are_the_base(
        head in proptest::collection::vec("[ab]{0,2}", 0..12),
        text in proptest::collection::vec("[ab]{0,2}", 0..12),
        edits in proptest::collection::vec((0usize..40, 0usize..8, "[ab\\n]{0,6}"), 1..4),
    ) {
        let head = head.iter().map(|line| line.clone() + "\n").collect::<String>();
        let mut text = text.iter().map(|line| line.clone() + "\n").collect::<String>();
        let mut changes = compute(Some(&head), Some(&head), &text);
        for (from, len, insert) in edits {
            let chars = text.chars().count();
            let from = from.min(chars);
            let to = (from + len).min(chars);
            let (before, after, set) = edited(&text, from, to, &insert);
            changes.map(&set, &before, &after);
            text = after.to_string();
        }
        let head_lines = git_lines(&Rope::from_str(&head));
        let text_lines = git_lines(&Rope::from_str(&text));
        let mut rebuilt = Vec::new();
        let (mut at, mut end) = (0, 0);
        for hunk in &changes.hunks {
            prop_assert!(hunk.base.start >= at && hunk.current.start >= end);
            prop_assert!(hunk.base.end <= head_lines.len());
            prop_assert!(hunk.current.end <= text_lines.len());
            rebuilt.extend_from_slice(&head_lines[at..hunk.base.start]);
            rebuilt.extend_from_slice(&text_lines[hunk.current.clone()]);
            at = hunk.base.end;
            end = hunk.current.end;
        }
        rebuilt.extend_from_slice(&head_lines[at.min(head_lines.len())..]);
        prop_assert_eq!(rebuilt, text_lines);
    }
}

#[test]
fn changed_words_of_a_line_are_found_apart() {
    let changes = compute(Some("one b two\n"), Some("one b two\n"), "1 b 2\n");
    let words = changes.hunks[0]
        .words
        .as_deref()
        .unwrap_or_else(|| panic!("no words"));
    assert_eq!(words.old, [[0..3, 6..9]]);
    assert_eq!(words.new, [[0..1, 4..5]]);
}

#[test]
fn edits_on_one_line_are_one_and_on_neighbouring_lines_two() {
    let before = Rope::from_str("ab\ncd\nef\n");
    let lines = |edits: Vec<Edit>| -> Vec<(Range<usize>, Range<usize>)> {
        let changes =
            ChangeSet::from_edits(before.len_chars(), edits).unwrap_or_else(|err| panic!("{err}"));
        let mut after = before.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        line_edits(&changes, &before, &after)
            .into_iter()
            .map(|edit| (edit.old, edit.new))
            .collect()
    };
    assert_eq!(
        lines(vec![Edit::replace(0, 1, "x"), Edit::replace(3, 4, "y")]),
        [(0..1, 0..1), (1..2, 1..2)]
    );
    assert_eq!(
        lines(vec![Edit::replace(0, 1, "x"), Edit::insert(2, "y\nz")]),
        [(0..1, 0..2)]
    );
}

#[test]
fn a_revert_overlapping_an_earlier_one_is_dropped() {
    let reverted = |ranges: [Range<usize>; 2]| -> Vec<(usize, usize)> {
        let hunks = ranges.map(|current| Hunk::new(0..1, current, Stage::Unstaged));
        let changes = Changes {
            hunks: Vec::new(),
            unstaged: Vec::new(),
            staged: Vec::new(),
            version: 0,
        };
        reverts(&changes, &base(Some(HEAD), None), 6, &hunks.each_ref())
            .into_iter()
            .map(|revert| (revert.current.start, revert.current.end))
            .collect()
    };
    assert_eq!(reverted([1..2, 2..3]), [(1, 2), (2, 3)], "touching");
    assert_eq!(reverted([1..4, 2..3]), [(1, 4)], "overlapping");
    assert_eq!(reverted([2..2, 2..3]), [(2, 2)], "an empty one first");
    assert_eq!(reverted([2..2, 2..2]), [(2, 2)], "both empty");
}

fn git_of(editor: &mut Editor, document: DocumentId) -> &mut GitState {
    &mut editor
        .documents
        .get_mut(&document)
        .unwrap_or_else(|| panic!("no document"))
        .git
}

/// A Rust file with its text at `HEAD` as its base.
fn rust_file() -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let path = std::path::PathBuf::from("/r/a.rs");
    let document = editor.open_document(Rope::from_str("fn b() {}\n"), Some(path));
    let git = git_of(&mut editor, document);
    git.compared.base = Some(base(Some("fn a() {}\n"), None));
    git.compared.generation = 1;
    (editor, document)
}

fn rust_tree() -> Tree {
    glyph_syntax::parse(Grammar::Rust, &Rope::from_str("fn a() {}\n"), None)
        .unwrap_or_else(|| panic!("no tree"))
}

#[test]
fn the_syntax_serial_of_a_base_rises_with_every_change() {
    let (mut editor, document) = rust_file();
    let serial = |editor: &Editor| editor.documents[&document].git.old[0].serial;
    assert_eq!(serial(&editor), 0);
    editor.queue_base_parse(document, ChangesBase::Head);
    assert_eq!(serial(&editor), 1, "asked");
    assert!(editor.base_parse_result(document, ChangesBase::Head, 1, Grammar::Rust, rust_tree()));
    assert_eq!(serial(&editor), 2, "a tree came");
    git_of(&mut editor, document).compared.base = None;
    editor.queue_base_parse(document, ChangesBase::Head);
    assert_eq!(serial(&editor), 3, "dropped");
}

#[test]
fn a_base_tree_of_an_older_base_or_another_language_is_refused() {
    let (mut editor, document) = rust_file();
    editor.queue_base_parse(document, ChangesBase::Head);
    let mut answer = |generation, grammar, now| {
        git_of(&mut editor, document).compared.generation = now;
        editor.base_parse_result(
            document,
            ChangesBase::Head,
            generation,
            grammar,
            rust_tree(),
        )
    };
    assert!(!answer(1, Grammar::Rust, 2), "the base changed since");
    assert!(!answer(2, Grammar::Rust, 2), "not asked for");
    assert!(!answer(1, Grammar::Toml, 1), "another language");
    assert!(answer(1, Grammar::Rust, 1));
}

#[test]
fn a_base_is_parsed_again_after_its_text_or_its_language_changed() {
    let (mut editor, document) = rust_file();
    let mut asked = |generation, grammar| {
        if let Some(doc) = editor.documents.get_mut(&document) {
            doc.set_grammar(Some(grammar));
            doc.git.compared.generation = generation;
        }
        editor.requests.clear();
        editor.queue_base_parse(document, ChangesBase::Head);
        editor.requests.len()
    };
    assert_eq!(asked(1, Grammar::Rust), 1);
    assert_eq!(asked(1, Grammar::Rust), 0, "asked already");
    assert_eq!(asked(2, Grammar::Rust), 1, "another text");
    assert_eq!(asked(2, Grammar::Toml), 1, "another language");
}
