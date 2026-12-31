use std::collections::BTreeMap;
use std::ops::Range;

use glyph_core::{ChangeSet, Operation, Rope};
use glyph_syntax::{HIGHLIGHT_LINE_LIMIT, Span, Syntax};

/// What is known of some lines of a text of `lines` lines. Edits drop the
/// lines they touch and move the others.
#[derive(Debug, Clone)]
pub(crate) struct LineStore<T> {
    pub(crate) lines: usize,
    pub(crate) known: BTreeMap<usize, T>,
}

impl<T> Default for LineStore<T> {
    fn default() -> Self {
        Self {
            lines: 0,
            known: BTreeMap::new(),
        }
    }
}

/// A document's highlight spans per line, in bytes from the line start,
/// for its text and its tree. Edits move it; a new tree drops the lines
/// whose syntax changed.
#[derive(Debug, Clone, Default)]
pub(crate) struct LineSpans {
    store: LineStore<Line>,
    #[cfg(test)]
    pub(crate) queried: usize,
}

/// One line's length in bytes with its line break, and its spans.
#[derive(Debug, Clone)]
struct Line {
    len: usize,
    spans: Box<[Span]>,
}

impl LineSpans {
    pub(crate) fn clear(&mut self) {
        self.store.known.clear();
    }

    #[cfg(test)]
    pub(crate) fn get(&self, line: usize) -> Option<&[Span]> {
        self.store.known.get(&line).map(|line| &line.spans[..])
    }

    #[cfg(test)]
    pub(crate) fn cached(&self) -> Vec<usize> {
        self.store.known.keys().copied().collect()
    }

    /// Queries the lines of `lines` not cached yet, consecutive ones in
    /// one query; lines over `HIGHLIGHT_LINE_LIMIT` bytes are kept with
    /// no spans. A text of another line count than the cache's starts
    /// it over.
    pub(crate) fn fill(&mut self, syntax: &Syntax, text: &Rope, lines: Range<usize>) {
        self.store.fit(text);
        let mut run: Option<Range<usize>> = None;
        for line in lines.start..lines.end.min(text.len_lines()) {
            if self.store.known.contains_key(&line) {
                if let Some(run) = run.take() {
                    self.query(syntax, text, run);
                }
                continue;
            }
            let len = text.line(line).len_bytes();
            if len > HIGHLIGHT_LINE_LIMIT {
                if let Some(run) = run.take() {
                    self.query(syntax, text, run);
                }
                self.store.known.insert(
                    line,
                    Line {
                        len,
                        spans: Box::new([]),
                    },
                );
                continue;
            }
            run = Some(run.map_or(line..line + 1, |run| run.start..line + 1));
        }
        if let Some(run) = run {
            self.query(syntax, text, run);
        }
    }

    fn query(&mut self, syntax: &Syntax, text: &Rope, lines: Range<usize>) {
        #[cfg(test)]
        {
            self.queried += lines.len();
        }
        let first = text.line_to_byte(lines.start);
        let spans = glyph_syntax::highlights(syntax, text, first..text.line_to_byte(lines.end));
        let mut next = 0;
        let mut start = first;
        let slices = text.lines_at(lines.start);
        for (line, slice) in lines.zip(slices) {
            let len = slice.len_bytes();
            let end = start + len;
            let mut own = Vec::new();
            while let Some(span) = spans.get(next)
                && span.bytes.start < end
            {
                own.push(Span {
                    bytes: span.bytes.start.max(start) - start..span.bytes.end.min(end) - start,
                    highlight: span.highlight,
                });
                if span.bytes.end > end {
                    break;
                }
                next += 1;
            }
            self.store.known.insert(
                line,
                Line {
                    len,
                    spans: own.into(),
                },
            );
            start = end;
        }
    }

