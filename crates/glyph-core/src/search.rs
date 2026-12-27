//! Regex search over a rope, in char offsets. Matches are never empty and
//! always widened to grapheme boundaries.

use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use regex_cursor::engines::meta::{Cache, Config, Regex};
use regex_cursor::regex_automata::util::captures::Captures;
use regex_cursor::regex_automata::util::interpolate;
use regex_cursor::regex_automata::util::prefilter::Prefilter;
use regex_cursor::regex_automata::util::syntax;
use regex_cursor::regex_automata::{Match, MatchKind, PatternID};
use regex_cursor::{Cursor, Input, RopeyCursor};
use regex_syntax::ast::{self, Ast, ClassSetItem};
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Class, Hir, HirKind, Repetition};

use crate::change::Edit;
use crate::grapheme::{snap_to_grapheme_next, snap_to_grapheme_prev};
use crate::selection::Range;
use crate::text::RopeSlice;

/// The first window a backward search scans before doubling it.
const BACK_WINDOW: usize = 64 * 1024;

/// The empty matches `Skips::limited` lets a search skip, each a search of
/// its own: about 20 ms.
const SKIP_LIMIT: usize = 50_000;

/// As `SKIP_LIMIT` for `Skips::few`: about 2 ms.
const FEW_SKIPS: usize = 5_000;

/// Why a pattern does not compile: the regex parser's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchError(String);

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for SearchError {}

/// A search gave up: its pattern matched empty more often than its `Skips`
/// allow, or it was told to stop, so whether there is another match is not
/// known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("search stopped: the pattern matches empty text")
    }
}

impl Error for Stopped {}

/// The empty matches searches may still skip, shared by all the searches
/// of one key, and what else stops them.
#[derive(Debug, Clone)]
pub struct Skips<'s> {
    left: Option<usize>,
    stop: Option<&'s AtomicBool>,
}

impl Skips<'static> {
    /// For the UI thread.
    #[must_use]
    pub const fn limited() -> Self {
        Self::at_most(SKIP_LIMIT)
    }

    /// For a search on the UI thread that another thread can finish.
    #[must_use]
    pub const fn few() -> Self {
        Self::at_most(FEW_SKIPS)
    }

    /// For a thread that blocks nobody.
    #[must_use]
    pub const fn unlimited() -> Self {
        Self {
            left: None,
            stop: None,
        }
    }

    const fn at_most(left: usize) -> Self {
        Self {
            left: Some(left),
            stop: None,
        }
    }
}

impl<'s> Skips<'s> {
    /// For a thread that blocks nobody, until `stop` is set: a search then
    /// ends within a chunk of the rope.
    #[must_use]
    pub const fn until(stop: &'s AtomicBool) -> Self {
        Self {
            left: None,
            stop: Some(stop),
        }
    }

    fn take(&mut self) -> Result<(), Stopped> {
        if let Some(left) = &mut self.left {
            *left = left.checked_sub(1).ok_or(Stopped)?;
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Stopped> {
        if is_set(self.stop) {
            return Err(Stopped);
        }
        Ok(())
    }
}

fn is_set(stop: Option<&AtomicBool>) -> bool {
    stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
}

/// A compiled pattern: multi-line, `^` and `$` at `\n`, `\r\n` and lone
/// `\r` breaks, Unicode on, and case-insensitive unless the pattern has
/// an uppercase letter.
#[derive(Debug, Clone)]
pub struct Query {
    pattern: String,
    regex: Regex,
    find: Find,
    reach: Reach,
    ignores_case: bool,
}

/// What finds the non-empty matches of a query.
#[derive(Debug, Clone)]
enum Find {
    /// The pattern's own regex, its empty matches skipped one by one.
    Own,
    /// A regex that matches only where the pattern's match is not empty,
    /// and the same there. Its groups are not the pattern's.
    Form(Regex),
    /// The pattern matches nothing but empty.
    Never,
}

impl Query {
    /// # Errors
    ///
    /// `SearchError` with the parser's message for an invalid pattern.
    pub fn new(pattern: &str) -> Result<Self, SearchError> {
        let ignores_case = !has_uppercase(pattern);
        let config = syntax::Config::new()
            .multi_line(true)
            .crlf(true)
            .unicode(true)
            .case_insensitive(ignores_case);
        let hir = syntax::parse_with(pattern, &config).map_err(|err| {
            SearchError(match err {
                regex_syntax::Error::Parse(err) => err.kind().to_string(),
                regex_syntax::Error::Translate(err) => err.kind().to_string(),
                err => err.to_string(),
            })
        })?;
        let regex = compile(&hir)?;
        let (find, reach) = Find::new(&hir);
        Ok(Self {
            pattern: pattern.to_owned(),
            find,
            reach,
            regex,
            ignores_case,
        })
    }

    #[must_use]
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Whether letters match either case: the pattern has no uppercase
    /// letter.
    #[must_use]
    pub const fn ignores_case(&self) -> bool {
        self.ignores_case
    }

    /// `None` when the pattern matches nothing but empty.
    fn engine(&self) -> Option<Engine<'_>> {
        let regex = match &self.find {
            Find::Own => &self.regex,
            Find::Form(regex) => regex,
            Find::Never => return None,
        };
        Some(Engine {
            regex,
            cache: regex.create_cache(),
        })
    }
}

fn compile(hir: &Hir) -> Result<Regex, SearchError> {
    Regex::builder()
        .configure(literal_search(hir))
        .build_many_from_hir(&[hir])
        .map_err(|err| {
            SearchError(if err.size_limit().is_some() {
                "the pattern is too large".to_owned()
            } else {
                err.to_string()
            })
        })
}

/// The literal search of `regex-cursor` 0.1.5 can find a wrong match where
/// two chunks meet when its literals differ in length. Such literals,
/// extracted as it does, are cut to the shortest and only say where a match
/// can start; the engine finds the match.
fn literal_search(hir: &Hir) -> Config {
    let config = Regex::config();
    let mut literals = Extractor::new().extract(hir);
    literals.optimize_for_prefix_by_preference();
    let shortest = literals.min_literal_len();
    if shortest.is_some() && shortest == literals.max_literal_len() {
        return config;
    }
    let config = config.auto_prefilter(false);
    let Some(shortest) = shortest else {
        return config;
    };
    literals.keep_first_bytes(shortest);
    literals.dedup();
    config.prefilter(
        literals
            .literals()
            .and_then(|literals| Prefilter::new(MatchKind::LeftmostFirst, literals)),
    )
}

/// What finds a query's non-empty matches, with the cache all the scans of
/// one search share.
struct Engine<'q> {
    regex: &'q Regex,
    cache: Cache,
}

impl Find {
    /// With the reach of the matches it finds.
    fn new(hir: &Hir) -> (Self, Reach) {
        let own = Reach::of(hir);
        if !matches_empty(hir) {
            return (Self::Own, own);
        }
        match non_empty(hir, false) {
            Some(form) if never_matches(&form) => (Self::Never, own),
            Some(form) => {
                let reach = Reach::of(&form);
                compile(&form).map_or((Self::Own, own), |regex| (Self::Form(regex), reach))
            }
            None => (Self::Own, own),
        }
    }
}

/// How far a match can reach from where it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reach {
    /// The most bytes of a match, if there is a most.
    longest: Option<usize>,
    /// No match holds a line break.
    one_line: bool,
}

impl Reach {
    fn of(hir: &Hir) -> Self {
        Self {
            longest: hir.properties().maximum_len(),
            one_line: !holds_break(hir),
        }
    }

    /// A byte by which every match starting before byte `at` has ended.
    fn end_before(self, text: RopeSlice<'_>, at: usize) -> usize {
        if at == 0 {
            return 0;
        }
        let len = text.len_bytes();
        let by_length = self
            .longest
            .map(|longest| at.saturating_add(longest))
            .filter(|&end| end < len)
            .map_or(len, |end| text.char_to_byte(text.byte_to_char(end) + 1));
        if !self.one_line {
            return by_length;
        }
        let line = text.byte_to_line(at - 1);
        by_length.min(text.line_to_byte(line + 1))
    }

    /// A byte before which no match ending after byte `at` starts.
    fn start_after(self, text: RopeSlice<'_>, at: usize) -> usize {
        if at >= text.len_bytes() {
            return at;
        }
        let by_length = self.longest.map_or(0, |longest| {
            text.char_to_byte(text.byte_to_char(at.saturating_sub(longest)))
        });
        if !self.one_line {
            return by_length;
        }
        by_length.max(text.line_to_byte(text.byte_to_line(at)))
    }
}

