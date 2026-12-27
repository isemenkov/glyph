#![allow(clippy::expect_used)]

mod preview;

use std::hint::black_box;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use divan::Bencher;
use divan::counter::BytesCount;
use glyph_core::Rope;
use glyph_editor::{Cell, CellStyle, Item, Items, PickerKind, RANK_CAP, Ranked, Target, picker};
use glyph_syntax::{Syntax, highlights, parse, parse_until};
use preview::{INPUTS, frame, input};

const FILES: usize = 100_000;
/// Few samples: the largest inputs parse in a quarter second.
const PARSE_SAMPLES: u32 = 20;

fn main() {
    divan::main();
}

fn path(n: usize) -> String {
    format!("crates/crate{}/src/module{}/file_{n}.rs", n % 97, n % 1009)
}

/// File rows: one matched cell each.
fn files() -> Items {
    file_rows(FILES)
}

fn file_rows(count: usize) -> Items {
    (0..count)
        .map(|n| {
            Item::new(
                [Cell::matched(path(n))],
                Target::Path(PathBuf::from(path(n))),
            )
        })
        .collect()
}

/// Spot rows: the place and the line's text, both matched, so the
/// haystack joins them.
fn spots() -> Items {
    spot_rows(FILES)
}

fn spot_rows(count: usize) -> Items {
    (0..count)
        .map(|n| {
            Item::new(
                [
                    Cell::matched(format!("{}:{}:1", path(n), n % 500)),
                    Cell::new("let value = compute(input);", CellStyle::Dim, true),
                ],
                Target::Path(PathBuf::from(path(n))),
            )
        })
        .collect()
}

fn kind() -> PickerKind {
    PickerKind::Files {
        root: PathBuf::from("/r"),
    }
}

#[divan::bench(args = ["file", "mod5fil"])]
fn rank_one_cell(bencher: Bencher, query: &str) {
    let items = files();
    bencher.bench(|| black_box(picker::rank(&items, query, &kind(), RANK_CAP)));
}

#[divan::bench(args = ["file", "mod5fil"])]
fn rank_two_cells(bencher: Bencher, query: &str) {
    let items = spots();
    bencher.bench(|| black_box(picker::rank(&items, query, &PickerKind::Jumps, RANK_CAP)));
}

/// The preview job's first step: the file's bytes checked as UTF-8.
#[divan::bench(args = INPUTS)]
fn preview_decode(bencher: Bencher, name: &str) {
    let (_, bytes) = input(name);
    bencher
        .counter(BytesCount::new(bytes.len()))
        .bench(|| black_box(std::str::from_utf8(&bytes).is_ok()));
}

#[divan::bench(args = INPUTS)]
fn preview_rope(bencher: Bencher, name: &str) {
    let (_, bytes) = input(name);
    let text = String::from_utf8(bytes).expect("UTF-8");
    bencher
        .counter(BytesCount::new(text.len()))
        .bench(|| black_box(Rope::from_str(&text)));
}

#[divan::bench(args = INPUTS, sample_count = PARSE_SAMPLES)]
fn preview_parse(bencher: Bencher, name: &str) {
    let (grammar, bytes) = input(name);
    let rope = Rope::from_str(std::str::from_utf8(&bytes).expect("UTF-8"));
    bencher
        .counter(BytesCount::new(bytes.len()))
        .bench(|| black_box(parse(grammar, &rope, None).expect("a tree")));
}

/// `parse_until` asked to stop when a newer preview generation comes,
/// which never happens here: the cost of the check.
#[divan::bench(args = INPUTS, sample_count = PARSE_SAMPLES)]
fn preview_parse_until_newer(bencher: Bencher, name: &str) {
    let (grammar, bytes) = input(name);
    let rope = Rope::from_str(std::str::from_utf8(&bytes).expect("UTF-8"));
    let latest = AtomicU64::new(1);
    bencher.counter(BytesCount::new(bytes.len())).bench(|| {
        black_box(
            parse_until(grammar, &rope, || latest.load(Ordering::Relaxed) != 1).expect("a tree"),
        )
    });
}

/// The highlights of the preview's first frame once the parse is in.
#[divan::bench(args = INPUTS)]
fn preview_first_frame(bencher: Bencher, name: &str) {
    let (grammar, bytes) = input(name);
    let rope = Rope::from_str(std::str::from_utf8(&bytes).expect("UTF-8"));
    let mut syntax = Syntax::new(grammar);
    syntax.set_tree(parse(grammar, &rope, None).expect("a tree"));
    let lines = frame(&rope);
    bencher.bench(|| black_box(highlights(&syntax, &rope, lines.clone())));
}

const ROW_COUNTS: [usize; 3] = [10_000, 100_000, 1_000_000];
/// A query typed char by char, each prefix ranked as one key.
const TYPED: &str = "mod5fil";

static ROWS: Mutex<Option<(usize, usize, Items)>> = Mutex::new(None);

/// `count` rows of `cells` matched cells, kept for the next bench.
fn rows(cells: usize, count: usize) -> Items {
    let mut slot = ROWS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((held_cells, held_count, items)) = slot.as_ref()
        && (*held_cells, *held_count) == (cells, count)
    {
        return items.clone();
    }
    *slot = None;
    let items = if cells == 1 {
        file_rows(count)
    } else {
        spot_rows(count)
    };
    *slot = Some((cells, count, items.clone()));
    items
}

fn kind_of(cells: usize) -> PickerKind {
    if cells == 1 {
        kind()
    } else {
        PickerKind::Jumps
    }
}

fn prefixes() -> impl Iterator<Item = &'static str> {
    (1..=TYPED.len()).map(|end| &TYPED[..end])
}

/// The picker's ranking as shipped: each key after the last one's.
#[divan::bench(args = ROW_COUNTS, consts = [1, 2], sample_count = 10)]
fn typed_a_now<const CELLS: usize>(bencher: Bencher, count: usize) {
    let items = rows(CELLS, count);
    let kind = kind_of(CELLS);
    let type_all = || {
        let mut shown: Option<Ranked> = None;
        let mut per_key = Vec::new();
        for query in prefixes() {
            let start = Instant::now();
            let ranked = picker::rank_after(
                &items,
                query,
                &kind,
                RANK_CAP,
                shown.as_ref().map(|r| &r.narrow),
            );
            per_key.push(start.elapsed());
            shown = Some(black_box(ranked));
        }
        per_key
    };
    let keys: Vec<String> = type_all()
        .iter()
        .map(|time| format!("{:.2}", time.as_secs_f64() * 1e3))
        .collect();
    eprintln!(
        "typed now cells {CELLS} rows {count}: per key ms {}",
        keys.join(" ")
    );
    bencher.bench_local(type_all);
}
