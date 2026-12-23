//! Searches over generated text, and what each char typed in a `/` or
//! `?` prompt costs the UI thread. Then the candidates of change 305 for
//! reading the text once and for stopping a search.

#![allow(clippy::expect_used)]

#[allow(dead_code)]
mod common;
#[allow(dead_code)]
mod search_scans;

use std::cell::RefCell;
use std::fmt;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use common::{Input, check, generate, lines};
use divan::Bencher;
use divan::counter::BytesCount;
use glyph_config::keymap::defaults;
use glyph_config::{Key, KeyCode, KeymapFile, Modifiers};
use glyph_core::search::{Query, Skips, find_all, find_next, find_prev};
use glyph_core::{Rope, Selection};
use glyph_editor::{Editor, HIT_CAP, KeyPress, Keymap, WHOLE_FILE_LIMIT};
use search_scans::{BACK_WINDOW, FIXED_WINDOW, Pattern, Windows, next_once, next_stopping, prev};

const INPUTS: [&str; 2] = ["multi_1m", "multi_100m"];
const MISS: &str = "no such text here";
const COMMON: &str = "fn";

fn main() {
    divan::main();
}

static SLOT: Mutex<Option<(Input, Arc<Rope>)>> = Mutex::new(None);

fn rope(name: &str) -> Arc<Rope> {
    let input = Input::from_name(name).expect("a known input");
    let mut slot = SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, rope)) = slot.as_ref().filter(|(held, _)| *held == input) {
        return Arc::clone(rope);
    }
    *slot = None;
    let generated = generate(input);
    let rope = Rope::from_str(&generated.text);
    check(input, &generated, &rope);
    let rope = Arc::new(rope);
    *slot = Some((input, Arc::clone(&rope)));
    rope
}

fn query(pattern: &str) -> Query {
    Query::new(pattern).expect("the bench patterns compile")
}

#[divan::bench(args = INPUTS)]
fn next_miss(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let q = query(MISS);
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| {
            let mut skips = Skips::limited();
            find_next(
                black_box(rope.slice(..)),
                &q,
                0,
                WHOLE_FILE_LIMIT,
                &mut skips,
            )
        });
}

#[divan::bench(args = INPUTS)]
fn prev_miss(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let q = query(MISS);
    let end = rope.len_chars();
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| {
            let mut skips = Skips::limited();
            find_prev(
                black_box(rope.slice(..)),
                &q,
                end,
                WHOLE_FILE_LIMIT,
                &mut skips,
            )
        });
}

#[divan::bench(args = INPUTS)]
fn all_common(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let q = query(COMMON);
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| find_all(black_box(rope.slice(..)), &q, usize::MAX, HIT_CAP));
}

#[divan::bench(args = INPUTS)]
fn all_miss(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let q = query(MISS);
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| find_all(black_box(rope.slice(..)), &q, usize::MAX, HIT_CAP));
}

/// `next_miss` reading the text once.
#[divan::bench(args = INPUTS)]
fn next_miss_once(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let pattern = Pattern::new(MISS, true);
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| next_once(black_box(&rope), &pattern, 0, WHOLE_FILE_LIMIT));
}

/// `next_miss_once` on a cursor that looks for a stop at each chunk.
#[divan::bench(args = INPUTS)]
fn next_miss_stopping(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let pattern = Pattern::new(MISS, true);
    let stop = AtomicBool::new(false);
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| next_stopping(black_box(&rope), &pattern, 0, WHOLE_FILE_LIMIT, &stop));
}

/// `prev_miss` with each window read once, windows doubled or of one size.
#[divan::bench(args = INPUTS, consts = [false, true])]
fn prev_miss_once<const FIXED: bool>(bencher: Bencher, input: &str) {
    let rope = rope(input);
    let pattern = Pattern::new(MISS, true);
    let windows = if FIXED {
        Windows::Fixed(FIXED_WINDOW)
    } else {
        Windows::Doubled(BACK_WINDOW)
    };
    let end = rope.len_chars();
    bencher
        .counter(BytesCount::new(rope.len_bytes()))
        .bench(|| prev(black_box(&rope), &pattern, end, WHOLE_FILE_LIMIT, windows));
}

/// How long a search over 100 MB still runs once it is told to stop.
#[divan::bench(args = [MISS, WORDS_MISS], sample_count = 20, sample_size = 1)]
fn stop(bencher: Bencher, pattern: &str) {
    let rope = rope("multi_100m");
    let pattern = Arc::new(Pattern::new(pattern, true));
    bencher
        .with_inputs(|| {
            let stop = Arc::new(AtomicBool::new(false));
            let search = thread::spawn({
                let (rope, pattern, stop) =
                    (Arc::clone(&rope), Arc::clone(&pattern), Arc::clone(&stop));
                move || next_stopping(&rope, &pattern, 0, WHOLE_FILE_LIMIT, &stop)
            });
            thread::sleep(Duration::from_millis(5));
            (stop, search)
        })
        .bench_local_values(|(stop, search)| {
            stop.store(true, Ordering::Relaxed);
            search.join().expect("the search thread")
        });
}