    /// The cached spans of `lines` in bytes of the text, sorted; spans
    /// of one highlight meeting at a line end are joined.
    pub(crate) fn collect(&self, text: &Rope, lines: Range<usize>) -> Vec<Span> {
        let mut out: Vec<Span> = Vec::new();
        let end = lines.end.min(text.len_lines());
        let mut at: Option<(usize, usize)> = None;
        for (&line, cached) in self.store.known.range(lines.start..end.max(lines.start)) {
            let start = match at {
                Some((next, byte)) if next == line => byte,
                _ => text.line_to_byte(line),
            };
            at = Some((line + 1, start + cached.len));
            for span in &cached.spans {
                let bytes = start + span.bytes.start..start + span.bytes.end;
                match out.last_mut() {
                    Some(last)
                        if last.bytes.end == bytes.start && last.highlight == span.highlight =>
                    {
                        last.bytes.end = bytes.end;
                    }
                    _ => out.push(Span {
                        bytes,
                        highlight: span.highlight,
                    }),
                }
            }
        }
        out
    }

    /// See `LineStore::edited`.
    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: &Rope, after: &Rope) {
        self.store.edited(changes, before, after);
    }

    /// Drops the lines of `text` that the byte ranges reach.
    pub(crate) fn drop_bytes(&mut self, text: &Rope, ranges: &[Range<usize>]) {
        self.store.drop_bytes(text, ranges);
    }

    /// Keeps the lines inside one of `ranges` only.
    pub(crate) fn keep(&mut self, ranges: &[Range<usize>]) {
        self.store.keep(ranges);
    }
}

impl<T> LineStore<T> {
    /// Starts over for a text of another line count than the store's.
    pub(crate) fn fit(&mut self, text: &Rope) {
        if self.lines != text.len_lines() {
            self.known.clear();
            self.lines = text.len_lines();
        }
    }

    /// After `changes` turned `before` into `after`: drops the lines the
    /// changes touched and renumbers the lines after them.
    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: &Rope, after: &Rope) {
        if self.lines != before.len_lines() {
            self.known.clear();
        }
        self.lines = after.len_lines();
        if self.known.is_empty() {
            return;
        }
        let touched = touched_lines(changes, before, after);
        let Some(first) = touched.first() else {
            return;
        };
        if touched.iter().all(|run| run.shift == 0) {
            for run in &touched {
                self.remove(run.old.clone());
            }
            return;
        }
        let tail = self.known.split_off(&first.old.start);
        let mut touched = touched.iter().peekable();
        let mut shift = 0;
        for (line, cached) in tail {
            while let Some(run) = touched.peek()
                && run.old.end <= line
            {
                shift = run.shift;
                touched.next();
            }
            if touched.peek().is_some_and(|run| run.old.start <= line) {
                continue;
            }
            if let Some(line) = line.checked_add_signed(shift) {
                self.known.insert(line, cached);
            }
        }
    }

    /// Drops the lines of `text` that the byte ranges reach.
    pub(crate) fn drop_bytes(&mut self, text: &Rope, ranges: &[Range<usize>]) {
        for range in ranges {
            let start = range.start.min(text.len_bytes());
            let end = range.end.clamp(start, text.len_bytes());
            let first = text.byte_to_line(start);
            let last = text.byte_to_line(end.saturating_sub(1).max(start));
            self.remove(first..last + 1);
        }
    }

    /// Drops `lines`.
    pub(crate) fn remove(&mut self, lines: Range<usize>) {
        while let Some((&line, _)) = self.known.range(lines.clone()).next() {
            self.known.remove(&line);
        }
    }

    /// Keeps the lines inside one of `ranges` only.
    pub(crate) fn keep(&mut self, ranges: &[Range<usize>]) {
        self.known
            .retain(|line, _| ranges.iter().any(|range| range.contains(line)));
    }
}

/// The old lines one run of deletes and inserts touched, and how far the
/// lines after it move.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Touched {
    pub(crate) old: Range<usize>,
    pub(crate) shift: isize,
}

