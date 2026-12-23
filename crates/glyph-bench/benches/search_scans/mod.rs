//! Bench-only stand-in for a candidate of change 305: a search that can be
//! stopped; none of this is product code.

use std::sync::atomic::{AtomicBool, Ordering};

use glyph_core::{Rope, RopeSlice};
use regex_cursor::engines::meta::{Cache, Regex};
use regex_cursor::regex_automata::Match;
use regex_cursor::regex_automata::util::syntax;
use regex_cursor::{Cursor, Input, RopeyCursor};
use regex_syntax::hir::{Class, Hir, HirKind};

/// A pattern compiled as `glyph_core::search::Query` does, and how far
/// its matches can reach.
#[derive(Debug)]
pub(crate) struct Pattern {
    regex: Regex,
    /// The most bytes of a match, if there is a most.
    longest: Option<usize>,
    /// No match holds a line break.
    one_line: bool,
}

impl Pattern {
    pub(crate) fn new(pattern: &str, ignores_case: bool) -> Self {
        let config = syntax::Config::new()
            .multi_line(true)
            .crlf(true)
            .unicode(true)
            .case_insensitive(ignores_case);
        let hir = syntax::parse_with(pattern, &config).expect("the pattern parses");
        Self {
            regex: Regex::builder()
                .syntax(config)
                .build(pattern)
                .expect("the pattern compiles"),
            longest: hir.properties().maximum_len(),
            one_line: !holds_break(&hir),
        }
    }

    /// Where every match starting before byte `at` has ended.
    fn end_before(&self, text: RopeSlice<'_>, at: usize) -> usize {
        let len = text.len_bytes();
        if at == 0 {
            return 0;
        }
        let by_length = self.longest.map_or(len, |longest| {
            let end = at.saturating_add(longest);
            if end >= len {
                len
            } else {
                text.char_to_byte(text.byte_to_char(end) + 1)
            }
        });
        if !self.one_line {
            return by_length;
        }
        let line = text.byte_to_line(at - 1);
        by_length.min(text.line_to_byte((line + 1).min(text.len_lines())))
    }
}

fn holds_break(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => false,
        HirKind::Literal(literal) => literal.0.iter().any(|byte| matches!(byte, b'\n' | b'\r')),
        HirKind::Class(Class::Unicode(class)) => ['\n', '\r'].iter().any(|c| {
            class
                .iter()
                .any(|range| (range.start()..=range.end()).contains(c))
        }),
        HirKind::Class(Class::Bytes(class)) => b"\n\r".iter().any(|byte| {
            class
                .iter()
                .any(|range| (range.start()..=range.end()).contains(byte))
        }),
        HirKind::Repetition(repetition) => holds_break(&repetition.sub),
        HirKind::Capture(capture) => holds_break(&capture.sub),
        HirKind::Concat(parts) | HirKind::Alternation(parts) => parts.iter().any(holds_break),
    }
}

/// A rope cursor that acts as if the text ended once `stop` is set.
struct Stopping<'a> {
    inner: RopeyCursor<'a>,
    stop: &'a AtomicBool,
}

impl Cursor for Stopping<'_> {
    fn chunk(&self) -> &[u8] {
        self.inner.chunk()
    }

    fn advance(&mut self) -> bool {
        !self.stop.load(Ordering::Relaxed) && self.inner.advance()
    }

    fn backtrack(&mut self) -> bool {
        self.inner.backtrack()
    }

    fn total_bytes(&self) -> Option<usize> {
        self.inner.total_bytes()
    }

    fn offset(&self) -> usize {
        self.inner.offset()
    }
}

/// A cursor that does not advance to a chunk starting past `end`, as in
/// `glyph_core::search`.
struct Until<C> {
    inner: C,
    end: usize,
}

impl<C: Cursor> Cursor for Until<C> {
    fn chunk(&self) -> &[u8] {
        self.inner.chunk()
    }

    fn utf8_aware(&self) -> bool {
        self.inner.utf8_aware()
    }

    fn advance(&mut self) -> bool {
        self.inner.offset() + self.inner.chunk().len() <= self.end && self.inner.advance()
    }

    fn backtrack(&mut self) -> bool {
        self.inner.backtrack()
    }

    fn total_bytes(&self) -> Option<usize> {
        self.inner.total_bytes()
    }

    fn offset(&self) -> usize {
        self.inner.offset()
    }
}

/// The first match that is not empty in `start..end`; each search on a
/// fresh input, as in `glyph_core::search`.
fn first<C: Cursor>(
    text: RopeSlice<'_>,
    regex: &Regex,
    cache: &mut Cache,
    start: usize,
    end: usize,
    cursor: impl Fn(usize) -> C,
) -> Option<Match> {
    let mut at = start;
    while at <= end {
        let mut input = Input::new(Until {
            inner: cursor(at),
            end,
        });
        input.set_span(at..end);
        let found = regex.search_with(cache, &mut input)?;
        if !found.is_empty() {
            return Some(found);
        }
        if found.end() >= end {
            return None;
        }
        at = text.char_to_byte(text.byte_to_char(found.end()) + 1);
    }
    None
}

pub(crate) type Found = (std::ops::Range<usize>, bool);

/// `find_next` without the widening, byte offsets and whether it wrapped,
/// that gives up soon after `stop` is set; its answer then means nothing.
pub(crate) fn next_stopping(
    text: &Rope,
    pattern: &Pattern,
    from: usize,
    bound: usize,
    stop: &AtomicBool,
) -> Option<Found> {
    let text = text.slice(..);
    let cursor = |at| Stopping {
        inner: RopeyCursor::at(text, at),
        stop,
    };
    let len = text.len_bytes();
    let start = text.char_to_byte(from.min(text.len_chars()));
    let end = start.saturating_add(bound).min(len);
    let mut cache = pattern.regex.create_cache();
    if let Some(found) = first(text, &pattern.regex, &mut cache, start, end, cursor) {
        return Some((found.range(), false));
    }
    if end < len {
        return None;
    }
    let budget = bound - (len - start);
    let end = budget.min(pattern.end_before(text, start));
    first(text, &pattern.regex, &mut cache, 0, end, cursor).map(|found| (found.range(), true))
}