const MB: usize = 1_000_000;
/// Only near the start of a prompt's text, and only near its end.
const START: &str = "Harvest Moon harvest moon";
const END: &str = "Distant Star distant star";
/// Lines between a planted one and the text's start or end.
const NEAR: usize = 100;
const WORDS_MISS: &str = r"\bmissing\b";
/// The bytes the UI thread scans at most in `prompt_bounded`.
const UI_BOUND: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Typed {
    /// Of one case.
    Literal,
    /// Lowercase, so of either case.
    AnyCase,
    Regex,
    /// Between word boundaries, in a group so that the pattern is valid
    /// only once it is all there.
    Words,
    /// As `Words` but no group: `\b` alone matches nothing but empty.
    Boundary,
    /// Either of two words: with the second not there yet, it matches
    /// empty wherever the first one is not.
    Either,
    /// Valid only once it is all there, then empty at every word boundary
    /// before the word: its empty matches are skipped one by one.
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Near,
    Far,
    Miss,
}

#[derive(Debug, Clone, Copy)]
struct Prompt {
    megabytes: usize,
    backward: bool,
    typed: Typed,
    target: Target,
}

impl Prompt {
    /// Patterns that match empty while they are typed.
    fn empty(sizes: &[usize]) -> Vec<Self> {
        let mut prompts = Vec::new();
        for &megabytes in sizes {
            for typed in [Typed::Boundary, Typed::Either, Typed::Skipped] {
                for backward in [false, true] {
                    prompts.push(Self {
                        megabytes,
                        backward,
                        typed,
                        target: Target::Miss,
                    });
                }
            }
        }
        prompts
    }

    fn all(sizes: &[usize]) -> Vec<Self> {
        let mut prompts = Vec::new();
        for &megabytes in sizes {
            for backward in [false, true] {
                for typed in [Typed::Literal, Typed::AnyCase, Typed::Regex, Typed::Words] {
                    for target in [Target::Near, Target::Far, Target::Miss] {
                        prompts.push(Self {
                            megabytes,
                            backward,
                            typed,
                            target,
                        });
                    }
                }
            }
        }
        prompts
    }

    /// `/` starts at the text's start and `?` at its end.
    fn pattern(self) -> &'static str {
        let at_start = match self.target {
            Target::Miss => {
                return match self.typed {
                    Typed::Literal => "Missing Word",
                    Typed::AnyCase => "missing word",
                    Typed::Regex => r"miss\w+ word",
                    Typed::Words => r"(\bmissing\b)",
                    Typed::Boundary => WORDS_MISS,
                    Typed::Either => "missing|word",
                    Typed::Skipped => r"(\b|missing)",
                };
            }
            Target::Near => !self.backward,
            Target::Far => self.backward,
        };
        match (self.typed, at_start) {
            (Typed::Literal, true) => "Harvest Moon",
            (Typed::Literal, false) => "Distant Star",
            (Typed::AnyCase, true) => "harvest moon",
            (Typed::AnyCase, false) => "distant star",
            (Typed::Regex, true) => r"harv\w+ moon",
            (Typed::Regex, false) => r"dist\w+ star",
            (Typed::Words, true) => r"(\bharvest\b)",
            (Typed::Words, false) => r"(\bdistant\b)",
            (Typed::Boundary | Typed::Either | Typed::Skipped, _) => {
                unreachable!("only typed to miss")
            }
        }
    }
}

impl fmt::Display for Prompt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = if self.backward { "prev" } else { "next" };
        write!(
            f,
            "{}m_{key}_{:?}_{:?}",
            self.megabytes, self.typed, self.target
        )
    }
}

static PROMPT_TEXT: Mutex<Option<(usize, Rope)>> = Mutex::new(None);

fn prompt_text(megabytes: usize) -> Rope {
    let mut slot = PROMPT_TEXT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, rope)) = slot.as_ref().filter(|(held, _)| *held == megabytes) {
        return rope.clone();
    }
    *slot = None;
    let mut rope = Rope::from_str(&lines(megabytes * MB, true).text);
    for (line, planted) in [(rope.len_lines() - NEAR, END), (NEAR, START)] {
        let at = rope.line_to_char(line);
        rope.insert(at, planted);
    }
    *slot = Some((megabytes, rope.clone()));
    rope
}

