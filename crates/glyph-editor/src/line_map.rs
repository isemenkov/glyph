use std::borrow::Cow;
use std::ops::Range;

use crate::lsp::inlays::Affinity;

/// Chars of a line that a view draws as another text, or not at all when
/// `text` is empty. The text of the document stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StandIn {
    /// From the line's start, not empty.
    pub chars: Range<usize>,
    pub text: Cow<'static, str>,
}

/// What an entry of a `LineMap` draws, by its index among those the map
/// was built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Inlay(usize),
    StandIn(usize),
}

/// The inlays and stand-ins on one drawn row and where they sit in its
/// drawn text, which is the row's text with each inlay's text put in
/// before the char it is at and each stand-in's text put in place of its
/// chars, after the cells the row is moved in by. Offsets are chars from
/// the row's start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineMap {
    /// In the order they show, so sorted by `chars`, not overlapping.
    entries: Vec<Entry>,
    /// The spaces drawn before the row: part of no char, so nothing marked
    /// covers them.
    indent: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// The chars of the row it stands for; empty for an inlay, at the
    /// char it shows before.
    chars: Range<usize>,
    /// Its chars in the drawn text.
    drawn: usize,
    affinity: Affinity,
    piece: Piece,
}

/// One entry as drawn: the chars of the row it stands for, its chars in
/// the drawn text and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub chars: Range<usize>,
    pub drawn: Range<usize>,
    pub piece: Piece,
}

/// The map of a row drawn as it is.
pub static PLAIN_ROW: LineMap = LineMap {
    entries: Vec::new(),
    indent: 0,
};

impl LineMap {
    /// The map of `inlays`, given as `(index, char of the row, affinity,
    /// chars of its text)` in the order they show, and `stand_ins`, given
    /// as `(index, chars of the row, chars of its text)`, sorted and not
    /// overlapping. An inlay inside a stand-in shows after it.
    pub fn new(
        inlays: impl IntoIterator<Item = (usize, usize, Affinity, usize)>,
        stand_ins: impl IntoIterator<Item = (usize, Range<usize>, usize)>,
    ) -> Self {
        let mut stand_ins = stand_ins
            .into_iter()
            .map(|(index, chars, drawn)| Entry {
                chars,
                drawn,
                affinity: Affinity::After,
                piece: Piece::StandIn(index),
            })
            .peekable();
        let mut entries: Vec<Entry> = Vec::new();
        for (index, at, affinity, drawn) in inlays {
            while let Some(entry) = stand_ins.next_if(|entry| entry.chars.start < at) {
                entries.push(entry);
            }
            let at = entries.last().map_or(at, |last| last.chars.end.max(at));
            entries.push(Entry {
                chars: at..at,
                drawn,
                affinity,
                piece: Piece::Inlay(index),
            });
        }
        entries.extend(stand_ins);
        Self { entries, indent: 0 }
    }

    /// The map with the row drawn after `indent` spaces.
    #[must_use]
    pub fn moved_in(self, indent: usize) -> Self {
        Self { indent, ..self }
    }

    /// The spaces drawn before the row.
    #[must_use]
    pub const fn indent(&self) -> usize {
        self.indent
    }

    /// Whether the row is drawn as it is.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.indent == 0
    }

    /// The drawn offset of `at` past the entries `before` holds for,
    /// which come first among those at `at`; for a char inside a
    /// stand-in, the side of it that `left` names.
    fn drawn(&self, at: usize, left: bool, before: impl Fn(&Entry) -> bool) -> usize {
        let (mut from, mut to) = (0, self.indent);
        for entry in &self.entries {
            let inside = if left {
                entry.chars.start <= at && at < entry.chars.end
            } else {
                entry.chars.start < at && at < entry.chars.end
            };
            if inside {
                let start = to + (entry.chars.start - from);
                return if left { start } else { start + entry.drawn };
            }
            if entry.chars.end > at || !before(entry) {
                break;
            }
            to += entry.chars.start - from + entry.drawn;
            from = entry.chars.end;
        }
        to + (at - from)
    }

    /// The drawn offset of the char `at`'s left edge, after the inlays
    /// there; for a char inside a stand-in, the stand-in's.
    #[must_use]
    pub fn start(&self, at: usize) -> usize {
        self.drawn(at, true, |_| true)
    }

    /// The drawn offset of the right edge of the char before `at`,
    /// before the inlays at `at`; for a char inside a stand-in, the
    /// stand-in's.
    #[must_use]
    pub fn end(&self, at: usize) -> usize {
        self.drawn(at, false, |entry| entry.chars.start < at)
    }

    /// Where text typed at `at` goes in the drawn text: after the inlays
    /// there that stay before it, before those that move along.
    #[must_use]
    pub fn caret(&self, at: usize) -> usize {
        self.drawn(at, true, |entry| {
            entry.chars.start < at || entry.affinity == Affinity::Before
        })
    }

    /// The char of the row at the drawn offset `drawn`; any offset in an
    /// inlay gives the char it is at, any in a stand-in its first char, any
    /// before the row its first char.
    #[must_use]
    pub fn to_buffer(&self, drawn: usize) -> usize {
        let drawn = drawn.max(self.indent);
        let (mut from, mut to) = (0, self.indent);
        for entry in &self.entries {
            let start = to + (entry.chars.start - from);
            if drawn < start {
                break;
            }
            if drawn < start + entry.drawn {
                return entry.chars.start;
            }
            to = start + entry.drawn;
            from = entry.chars.end;
        }
        from + (drawn - to)
    }

    /// Each entry with its chars in the drawn text, in order.
    pub fn placed(&self) -> impl Iterator<Item = Placed> + '_ {
        let (mut from, mut to) = (0, self.indent);
        self.entries.iter().map(move |entry| {
            let start = to + (entry.chars.start - from);
            to = start + entry.drawn;
            from = entry.chars.end;
            Placed {
                chars: entry.chars.clone(),
                drawn: start..to,
                piece: entry.piece,
            }
        })
    }
}