/// Whether a match of `hir` can hold a char that ends a line of the rope.
fn holds_break(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => false,
        HirKind::Literal(literal) => literal.0.iter().any(|byte| matches!(byte, b'\n' | b'\r')),
        HirKind::Class(Class::Unicode(class)) => class.iter().any(|range| {
            ['\n', '\r']
                .iter()
                .any(|c| (range.start()..=range.end()).contains(c))
        }),
        HirKind::Class(Class::Bytes(class)) => class.iter().any(|range| {
            b"\n\r"
                .iter()
                .any(|byte| (range.start()..=range.end()).contains(byte))
        }),
        HirKind::Repetition(repetition) => holds_break(&repetition.sub),
        HirKind::Capture(capture) => holds_break(&capture.sub),
        HirKind::Concat(parts) | HirKind::Alternation(parts) => parts.iter().any(holds_break),
    }
}

fn matches_empty(hir: &Hir) -> bool {
    hir.properties().minimum_len() == Some(0)
}

fn only_matches_empty(hir: &Hir) -> bool {
    hir.properties().maximum_len() == Some(0)
}

fn never_matches(hir: &Hir) -> bool {
    hir.properties().minimum_len().is_none()
}

/// Whether `hir` matches at every position, if only empty.
fn always_matches(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Empty => true,
        HirKind::Repetition(repetition) => repetition.min == 0 || always_matches(&repetition.sub),
        HirKind::Capture(capture) => always_matches(&capture.sub),
        HirKind::Concat(parts) => parts.iter().all(always_matches),
        HirKind::Alternation(branches) => branches.iter().any(always_matches),
        HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => false,
    }
}

/// An expression that matches at a position what `hir` prefers there when
/// that is not empty, and nothing when it is. `None` when no simple one is
/// known to.
///
/// With `retried` an assertion follows and can refuse the preferred match
/// for a later one, so the form has to keep all the non-empty ones in
/// order, and `hir` may prefer an empty one only after all of them.
fn non_empty(hir: &Hir, retried: bool) -> Option<Hir> {
    if !matches_empty(hir) {
        return Some(hir.clone());
    }
    if only_matches_empty(hir) {
        return Some(Hir::fail());
    }
    match hir.kind() {
        HirKind::Capture(capture) => non_empty(&capture.sub, retried),
        HirKind::Repetition(repetition) if repetition.min == 0 => {
            if !repetition.greedy {
                return (!retried).then(Hir::fail);
            }
            if repetition.max == Some(1) {
                return non_empty(&repetition.sub, retried);
            }
            (!matches_empty(&repetition.sub)).then(|| {
                Hir::repetition(Repetition {
                    min: 1,
                    ..repetition.clone()
                })
            })
        }
        HirKind::Alternation(branches) => {
            let reached = if retried {
                None
            } else {
                branches.iter().position(always_matches)
            };
            let (last, before) =
                branches[..reached.map_or(branches.len(), |idx| idx + 1)].split_last()?;
            if before.iter().any(matches_empty) {
                return None;
            }
            let last = non_empty(last, retried)?;
            let mut kept = before.to_vec();
            if !never_matches(&last) {
                kept.push(last);
            }
            Some(Hir::alternation(kept))
        }
        HirKind::Concat(parts) => {
            let idx = parts.iter().position(|part| !only_matches_empty(part))?;
            let after = &parts[idx + 1..];
            if !after.iter().all(only_matches_empty) {
                return None;
            }
            let form = non_empty(&parts[idx], retried || !after.is_empty())?;
            if never_matches(&form) {
                return Some(form);
            }
            let mut parts = parts.clone();
            parts[idx] = form;
            Some(Hir::concat(parts))
        }
        _ => None,
    }
}

/// Whether a literal of the pattern is an uppercase letter; escapes such
/// as `\W` and class names such as `\p{Greek}` do not count.
fn has_uppercase(pattern: &str) -> bool {
    struct Upper(bool);

    impl ast::Visitor for Upper {
        type Output = bool;
        type Err = ();

        fn finish(self) -> Result<bool, ()> {
            Ok(self.0)
        }

        fn visit_pre(&mut self, ast: &Ast) -> Result<(), ()> {
            if let Ast::Literal(lit) = ast {
                self.0 |= lit.c.is_uppercase();
            }
            Ok(())
        }

        fn visit_class_set_item_pre(&mut self, item: &ClassSetItem) -> Result<(), ()> {
            match item {
                ClassSetItem::Literal(lit) => self.0 |= lit.c.is_uppercase(),
                ClassSetItem::Range(range) => {
                    self.0 |= range.start.c.is_uppercase() || range.end.c.is_uppercase();
                }
                _ => {}
            }
            Ok(())
        }
    }

    ast::parse::Parser::new()
        .parse(pattern)
        .ok()
        .and_then(|ast| ast::visit(&ast, Upper(false)).ok())
        .unwrap_or_else(|| pattern.chars().any(char::is_uppercase))
}

/// `text` with every regex meta character escaped.
#[must_use]
pub fn escape(text: &str) -> String {
    regex_syntax::escape(text)
}

/// A match a search went to, and whether it wrapped around the text end
/// to find it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub range: Range,
    pub wrapped: bool,
}

/// What a search over a bounded part of a text found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Searched {
    pub found: Option<Found>,
    /// Whether a search without a bound finds the same. If not, there may
    /// be a match out of reach, or `found` may be cut short or not the
    /// nearest.
    pub sure: bool,
}

/// Every match of a text in order, and whether more were left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllMatches {
    pub ranges: Vec<Range>,
    pub capped: bool,
}

/// A rope cursor that does not advance to a chunk starting past `end`:
/// `regex-cursor` 0.1.5 does while it compares literals, and overflows. A
/// chunk starting at `end` stays readable, for `$` and `\b` there. Once
/// `stop` is set the text seems to end at the furthest chunk read, so the
/// engine finishes with what it has.
struct Until<'a> {
    inner: RopeyCursor<'a>,
    end: usize,
    stop: Option<&'a AtomicBool>,
    furthest: usize,
}

impl Cursor for Until<'_> {
    fn chunk(&self) -> &[u8] {
        self.inner.chunk()
    }

    fn utf8_aware(&self) -> bool {
        self.inner.utf8_aware()
    }

    fn advance(&mut self) -> bool {
        let next = self.inner.offset() + self.inner.chunk().len();
        if next > self.end || (next > self.furthest && is_set(self.stop)) {
            return false;
        }
        self.furthest = self.furthest.max(next);
        self.inner.advance()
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

fn input<'a>(
    text: RopeSlice<'a>,
    start: usize,
    end: usize,
    stop: Option<&'a AtomicBool>,
) -> Input<Until<'a>> {
    let inner = RopeyCursor::at(text, start);
    let furthest = inner.offset();
    let mut input = Input::new(Until {
        inner,
        end,
        stop,
        furthest,
    });
    input.set_span(start..end);
    input
}

/// Where the next search of a scan over `..end` starts. Each search gets
/// a fresh input: `regex-cursor` 0.1.5's own iterators reuse one cursor
/// and in some texts lose a match starting right at the previous one's
/// end, such as `"\u{301}é\u{301}"` twice in a row.
struct Scan<'a> {
    text: RopeSlice<'a>,
    at: Option<usize>,
    end: usize,
}

impl<'a> Scan<'a> {
    const fn new(text: RopeSlice<'a>, start: usize, end: usize) -> Self {
        Self {
            text,
            at: Some(start),
            end,
        }
    }

    fn input(&self, stop: Option<&'a AtomicBool>) -> Option<Input<Until<'a>>> {
        self.at.map(|at| input(self.text, at, self.end, stop))
    }

    /// Moves past what the last search found, one char on after an empty
    /// match; the match unless it is empty. What a stopped search found
    /// means nothing.
    fn pass(
        &mut self,
        found: Option<Match>,
        skips: &mut Skips<'_>,
    ) -> Result<Option<Match>, Stopped> {
        if let Err(stopped) = skips.check() {
            self.at = None;
            return Err(stopped);
        }
        match found {
            Some(m) if !m.is_empty() => {
                self.at = Some(m.end());
                return Ok(found);
            }
            Some(m) if m.end() < self.end => {
                self.at = None;
                skips.take()?;
                let next = self.text.char_to_byte(self.text.byte_to_char(m.end()) + 1);
                self.at = Some(next).filter(|&next| next <= self.end);
            }
            _ => self.at = None,
        }
        Ok(None)
    }
}

struct Matches<'a, 'q, 's> {
    scan: Scan<'a>,
    engine: &'a mut Engine<'q>,
    skips: &'a mut Skips<'s>,
}

impl Iterator for Matches<'_, '_, '_> {
    type Item = Result<Match, Stopped>;

    fn next(&mut self) -> Option<Self::Item> {
        let Engine { regex, cache } = &mut *self.engine;
        loop {
            let mut input = self.scan.input(self.skips.stop)?;
            let found = regex.search_with(cache, &mut input);
            if let Some(item) = self.scan.pass(found, self.skips).transpose() {
                return Some(item);
            }
        }
    }
}

/// The non-empty matches of the bytes `start..end`; nothing follows a
/// `Stopped`.
const fn matches<'a, 'q, 's>(
    text: RopeSlice<'a>,
    engine: &'a mut Engine<'q>,
    start: usize,
    end: usize,
    skips: &'a mut Skips<'s>,
) -> Matches<'a, 'q, 's> {
    Matches {
        scan: Scan::new(text, start, end),
        engine,
        skips,
    }
}