fn press(code: KeyCode, text: Option<&str>) -> KeyPress {
    KeyPress {
        key: Key::new(code, Modifiers::NONE),
        fallback: None,
        text: text.map(str::to_owned),
    }
}

struct Session {
    editor: Editor,
    prompt: Prompt,
    /// Of each query typed, the time of each key.
    keys: Vec<Vec<Duration>>,
}

impl Session {
    fn new(prompt: Prompt, bound: usize) -> Self {
        let text = prompt_text(prompt.megabytes);
        let from = if prompt.backward { text.len_chars() } else { 0 };
        let mut editor = Editor::with_builtin_commands();
        let keymap = Keymap::resolve(&defaults(), &KeymapFile::default(), editor.registry())
            .expect("the default keymap");
        editor.set_keymap(keymap);
        editor.set_scan_limit(bound);
        let document = editor.open_document(text, None);
        editor.show_document(document).expect("shown");
        let view = editor.focused();
        editor.set_view_size(view, 60, 200).expect("view size");
        editor
            .set_selection(view, Selection::point(from))
            .expect("selection");
        Self {
            editor,
            prompt,
            keys: Vec::new(),
        }
    }

    fn open(&mut self) {
        if self.editor.prompt().is_some() {
            self.press(&press(KeyCode::Esc, None));
        }
        let key = if self.prompt.backward { '?' } else { '/' };
        self.press(&press(KeyCode::Char(key), None));
        assert!(self.editor.prompt().is_some(), "the prompt is open");
    }

    fn press(&mut self, press: &KeyPress) {
        self.editor.key(press, Instant::now()).expect("key");
        drop(self.editor.take_requests());
    }

    fn type_query(&mut self) {
        let mut times = Vec::new();
        for c in self.prompt.pattern().chars() {
            let press = press(KeyCode::Char(c), Some(c.encode_utf8(&mut [0; 4])));
            let start = Instant::now();
            self.press(&press);
            times.push(start.elapsed());
        }
        self.keys.push(times);
    }

    /// The key with the longest median, and that median.
    fn longest(&self) -> (usize, Duration) {
        (0..self.prompt.pattern().chars().count())
            .map(|n| {
                let mut times: Vec<Duration> = self.keys.iter().map(|keys| keys[n]).collect();
                times.sort_unstable();
                (n, times[times.len() / 2])
            })
            .max_by_key(|&(_, time)| time)
            .expect("a key")
    }

    fn check(&self) {
        let line = self.editor.prompt().map(|prompt| prompt.input().to_owned());
        assert_eq!(line.as_deref(), Some(self.prompt.pattern()), "typed");
    }
}

/// Types the whole pattern; the longest key goes to stderr.
fn type_prompt(bencher: Bencher, name: &str, prompt: Prompt, bound: usize) {
    let session = RefCell::new(Session::new(prompt, bound));
    bencher
        .with_inputs(|| session.borrow_mut().open())
        .bench_local_values(|()| session.borrow_mut().type_query());
    let session = session.into_inner();
    if session.keys.is_empty() {
        return;
    }
    session.check();
    let (key, time) = session.longest();
    let typed: String = prompt.pattern().chars().take(key + 1).collect();
    eprintln!(
        "{name} {prompt}: longest key {:.3} ms, after {typed:?}",
        time.as_secs_f64() * 1e3
    );
}

#[divan::bench(args = Prompt::all(&[1, 10]), sample_count = 5, sample_size = 1)]
fn prompt(bencher: Bencher, prompt: &Prompt) {
    type_prompt(bencher, "prompt", *prompt, WHOLE_FILE_LIMIT);
}

#[divan::bench(args = Prompt::empty(&[1, 100]), sample_count = 1, sample_size = 1)]
fn prompt_empty(bencher: Bencher, prompt: &Prompt) {
    type_prompt(bencher, "prompt_empty", *prompt, WHOLE_FILE_LIMIT);
}

#[divan::bench(args = Prompt::all(&[100, 256]), sample_count = 1, sample_size = 1)]
fn prompt_large(bencher: Bencher, prompt: &Prompt) {
    type_prompt(bencher, "prompt_large", *prompt, WHOLE_FILE_LIMIT);
}

/// The UI thread's part when it scans `UI_BOUND` and leaves the rest to a
/// worker.
#[divan::bench(args = Prompt::all(&[100]), sample_count = 5, sample_size = 1)]
fn prompt_bounded(bencher: Bencher, prompt: &Prompt) {
    type_prompt(bencher, "prompt_bounded", *prompt, UI_BOUND);
}
