use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use glyph_core::RopeSlice;
use glyph_core::grapheme::next_grapheme_boundary;

use crate::line_map::StandIn;
use crate::lsp::inlays::Affinity;

/// Kerning and ligatures can make a shaped row a little wider than the
/// sum of its graphemes' advances.
const SLACK: f32 = 1.0;

/// Cached lines per view before the cache starts over.
const CACHE_LINES: usize = 8192;

/// A grapheme's advance in logical pixels, with the tab stop and the
/// cell a line break takes, as the binary's fonts lay them out.
#[derive(Clone)]
pub struct Measure {
    advance: Arc<dyn Fn(&str) -> f32 + Send + Sync>,
    tab: f32,
    cell: f32,
}

impl fmt::Debug for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Measure")
            .field("tab", &self.tab)
            .field("cell", &self.cell)
            .finish_non_exhaustive()
    }
}

impl Measure {
    /// `advance` gives a grapheme's advance; a tab reaches the next
    /// multiple of `tab` from its row's start; a line break takes `cell`.
    pub fn new(advance: impl Fn(&str) -> f32 + Send + Sync + 'static, tab: f32, cell: f32) -> Self {
        Self {
            advance: Arc::new(advance),
            tab,
            cell,
        }
    }

    /// Every grapheme one `cell` wide, a tab stop every `tab_cells`.
    #[must_use]
    pub fn cells(cell: f32, tab_cells: u16) -> Self {
        Self::new(move |_| cell, cell * f32::from(tab_cells), cell)
    }

    /// The whole cells of a text area `width` pixels wide; `None` without
    /// one.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn cells_in(&self, width: f32) -> Option<usize> {
        (self.cell > 0.0 && width > 0.0)
            .then(|| ((width - SLACK) / self.cell).max(0.0).floor() as usize)
    }

    /// The width of one cell.
    pub(crate) const fn cell(&self) -> f32 {
        self.cell
    }

    /// The advance of `grapheme` starting `x` pixels into its row.
    pub(crate) fn width(&self, grapheme: &str, x: f32) -> f32 {
        if grapheme == "\t" {
            if self.tab > 0.0 {
                return self.tab - x.rem_euclid(self.tab);
            }
            return 0.0;
        }
        (self.advance)(grapheme).max(0.0)
    }
}

/// What a line shows in one piece: a grapheme, or a stand-in's text for
/// its chars.
#[derive(Debug, PartialEq, Eq)]
struct Unit<'a> {
    at: usize,
    len: usize,
    text: Cow<'a, str>,
    stands_in: bool,
}

impl Unit<'_> {
    fn width(&self, x: f32, measure: &Measure) -> f32 {
        if self.stands_in {
            inlay_width(&self.text, x, measure)
        } else {
            measure.width(&self.text, x)
        }
    }

    /// Whether it draws anything.
    fn shows(&self) -> bool {
        !self.text.is_empty()
    }

    fn is_blank(&self) -> bool {
        !self.stands_in && (self.text == " " || self.text == "\t")
    }
}

/// The units of `line` from `from` to `to`, their chars from the line's
/// start. `stand_ins` are the whole line's; one that `from` or `to` cuts
/// counts from its first char on.
fn units<'a>(
    line: RopeSlice<'a>,
    (from, to): (usize, usize),
    stand_ins: &'a [StandIn],
) -> impl Iterator<Item = Unit<'a>> {
    let mut next = stand_ins.partition_point(|stand_in| stand_in.chars.start < from);
    let mut at = from;
    let mut text = (from, line.slice(from..from));
    std::iter::from_fn(move || {
        if at >= to {
            return None;
        }
        if let Some(stand_in) = stand_ins.get(next)
            && stand_in.chars.start <= at
        {
            next += 1;
            at = stand_in.chars.end;
            return Some(Unit {
                at: stand_in.chars.start,
                len: stand_in.chars.len(),
                text: Cow::Borrowed(&stand_in.text),
                stands_in: true,
            });
        }
        if at >= text.0 + text.1.len_chars() {
            let end = stand_ins
                .get(next)
                .map_or(to, |stand_in| stand_in.chars.start.min(to));
            text = (at, line.slice(at..end));
        }
        let (start, slice) = text;
        let end = start + next_grapheme_boundary(slice, at - start).max(at - start + 1);
        let unit = Unit {
            at,
            len: end - at,
            text: slice.slice(at - start..end - start).into(),
            stands_in: false,
        };
        at = end;
        Some(unit)
    })
}

