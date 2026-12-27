use glyph_core::diff;
use proptest::prelude::*;

use super::*;
use crate::git::diff::Changes;
use crate::git::{Base, ObjectId, Repo, Side};
use crate::lsp::inlays::{Affinity, Inlay, InlayContent, InlaySource, Inlays};
use crate::rows::Wrap;
use crate::wrap::{Measure, WrapCache};

/// `(line, count)` rows of another source than the diff.
fn map(others: &[Filler], fillers: &[Filler]) -> Arc<RowMap> {
    Arc::new(
        RowMap::default()
            .with(BlockSource::Test, filler_blocks(others), 1)
            .with(BlockSource::DiffSplit, filler_blocks(fillers), 2),
    )
}

fn hunks(base: &Rope, text: &Rope) -> Vec<Hunk> {
    diff::lines(base, text)
        .into_iter()
        .map(|hunk| Hunk::new(hunk.base, hunk.current, Stage::Unstaged))
        .collect()
}

struct Sides {
    base: Rope,
    text: Rope,
    hunks: Vec<Hunk>,
    others: Vec<Filler>,
    measure: Measure,
    caches: [WrapCache; 2],
    /// The base's and the current text's.
    inlays: [Inlays; 2],
    cells: Option<u16>,
}

impl Sides {
    fn new(base: &str, text: &str, others: &[Filler], cells: Option<u16>) -> Self {
        let (base, text) = (Rope::from_str(base), Rope::from_str(text));
        Self {
            hunks: hunks(&base, &text),
            base,
            text,
            others: others.to_vec(),
            measure: Measure::cells(10.0, 4),
            caches: <[WrapCache; 2]>::default(),
            inlays: <[Inlays; 2]>::default(),
            cells,
        }
    }

    fn wrap(&self, n: usize) -> Option<Wrap<'_>> {
        self.cells.map(|cells| Wrap {
            measure: &self.measure,
            generation: 1,
            width: f32::from(cells) * 10.0 + 1.0,
            cache: &self.caches[n],
            inlays: &self.inlays[n],
        })
    }

    fn rows<'a>(&'a self, maps: &'a [Arc<RowMap>; 2]) -> [ViewRows<'a>; 2] {
        [
            ViewRows::new(&maps[0], self.base.slice(..), self.wrap(0)),
            ViewRows::new(&maps[1], self.text.slice(..), self.wrap(1)),
        ]
    }

    fn fillers(&self) -> (Vec<Filler>, Vec<Filler>) {
        let maps = [map(&[], &[]), map(&self.others, &[])];
        let [base, current] = self.rows(&maps);
        let mut uneven: Vec<usize> = self.others.iter().map(|&(line, _)| line).collect();
        uneven.sort_unstable();
        uneven.dedup();
        fillers(&self.hunks, &base, &current, &uneven)
    }
}

fn placed(base: &str, text: &str) -> (Vec<Filler>, Vec<Filler>) {
    Sides::new(base, text, &[], None).fillers()
}

#[test]
fn the_shorter_side_of_a_hunk_gets_the_missing_rows_after_it() {
    let head = "a\nb\nc\nd\n";
    assert_eq!(placed(head, head), (vec![], vec![]));
    assert_eq!(placed(head, "a\nx\ny\nb\nc\nd\n"), (vec![(1, 2)], vec![]));
    assert_eq!(placed(head, "a\nd\n"), (vec![], vec![(1, 2)]));
    assert_eq!(placed(head, "a\nB\nc\nd\n"), (vec![], vec![]));
    assert_eq!(placed(head, "a\nB\nX\nY\nc\nd\n"), (vec![(2, 2)], vec![]));
    assert_eq!(placed("", "a\nb\n"), (vec![(0, 2)], vec![]));
    assert_eq!(placed("a\nb\n", ""), (vec![], vec![(0, 2)]));
}