fn widen(text: RopeSlice<'_>, m: Match) -> Range {
    Range::new(
        snap_to_grapheme_prev(text, text.byte_to_char(m.start())),
        snap_to_grapheme_next(text, text.byte_to_char(m.end())),
    )
}

/// Ranges sorted by start, overlapping ones merged.
fn merge(ranges: &mut Vec<Range>, range: Range) {
    match ranges.last_mut() {
        Some(last) if range.from() < last.to() => {
            *last = Range::new(last.from(), last.to().max(range.to()));
        }
        _ => ranges.push(range),
    }
}

/// The start of the char byte `at` is in.
fn char_start(text: RopeSlice<'_>, at: usize) -> usize {
    text.char_to_byte(text.byte_to_char(at))
}

fn byte_of(text: RopeSlice<'_>, char_idx: usize) -> usize {
    text.char_to_byte(char_idx.min(text.len_chars()))
}

/// The first match starting at or after `from`, else the first one from
/// the text start, scanning at most about `bound` bytes in all. After
/// wrapping it scans only as far as a match from before `from` can reach.
///
/// # Errors
///
/// `Stopped` when `skips` ran out or were stopped.
pub fn find_next(
    text: RopeSlice<'_>,
    query: &Query,
    from: usize,
    bound: usize,
    skips: &mut Skips<'_>,
) -> Result<Searched, Stopped> {
    let Some(mut engine) = query.engine() else {
        return Ok(Searched {
            found: None,
            sure: true,
        });
    };
    let len = text.len_bytes();
    let start = byte_of(text, from);
    let mut first = |start: usize, end: usize, whole: usize, wrapped| {
        let m = matches(text, &mut engine, start, end, &mut *skips)
            .next()
            .transpose()?;
        let reach = m.map_or(whole, |m| {
            query.reach.end_before(text, m.start() + 1).min(whole)
        });
        Ok(Searched {
            found: m.map(|m| Found {
                range: widen(text, m),
                wrapped,
            }),
            sure: reach <= end,
        })
    };
    let end = char_start(text, start.saturating_add(bound).min(len));
    let ahead = first(start, end, len, false)?;
    if ahead.found.is_some() || end < len {
        return Ok(ahead);
    }
    let whole = query.reach.end_before(text, start);
    let budget = bound.saturating_sub(len - start);
    first(0, char_start(text, budget.min(whole)), whole, true)
}

/// The last match ending at or before `from`, else the last one of the
/// text, scanning at most about `bound` bytes in all. It is the last one
/// forward iteration from the text start finds, except for a match
/// crossing lines that such iteration would skip.
///
/// # Errors
///
/// `Stopped` when `skips` ran out or were stopped.
pub fn find_prev(
    text: RopeSlice<'_>,
    query: &Query,
    from: usize,
    bound: usize,
    skips: &mut Skips<'_>,
) -> Result<Searched, Stopped> {
    find_prev_in(text, query, from, bound, BACK_WINDOW, skips)
}

fn find_prev_in(
    text: RopeSlice<'_>,
    query: &Query,
    from: usize,
    bound: usize,
    window: usize,
    skips: &mut Skips<'_>,
) -> Result<Searched, Stopped> {
    let Some(mut engine) = query.engine() else {
        return Ok(Searched {
            found: None,
            sure: true,
        });
    };
    let len = text.len_bytes();
    let end = byte_of(text, from);
    let mut last = |end: usize, limit: usize, whole: usize, wrapped| {
        let Last { found, settled } = last_match(
            text,
            &mut engine,
            query.reach,
            end,
            limit,
            window,
            &mut *skips,
        )?;
        Ok(Searched {
            found: found.map(|m| Found {
                range: widen(text, m),
                wrapped,
            }),
            sure: settled || limit <= whole,
        })
    };
    let limit = char_start(text, end.saturating_sub(bound));
    let before = last(end, limit, 0, false)?;
    if before.found.is_some() || limit > 0 {
        return Ok(before);
    }
    let whole = query.reach.start_after(text, end);
    let budget = bound.saturating_sub(end);
    let limit = char_start(text, len.saturating_sub(budget)).max(whole);
    last(len, limit, whole, true)
}

/// What `last_match` found, and whether it finds the same with any lower
/// `limit`.
struct Last {
    found: Option<Match>,
    settled: bool,
}

/// The last match ending at or before byte `end`, not starting before
/// `limit`. Windows start at line starts and double; a hit counts once it
/// starts past its window's first line, where a match from before the
/// window cannot have changed what iteration finds, or the window reached
/// `limit`. A window ends where no match starting before what the one
/// before it left open can reach, so it reads little text again.
fn last_match(
    text: RopeSlice<'_>,
    engine: &mut Engine<'_>,
    reach: Reach,
    end: usize,
    limit: usize,
    window: usize,
    skips: &mut Skips<'_>,
) -> Result<Last, Stopped> {
    let mut size = window.max(1);
    let mut scan_end = end;
    let mut scanned = None;
    loop {
        let want = end.saturating_sub(size).max(limit);
        size = size.saturating_mul(2);
        let line = text.byte_to_line(want);
        let start = text.line_to_byte(line).max(limit);
        if scanned == Some(start) {
            continue;
        }
        scanned = Some(start);
        let first_line_end = text.line_to_byte((line + 1).min(text.len_lines()));
        let last = matches(text, engine, start, scan_end, skips)
            .last()
            .transpose()?;
        let past = last.is_some_and(|m| m.start() >= first_line_end);
        if past || start == limit {
            return Ok(Last {
                found: last,
                settled: past && (start > limit || reach.one_line),
            });
        }
        let open = last.map_or(start, |m| m.end());
        scan_end = scan_end.min(reach.end_before(text, open));
    }
}

/// Every match from the text start, at most `cap`, scanning at most
/// `bound` bytes and skipping any number of empty ones.
#[must_use]
pub fn find_all(text: RopeSlice<'_>, query: &Query, bound: usize, cap: usize) -> AllMatches {
    let end = bound.min(text.len_bytes());
    let mut all = AllMatches::default();
    let Some(mut engine) = query.engine() else {
        return all;
    };
    let mut skips = Skips::unlimited();
    for m in matches(text, &mut engine, 0, end, &mut skips).map_while(Result::ok) {
        if all.ranges.len() == cap {
            all.capped = true;
            break;
        }
        merge(&mut all.ranges, widen(text, m));
    }
    all
}

/// The matches inside `range`; the text around it counts for `^`, `$`
/// and `\b`.
///
/// # Errors
///
/// `Stopped` when `skips` ran out.
pub fn matches_in(
    text: RopeSlice<'_>,
    query: &Query,
    range: Range,
    skips: &mut Skips<'_>,
) -> Result<Vec<Range>, Stopped> {
    let (start, end) = (byte_of(text, range.from()), byte_of(text, range.to()));
    let mut ranges = Vec::new();
    let Some(mut engine) = query.engine() else {
        return Ok(ranges);
    };
    for m in matches(text, &mut engine, start, end, skips) {
        merge(&mut ranges, widen(text, m?));
    }
    Ok(ranges)
}

/// An edit for every match inside `range`, as `matches_in` finds them but
/// not widened: the match replaced by `replacement` with `$1`, `${name}`
/// and `$$` filled in from its groups.
///
/// # Errors
///
/// `Stopped` when `skips` ran out.
pub fn replacements(
    text: RopeSlice<'_>,
    query: &Query,
    range: Range,
    replacement: &str,
    skips: &mut Skips<'_>,
) -> Result<Vec<Edit>, Stopped> {
    let (start, end) = (byte_of(text, range.from()), byte_of(text, range.to()));
    let mut edits = Vec::new();
    let Some(mut engine) = query.engine() else {
        return Ok(edits);
    };
    let mut cache = query.regex.create_cache();
    let mut caps = query.regex.create_captures();
    if matches!(query.find, Find::Own) {
        let mut scan = Scan::new(text, start, end);
        while let Some(mut input) = scan.input(skips.stop) {
            query
                .regex
                .search_captures_with(&mut cache, &mut input, &mut caps);
            if let Some(m) = scan.pass(caps.get_match(), skips)? {
                edits.push(filled(text, m, &caps, replacement));
            }
        }
    } else {
        for m in matches(text, &mut engine, start, end, skips) {
            let m = m?;
            query.regex.search_captures_with(
                &mut cache,
                &mut input(text, m.start(), end, None),
                &mut caps,
            );
            edits.push(filled(text, m, &caps, replacement));
        }
    }
    Ok(edits)
}

