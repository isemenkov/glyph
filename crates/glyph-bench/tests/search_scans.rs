//! The candidates of change 305 find what the product's searches find.

#![allow(clippy::expect_used)]

#[path = "../benches/search_scans/mod.rs"]
mod search_scans;

use std::sync::atomic::{AtomicBool, Ordering};

use glyph_core::Rope;
use glyph_core::grapheme::{snap_to_grapheme_next, snap_to_grapheme_prev};
use glyph_core::search::{self, Query, Skips, Stopped, find_next, find_prev};
use search_scans::{
    BACK_WINDOW, FIXED_WINDOW, Found, Pattern, Windows, next_once, next_stopping, prev,
};

const ALL: usize = usize::MAX;
const SMALL: usize = 300;
const BIG: usize = 1;
const PATTERNS: [&str; 34] = [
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
const COMMON: [&str; 12] = [
    "a", "b", "a", "b", " ", "\n", "\r\n", "\r", "x", "é", "e\u{301}", "\n",
];
const FILLER: [&str; 6] = ["c", "d", " ", "é", "\n", "\r\n"];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or_default()
    }
}

fn pattern(pattern: &str) -> (Query, Pattern) {
    let query = Query::new(pattern).unwrap_or_else(|err| panic!("{pattern}: {err}"));
    let ignores_case = query.ignores_case();
    (query, Pattern::new(pattern, ignores_case))
}

/// The match in chars, widened as the product's.
fn widened(text: &Rope, found: Option<Found>) -> Option<(usize, usize, bool)> {
    let text = text.slice(..);
    found.map(|(range, wrapped)| {
        (
            snap_to_grapheme_prev(text, text.byte_to_char(range.start)),
            snap_to_grapheme_next(text, text.byte_to_char(range.end)),
            wrapped,
        )
    })
}

fn product(found: Result<Option<search::Found>, Stopped>) -> Option<(usize, usize, bool)> {
    found
        .expect("unlimited skips")
        .map(|found| (found.range.from(), found.range.to(), found.wrapped))
}

fn small(rng: &mut Rng) -> Rope {
    let parts = rng.below(60);
    let text: String = (0..parts)
        .map(|_| COMMON[rng.below(COMMON.len())])
        .collect();
    Rope::from_str(&text)
}

/// Several windows of text with few matches.
fn big(rng: &mut Rng) -> Rope {
    let mut text = String::new();
    let target = BACK_WINDOW * 3 + rng.below(BACK_WINDOW);
    let rare = 2_000 + rng.below(60_000);
    while text.len() < target {
        if rng.below(rare) == 0 {
            for _ in 0..6 {
                text.push_str(COMMON[rng.below(COMMON.len())]);
            }
        } else {
            text.push_str(FILLER[rng.below(FILLER.len())]);
        }
    }
    Rope::from_str(&text)
}

fn bound(rng: &mut Rng, text: &Rope) -> usize {
    match rng.below(3) {
        0 => rng.below(text.len_bytes() * 2 + 2),
        _ => ALL,
    }
}

fn check_next(texts: impl Iterator<Item = Rope>, mut rng: Rng) {
    let patterns = PATTERNS.map(|p| (p, pattern(p)));
    let go = AtomicBool::new(false);
    for text in texts {
        for (name, (query, pattern)) in &patterns {
            let from = rng.below(text.len_chars() + 1);
            let bound = bound(&mut rng, &text);
            let now = product(find_next(
                text.slice(..),
                query,
                from,
                bound,
                &mut Skips::unlimited(),
            ));
            let context = || format!("{name:?} from {from} bound {bound}");
            let once = next_once(&text, pattern, from, bound);
            assert_eq!(widened(&text, once), now, "once, {}", context());
            let stopping = next_stopping(&text, pattern, from, bound, &go);
            assert_eq!(widened(&text, stopping), now, "stopping, {}", context());
        }
    }
}

fn texts(count: usize, make: fn(&mut Rng) -> Rope) -> impl Iterator<Item = Rope> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    (0..count).map(move |_| make(&mut rng))
}

#[test]
fn next_finds_the_same_match_in_small_texts() {
    check_next(texts(SMALL, small), Rng(0x2545_F491_4F6C_DD1D));
}

#[test]
fn next_finds_the_same_match_in_big_texts() {
    check_next(texts(BIG, big), Rng(0x2545_F491_4F6C_DD1D));
}

#[test]
fn prev_finds_the_same_match_in_small_texts() {
    let patterns = PATTERNS.map(|p| (p, pattern(p)));
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for text in texts(SMALL, small) {
        for (name, (_, pattern)) in &patterns {
            let from = rng.below(text.len_chars() + 1);
            let bound = bound(&mut rng, &text);
            let window = 1 + rng.below(20);
            let find = |windows| prev(&text, pattern, from, bound, windows);
            let context = || format!("{name:?} from {from} bound {bound} window {window}");
            let now = find(Windows::Rescanned(window));
            assert_eq!(
                find(Windows::Doubled(window)),
                now,
                "doubled, {}",
                context()
            );
            if pattern.one_line() {
                assert_eq!(find(Windows::Fixed(window)), now, "fixed, {}", context());
            }
        }
    }
}

fn check_prev_in_big_texts(names: &[&str]) {
    let patterns: Vec<_> = names.iter().map(|&p| (p, pattern(p))).collect();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for text in texts(BIG, big) {
        for (name, (query, pattern)) in &patterns {
            let from = rng.below(text.len_chars() + 1);
            let bound = bound(&mut rng, &text);
            let now = product(find_prev(
                text.slice(..),
                query,
                from,
                bound,
                &mut Skips::unlimited(),
            ));
            let find = |windows| widened(&text, prev(&text, pattern, from, bound, windows));
            let context = || format!("{name:?} from {from} bound {bound}");
            let rescanned = find(Windows::Rescanned(BACK_WINDOW));
            assert_eq!(rescanned, now, "the stand-in, {}", context());
            let doubled = find(Windows::Doubled(BACK_WINDOW));
            assert_eq!(doubled, now, "doubled, {}", context());
            if pattern.one_line() {
                let fixed = find(Windows::Fixed(FIXED_WINDOW));
                assert_eq!(fixed, now, "fixed, {}", context());
            }
        }
    }
}

#[test]
fn prev_finds_the_same_match_in_big_texts() {
    check_prev_in_big_texts(&PATTERNS[..PATTERNS.len() / 2]);
}

#[test]
fn prev_finds_the_same_match_in_big_texts_with_more_patterns() {
    check_prev_in_big_texts(&PATTERNS[PATTERNS.len() / 2..]);
}

#[test]
fn a_set_stop_ends_the_search_at_once() {
    let mut text = "c d\n".repeat(10_000);
    text.push_str("ab");
    let text = Rope::from_str(&text);
    let (_, pattern) = pattern("ab");
    let stop = AtomicBool::new(false);
    assert!(next_stopping(&text, &pattern, 0, ALL, &stop).is_some());
    stop.store(true, Ordering::Relaxed);
    assert_eq!(next_stopping(&text, &pattern, 0, ALL, &stop), None);
}