#[test]
fn rows_of_other_sources_are_matched_beside_them() {
    let sides = Sides::new("a\nb\nc\n", "a\nb\nc\n", &[(1, 2), (3, 1)], None);
    assert_eq!(sides.fillers(), (vec![(1, 2), (3, 1)], vec![]));
    let sides = Sides::new("a\nb\nc\n", "a\nb\nc\n", &[(1, 2), (2, 1)], None);
    assert_eq!(sides.fillers(), (vec![(1, 2), (2, 1)], vec![]));
}

#[test]
fn rows_above_a_changed_base_line_are_matched_beside_them() {
    let sides = Sides::new("a\nb\nc\n", "a\nB\nc\n", &[], None);
    let maps = [map(&[(1, 2)], &[]), map(&[], &[])];
    let [base, current] = sides.rows(&maps);
    assert_eq!(
        fillers(&sides.hunks, &base, &current, &[]),
        (vec![], vec![(1, 2)])
    );
}

#[test]
fn between_hunks_only_lines_both_sides_have_are_paired() {
    let mut sides = Sides::new("a\nb\nc\n", "a\nb\nc\nd\ne\n", &[(2, 1)], None);
    sides.hunks = vec![
        Hunk::new(0..1, 0..1, Stage::Unstaged),
        Hunk::new(2..3, 4..5, Stage::Unstaged),
    ];
    assert_eq!(sides.fillers(), (vec![], vec![]));
    let mut sides = Sides::new("a\nb\nc\nd\ne\n", "a\nb\nc\n", &[(2, 1)], None);
    sides.hunks = vec![
        Hunk::new(0..1, 0..1, Stage::Unstaged),
        Hunk::new(4..5, 2..3, Stage::Unstaged),
    ];
    assert_eq!(sides.fillers(), (vec![(4, 1)], vec![]));
}

#[test]
fn a_wrapped_line_beside_a_short_one_gets_its_rows_back() {
    let sides = Sides::new("a\nb\nc\n", "a\nbbb bbb bbb\nc\n", &[], Some(5));
    assert_eq!(sides.fillers(), (vec![(2, 2)], vec![]));
}

#[test]
fn a_line_only_its_inlay_wraps_gets_its_rows_back_before_the_next_pair() {
    let base = "a\naa\nbb\ncc\nb\n";
    let text = "x\ny\naa\nbb\ncc\nc\n";
    for (line, after) in [(2, 2), (3, 3), (4, 4)] {
        let mut sides = Sides::new(base, text, &[], Some(5));
        let pos = sides.text.line_to_char(line);
        let len = sides.text.len_chars();
        sides.inlays[1].set(InlaySource::Test, vec![hint(pos)], len);
        let maps = [map(&[], &[]), map(&[], &[])];
        let [base, current] = sides.rows(&maps);
        assert_eq!((base.parts(line - 1), current.parts(line)), (1, 2));
        assert_eq!(
            fillers(&sides.hunks, &base, &current, &[line]),
            (vec![(1, 1), (after, 1)], vec![]),
            "line {line}"
        );
    }
}

fn hint(pos: usize) -> Inlay {
    Inlay {
        pos,
        affinity: Affinity::Before,
        content: InlayContent::Text {
            text: "hint ".to_owned(),
            role: Role::Text,
        },
    }
}

#[test]
fn the_edit_between_two_texts_is_the_part_that_differs() {
    for (old, new) in [
        ("abc", "abc"),
        ("abc", "axc"),
        ("aa", "aaa"),
        ("aaa", "aa"),
        ("", "é"),
        ("é", ""),
    ] {
        let mut rope = Rope::from_str(old);
        let changes = replacement(&rope, &Rope::from_str(new)).unwrap_or_else(|| panic!("{old}"));
        changes
            .apply(&mut rope)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(rope, new, "{old:?} to {new:?}");
    }
}

#[test]
fn a_base_changed_in_one_place_is_edited_only_there() {
    let changes = replacement(&Rope::from_str("abcd"), &Rope::from_str("abxd"));
    let only = ChangeSet::from_edits(4, [Edit::replace(2, 3, "x")]);
    assert_eq!(changes, only.ok());
}