/// The advance of an inlay's `text` starting `x` pixels into its row.
pub(crate) fn inlay_width(text: &str, x: f32, measure: &Measure) -> f32 {
    let mut w = 0.0;
    let line = RopeSlice::from(text);
    for unit in units(line, (0, line.len_chars()), &[]) {
        w += measure.width(&unit.text, x + w);
    }
    w
}

/// The advance of `inlays` one after another from `x`.
fn inlays_width(inlays: &[LineInlay<'_>], x: f32, measure: &Measure) -> f32 {
    inlays.iter().fold(0.0, |w, &(_, _, text)| {
        w + inlay_width(text, x + w, measure)
    })
}

/// An inlay of a line: its char offset in the line, its affinity and its
/// text.
pub(crate) type LineInlay<'a> = (usize, Affinity, &'a str);

/// What a line shows besides its own chars: its inlays, sorted as they
/// show, and its stand-ins, sorted and not overlapping; on the row of a
/// call in a conversation, the char its mark stands at.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Extras<'a> {
    pub(crate) inlays: &'a [LineInlay<'a>],
    pub(crate) stand_ins: &'a [StandIn],
    pub(crate) call: Option<usize>,
}

/// The cells between the left edge of a call's box and the row in it.
pub(crate) const CALL_GAP: usize = 1;

/// The right edge of a box at `depth` in a text area `width` wide, from
/// the area's left: a cell further in for each box around it and its own,
/// at least a cell from the left; the area's edge at depth 0. What is
/// drawn in a box, wrapped, cut or scrolled to goes by this one.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn box_right(width: f32, depth: usize, cell: f32) -> f32 {
    if depth == 0 {
        return width;
    }
    (width - depth as f32 * cell).max(cell.min(width))
}

/// The width a line in `depth` boxes wraps at: up to half a cell before
/// the right edge of the innermost one, at least a cell.
pub(crate) fn line_width(width: f32, depth: usize, cell: f32) -> f32 {
    if depth == 0 {
        return width;
    }
    (box_right(width, depth, cell) - cell / 2.0).max(cell.min(width))
}

/// The whole cells the rows of `line` after its first start in when it
/// wraps at `width`: those of the white space it starts with, at most half
/// of the width; none for a line of white space alone.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn hanging(line: RopeSlice<'_>, stand_ins: &[StandIn], width: f32, measure: &Measure) -> usize {
    if measure.cell <= 0.0 {
        return 0;
    }
    let most = width / 2.0;
    let mut x = 0.0;
    for unit in units(line, (0, line.len_chars()), stand_ins) {
        if !unit.is_blank() || x >= most {
            // A tab stop a hair short of its cell still counts as on it.
            return (f32::min(x, most) / measure.cell + 0.01).floor() as usize;
        }
        x += unit.width(x, measure);
    }
    0
}

/// The cells the first row of a call and the others start in, its mark at
/// the char `mark`: the others under the words after the mark; each at most
/// half of the width.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn call_indents(mark: usize, width: f32, cell: f32) -> (usize, usize) {
    if cell <= 0.0 {
        return (0, 0);
    }
    let most = (width / 2.0 / cell).floor() as usize;
    let words = CALL_GAP + mark + "- ".len();
    (CALL_GAP.min(most), words.min(most))
}

/// Whether an inlay of `affinity` at the char offset `at` of a line
/// shows on the row `start..end` of it: at the row's start for `After`
/// or on the line's first row, at its end for `Before` or on the line's
/// `last` row.
#[must_use]
pub fn inlay_on_row(
    at: usize,
    affinity: Affinity,
    (start, end): (usize, usize),
    last: bool,
) -> bool {
    if at == start && at == end {
        return true;
    }
    if at == start {
        return affinity == Affinity::After || start == 0;
    }
    if at == end {
        return affinity == Affinity::Before || last;
    }
    start < at && at < end
}