/// `m` replaced by `replacement` with the groups of `caps` filled in.
fn filled(text: RopeSlice<'_>, m: Match, caps: &Captures, replacement: &str) -> Edit {
    let mut value = String::new();
    interpolate::string(
        replacement,
        |group, dst| {
            if let Some(span) = caps.get_group(group) {
                dst.extend(text.byte_slice(span.start..span.end).chunks());
            }
        },
        |name| caps.group_info().to_index(PatternID::ZERO, name),
        &mut value,
    );
    Edit::replace(
        text.byte_to_char(m.start()),
        text.byte_to_char(m.end()),
        value,
    )
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::change::ChangeSet;
    use crate::text::Rope;

    const ALL: usize = usize::MAX;
    const NOTHING: Searched = Searched {
        found: None,
        sure: true,
    };

    fn query(pattern: &str) -> Query {
        Query::new(pattern).unwrap_or_else(|err| panic!("{pattern}: {err}"))
    }

    fn engine(query: &Query) -> Engine<'_> {
        query
            .engine()
            .unwrap_or_else(|| panic!("{} matches only empty", query.pattern()))
    }

    fn find_next(text: RopeSlice<'_>, query: &Query, from: usize, bound: usize) -> Option<Found> {
        super::find_next(text, query, from, bound, &mut Skips::limited())
            .unwrap_or_else(|err| panic!("{}: {err}", query.pattern()))
            .found
    }

    fn find_prev(text: RopeSlice<'_>, query: &Query, from: usize, bound: usize) -> Option<Found> {
        find_prev_in(text, query, from, bound, BACK_WINDOW)
    }

    fn find_prev_in(
        text: RopeSlice<'_>,
        query: &Query,
        from: usize,
        bound: usize,
        window: usize,
    ) -> Option<Found> {
        super::find_prev_in(text, query, from, bound, window, &mut Skips::limited())
            .unwrap_or_else(|err| panic!("{}: {err}", query.pattern()))
            .found
    }

    fn matches_in(text: RopeSlice<'_>, query: &Query, range: Range) -> Vec<Range> {
        super::matches_in(text, query, range, &mut Skips::limited())
            .unwrap_or_else(|err| panic!("{}: {err}", query.pattern()))
    }

    fn replacements(
        text: RopeSlice<'_>,
        query: &Query,
        range: Range,
        replacement: &str,
    ) -> Vec<Edit> {
        super::replacements(text, query, range, replacement, &mut Skips::limited())
            .unwrap_or_else(|err| panic!("{}: {err}", query.pattern()))
    }

    const fn r(from: usize, to: usize) -> Range {
        Range::new(from, to)
    }

    fn all(text: &str, pattern: &str) -> Vec<(usize, usize)> {
        let rope = Rope::from_str(text);
        find_all(rope.slice(..), &query(pattern), ALL, ALL)
            .ranges
            .iter()
            .map(|range| (range.from(), range.to()))
            .collect()
    }

    fn next(text: &str, pattern: &str, from: usize) -> Option<(usize, usize, bool)> {
        let rope = Rope::from_str(text);
        find_next(rope.slice(..), &query(pattern), from, ALL)
            .map(|found| (found.range.from(), found.range.to(), found.wrapped))
    }

    fn prev(text: &str, pattern: &str, from: usize) -> Option<(usize, usize, bool)> {
        let rope = Rope::from_str(text);
        find_prev(rope.slice(..), &query(pattern), from, ALL)
            .map(|found| (found.range.from(), found.range.to(), found.wrapped))
    }

    #[test]
    fn smart_case() {
        assert_eq!(all("Foo foo FOO", "foo"), [(0, 3), (4, 7), (8, 11)]);
        assert_eq!(all("Foo foo FOO", "Foo"), [(0, 3)]);
        assert_eq!(all("Foo foo FOO", "(?-i)foo"), [(4, 7)]);
        assert_eq!(all("a-B c", r"\W"), [(1, 2), (3, 4)]);
        assert_eq!(all("a-B c", r"[A-Z]"), [(2, 3)]);
        assert_eq!(all("ΑΒγ", r"\p{Greek}"), [(0, 1), (1, 2), (2, 3)]);
        assert_eq!(all("Ärger ärger", "ärger"), [(0, 5), (6, 11)]);
        assert_eq!(all("Ärger ärger", "Ärger"), [(0, 5)]);
        assert!(has_uppercase("a[B]"));
        assert!(!has_uppercase(r"\S\D\B\pL"));
        assert!(has_uppercase("[A-z]"));
        assert!(has_uppercase("[0-Z]"));
        assert!(!has_uppercase("[0-z]"));
        assert!(query("foo").ignores_case());
        assert!(query(r"\W").ignores_case());
        assert!(!query("Foo").ignores_case());
    }

    #[test]
    fn unicode_classes() {
        assert_eq!(all("ab12 ٣", r"\d+"), [(2, 4), (5, 6)]);
        assert_eq!(all("über straße", r"\w+"), [(0, 4), (5, 11)]);
        assert_eq!(all("x ünd y", r"\bünd\b"), [(2, 5)]);
    }

    #[test]
    fn line_anchors_on_every_break() {
        let text = "ab\ncd\r\nef\rgh";
        assert_eq!(all(text, "^."), [(0, 1), (3, 4), (7, 8), (10, 11)]);
        assert_eq!(all(text, ".$"), [(1, 2), (4, 5), (8, 9), (11, 12)]);
        assert_eq!(all(text, "d$"), [(4, 5)]);
        assert_eq!(all(text, "^c"), [(3, 4)]);
        assert_eq!(all("a\r\nb", r"\n"), [(1, 3)]);
    }

    #[test]
    fn invalid_patterns_name_the_problem() {
        let err = Query::new("a(b").err().map(|err| err.to_string());
        assert_eq!(err.as_deref(), Some("unclosed group"));
        let err = Query::new("[z-a]").err().map(|err| err.to_string());
        assert_eq!(
            err.as_deref(),
            Some("invalid character class range, the start must be <= the end")
        );
        let err = Query::new(r"\p{Nope}").err().map(|err| err.to_string());
        assert_eq!(err.as_deref(), Some("Unicode property not found"));
        assert_eq!(query("a+").pattern(), "a+");
    }

    #[test]
    fn next_from_inside_before_and_after_matches() {
        let text = "foo bar foo";
        assert_eq!(next(text, "foo", 0), Some((0, 3, false)));
        assert_eq!(next(text, "foo", 1), Some((8, 11, false)));
        assert_eq!(next(text, "foo", 3), Some((8, 11, false)));
        assert_eq!(next(text, "foo", 8), Some((8, 11, false)));
        assert_eq!(next(text, "foo", 9), Some((0, 3, true)));
        assert_eq!(next(text, "foo", 11), Some((0, 3, true)));
        assert_eq!(next(text, "foo", 99), Some((0, 3, true)));
        assert_eq!(next(text, "baz", 0), None);
        assert_eq!(next("", "a", 0), None);
    }

    #[test]
    fn prev_from_inside_before_and_after_matches() {
        let text = "foo bar foo";
        assert_eq!(prev(text, "foo", 11), Some((8, 11, false)));
        assert_eq!(prev(text, "foo", 10), Some((0, 3, false)));
        assert_eq!(prev(text, "foo", 3), Some((0, 3, false)));
        assert_eq!(prev(text, "foo", 2), Some((8, 11, true)));
        assert_eq!(prev(text, "foo", 0), Some((8, 11, true)));
        assert_eq!(prev(text, "baz", 11), None);
        assert_eq!(prev("", "a", 0), None);
    }

    #[test]
    fn the_bound_cuts_scans_short() {
        let rope = Rope::from_str("xxxxxxxxxx foo");
        let text = rope.slice(..);
        let q = query("foo");
        assert_eq!(find_next(text, &q, 0, 5), None);
        assert_eq!(find_next(text, &q, 0, 14).map(|f| f.range), Some(r(11, 14)));
        assert_eq!(find_next(text, &q, 12, 2), None);
        assert_eq!(find_next(text, &q, 12, 13), None);
        assert_eq!(
            find_next(rope.slice(..), &q, 12, 16).map(|f| f.wrapped),
            Some(true)
        );
        let rope = Rope::from_str("foo xxxxxxxxxx");
        let text = rope.slice(..);
        assert_eq!(find_prev(text, &q, 14, 5), None);
        assert_eq!(find_prev(text, &q, 14, 14).map(|f| f.range), Some(r(0, 3)));
        assert_eq!(find_prev(text, &q, 2, 2), None);
        assert_eq!(find_prev(text, &q, 2, 13), None);
        assert_eq!(find_prev(text, &q, 2, 16).map(|f| f.wrapped), Some(true));
        let rope = Rope::from_str("foo foo foo");
        let all = find_all(rope.slice(..), &q, 7, ALL);
        assert_eq!(all.ranges, [r(0, 3), r(4, 7)]);
    }

    #[test]
    fn a_bounded_search_says_whether_it_is_sure() {
        let next = |text: &str, pattern: &str, from, bound| {
            let rope = Rope::from_str(text);
            super::find_next(
                rope.slice(..),
                &query(pattern),
                from,
                bound,
                &mut Skips::limited(),
            )
            .map(|searched| {
                let found = searched.found.map(|f| (f.range.from(), f.range.to()));
                (found, searched.sure)
            })
        };
        assert_eq!(next("xxxxxx foo", "foo", 0, 5), Ok((None, false)));
        assert_eq!(next("xxxxxx foo", "bar", 0, ALL), Ok((None, true)));
        assert_eq!(next("x foo xxxx", "foo", 0, 7), Ok((Some((2, 5)), true)));
        assert_eq!(next("aaaaaaaaaa", "a+", 0, 4), Ok((Some((0, 4)), false)));
        assert_eq!(next("aa\naaaaaa", "a+", 0, 4), Ok((Some((0, 2)), true)));
        assert_eq!(
            next("ab xxxxx c", "a.*c|b", 0, 4),
            Ok((Some((1, 2)), false))
        );
        assert_eq!(next("foo\nxxxxxx", "foo", 4, 8), Ok((None, false)));
        assert_eq!(next("foo\nxxxxxx", "foo", 4, 10), Ok((Some((0, 3)), true)));
        assert_eq!(next("xxxxxxxxxx", r"\b", 0, 1), Ok((None, true)));
        let prev = |text: &str, pattern: &str, from, bound, window| {
            let rope = Rope::from_str(text);
            super::find_prev_in(
                rope.slice(..),
                &query(pattern),
                from,
                bound,
                window,
                &mut Skips::limited(),
            )
            .map(|searched| {
                let found = searched.found.map(|f| (f.range.from(), f.range.to()));
                (found, searched.sure)
            })
        };
        assert_eq!(prev("foo xxxxxx", "foo", 10, 5, 1), Ok((None, false)));
        assert_eq!(prev("foo xxxxxx", "bar", 10, ALL, 1), Ok((None, true)));
        assert_eq!(
            prev("aaaaaaaaaa", "a+", 10, 4, 1),
            Ok((Some((6, 10)), false))
        );
        assert_eq!(
            prev("xxxx\naa xx", "a+", 10, 7, 1),
            Ok((Some((5, 7)), true))
        );
        assert_eq!(
            prev("xxxx\naa xx", r"\s?a+", 10, 7, 9),
            Ok((Some((4, 7)), false))
        );
        assert_eq!(
            prev("a\nb\nc\nd\nfoo", r"\s?foo", 11, 9, 6),
            Ok((Some((7, 11)), true))
        );
    }

    #[test]
    fn a_set_stop_ends_a_search() {
        let rope = Rope::from_str(&format!("{}ab", "c d\n".repeat(10_000)));
        let text = rope.slice(..);
        for pattern in ["ab", "a*b*", r"\bab\b", "(?s)c.*b"] {
            let q = query(pattern);
            let stop = AtomicBool::new(false);
            let next = || super::find_next(text, &q, 1, ALL, &mut Skips::until(&stop));
            let prev = || super::find_prev(text, &q, 39_999, ALL, &mut Skips::until(&stop));
            assert!(next().is_ok_and(|searched| searched.found.is_some()));
            assert!(prev().is_ok_and(|searched| searched.found.is_some()));
            stop.store(true, Ordering::Relaxed);
            assert_eq!(next(), Err(Stopped), "{pattern}");
            assert_eq!(prev(), Err(Stopped), "{pattern}");
        }
    }

    #[test]
    fn a_stop_ends_the_text_at_the_furthest_chunk_read() {
        let rope = Rope::from_str(&"x".repeat(10_000));
        assert!(rope.chunks().count() > 3);
        let stop = AtomicBool::new(false);
        let mut cursor = Until {
            inner: RopeyCursor::at(rope.slice(..), 0),
            end: rope.len_bytes(),
            stop: Some(&stop),
            furthest: 0,
        };
        assert!(cursor.advance());
        assert!(cursor.advance());
        let furthest = cursor.offset();
        assert!(cursor.backtrack());
        assert!(cursor.backtrack());
        assert_eq!(cursor.offset(), 0);
        stop.store(true, Ordering::Relaxed);
        assert!(cursor.advance());
        assert!(cursor.advance());
        assert_eq!(cursor.offset(), furthest);
        assert!(!cursor.advance());
        assert_eq!(cursor.offset(), furthest);
    }

    #[test]
    fn a_stop_during_a_search_ends_it() {
        let rope = Rope::from_str(&"é c d\n".repeat(400_000));
        let text = rope.slice(..);
        for pattern in ["ab", "a*b*", r"\bab\b", "(?s)d.*b", r"\w+\sab"] {
            let q = query(pattern);
            for micros in [0, 5, 20, 100, 400] {
                let stop = AtomicBool::new(false);
                std::thread::scope(|scope| {
                    let next = scope
                        .spawn(|| super::find_next(text, &q, 9, ALL, &mut Skips::until(&stop)));
                    let prev = scope
                        .spawn(|| super::find_prev(text, &q, 9, ALL, &mut Skips::until(&stop)));
                    std::thread::sleep(std::time::Duration::from_micros(micros));
                    stop.store(true, Ordering::Relaxed);
                    for search in [next, prev] {
                        let searched = search
                            .join()
                            .unwrap_or_else(|_| panic!("{pattern} panicked after {micros} µs"));
                        assert!(
                            matches!(searched, Err(Stopped) | Ok(NOTHING)),
                            "{pattern}: {searched:?}"
                        );
                    }
                });
            }
        }
    }

    #[test]
    fn empty_matches_are_skipped() {
        assert_eq!(all("ab", "x*"), []);
        assert_eq!(all("a\nb", "^"), []);
        assert_eq!(all("baab", "a*"), [(1, 3)]);
        assert_eq!(next("ab", "x*", 0), None);
        assert_eq!(prev("ab", "x*", 2), None);
    }

    /// `query` as it searched before it had a form: every empty match
    /// skipped by a new search.
    fn looping(pattern: &str) -> Query {
        Query {
            find: Find::Own,
            reach: Reach {
                longest: None,
                one_line: false,
            },
            ..query(pattern)
        }
    }

    #[test]
    fn patterns_that_match_empty_have_a_form() {
        let kind = |pattern: &str| match query(pattern).find {
            Find::Own => "own",
            Find::Form(_) => "form",
            Find::Never => "never",
        };
        for pattern in [
            "", r"\b", "^", "$", "^$", "|foo", "x*?", "x??", "(|foo)", r"(\b|^)", "x{0}", "^x*?",
        ] {
            assert_eq!(kind(pattern), "never", "{pattern}");
        }
        for pattern in [
            "foo|",
            "x*",
            "x?",
            "x{0,3}",
            "(foo|)",
            "(foo)?",
            "(x*)?",
            "foo|x*",
            "x*|foo",
            r"foo|\b",
            "(a)|((b)|)",
            r"^\s*",
            r"\s*$",
            r"^\s*$",
            r"\b(foo|)$",
        ] {
            assert_eq!(kind(pattern), "form", "{pattern}");
        }
        for pattern in [
            "foo",
            "x+",
            "[^\\s\\S]",
            "a*b*",
            r"\b|foo",
            r"(x*|foo)$",
            "x*?$",
            "(x*)*",
            "(x?)+",
            "(x*)+?",
            "(x*){2,}",
        ] {
            assert_eq!(kind(pattern), "own", "{pattern}");
        }
        assert_eq!(all("a xx", "(x*)+?"), [(2, 4)]);
    }

    #[test]
    fn patterns_that_match_empty_find_their_other_matches() {
        let text = "foo xx foo";
        for pattern in [r"\b", "^", "$", "|foo", "x*?"] {
            assert_eq!(all(text, pattern), [], "{pattern}");
            assert_eq!(next(text, pattern, 0), None, "{pattern}");
            assert_eq!(prev(text, pattern, 10), None, "{pattern}");
        }
        for pattern in ["foo|", "(foo|)"] {
            assert_eq!(all(text, pattern), [(0, 3), (7, 10)], "{pattern}");
            assert_eq!(next(text, pattern, 1), Some((7, 10, false)), "{pattern}");
            assert_eq!(prev(text, pattern, 9), Some((0, 3, false)), "{pattern}");
        }
        assert_eq!(all(text, "x*"), [(4, 6)]);
        assert_eq!(all(text, "x*o*"), [(1, 3), (4, 6), (8, 10)]);
        assert_eq!(all(text, r"\b|oo"), [(1, 3), (8, 10)]);
        assert_eq!(all("a  \n b \n", r"\s*$"), [(1, 3), (6, 8)]);
    }

    #[test]
    fn a_form_keeps_the_groups_of_the_pattern() {
        let rope = Rope::from_str("ab b");
        let edits = replacements(
            rope.slice(..),
            &query("(a)?(?P<last>b)|(c)|"),
            r(0, 4),
            "<$1,${last},$3>",
        );
        assert_eq!(
            edits,
            [Edit::replace(0, 2, "<a,b,>"), Edit::replace(3, 4, "<,b,>")]
        );
    }

    #[test]
    fn a_search_stops_after_too_many_empty_matches() {
        let far = |empty: usize| Rope::from_str(&format!("{}a", "x".repeat(empty)));
        let q = query("a*b*");
        let (near, far) = (far(SKIP_LIMIT), far(SKIP_LIMIT + 1));
        let end = near.len_chars();
        let found = Ok(Searched {
            found: Some(Found {
                range: r(end - 1, end),
                wrapped: false,
            }),
            sure: true,
        });
        let next = |text: &Rope, q: &Query| {
            super::find_next(text.slice(..), q, 0, ALL, &mut Skips::limited())
        };
        assert_eq!(next(&near, &q), found);
        assert_eq!(next(&far, &q), Err(Stopped));
        for pattern in ["a|", "a*"] {
            assert!(
                next(&far, &query(pattern)).is_ok_and(|searched| searched.found.is_some()),
                "{pattern}"
            );
        }
        let all = r(0, far.len_chars());
        let text = far.slice(..);
        assert_eq!(
            super::matches_in(text, &q, all, &mut Skips::limited()),
            Err(Stopped)
        );
        assert_eq!(
            super::replacements(text, &q, all, "", &mut Skips::limited()),
            Err(Stopped)
        );
        assert_eq!(find_all(text, &q, ALL, ALL).ranges.len(), 1);
    }

    #[test]
    fn a_backward_search_counts_skips_over_all_windows() {
        let rope = Rope::from_str(&"x\n".repeat(20));
        let q = query("a*b*");
        let find =
            |skips| super::find_prev_in(rope.slice(..), &q, 40, ALL, 1, &mut Skips::at_most(skips));
        assert_eq!(find(1000), Ok(NOTHING));
        assert_eq!(find(30), Err(Stopped));
    }

    #[test]
    fn searches_share_their_skips() {
        let rope = Rope::from_str("xxx");
        let q = query("a*b*");
        let mut skips = Skips::at_most(5);
        let mut find = || super::matches_in(rope.slice(..), &q, r(0, 3), &mut skips);
        assert_eq!(find(), Ok(Vec::new()));
        assert_eq!(find(), Err(Stopped));
        assert_eq!(
            Stopped.to_string(),
            "search stopped: the pattern matches empty text"
        );
    }

    #[test]
    fn matches_widen_to_whole_graphemes() {
        assert_eq!(all("e\u{301}x", "e"), [(0, 2)]);
        assert_eq!(all("e\u{301}x", "\u{301}"), [(0, 2)]);
        assert_eq!(all("a👩\u{200d}💻b", "💻"), [(1, 4)]);
        assert_eq!(all("a\r\nb", r"\r"), [(1, 3)]);
        assert_eq!(all("e\u{301}\u{301}", "\u{301}"), [(0, 3)]);
    }

    #[test]
    fn matches_across_chunks() {
        let text = format!("{}needle{}needle", "x".repeat(3000), "y".repeat(5000));
        let rope = Rope::from_str(&text);
        assert!(rope.chunks().count() > 10);
        assert_eq!(all(&text, "needle"), [(3000, 3006), (8006, 8012)]);
        assert_eq!(next(&text, "needle", 3001), Some((8006, 8012, false)));
        assert_eq!(prev(&text, "needle", 8011), Some((3000, 3006, false)));
        let wide = format!("{}é😀{}", "x".repeat(4093), "z".repeat(4000));
        assert_eq!(all(&wide, "é😀"), [(4093, 4095)]);
        assert_eq!(all(&wide, r"\bé"), []);
        assert_eq!(
            all(&wide, r"x\B"),
            (0..4093).map(|n| (n, n + 1)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn find_all_caps() {
        let rope = Rope::from_str("aaaa");
        let text = rope.slice(..);
        let q = query("a");
        let capped = find_all(text, &q, ALL, 2);
        assert_eq!(capped.ranges, [r(0, 1), r(1, 2)]);
        assert!(capped.capped);
        let exact = find_all(text, &q, ALL, 4);
        assert_eq!(exact.ranges.len(), 4);
        assert!(!exact.capped);
    }

    #[test]
    fn matches_in_a_range() {
        let rope = Rope::from_str("foo foo foo\nfoo");
        let text = rope.slice(..);
        let q = query("foo");
        assert_eq!(matches_in(text, &q, r(1, 11)), [r(4, 7), r(8, 11)]);
        assert_eq!(matches_in(text, &q, r(10, 2)), [r(4, 7)]);
        assert_eq!(matches_in(text, &q, r(4, 4)), []);
        assert_eq!(matches_in(text, &query("^foo"), r(1, 15)), [r(12, 15)]);
        assert_eq!(matches_in(text, &query(r"\bo"), r(1, 3)), []);
    }

    #[test]
    fn replacements_fill_in_groups() {
        let rope = Rope::from_str("k1=v1 k2=v2");
        let text = rope.slice(..);
        let edits = replacements(text, &query(r"(\w+)=(?P<v>\w+)"), r(0, 11), "${v}:$1$$");
        assert_eq!(
            edits,
            [
                Edit::replace(0, 5, "v1:k1$"),
                Edit::replace(6, 11, "v2:k2$")
            ]
        );
        let edits = replacements(text, &query("x*"), r(0, 11), "y");
        assert_eq!(edits, []);
        let edits = replacements(text, &query(r"(\d)"), r(0, 5), "<$2$9>");
        assert_eq!(
            edits,
            [Edit::replace(1, 2, "<>"), Edit::replace(4, 5, "<>")]
        );
        let rope = Rope::from_str("e\u{301}");
        let edits = replacements(rope.slice(..), &query("e"), r(0, 2), "a");
        assert_eq!(edits, [Edit::replace(0, 1, "a")]);
        assert!(ChangeSet::from_edits(2, edits).is_ok());
    }

    #[test]
    fn a_match_right_at_the_previous_end_is_found() {
        let text = "\u{301}é\u{301}\u{301}é\u{301}";
        let pattern = "\u{301}é\u{301}";
        assert_eq!(all(text, pattern), [(0, 6)]);
        assert_eq!(next(text, pattern, 0), Some((0, 4, false)));
        assert_eq!(next(text, pattern, 3), Some((1, 6, false)));
        assert_eq!(prev(text, pattern, 6), Some((1, 6, false)));
        let rope = Rope::from_str(text);
        let slice = rope.slice(..);
        let q = query(pattern);
        assert_eq!(matches_in(slice, &q, r(0, 6)), [r(0, 6)]);
        assert_eq!(
            replacements(slice, &q, r(0, 6), "x"),
            [Edit::replace(0, 3, "x"), Edit::replace(3, 6, "x")]
        );
    }

    #[test]
    fn empty_matches_step_one_char() {
        assert_eq!(all("éaé", "a?"), [(1, 2)]);
        let rope = Rope::from_str("éaé");
        let edits = replacements(rope.slice(..), &query("a?"), r(0, 3), "x");
        assert_eq!(edits, [Edit::replace(1, 2, "x")]);
        let rope = Rope::from_str("aéa");
        let all = find_all(rope.slice(..), &query("a?"), 2, ALL);
        assert_eq!(all.ranges, [r(0, 1)]);
    }

    #[test]
    fn a_span_end_near_a_chunk_end_changes_no_match() {
        let text = "ab b\nxb ba  b\r\nabb éb b";
        let rope = Rope::from_str(text);
        let slice = rope.slice(..);
        assert!(slice.chunks().count() > 2);
        for pattern in [
            r"b(?:a|\b)",
            r"b(?:a x|\b)",
            "b$",
            r"b\b",
            r"b\B",
            "b(?:$|b)",
        ] {
            let q = query(pattern);
            let ends = text.char_indices().map(|(at, _)| at).chain([text.len()]);
            for end in ends {
                let found: Vec<_> =
                    matches(slice, &mut engine(&q), 0, end, &mut Skips::unlimited())
                        .map(|m| m.map(|m| m.range()))
                        .collect();
                let mut whole = Input::new(text);
                whole.set_span(0..end);
                let expected: Vec<_> = q.regex.find_iter(whole).map(|m| Ok(m.range())).collect();
                assert_eq!(found, expected, "{pattern} up to {end}");
            }
        }
    }

    #[test]
    fn a_backward_window_does_not_cut_a_match_from_the_line_before() {
        let rope = Rope::from_str("a\nb");
        let found = find_prev_in(rope.slice(..), &query("a\nb|b"), 3, ALL, 1)
            .map(|found| (found.range.from(), found.range.to(), found.wrapped));
        assert_eq!(found, Some((0, 3, false)));
    }

    #[test]
    fn escape_makes_literals() {
        assert_eq!(escape("a.b*(c)"), r"a\.b\*\(c\)");
        assert_eq!(all("a.b axb", &escape("a.b")), [(0, 3)]);
    }

    /// The last match whole-prefix forward iteration finds ending at or
    /// before `from`, as `find_prev` without wrapping should give it.
    fn prefix_last(text: &str, pattern: &str, from: usize) -> Option<(usize, usize)> {
        let rope = Rope::from_str(text);
        let slice = rope.slice(..);
        let q = query(pattern);
        let end = byte_of(slice, from);
        matches(slice, &mut engine(&q), 0, end, &mut Skips::unlimited())
            .last()
            .transpose()
            .unwrap_or_else(|err| panic!("{pattern}: {err}"))
            .map(|m| (slice.byte_to_char(m.start()), slice.byte_to_char(m.end())))
    }

    /// `find_next` as it was before change 312: after wrapping it scans the
    /// whole text again.
    fn whole_next(text: RopeSlice<'_>, query: &Query, from: usize, bound: usize) -> Option<Found> {
        let mut engine = query.engine()?;
        let mut skips = Skips::unlimited();
        let mut first = |start, end| {
            matches(text, &mut engine, start, end, &mut skips)
                .next()
                .and_then(Result::ok)
        };
        let len = text.len_bytes();
        let start = byte_of(text, from);
        let end = char_start(text, start.saturating_add(bound).min(len));
        let found = |m, wrapped| Found {
            range: widen(text, m),
            wrapped,
        };
        if let Some(m) = first(start, end) {
            return Some(found(m, false));
        }
        if end < len {
            return None;
        }
        first(0, char_start(text, (bound - (len - start)).min(len))).map(|m| found(m, true))
    }

    /// `find_prev_in` as it was before change 312: each window, and the
    /// pass after wrapping, scans up to the end again.
    fn whole_prev(
        text: RopeSlice<'_>,
        query: &Query,
        from: usize,
        bound: usize,
        window: usize,
    ) -> Option<Found> {
        let mut engine = query.engine()?;
        let mut skips = Skips::unlimited();
        let mut last_match = |end: usize, limit: usize| {
            let mut size = window;
            loop {
                let want = end.saturating_sub(size).max(limit);
                let line = text.byte_to_line(want);
                let start = text.line_to_byte(line).max(limit);
                let first_line_end = text.line_to_byte((line + 1).min(text.len_lines()));
                let last = matches(text, &mut engine, start, end, &mut skips)
                    .last()
                    .and_then(Result::ok);
                match last {
                    Some(m) if start == limit || m.start() >= first_line_end => return Some(m),
                    _ if start == limit => return None,
                    _ => size = size.saturating_mul(2),
                }
            }
        };
        let len = text.len_bytes();
        let end = byte_of(text, from);
        let limit = char_start(text, end.saturating_sub(bound));
        let found = |m, wrapped| Found {
            range: widen(text, m),
            wrapped,
        };
        if let Some(m) = last_match(end, limit) {
            return Some(found(m, false));
        }
        if limit > 0 {
            return None;
        }
        let budget = bound.saturating_sub(end);
        last_match(len, char_start(text, len.saturating_sub(budget))).map(|m| found(m, true))
    }

    #[test]
    fn a_bound_ending_in_the_first_char_leaves_nothing_to_wrap() {
        let rope = Rope::from_str("éab\né");
        let text = rope.slice(..);
        for pattern in ["é", "b", "x"] {
            let q = query(pattern);
            for from in 0..=text.len_chars() {
                for bound in 0..=2 * text.len_bytes() {
                    assert_eq!(
                        find_prev_in(text, &q, from, bound, 1),
                        whole_prev(text, &q, from, bound, 1),
                        "{pattern} from {from}, bound {bound}"
                    );
                }
            }
        }
        assert_eq!(find_prev_in(text, &query("b"), 1, 1, 1), None);
    }

    fn reach(pattern: &str) -> (Option<usize>, bool) {
        let Reach { longest, one_line } = query(pattern).reach;
        (longest, one_line)
    }

    #[test]
    fn the_reach_of_a_pattern() {
        assert_eq!(reach("ab"), (Some(2), true));
        assert_eq!(reach("(?-i)é|abc"), (Some(3), true));
        assert_eq!(reach("a.*b"), (None, true));
        assert_eq!(reach("^a+$"), (None, true));
        assert_eq!(reach("a\nb"), (Some(3), false));
        assert_eq!(reach(r"(a\r)?b"), (Some(3), false));
        assert_eq!(reach("(?s)a.b"), (Some(6), false));
        assert_eq!(reach("[^a]"), (Some(4), false));
        assert_eq!(reach(r"a\s+"), (None, false));
        assert_eq!(reach(r"(?-u:[\n-a])"), (Some(1), false));
        assert_eq!(reach(r"(?-u:[b-d])"), (Some(1), true));
    }

    #[test]
    fn the_reach_is_the_one_of_the_form() {
        assert!(matches!(query(r"foo|\n{0}").find, Find::Form(_)));
        assert_eq!(reach(r"foo|\n{0}"), (Some(3), true));
        assert_eq!(reach("foo|"), (Some(3), true));
        assert_eq!(reach("a*b*"), (None, true));
        assert_eq!(reach(r"(|\n)$"), (Some(1), false));
    }

    #[test]
    fn a_reach_ends_at_the_longest_match_or_the_line() {
        let rope = Rope::from_str("abcé\r\nxyz\n");
        let text = rope.slice(..);
        let ends = |longest, one_line| {
            [0, 1, 3, 7, 8, 11].map(|at| Reach { longest, one_line }.end_before(text, at))
        };
        assert_eq!(ends(None, false), [0, 11, 11, 11, 11, 11]);
        assert_eq!(ends(None, true), [0, 7, 7, 7, 11, 11]);
        assert_eq!(ends(Some(1), false), [0, 3, 5, 9, 10, 11]);
        assert_eq!(ends(Some(3), true), [0, 5, 7, 7, 11, 11]);
        let starts = |longest, one_line| {
            [0, 3, 6, 7, 9, 11].map(|at| Reach { longest, one_line }.start_after(text, at))
        };
        assert_eq!(starts(None, false), [0, 0, 0, 0, 0, 11]);
        assert_eq!(starts(None, true), [0, 0, 0, 7, 7, 11]);
        assert_eq!(starts(Some(2), false), [0, 1, 3, 5, 7, 11]);
        assert_eq!(starts(Some(1), true), [0, 2, 5, 7, 8, 11]);
    }

    #[test]
    fn a_search_reads_the_text_about_once() {
        let rope = Rope::from_str(&"x\n".repeat(1_000));
        let text = rope.slice(..);
        let q = query("a*b*");
        let mut skips = Skips::at_most(2_100);
        assert_eq!(
            super::find_next(text, &q, 1_000, ALL, &mut skips),
            Ok(NOTHING)
        );
        let mut skips = Skips::at_most(2_100);
        assert_eq!(
            super::find_prev_in(text, &q, 1_000, ALL, 1, &mut skips),
            Ok(NOTHING)
        );
        let rope = Rope::from_str(&format!("x\n{}", "x".repeat(1_000)));
        let mut skips = Skips::at_most(1_100);
        assert_eq!(
            super::find_prev_in(rope.slice(..), &q, 1_002, ALL, 1, &mut skips),
            Ok(NOTHING)
        );
    }

    /// The matches in the text in one piece, without the literal search.
    fn reference(text: &str, pattern: &str) -> Vec<(usize, usize)> {
        let flags = if has_uppercase(pattern) { "" } else { "(?i)" };
        let Ok(re) = Regex::builder()
            .configure(Regex::config().auto_prefilter(false))
            .build(&format!("{flags}{pattern}"))
        else {
            return Vec::new();
        };
        let rope = Rope::from_str(text);
        let slice = rope.slice(..);
        let mut out: Vec<Range> = Vec::new();
        for m in re.find_iter(Input::new(text)).filter(|m| !m.is_empty()) {
            merge(&mut out, widen(slice, m));
        }
        out.iter().map(|range| (range.from(), range.to())).collect()
    }

    #[test]
    fn literals_of_different_lengths_match_across_chunks() {
        let text = "éaa a éa";
        assert!(Rope::from_str(text).chunks().count() > 1);
        assert_eq!(all(text, "aa|a"), [(1, 3), (4, 5), (7, 8)]);
        let rope = Rope::from_str(text);
        let edits = replacements(rope.slice(..), &query("aa|a"), r(0, 8), "x");
        let replaced: Vec<_> = edits.iter().map(|edit| (edit.from, edit.to)).collect();
        assert_eq!(replaced, [(1, 3), (4, 5), (7, 8)]);
    }

    #[test]
    fn a_match_is_the_same_with_the_edge_anywhere_in_it() {
        for (pattern, matched) in [("ab|a", "ab"), ("Tests?", "Tests"), ("abab|b", "abab")] {
            let mut edges = Vec::new();
            for pad in 0..40 {
                let text = format!("{}{matched} b{}", " ".repeat(pad), " ".repeat(40));
                let end = pad + matched.len();
                let mut at = 0;
                for chunk in Rope::from_str(&text).chunks() {
                    at += chunk.len();
                    if (pad..end).contains(&at) {
                        edges.push(at - pad);
                    }
                }
                assert_eq!(
                    next(&text, pattern, 0),
                    Some((pad, end, false)),
                    "{pattern} after {pad} spaces"
                );
            }
            edges.sort_unstable();
            edges.dedup();
            assert_eq!(edges, Vec::from_iter(0..matched.len()), "{pattern}");
        }
    }

    #[test]
    fn literals_of_different_lengths_are_cut_to_the_shortest() {
        let search = |regex: &Regex| {
            let config = regex.get_config();
            let cut = config.get_prefilter().map(Prefilter::max_needle_len);
            (config.get_auto_prefilter(), cut)
        };
        for pattern in ["foo", "foo|bar", "a+b"] {
            assert_eq!(search(&query(pattern).regex), (true, None), "{pattern}");
        }
        for (pattern, shortest) in [("aa|a", 1), ("ask", 3), ("abab|b.", 1), (r"\bfoo|\bba", 2)] {
            let cut = search(&query(pattern).regex);
            assert_eq!(cut, (false, Some(shortest)), "{pattern}");
        }
        assert_eq!(search(&query(r"\w+a").regex), (false, None));
        let form = |pattern: &str| match query(pattern).find {
            Find::Form(regex) => search(&regex),
            Find::Own | Find::Never => panic!("{pattern} has no form"),
        };
        assert_eq!(form("foo|"), (true, None));
        assert_eq!(form("aa|a|"), (false, Some(1)));
    }

    /// Patterns of which most match empty somewhere.
    fn patterns() -> impl Strategy<Value = String> {
        let leaf = prop::sample::select(vec![
            "a", "b", "ab", "é", "[ab]", ".", r"\s", r"\n", r"\b", "^", "$", "",
        ])
        .prop_map(str::to_owned);
        leaf.prop_recursive(4, 24, 3, |inner| {
            let suffix =
                prop::sample::select(vec!["*", "?", "+", "*?", "??", "{0,2}", "{0,2}?", "{2}"]);
            prop_oneof![
                prop::collection::vec(inner.clone(), 1..4)
                    .prop_map(|branches| format!("(?:{})", branches.join("|"))),
                prop::collection::vec(inner.clone(), 1..4).prop_map(|parts| parts.concat()),
                (inner.clone(), suffix).prop_map(|(sub, suffix)| format!("(?:{sub}){suffix}")),
                inner.prop_map(|sub| format!("({sub})")),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn a_form_finds_what_skipping_finds(
            pattern in patterns(),
            text in "[ab \n\r\u{301}é]{0,24}",
            (from, to) in (0usize..26, 0usize..26),
            bound in prop_oneof![Just(ALL), 0usize..60],
            window in 1usize..8,
        ) {
            let rope = Rope::from_str(&text);
            let slice = rope.slice(..);
            let (q, old) = (query(&pattern), looping(&pattern));
            let from = from.min(slice.len_chars());
            let range = r(from, to.min(slice.len_chars()));
            prop_assert_eq!(
                find_next(slice, &q, from, bound),
                find_next(slice, &old, from, bound)
            );
            prop_assert_eq!(
                find_prev_in(slice, &q, from, bound, window),
                find_prev_in(slice, &old, from, bound, window)
            );
            prop_assert_eq!(
                find_all(slice, &q, bound, ALL),
                find_all(slice, &old, bound, ALL)
            );
            prop_assert_eq!(matches_in(slice, &q, range), matches_in(slice, &old, range));
            prop_assert_eq!(
                replacements(slice, &q, range, "<$0,$1,$2>"),
                replacements(slice, &old, range, "<$0,$1,$2>")
            );
        }
    }

    const TYPED: [&str; 34] = [
        "ab",
        "B",
        "é",
        "a{2,3}",
        "a+",
        "a+b",
        "x*",
        "x|",
        "|x",
        "^a",
        "^ab*",
        "b$",
        "^$",
        "a.*b",
        "a.*?x",
        r"\bab\b",
        r"\bé",
        r"\w+ x",
        "[^a]b",
        "[^x]+x",
        r"a\sb",
        r"\s+x",
        "a\nb",
        r"a\na",
        r"b\n?a",
        r"b\r",
        r"\n+",
        r"(?:a\n)+x",
        "(?s)a.*b",
        "(?s)x.*?x",
        r"x\z",
        r"\Aa",
        "a|ab",
        "(?-i)A",
    ];

    fn texts() -> impl Strategy<Value = String> {
        let part = prop::sample::select(vec![
            "a", "b", "a", "b", " ", "\n", "\r\n", "\r", "x", "é", "e\u{301}",
        ]);
        prop::collection::vec(part, 0..60).prop_map(|parts| parts.concat())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        #[test]
        fn searches_find_what_whole_scans_find(
            pattern in prop::sample::select(TYPED.to_vec()),
            text in texts(),
            from in 0usize..121,
            bound in prop_oneof![2 => Just(ALL), 1 => 0usize..260],
            window in 1usize..21,
        ) {
            let rope = Rope::from_str(&text);
            let slice = rope.slice(..);
            let q = query(pattern);
            prop_assert_eq!(
                find_next(slice, &q, from, bound),
                whole_next(slice, &q, from, bound)
            );
            prop_assert_eq!(
                find_prev_in(slice, &q, from, bound, window),
                whole_prev(slice, &q, from, bound, window)
            );
        }

        #[test]
        fn a_sure_bounded_search_finds_what_an_unbounded_one_does(
            pattern in prop::sample::select(TYPED.to_vec()),
            text in texts(),
            from in 0usize..121,
            bound in 0usize..260,
            window in 1usize..21,
        ) {
            let rope = Rope::from_str(&text);
            let slice = rope.slice(..);
            let q = query(pattern);
            let mut skips = Skips::unlimited();
            let bounded = super::find_next(slice, &q, from, bound, &mut skips);
            let whole = super::find_next(slice, &q, from, ALL, &mut skips);
            prop_assert!(whole.is_ok_and(|whole| whole.sure));
            if bounded.is_ok_and(|bounded| bounded.sure) {
                prop_assert_eq!(bounded, whole);
            }
            let bounded = super::find_prev_in(slice, &q, from, bound, window, &mut skips);
            let whole = super::find_prev_in(slice, &q, from, ALL, window, &mut skips);
            prop_assert!(whole.is_ok_and(|whole| whole.sure));
            if bounded.is_ok_and(|bounded| bounded.sure) {
                prop_assert_eq!(bounded, whole);
            }
        }
    }

    /// Alternations of short literals, some with an optional last letter.
    fn literals() -> impl Strategy<Value = String> {
        prop::collection::vec("[abskſ\u{212a}]{1,4}\\??", 1..4)
            .prop_map(|branches| branches.join("|"))
            .prop_filter("matches empty", |pattern| {
                pattern.split('|').all(|branch| {
                    branch.trim_end_matches('?').chars().count()
                        > usize::from(branch.ends_with('?'))
                })
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        #[test]
        fn literals_find_what_they_find_in_one_piece(
            pattern in literals(),
            text in "[abskſ\u{212a} ]{0,60}",
        ) {
            prop_assert_eq!(all(&text, &pattern), reference(&text, &pattern));
        }
    }

    proptest! {
        #[test]
        fn find_all_equals_a_string_search(
            text in "[ab\n\r\u{301}é]{0,40}",
            literal in "[ab\u{301}é]{1,3}",
        ) {
            let pattern = escape(&literal);
            prop_assert_eq!(all(&text, &pattern), reference(&text, &pattern));
        }

        #[test]
        fn find_prev_equals_the_prefix_iteration_on_one_line(
            text in "[ab\n]{0,60}",
            literal in "[ab]{1,3}",
            from in 0usize..70,
            window in 1usize..8,
        ) {
            let rope = Rope::from_str(&text);
            let slice = rope.slice(..);
            let from = from.min(slice.len_chars());
            let pattern = escape(&literal);
            let found = find_prev_in(slice, &query(&pattern), from, ALL, window)
                .filter(|found| !found.wrapped)
                .map(|found| (found.range.from(), found.range.to()));
            prop_assert_eq!(found, prefix_last(&text, &pattern, from));
        }

        #[test]
        fn find_prev_across_lines_finds_a_match_before_the_cursor(
            text in "[ab\n]{0,60}",
            literal in "[ab]{0,2}\n[ab]{0,2}",
            from in 0usize..70,
            window in 1usize..8,
        ) {
            let rope = Rope::from_str(&text);
            let slice = rope.slice(..);
            let from = from.min(slice.len_chars());
            let pattern = escape(&literal);
            let q = query(&pattern);
            let found = find_prev_in(slice, &q, from, ALL, window);
            let expected = prefix_last(&text, &pattern, from);
            match found {
                Some(found) if !found.wrapped => {
                    prop_assert!(found.range.to() <= from);
                    let piece: String = slice.slice(found.range.from()..found.range.to()).into();
                    prop_assert_eq!(piece, literal.clone());
                    prop_assert!(expected.is_some());
                }
                _ => prop_assert_eq!(expected, None),
            }
        }
    }
}
