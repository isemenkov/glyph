use super::*;

fn changes(len: usize, edits: Vec<glyph_core::Edit>) -> ChangeSet {
    ChangeSet::from_edits(len, edits).unwrap_or_else(|err| panic!("{err}"))
}

#[test]
fn edits_inside_the_word_are_typing() {
    use glyph_core::Edit;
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