/// The char offsets in `line`, a line without its break, where its rows
/// after the first start when it wraps at `width` pixels, the first row
/// moved in by `first_lead` pixels and those by `lead`: after the last
/// space or tab on a row before the grapheme that would cross the edge,
/// else at that grapheme. The line break takes a cell after the last
/// grapheme on the last row, which breaks as if a grapheme stood there
/// but never leaves the break alone on a row. A row holds at least one
/// grapheme. Each inlay goes onto the row of the grapheme it sticks to:
/// the one before it for `Before`, the one after it for `After`, the line
/// break at the line's end. A stand-in counts as one grapheme, never a
/// blank; one without a text takes no room and never has a row of its
/// own.
#[must_use]
pub(crate) fn breaks(
    line: RopeSlice<'_>,
    Extras {
        inlays, stand_ins, ..
    }: Extras<'_>,
    (width, first_lead, lead): (f32, f32, f32),
    measure: &Measure,
) -> Vec<usize> {
    let mut out = Vec::new();
    if width.is_nan() {
        return out;
    }
    let width = (width - SLACK).max(0.0);
    let mut row = 0;
    let mut x = first_lead;
    let mut blank: Option<(usize, f32)> = None;
    let mut last: Option<usize> = None;
    let mut next = 0;
    for shown in units(line, (0, line.len_chars()), stand_ins) {
        let (at, len) = (shown.at, shown.len);
        let first = next;
        while inlays.get(next).is_some_and(|&(pos, _, _)| pos <= at) {
            next += 1;
        }
        let middle = next;
        while inlays.get(next).is_some_and(|&(pos, affinity, _)| {
            pos < at + len || (pos == at + len && affinity == Affinity::Before)
        }) {
            next += 1;
        }
        let (leading, trailing) = (&inlays[first..middle], &inlays[middle..next]);
        let unit = |x: f32| {
            let mut w = inlays_width(leading, x, measure);
            w += shown.width(x + w, measure);
            w + inlays_width(trailing, x + w, measure)
        };
        let holds = |row: usize| last.is_some_and(|last| last >= row);
        let mut w = unit(x);
        if x + w > width && at > row && holds(row) {
            let (start, before) = match blank {
                Some((start, before)) if start > row => (start, before),
                _ => (at, x),
            };
            out.push(start);
            row = start;
            x += lead - before;
            blank = None;
            w = unit(x);
            if x + w > width && at > row && holds(row) {
                out.push(at);
                row = at;
                x = lead;
                w = unit(x);
            }
        }
        x += w;
        if shown.shows() {
            last = Some(at);
        }
        if shown.is_blank() {
            blank = Some((at + len, x));
        }
    }
    let end = inlays_width(&inlays[next..], x, measure);
    if x + end + measure.cell > width {
        let start = match blank {
            Some((start, _)) if start > row && last.is_some_and(|last| last >= start) => {
                Some(start)
            }
            _ => last.filter(|&last| last > row),
        };
        out.extend(start);
    }
    out
}

/// The x of the char offset `to` of `line` in its row, which starts with
/// `from` at the x `lead`; `to` past the line's end reads as its end, one inside a
/// stand-in as the stand-in's start.
pub(crate) fn x_at(
    line: RopeSlice<'_>,
    (from, lead): (usize, f32),
    to: usize,
    stand_ins: &[StandIn],
    measure: &Measure,
) -> f32 {
    let mut x = lead;
    let to = to.min(line.len_chars());
    for unit in units(line, (from, to), stand_ins) {
        if unit.at + unit.len > to {
            break;
        }
        x += unit.width(x, measure);
    }
    x
}

/// The char offset of the grapheme or stand-in of `line` between `from`
/// and `to` that holds the `x` of a row which starts with `from` at the x
/// `lead`; the first one left of them, the last one that shows right of
/// them, `to` when `to_end`.
pub(crate) fn offset_at(
    line: RopeSlice<'_>,
    (from, to): (usize, usize),
    (x, lead): (f32, f32),
    to_end: bool,
    stand_ins: &[StandIn],
    measure: &Measure,
) -> usize {
    let mut left = lead;
    let mut last = from;
    for unit in units(line, (from, to.min(line.len_chars())), stand_ins) {
        let w = unit.width(left, measure);
        if x < left + w {
            return unit.at;
        }
        left += w;
        if unit.shows() {
            last = unit.at;
        }
    }
    if to_end { to } else { last }
}

