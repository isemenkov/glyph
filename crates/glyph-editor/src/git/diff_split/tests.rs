use glyph_core::diff;
use proptest::prelude::*;

use super::*;
use crate::lsp::inlays::Inlays;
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
    inlays: Inlays,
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
            inlays: Inlays::default(),
            cells,
        }
    }

    fn wrap(&self, n: usize) -> Option<Wrap<'_>> {
        self.cells.map(|cells| Wrap {
            measure: &self.measure,
            generation: 1,
            width: f32::from(cells) * 10.0 + 1.0,
            cache: &self.caches[n],
            inlays: &self.inlays,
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
}

#[test]
fn a_wrapped_line_beside_a_short_one_gets_its_rows_back() {
    let sides = Sides::new("a\nb\nc\n", "a\nbbb bbb bbb\nc\n", &[], Some(5));
    assert_eq!(sides.fillers(), (vec![(2, 2)], vec![]));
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