pub(crate) fn touched_lines(changes: &ChangeSet, before: &Rope, after: &Rope) -> Vec<Touched> {
    let mut touched = Vec::new();
    let (mut old, mut new) = (0, 0);
    let mut run: Option<(usize, usize)> = None;
    let mut flush = |run: Option<(usize, usize)>, old_end: usize, new_end: usize| {
        if let Some((old_start, _)) = run {
            let first = line_at(before, old_start);
            let last = before.char_to_line(old_end);
            let new_last = after.char_to_line(new_end);
            touched.push(Touched {
                old: first..last + 1,
                shift: new_last.cast_signed() - last.cast_signed(),
            });
        }
    };
    for op in changes.ops() {
        match op {
            Operation::Retain(n) => {
                flush(run.take(), old, new);
                old += n;
                new += n;
            }
            Operation::Delete(n) => {
                run.get_or_insert((old, new));
                old += n;
            }
            Operation::Insert(text) => {
                run.get_or_insert((old, new));
                new += text.chars().count();
            }
        }
    }
    flush(run, old, new);
    touched
}

/// The line of the char at `pos`; at the start of a line after a lone
/// `\r` the line before, as a `\n` inserted there joins it.
fn line_at(text: &Rope, pos: usize) -> usize {
    let line = text.char_to_line(pos);
    if line > 0 && pos == text.line_to_char(line) && text.char(pos - 1) == '\r' {
        line - 1
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Edit;
    use glyph_syntax::{Changed, Grammar, input_edits, parse};
    use proptest::prelude::*;

    use super::*;

    const SAMPLE: &str = "fn a() {\n    let s = \"x\";\n}\n\nfn b() { 1 }\n";

    fn syntax(text: &Rope) -> Syntax {
        let mut syntax = Syntax::new(Grammar::Rust);
        if let Some(tree) = parse(Grammar::Rust, text, None) {
            syntax.set_tree(tree);
        }
        syntax
    }

    fn filled(text: &Rope) -> (Syntax, LineSpans) {
        let syntax = syntax(text);
        let mut cache = LineSpans::default();
        cache.fill(&syntax, text, 0..text.len_lines());
        (syntax, cache)
    }

    fn fresh(syntax: &Syntax, text: &Rope, line: usize) -> Vec<Span> {
        let start = text.line_to_byte(line);
        glyph_syntax::highlights(syntax, text, start..text.line_to_byte(line + 1))
            .into_iter()
            .map(|span| Span {
                bytes: span.bytes.start - start..span.bytes.end - start,
                highlight: span.highlight,
            })
            .collect()
    }

    fn edit(text: &Rope, edits: Vec<Edit>) -> (ChangeSet, Rope) {
        let changes =
            ChangeSet::from_edits(text.len_chars(), edits).unwrap_or_else(|err| panic!("{err}"));
        let mut after = text.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        (changes, after)
    }

    fn moved(text: &str, edits: Vec<Edit>) -> Vec<usize> {
        let before = Rope::from_str(text);
        let mut cache = LineSpans {
            store: LineStore {
                lines: before.len_lines(),
                ..LineStore::default()
            },
            ..LineSpans::default()
        };
        for line in 0..before.len_lines() {
            cache.store.known.insert(
                line,
                Line {
                    len: before.line(line).len_bytes(),
                    spans: Box::new([]),
                },
            );
        }
        let (changes, after) = edit(&before, edits);
        cache.edited(&changes, &before, &after);
        assert_eq!(cache.store.lines, after.len_lines());
        cache.cached()
    }

    #[test]
    fn edits_drop_their_lines_and_move_the_ones_after() {
        let text = "a\nb\nc\nd\n";
        assert_eq!(moved(text, vec![Edit::insert(2, "x")]), [0, 2, 3, 4]);
        assert_eq!(moved(text, vec![Edit::delete(2, 3)]), [0, 2, 3, 4]);
        assert_eq!(moved(text, vec![Edit::insert(3, "\nx")]), [0, 3, 4, 5]);
        assert_eq!(moved(text, vec![Edit::delete(3, 4)]), [0, 2, 3]);
        assert_eq!(moved(text, vec![Edit::delete(1, 6)]), [1]);
        assert_eq!(
            moved(text, vec![Edit::insert(0, "\n"), Edit::delete(5, 6)]),
            [2, 4]
        );
        assert_eq!(moved(text, vec![Edit::insert(8, "e")]), [0, 1, 2, 3]);
    }

    #[test]
    fn a_line_break_after_a_lone_cr_joins_the_line_before() {
        assert_eq!(moved("a\rb\nc\n", vec![Edit::insert(2, "\n")]), [2, 3]);
        assert_eq!(moved("a\nb\nc\n", vec![Edit::insert(2, "\n")]), [0, 3, 4]);
    }

    #[test]
    fn fill_queries_missing_lines_only_and_splits_at_line_ends() {
        let text = Rope::from_str(SAMPLE);
        let syntax = syntax(&text);
        let mut cache = LineSpans::default();
        cache.fill(&syntax, &text, 1..3);
        assert_eq!(cache.queried, 2);
        cache.fill(&syntax, &text, 0..9);
        assert_eq!(cache.queried, text.len_lines());
        for line in 0..text.len_lines() {
            assert_eq!(cache.get(line), Some(&fresh(&syntax, &text, line)[..]));
        }
        let whole = glyph_syntax::highlights(&syntax, &text, 0..text.len_bytes());
        assert_eq!(cache.collect(&text, 0..9), whole);
    }

    #[test]
    fn spans_crossing_lines_are_cut_and_joined_again() {
        let text = Rope::from_str("/* a\nb\nc */ fn f() {}\n");
        let (syntax, cache) = filled(&text);
        assert_eq!(cache.get(1).map(<[Span]>::len), Some(1));
        let whole = glyph_syntax::highlights(&syntax, &text, 0..text.len_bytes());
        assert_eq!(cache.collect(&text, 0..4), whole);
        assert_eq!(cache.collect(&text, 1..2)[0].bytes, 5..7);
    }

    #[test]
    fn long_lines_are_kept_empty() {
        let long = format!("// {}\n", "x".repeat(HIGHLIGHT_LINE_LIMIT));
        let text = Rope::from_str(&format!("fn a() {{}}\n{long}fn b() {{}}\n"));
        let (_, cache) = filled(&text);
        assert_eq!(cache.get(1), Some(&[][..]));
        assert_eq!(cache.queried, 3);
        assert_ne!(cache.get(2).map(<[Span]>::len), Some(0));
    }

    #[test]
    fn a_line_of_the_limit_is_highlighted() {
        let line = format!("// {}\n", "x".repeat(4092));
        assert_eq!(line.len(), 4096);
        let (_, cache) = filled(&Rope::from_str(&line));
        assert_eq!(cache.get(0).map(<[Span]>::len), Some(1));
    }

    #[test]
    fn spans_after_a_line_not_kept_lie_on_their_own_line() {
        let text = Rope::from_str(SAMPLE);
        let (syntax, mut cache) = filled(&text);
        cache.keep(&[0..1, 4..5]);
        let start = text.line_to_byte(4);
        let mut want = fresh(&syntax, &text, 0);
        want.extend(fresh(&syntax, &text, 4).into_iter().map(|span| Span {
            bytes: start + span.bytes.start..start + span.bytes.end,
            highlight: span.highlight,
        }));
        assert_eq!(cache.collect(&text, 0..6), want);
    }

    #[test]
    fn another_line_count_starts_over() {
        let text = Rope::from_str(SAMPLE);
        let (syntax, mut cache) = filled(&text);
        let other = Rope::from_str("fn a() {}\n");
        cache.fill(&syntax, &other, 0..1);
        assert_eq!(cache.cached(), [0]);
        let mut cache = filled(&text).1;
        let (changes, after) = edit(&other, vec![Edit::insert(0, "x")]);
        cache.edited(&changes, &other, &after);
        assert_eq!(cache.cached(), Vec::<usize>::new());
    }

    #[test]
    fn byte_ranges_drop_the_lines_they_reach() {
        let text = Rope::from_str(SAMPLE);
        let mut cache = filled(&text).1;
        let second = text.line_to_byte(1);
        cache.drop_bytes(
            &text,
            &[
                second..second + 1,
                text.line_to_byte(4)..text.line_to_byte(4),
            ],
        );
        assert_eq!(cache.cached(), [0, 2, 3, 5]);
        cache.drop_bytes(&text, &[0..text.line_to_byte(3), 1000..2000]);
        assert_eq!(cache.cached(), [3]);
        cache.keep(std::slice::from_ref(&(0..3)));
        assert_eq!(cache.cached(), Vec::<usize>::new());
    }

    fn piece() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec![
            "a", "fn ", "x()", " ", "\n", "\r", "\r\n", "\"", "/*", "/**", "*/", "*", "!", "{",
            "}", ";", "//", "///", "#[", "]", "1",
        ])
    }

    fn source() -> impl Strategy<Value = String> {
        prop::collection::vec(piece(), 0..40).prop_map(|pieces| pieces.concat())
    }

    /// Edits `text`, with `drawn` queries the lines a frame before the new
    /// tree does, and compares every kept line once the tree is there.
    fn kept_lines_match(
        text: &str,
        edits: Vec<(usize, usize, Option<String>)>,
        drawn: bool,
    ) -> Result<(), TestCaseError> {
        let before = Rope::from_str(text);
        let (mut syntax, mut cache) = filled(&before);
        let len = before.len_chars();
        let mut points: Vec<(usize, usize, Option<String>)> = edits
            .into_iter()
            .map(|(at, del, text)| {
                let from = at % (len + 1);
                (from, (from + del).min(len), text)
            })
            .collect();
        points.sort_by_key(|point| point.0);
        let mut sorted = Vec::new();
        let mut end = 0;
        for (from, to, text) in points {
            if from < end {
                continue;
            }
            end = to;
            sorted.push(Edit::replace(from, to, text.unwrap_or_default()));
        }
        let (changes, after) = edit(&before, sorted);
        syntax.edit(&input_edits(&changes, &before, syntax.tree()));
        cache.edited(&changes, &before, &after);
        if drawn {
            cache.fill(&syntax, &after, 0..after.len_lines());
        }
        let tree = parse(Grammar::Rust, &after, syntax.tree()).unwrap_or_else(|| panic!("no tree"));
        let old = syntax
            .set_tree(tree.clone())
            .unwrap_or_else(|| panic!("no tree"));
        cache.drop_bytes(&after, &Changed::between(&old, &tree, &after).highlights);
        for line in cache.cached() {
            prop_assert!(line < after.len_lines());
            prop_assert_eq!(
                cache.get(line).map(<[Span]>::to_vec),
                Some(fresh(&syntax, &after, line)),
                "line {} of {:?}",
                line,
                after.to_string()
            );
        }
        Ok(())
    }

    #[test]
    fn kept_lines_after_a_lone_cr_equal_a_fresh_query() {
        for drawn in [false, true] {
            kept_lines_match("\r*/\"fn fn */\n\" ", vec![(112, 2, None)], drawn)
                .unwrap_or_else(|err| panic!("{err}"));
        }
    }

    #[test]
    fn kept_lines_after_lone_crs_in_comments_equal_a_fresh_query() {
        for drawn in [false, true] {
            kept_lines_match(
                " \r{a{ //fn {/*\r/* \r/*\r  \rfn \rfn a  /////*fn \n{",
                vec![(235, 3, None)],
                drawn,
            )
            .unwrap_or_else(|err| panic!("{err}"));
        }
    }

    proptest! {
        #[test]
        fn kept_lines_equal_a_fresh_query_with_the_new_tree(
            text in source(),
            edits in prop::collection::vec((0usize..400, 0usize..4, prop::option::of(source())), 1..4),
            drawn in any::<bool>(),
        ) {
            kept_lines_match(&text, edits, drawn)?;
        }

        #[test]
        fn kept_lines_equal_a_fresh_query_after_one_typed_piece(
            text in source(),
            at in 0usize..400,
            typed in piece(),
            drawn in any::<bool>(),
        ) {
            kept_lines_match(&text, vec![(at, 0, Some(typed.to_owned()))], drawn)?;
        }
    }
}