/// Where a line wraps: the char offsets its rows after the first start at,
/// the cells the first row is moved in by and those the others are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Wraps {
    pub(crate) breaks: Arc<[usize]>,
    pub(crate) first: usize,
    pub(crate) indent: usize,
}

/// `line` wrapped in a text area `width` wide inside `depth` boxes; only
/// in a box are its rows after the first moved in, all those of a call
/// anywhere.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn wraps(
    line: RopeSlice<'_>,
    extras: Extras<'_>,
    (width, depth): (f32, usize),
    measure: &Measure,
) -> Wraps {
    let width = line_width(width, depth, measure.cell);
    let (first, indent) = match extras.call {
        Some(mark) => call_indents(mark, width, measure.cell),
        None if depth == 0 => (0, 0),
        None => (0, hanging(line, extras.stand_ins, width, measure)),
    };
    let lead = |cells: usize| cells as f32 * measure.cell;
    let breaks: Arc<[usize]> =
        breaks(line, extras, (width, lead(first), lead(indent)), measure).into();
    let indent = if breaks.is_empty() { 0 } else { indent };
    Wraps {
        breaks,
        first,
        indent,
    }
}

/// A view's wraps by line text and the boxes around the line, for one
/// width of the text area and one measure.
#[derive(Default)]
pub(crate) struct WrapCache {
    inner: Mutex<Inner>,
    #[cfg(test)]
    pub(crate) lookups: std::sync::atomic::AtomicUsize,
}

#[derive(Default)]
struct Inner {
    width: u32,
    measure: u64,
    lines: HashMap<(u64, usize, usize), Wraps>,
}

impl Clone for WrapCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for WrapCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WrapCache").finish_non_exhaustive()
    }
}