/// The stand-in of `stand_ins`, sorted, whose chars hold `at`.
pub(crate) fn stand_in_at(stand_ins: &[StandIn], at: usize) -> Option<&StandIn> {
    let next = stand_ins.partition_point(|stand_in| stand_in.chars.end <= at);
    stand_ins
        .get(next)
        .filter(|stand_in| stand_in.chars.start <= at)
}

/// Whether the char `at` of a line is drawn: no stand-in holds it, or
/// one with a text starts there.
pub(crate) fn is_drawn(stand_ins: &[StandIn], at: usize) -> bool {
    stand_in_at(stand_ins, at)
        .is_none_or(|stand_in| stand_in.chars.start == at && !stand_in.text.is_empty())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::lsp::inlays::Affinity::{After, Before};

    fn inlays(of: &[(usize, Affinity, usize)]) -> LineMap {
        LineMap::new(
            of.iter()
                .enumerate()
                .map(|(index, &(at, affinity, chars))| (index, at, affinity, chars)),
            [],
        )
    }

    fn stand_ins(of: &[(Range<usize>, usize)]) -> LineMap {
        LineMap::new(
            [],
            of.iter()
                .enumerate()
                .map(|(index, (chars, drawn))| (index, chars.clone(), *drawn)),
        )
    }

    #[test]
    fn nothing_is_the_identity() {
        let empty = LineMap::default();
        assert!(empty.is_empty());
        for at in 0..5 {
            assert_eq!(
                (empty.start(at), empty.end(at), empty.caret(at)),
                (at, at, at)
            );
            assert_eq!(empty.to_buffer(at), at);
        }
    }

    #[test]
    fn one_text_inlay_moves_the_chars_after_it() {
        let one = inlays(&[(2, Before, 5)]);
        assert_eq!((one.start(1), one.end(1)), (1, 1));
        assert_eq!((one.start(2), one.end(2), one.caret(2)), (7, 2, 7));
        assert_eq!(one.start(3), 8);
        assert_eq!(
            (0..10).map(|s| one.to_buffer(s)).collect::<Vec<_>>(),
            [0, 1, 2, 2, 2, 2, 2, 2, 3, 4]
        );
        assert_eq!(
            one.placed().collect::<Vec<_>>(),
            [Placed {
                chars: 2..2,
                drawn: 2..7,
                piece: Piece::Inlay(0)
            }]
        );
    }

    #[test]
    fn text_typed_at_an_inlay_that_moves_along_goes_before_it() {
        let one = inlays(&[(0, After, 2)]);
        assert_eq!((one.start(0), one.end(0), one.caret(0)), (2, 0, 0));
        assert_eq!(one.to_buffer(1), 0);
        assert_eq!(one.to_buffer(2), 0);
        assert_eq!(one.to_buffer(3), 1);
    }

    #[test]
    fn two_inlays_at_one_char_show_in_order() {
        let two = inlays(&[(3, Before, 2), (3, After, 3)]);
        assert_eq!((two.start(3), two.end(3), two.caret(3)), (8, 3, 5));
        assert_eq!(
            two.placed().map(|p| p.drawn).collect::<Vec<_>>(),
            [3..5, 5..8]
        );
    }

    #[test]
    fn an_inlay_at_the_row_end_follows_its_last_char() {
        let end = inlays(&[(4, Before, 1)]);
        assert_eq!((end.end(4), end.start(4)), (4, 5));
        assert_eq!(end.to_buffer(5), 4);
    }

    #[test]
    fn hidden_chars_take_no_room() {
        // `a **bc** d`
        let map = stand_ins(&[(2..4, 0), (6..8, 0)]);
        assert_eq!(
            (0..10).map(|at| map.start(at)).collect::<Vec<_>>(),
            [0, 1, 2, 2, 2, 3, 4, 4, 4, 5]
        );
        assert_eq!((map.end(6), map.end(8), map.end(9)), (4, 4, 5));
        assert_eq!(
            (0..7).map(|drawn| map.to_buffer(drawn)).collect::<Vec<_>>(),
            [0, 1, 4, 5, 8, 9, 10]
        );
    }

    #[test]
    fn a_stand_in_is_one_place() {
        // `[x] a` as `V a`
        let map = stand_ins(&[(0..3, 1)]);
        assert_eq!((map.start(0), map.start(2), map.start(3)), (0, 0, 1));
        assert_eq!((map.end(0), map.end(1), map.end(3)), (0, 1, 1));
        assert_eq!((map.caret(1), map.caret(3)), (0, 1));
        assert_eq!(map.to_buffer(0), 0);
        assert_eq!(map.to_buffer(1), 3);
        let wide = stand_ins(&[(1..2, 4)]);
        assert_eq!(
            (0..7).map(|at| wide.to_buffer(at)).collect::<Vec<_>>(),
            [0, 1, 1, 1, 1, 2, 3]
        );
    }

    #[test]
    fn an_inlay_inside_a_stand_in_shows_after_it() {
        let map = LineMap::new([(0, 3, After, 2), (1, 5, Before, 1)], [(0, 2..4, 1)]);
        assert_eq!(
            map.placed().map(|p| (p.drawn, p.piece)).collect::<Vec<_>>(),
            [
                (2..3, Piece::StandIn(0)),
                (3..5, Piece::Inlay(0)),
                (6..7, Piece::Inlay(1))
            ]
        );
        assert_eq!((map.start(3), map.start(4), map.end(4)), (2, 5, 3));
        assert_eq!(map.to_buffer(3), 4);
    }

    #[test]
    fn a_row_moved_in_keeps_its_places() {
        let row = LineMap::default().moved_in(3);
        assert!(!row.is_empty());
        assert_eq!((row.start(0), row.end(0), row.caret(2)), (3, 3, 5));
        assert_eq!([0, 2, 3, 5].map(|drawn| row.to_buffer(drawn)), [0, 0, 0, 2]);
        let hint = inlays(&[(0, After, 2), (1, Before, 1)]).moved_in(3);
        assert_eq!((hint.start(0), hint.end(0), hint.caret(0)), (5, 3, 3));
        assert_eq!(
            [0, 4, 5, 6, 7].map(|at| hint.to_buffer(at)),
            [0, 0, 0, 1, 1]
        );
        assert_eq!(
            hint.placed().map(|p| p.drawn).collect::<Vec<_>>(),
            [3..5, 6..7]
        );
    }

    #[test]
    fn a_char_is_drawn_unless_a_stand_in_took_it() {
        let made = |chars: Range<usize>, text: &'static str| StandIn {
            chars,
            text: text.into(),
        };
        let all = [made(0..2, ""), made(4..7, "x")];
        assert_eq!(
            (0..8).map(|at| is_drawn(&all, at)).collect::<Vec<_>>(),
            [false, false, true, true, true, false, false, true]
        );
        assert_eq!(stand_in_at(&all, 5), Some(&all[1]));
        assert_eq!(stand_in_at(&all, 2), None);
    }

    proptest! {
        #[test]
        fn every_drawn_char_maps_back_to_itself(
            at in proptest::collection::vec((0usize..12, any::<bool>(), 1usize..4), 0..6),
            ranges in proptest::collection::vec((0usize..4, 1usize..4, 0usize..4), 0..4),
        ) {
            let mut at = at;
            at.sort_by_key(|&(at, before, _)| (at, !before));
            let mut stand_ins = Vec::new();
            let mut from = 0;
            for (index, &(gap, len, drawn)) in ranges.iter().enumerate() {
                let start = from + gap;
                stand_ins.push((index, start..start + len, drawn));
                from = start + len;
            }
            let map = LineMap::new(
                at.iter().enumerate().map(|(index, &(at, before, chars))| {
                    (index, at, if before { Before } else { After }, chars)
                }),
                stand_ins.clone(),
            );
            let mut last = 0;
            for pos in 0..30 {
                let held = stand_ins.iter().find(|(_, chars, _)| chars.contains(&pos));
                let start = map.start(pos);
                prop_assert!(last <= start);
                last = start;
                match held {
                    None => {
                        prop_assert_eq!(map.to_buffer(start), pos);
                        prop_assert!(map.end(pos) <= map.caret(pos));
                        prop_assert!(map.caret(pos) <= start);
                    }
                    Some((_, chars, drawn)) => {
                        if *drawn > 0 {
                            prop_assert_eq!(map.to_buffer(start), chars.start);
                        }
                        prop_assert_eq!(map.start(chars.start), start);
                    }
                }
            }
        }
    }
}