fn side(text: &str, digit: char) -> Side {
    let hex: String = std::iter::repeat_n(digit, 40).collect();
    Side {
        oid: ObjectId::parse(&hex).unwrap_or_else(|| panic!("{hex}")),
        text: Some(Rope::from_str(text)),
    }
}

/// `text` in the focused view, diffed against `head` and an index of
/// other text.
fn diffed(head: &str, text: &str) -> (Editor, ViewId) {
    let mut editor = Editor::with_builtin_commands();
    let path = std::path::PathBuf::from("/r/a.rs");
    let document = editor.open_document(Rope::from_str(text), Some(path.clone()));
    let view = editor
        .open_view(document)
        .unwrap_or_else(|err| panic!("{err}"));
    let repo = Repo {
        root: "/r".into(),
        git_dir: "/r/.git".into(),
        common_dir: "/r/.git".into(),
    };
    assert!(editor.set_git_repo(document, &path, Some(repo)));
    let base = Base {
        head: Some(side(head, '1')),
        index: Some(side("index\n", '2')),
    };
    assert!(editor.set_git_base(document, 1, Some(base.clone())));
    let doc = &editor.documents[&document];
    let (version, generation) = (doc.version, doc.git_base_generation());
    let changes = Changes::compute(&base, &doc.rope, version);
    assert!(editor.set_git_changes(document, version, generation, changes));
    (editor, view)
}

/// The base view of the only pair.
fn base_view(editor: &Editor) -> ViewId {
    let [pair] = editor.git.splits.pairs.as_slice() else {
        panic!("{:?}", editor.git.splits.pairs);
    };
    pair.base_view
}

#[test]
fn a_split_wanted_again_stays_and_one_on_the_other_base_replaces_it() {
    let (mut editor, view) = diffed("a\n", "b\n");
    editor.want_diff_split(view, ChangesBase::Head);
    assert_eq!(editor.diff_split_of(view), Some((view, ChangesBase::Head)));
    assert_eq!(editor.views[&view].changes_base(), None);
    let first = base_view(&editor);
    editor.want_diff_split(view, ChangesBase::Head);
    assert_eq!(base_view(&editor), first);
    editor.want_diff_split(view, ChangesBase::Index);
    assert_eq!(editor.diff_split_of(view), Some((view, ChangesBase::Index)));
    assert_ne!(base_view(&editor), first);
}

#[test]
fn a_wanted_split_without_room_shows_the_changes_in_the_text() {
    let (mut editor, view) = diffed("a\n", "b\n");
    assert_eq!(editor.set_view_size(view, 20, 12), Ok(()));
    editor.want_diff_split(view, ChangesBase::Index);
    assert_eq!(editor.diff_split_of(view), None);
    assert_eq!(editor.views[&view].changes_base(), Some(ChangesBase::Index));
}

#[test]
fn a_split_wanted_for_a_document_gone_from_its_view_or_a_paired_view_does_not_open() {
    let (mut editor, view) = diffed("a\n", "b\n");
    let document = editor.views[&view].document;
    let want = |editor: &mut Editor| {
        let splits = &mut editor.git.splits;
        splits.wanted.insert(view, (document, ChangesBase::Index));
        editor.settle_diff_splits();
    };
    let other = editor.open_document(Rope::from_str("c\n"), None);
    assert_eq!(editor.show_document(other), Ok(()));
    want(&mut editor);
    assert_eq!(editor.git.splits.pairs.len(), 0);
    assert!(editor.views[&view].changes_shown.is_empty());
    assert_eq!(editor.show_document(document), Ok(()));
    editor.want_diff_split(view, ChangesBase::Head);
    let first = base_view(&editor);
    want(&mut editor);
    assert_eq!(base_view(&editor), first);
}