impl WrapCache {
    /// How `line`, a line without its break, wraps with `extras` in a text
    /// area `width` wide inside `depth` boxes with the measure of
    /// generation `measure`, computed once per line text, extras and depth.
    pub(crate) fn wraps(
        &self,
        line: RopeSlice<'_>,
        extras: Extras<'_>,
        (width, depth): (f32, usize),
        (measure, generation): (&Measure, u64),
    ) -> Wraps {
        #[cfg(test)]
        self.lookups
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut hasher = DefaultHasher::new();
        for chunk in line.chunks() {
            hasher.write(chunk.as_bytes());
        }
        for &(at, affinity, text) in extras.inlays {
            hasher.write_usize(at);
            hasher.write_u8(affinity as u8);
            hasher.write(text.as_bytes());
            hasher.write_u8(0xff);
        }
        for stand_in in extras.stand_ins {
            hasher.write_u8(0xfe);
            stand_in.hash(&mut hasher);
        }
        if let Some(mark) = extras.call {
            hasher.write_u8(0xfd);
            hasher.write_usize(mark);
        }
        let key = (hasher.finish(), line.len_bytes(), depth);
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.width != width.to_bits() || inner.measure != generation {
            inner.width = width.to_bits();
            inner.measure = generation;
            inner.lines.clear();
        }
        if let Some(found) = inner.lines.get(&key) {
            return found.clone();
        }
        if inner.lines.len() >= CACHE_LINES {
            inner.lines.clear();
        }
        let found = wraps(line, extras, (width, depth), measure);
        inner.lines.insert(key, found.clone());
        found
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Rope;
    use proptest::prelude::*;

    use super::*;

    fn breaks(
        line: RopeSlice<'_>,
        extras: Extras<'_>,
        width: f32,
        measure: &Measure,
    ) -> Vec<usize> {
        super::breaks(line, extras, (width, 0.0, 0.0), measure)
    }

    fn at(text: &str, cells: usize) -> Vec<usize> {
        let rope = Rope::from_str(text);
        #[allow(clippy::cast_precision_loss)]
        let width = cells as f32 * 10.0 + SLACK;
        breaks(
            rope.slice(..),
            Extras::default(),
            width,
            &Measure::cells(10.0, 4),
        )
    }

    #[test]
    fn short_lines_do_not_wrap() {
        assert_eq!(at("", 5), Vec::<usize>::new());
        assert_eq!(at("abcd", 5), Vec::<usize>::new());
    }

    #[test]
    fn rows_break_after_the_last_space() {
        assert_eq!(at("aaa bbb ccc", 8), [8]);
        assert_eq!(at("aaa bbb ccc", 5), [4, 8]);
        assert_eq!(at("aa  bb", 3), [3, 4]);
    }

    #[test]
    fn long_tokens_break_at_any_grapheme() {
        assert_eq!(at("abcdefghij", 4), [4, 8]);
        assert_eq!(at("a bcdefghij", 4), [2, 6, 10]);
    }

    #[test]
    fn the_line_break_takes_a_cell() {
        assert_eq!(at("abcd", 4), [3]);
        assert_eq!(at("a", 1), Vec::<usize>::new());
        assert_eq!(at("ab cd", 5), [3]);
    }

    #[test]
    fn tabs_reach_the_next_stop_from_the_row_start() {
        assert_eq!(at("\tab", 7), Vec::<usize>::new());
        assert_eq!(at("\tabc", 7), [1]);
        assert_eq!(at("ab\tcd\tef", 8), [6]);
    }

    #[test]
    fn a_tab_without_stops_takes_no_room() {
        assert_eq!(Measure::cells(10.0, 0).width("\t", 5.0).to_bits(), 0);
    }

    #[test]
    fn a_line_as_wide_as_the_view_does_not_wrap() {
        let narrow = |text: &str| {
            let rope = Rope::from_str(text);
            breaks(
                rope.slice(..),
                Extras::default(),
                6.0,
                &Measure::cells(1.0, 4),
            )
        };
        assert_eq!(narrow("abcd"), Vec::<usize>::new());
        assert_eq!(narrow("abcde"), [4]);
    }

    #[test]
    fn wide_graphemes_take_their_advance() {
        let measure = Measure::new(|g| if g == "日" { 20.0 } else { 10.0 }, 40.0, 10.0);
        let rope = Rope::from_str("a日日日");
        assert_eq!(
            breaks(rope.slice(..), Extras::default(), 41.0, &measure),
            [2, 3]
        );
        let narrow = Rope::from_str("日日");
        assert_eq!(
            breaks(narrow.slice(..), Extras::default(), 5.0, &measure),
            [1]
        );
    }

    #[test]
    fn clusters_stay_on_one_row() {
        let rope = Rope::from_str("ae\u{301}e\u{301}e\u{301}");
        let found = breaks(
            rope.slice(..),
            Extras::default(),
            21.0,
            &Measure::cells(10.0, 4),
        );
        assert_eq!(found, [3, 5]);
        let spaced = Rope::from_str("a\u{301} b");
        assert_eq!(
            breaks(
                spaced.slice(..),
                Extras::default(),
                41.0,
                &Measure::cells(10.0, 4)
            ),
            Vec::<usize>::new()
        );
    }

    fn with(text: &str, inlays: &[LineInlay<'_>], cells: usize) -> Vec<usize> {
        let rope = Rope::from_str(text);
        #[allow(clippy::cast_precision_loss)]
        let width = cells as f32 * 10.0 + SLACK;
        breaks(
            rope.slice(..),
            Extras {
                inlays,
                ..Extras::default()
            },
            width,
            &Measure::cells(10.0, 4),
        )
    }

    #[test]
    fn inlays_take_room_on_the_row_of_the_grapheme_they_stick_to() {
        use Affinity::{After, Before};
        assert_eq!(with("abcdef", &[], 7), Vec::<usize>::new());
        assert_eq!(with("abcdef", &[(2, After, "xx")], 7), [5]);
        assert_eq!(with("abcde", &[(3, After, "x")], 3), [3, 4]);
        assert_eq!(with("abcde", &[(3, Before, "x")], 4), [3]);
        assert_eq!(with("abcde", &[(3, Before, "x")], 3), [2, 4]);
        assert_eq!(with("abc", &[(3, After, "xx")], 4), [2]);
        assert_eq!(with("abc", &[(3, Before, "x")], 5), Vec::<usize>::new());
        assert_eq!(with("ab", &[(0, Before, "wide inlay")], 3), [1]);
        assert_eq!(with("", &[(0, Before, "abc")], 3), Vec::<usize>::new());
    }

    #[test]
    fn an_inlay_after_a_rows_last_grapheme_stays_on_it() {
        use Affinity::{After, Before};
        assert_eq!(with("abcdefgh", &[(7, Before, "x")], 4), [4, 7]);
        assert_eq!(with("abcdefgh", &[(4, After, "x")], 4), [4, 7]);
    }

    #[test]
    fn an_inlay_after_a_cluster_stays_with_what_follows() {
        let after = [(5, Affinity::After, "xx")];
        assert_eq!(with("abce\u{301}d", &after, 5), [5]);
    }

    #[test]
    fn a_tab_beside_an_inlay_reaches_the_next_stop() {
        use Affinity::{After, Before};
        assert_eq!(with("\tab", &[(0, After, "x")], 6), [1]);
        assert_eq!(with("\tab", &[(0, After, "x")], 7), Vec::<usize>::new());
        assert_eq!(with("abc", &[(1, Before, "\t")], 6), [2]);
        assert_eq!(with("abc", &[(1, Before, "\t")], 7), Vec::<usize>::new());
        let measure = Measure::cells(10.0, 4);
        assert!((inlay_width("a\tb", 0.0, &measure) - 50.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_row_filled_to_its_edge_after_a_break_breaks_once() {
        let measure = Measure::new(|g| if g == "日" { 20.0 } else { 10.0 }, 40.0, 10.0);
        let rope = Rope::from_str(" bcd日e");
        assert_eq!(
            breaks(rope.slice(..), Extras::default(), 51.0, &measure),
            [1, 5]
        );
    }

    #[test]
    fn a_tab_in_an_inlay_reaches_the_next_stop() {
        let measure = Measure::new(|g| if g == "日" { 20.0 } else { 10.0 }, 40.0, 10.0);
        let two = [(0, Affinity::After, "a"), (0, Affinity::After, "\t")];
        assert!((inlays_width(&two, 0.0, &measure) - 40.0).abs() < f32::EPSILON);
        let rope = Rope::from_str("日a");
        let tab = [(1, Affinity::Before, "\t")];
        assert_eq!(
            breaks(
                rope.slice(..),
                Extras {
                    inlays: &tab,
                    ..Extras::default()
                },
                61.0,
                &measure
            ),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn inlays_at_a_row_edge_show_on_the_row_of_their_char() {
        use Affinity::{After, Before};
        assert!(inlay_on_row(3, After, (3, 6), false));
        assert!(!inlay_on_row(3, Before, (3, 6), false));
        assert!(inlay_on_row(0, Before, (0, 3), false));
        assert!(inlay_on_row(3, Before, (0, 3), false));
        assert!(!inlay_on_row(3, After, (0, 3), false));
        assert!(inlay_on_row(6, After, (3, 6), true));
        assert!(inlay_on_row(4, After, (3, 6), false));
        assert!(!inlay_on_row(7, Before, (3, 6), true));
        assert!(inlay_on_row(0, After, (0, 0), true));
    }

    #[test]
    fn the_cache_keeps_wraps_per_inlays() {
        let cache = WrapCache::default();
        let measure = Measure::cells(10.0, 4);
        let rope = Rope::from_str("aaa bbb");
        let line = rope.slice(..);
        assert_eq!(
            cache
                .wraps(line, Extras::default(), (81.0, 0), (&measure, 1))
                .breaks
                .len(),
            0
        );
        assert_eq!(
            &*cache
                .wraps(
                    line,
                    Extras {
                        inlays: &[(1, Affinity::After, "x")],
                        ..Extras::default()
                    },
                    (81.0, 0),
                    (&measure, 1)
                )
                .breaks,
            [4]
        );
        assert_eq!(
            cache
                .wraps(line, Extras::default(), (81.0, 0), (&measure, 1))
                .breaks
                .len(),
            0
        );
    }

    #[test]
    fn xs_and_offsets_walk_a_row() {
        let rope = Rope::from_str("ab\tcdef");
        let line = rope.slice(..);
        let measure = Measure::cells(10.0, 4);
        assert!((x_at(line, (0, 0.0), 3, &[], &measure) - 40.0).abs() < f32::EPSILON);
        assert!((x_at(line, (3, 0.0), 5, &[], &measure) - 20.0).abs() < f32::EPSILON);
        assert_eq!(
            offset_at(line, (0, 7), (35.0, 0.0), false, &[], &measure),
            2
        );
        assert_eq!(
            offset_at(line, (3, 7), (15.0, 0.0), false, &[], &measure),
            4
        );
        assert_eq!(
            offset_at(line, (3, 5), (99.0, 0.0), false, &[], &measure),
            4
        );
        assert_eq!(offset_at(line, (3, 7), (99.0, 0.0), true, &[], &measure), 7);
    }

    #[test]
    fn the_cache_keeps_wraps_per_text_and_starts_over_on_a_new_width() {
        let cache = WrapCache::default();
        let measure = Measure::cells(10.0, 4);
        let rope = Rope::from_str("aaa bbb");
        let line = rope.slice(..);
        assert_eq!(
            &*cache
                .wraps(line, Extras::default(), (41.0, 0), (&measure, 1))
                .breaks,
            [4]
        );
        assert_eq!(
            cache
                .wraps(line, Extras::default(), (81.0, 0), (&measure, 1))
                .breaks
                .len(),
            0
        );
        assert_eq!(
            &*cache
                .wraps(line, Extras::default(), (41.0, 0), (&measure, 2))
                .breaks,
            [4]
        );
    }

    #[test]
    fn the_cache_is_emptied_only_when_it_is_full() {
        let cache = WrapCache::default();
        let measure = Measure::cells(10.0, 4);
        let ask = |text: &str| {
            let _ = cache.wraps(
                RopeSlice::from(text),
                Extras::default(),
                (41.0, 0),
                (&measure, 1),
            );
            let inner = cache.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.lines.len()
        };
        for n in 1..=8192 {
            assert_eq!(ask(&n.to_string()), n);
        }
        assert_eq!(ask("1"), 8192);
        assert_eq!(ask("one more"), 1);
    }

    fn boxed(text: &str, width: f32, depth: usize) -> Wraps {
        let rope = Rope::from_str(text);
        let measure = Measure::new(|g| if g == "日" { 20.0 } else { 10.0 }, 40.0, 10.0);
        wraps(rope.slice(..), Extras::default(), (width, depth), &measure)
    }

    #[test]
    fn a_box_takes_a_cell_for_each_depth_but_leaves_one() {
        assert_eq!(
            [0, 1, 3, 9, 50].map(|n| box_right(100.0, n, 10.0)),
            [100.0, 90.0, 70.0, 10.0, 10.0]
        );
        assert_eq!(box_right(4.0, 2, 10.0), 4.0);
        assert_eq!(
            [0, 1, 3, 50].map(|n| line_width(100.0, n, 10.0)),
            [100.0, 85.0, 65.0, 10.0]
        );
    }

    #[test]
    fn rows_in_a_box_start_at_the_indent_of_their_line() {
        let found = boxed("    aaa bbb ccc", 126.0, 1);
        assert_eq!((&*found.breaks, found.indent), (&[8, 12][..], 4));
        let outside = boxed("    aaa bbb ccc", 126.0, 0);
        assert_eq!((&*outside.breaks, outside.indent), (&[12][..], 0));
        assert_eq!(boxed("    aaa", 126.0, 1), Wraps::default());
        let tab = boxed("\taaa bbb ccc", 126.0, 1);
        assert_eq!((&*tab.breaks, tab.indent), (&[5, 9][..], 4));
    }

    fn call(text: &str, width: f32, depth: usize) -> Wraps {
        let rope = Rope::from_str(text);
        let extras = Extras {
            call: Some(text.chars().take_while(|&c| c == ' ').count()),
            ..Extras::default()
        };
        let measure = Measure::cells(10.0, 4);
        wraps(rope.slice(..), extras, (width, depth), &measure)
    }

    #[test]
    fn a_call_starts_a_cell_in_and_goes_on_under_its_words() {
        for (width, depth) in [(111.0, 0), (126.0, 1)] {
            let found = call("- aaa bbb ccc", width, depth);
            assert_eq!(
                (&*found.breaks, found.first, found.indent),
                (&[10][..], 1, 3)
            );
        }
        let helper = call("  - aaa bbb", 111.0, 0);
        assert_eq!(
            (&*helper.breaks, helper.first, helper.indent),
            (&[8][..], 1, 5)
        );
        let short = call("- aaa", 111.0, 0);
        assert_eq!((&*short.breaks, short.first, short.indent), (&[][..], 1, 0));
    }

    #[test]
    fn a_call_in_few_cells_starts_at_most_half_of_them_in() {
        let narrow = call("- aaa", 41.0, 0);
        assert_eq!((narrow.first, narrow.indent), (1, 2));
        let one = call("- aaa", 41.0, 5);
        assert_eq!((one.first, one.indent), (0, 0));
    }

    #[test]
    fn the_cache_tells_a_call_from_the_same_text() {
        let cache = WrapCache::default();
        let measure = Measure::cells(10.0, 4);
        let line = RopeSlice::from("- aaa");
        let ask = |call| {
            let extras = Extras {
                call,
                ..Extras::default()
            };
            cache.wraps(line, extras, (81.0, 0), (&measure, 1)).first
        };
        assert_eq!([ask(None), ask(Some(0)), ask(None)], [0, 1, 0]);
    }

    #[test]
    fn an_indent_takes_at_most_half_of_the_width() {
        let deep = boxed(&format!("{}aaaa bbbb", " ".repeat(9)), 116.0, 1);
        assert_eq!(deep.indent, 5);
        assert_eq!(&*deep.breaks, [9, 14]);
        assert_eq!(boxed(&" ".repeat(40), 116.0, 1).indent, 5);
    }

    #[test]
    fn many_boxes_in_few_cells_leave_a_grapheme_on_each_row() {
        let found = boxed("  ab日c", 41.0, 5);
        assert_eq!(&*found.breaks, [1, 2, 3, 4, 5]);
        assert_eq!(found.indent, 0);
    }

    #[test]
    fn the_cache_keeps_depths_side_by_side() {
        let cache = WrapCache::default();
        let measure = Measure::cells(10.0, 4);
        let line = RopeSlice::from("aaa bbb");
        let ask = |depth| {
            let found = cache.wraps(line, Extras::default(), (85.0, depth), (&measure, 1));
            let inner = cache.inner.lock().unwrap_or_else(PoisonError::into_inner);
            (found.breaks.len(), inner.lines.len())
        };
        assert_eq!(
            [ask(0), ask(1), ask(0), ask(1)],
            [(0, 1), (1, 2), (0, 2), (1, 2)]
        );
    }

    #[test]
    fn xs_and_offsets_count_from_where_the_row_starts() {
        let line = RopeSlice::from("ab\tcdef");
        let measure = Measure::cells(10.0, 4);
        assert_eq!(x_at(line, (0, 20.0), 3, &[], &measure), 80.0);
        let at = |x| offset_at(line, (3, 7), (x, 20.0), false, &[], &measure);
        assert_eq!([0.0, 19.0, 25.0, 35.0, 99.0].map(at), [3, 3, 3, 4, 6]);
    }

    proptest! {
        #[test]
        fn rows_fit_and_cover_the_line(
            text in "[ \t]{0,12}[a b\t日]{0,60}",
            cells in 1usize..20,
            depth in 0usize..6,
            call in any::<bool>(),
        ) {
            let measure = Measure::new(|g| if g == "日" { 20.0 } else { 10.0 }, 40.0, 10.0);
            let rope = Rope::from_str(&text);
            let line = rope.slice(..);
            #[allow(clippy::cast_precision_loss)]
            let width = cells as f32 * 10.0 + SLACK;
            let mark = text.chars().take_while(|&c| c == ' ').count();
            let extras = Extras { call: call.then_some(mark), ..Extras::default() };
            let Wraps { breaks: found, first, indent } =
                wraps(line, extras, (width, depth), &measure);
            let width = line_width(width, depth, 10.0);
            #[allow(clippy::cast_precision_loss)]
            let [first, lead] = [first, indent].map(|cells| cells as f32 * 10.0);
            prop_assert!(first.max(lead) <= width / 2.0 + 0.1);
            let len = line.len_chars();
            let mut starts = vec![0];
            starts.extend(&*found);
            prop_assert!(starts.windows(2).all(|pair| pair[0] < pair[1]));
            prop_assert!(found.iter().all(|&at| at < len));
            let mut ends = found.to_vec();
            ends.push(len);
            for (&start, &end) in starts.iter().zip(&ends) {
                let lead = if start == 0 { first } else { lead };
                let x = x_at(line, (start, lead), end, &[], &measure);
                let one = end <= start + 1;
                prop_assert!(one || x <= width - SLACK, "{text:?} {start}..{end} {x}");
            }
        }
    }
}