#[test]
fn leaving_the_project_drops_the_wanted_splits() {
    let (mut editor, view) = diffed("a\n", "b\n");
    let document = editor.views[&view].document;
    let splits = &mut editor.git.splits;
    splits.wanted.insert(view, (document, ChangesBase::Head));
    splits.leave();
    assert_eq!(splits.wanted, BTreeMap::new());
}

#[test]
fn only_the_base_view_leads_to_the_documents_view() {
    let (mut editor, view) = diffed("a\n", "b\n");
    editor.want_diff_split(view, ChangesBase::Head);
    let base = base_view(&editor);
    assert_eq!(editor.beside_base(base), Some(view));
    assert_eq!(editor.beside_base(view), None);
}

#[test]
fn only_the_view_beside_the_focused_one_follows_it() {
    let (mut editor, view) = diffed("a\n", "b\n");
    editor.want_diff_split(view, ChangesBase::Head);
    let base = base_view(&editor);
    let follows = |editor: &Editor| (editor.follows_beside(base), editor.follows_beside(view));
    assert_eq!(editor.focused(), view);
    assert_eq!(follows(&editor), (true, false));
    assert_eq!(editor.focus(base), Ok(()));
    assert_eq!(follows(&editor), (false, true));
    let other = editor
        .split_view(Axis::Horizontal)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focused(), other);
    assert_eq!(follows(&editor), (false, false));
    assert!(!editor.follows_beside(other));
}

#[test]
fn lines_with_rows_above_and_wrapping_ones_with_inlays_are_uneven() {
    let (mut editor, view) = diffed("a\n", "a\nb\nc\nd");
    let document = editor.views[&view].document;
    assert_eq!(
        editor.set_inlays(document, InlaySource::Test, vec![hint(0), hint(7)]),
        Ok(())
    );
    let doc = &editor.documents[&document];
    let map = map(&[(2, 1)], &[]);
    assert_eq!(uneven_lines(doc, &map, false), [2]);
    assert_eq!(uneven_lines(doc, &map, true), [0, 2, 3]);
}

fn text() -> impl Strategy<Value = String> {
    let line = prop_oneof![
        Just("a"),
        Just("b"),
        Just("c"),
        Just(""),
        Just("long line here")
    ];
    (prop::collection::vec(line, 0..14), any::<bool>()).prop_map(|(lines, tail)| {
        let mut text = lines.join("\n");
        if tail {
            text.push('\n');
        }
        text
    })
}

proptest! {
    #[test]
    fn paired_lines_and_the_rows_beside_each_other_have_one_place(
        base in text(),
        text in text(),
        others in prop::collection::vec((0usize..15, 1usize..3), 0..4),
        cells in prop::option::of(3u16..12),
    ) {
        let sides = Sides::new(&base, &text, &others, cells);
        let (base_fillers, fillers) = sides.fillers();
        let maps = [map(&[], &base_fillers), map(&others, &fillers)];
        let [base, current] = sides.rows(&maps);
        let row = |rows: &ViewRows<'_>, top: Top| {
            rows.distance(rows.first(), top, usize::MAX).unwrap_or_else(|| panic!("{top:?}"))
        };
        prop_assert_eq!(row(&base, base.last()), row(&current, current.last()));
        for line in 0..base.lines() {
            if let Some((a, b)) = paired_line(&sides.hunks, PairSide::Base, line, current.lines()) {
                prop_assert_eq!(row(&base, base.line_row(a, 0)), row(&current, current.line_row(b, 0)));
            }
        }
        for (side, from, to) in [
            (PairSide::Base, &base, &current),
            (PairSide::Current, &current, &base),
        ] {
            let mut top = from.first();
            loop {
                let other = beside(&sides.hunks, side, top, from, to);
                prop_assert_eq!(row(from, top), row(to, other), "{:?} {:?}", side, top);
                let next = from.forward(top, 1);
                if next == top {
                    break;
                }
                top = next;
            }
        }
    }
}
