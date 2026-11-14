# Change 098 Implementation Plan — Profiling research: per-edit and per-key costs

The profiling pass of 2026-11-14 (change [029](029-profiling.md),
`make bench`, `perf` in the `profile` service, a read of the per-key
and per-frame code) found costs that grow with document or list size
on the UI thread or on the per-key path, whose fixes change data
structures or move work between threads. Each needs measurement and
a choice before a fix. This change measures them with benches, writes
the numbers here and ends with one recommendation per item for the
maintainer to approve; each approved fix is a change of its own.

Local fixes that need no design choice are in change
[097](097-frame-hot-paths.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#search),
[syntax.md](../../architecture/syntax.md#highlighting),
[editing-model.md](../../architecture/editing-model.md#pickers),
[concurrency.md](../../architecture/concurrency.md),
[render.md](../../architecture/render.md#profiling).

## Findings to research

| # | Finding | Evidence | Where |
|---|---|---|---|
| R1 | Every edit remaps all search hits (up to `HIT_CAP` 100 000) on the UI thread, though a new find-all for the new version is queued on a worker in the same key | `typing` bench: one typed char costs 210 µs (lavapipe) / 150–163 µs (RADV) against 21 µs for a cursor move; in change 025, before hits were in the bench, 11–22 µs. Linear in hits | `Editor` after a transaction (`search::map_hits`), `queue_find_all` |
| R2 | Picker ranking scores every item on each query change, on one thread, from scratch | `picker` bench: 100 000 file rows 12.4 / 16 ms; 100 000 two-cell rows (jumps, references) 78 / 34 ms per key | `picker::rank`, `Request::RankPicker` |
| R3 | The highlight query reruns over all visible lines after every edit, on the UI thread | `syntax` bench: 1.2 ms for 200 lines of Rust at 1 MB and 100 MB, about a third of the 4 ms frame target; not in `typing` (plain text) | `Editor::highlights`, `highlight_lines` |
| R4 | The full-redraw typing frame grew since change 025 | RADV 4K type one char 1.04 → 1.61 ms (frame 235 → 446 µs, `prepare` 494 → 618 µs); within the 2.5 ms budget | `Compositor::frame` components, `Renderer::prepare` |
| R5 | Stepping over one huge grapheme cluster is unbounded | `large_file`: 88 ms next / 31 ms previous at a 10 MB cluster (budget 1 ms); already a known follow-up in core.md | `glyph_core::grapheme` |

Not researched here: shaping long lines (10 ms per 10 000 chars), the
long-line step's own topic in [render.md](../../architecture/render.md#measurements);
preview parses, settled by change
[089](089-preview-plain-first-cancel.md).

## Scope recap

In scope, benches in `glyph-bench` and the analysis:

- **R1**: one typed char with 0, 1 000, 10 000 and 100 000 hits, key
  time alone. Candidates: (a) as now; (b) map only the hits after the
  first change, the ones before shared unchanged (`Arc` slices); (c)
  keep only the hits of the visible lines and the scrollbar ticks
  provisional, drop the rest until the worker's answer; (d) hits as
  positions relative to a list of pending shifts, applied on read.
  Measured: key time, frame time, how long hits stay provisional.
- **R2**: rank 10 000 / 100 000 / 1 000 000 rows, one and two cells,
  typing a query char by char. Candidates: (a) as now; (b) narrowing:
  when the query extends the last one, score only the last matches;
  (c) scoring chunks on several threads (`std::thread::scope`); (d)
  `nucleo`'s own worker (`Nucleo`, a dependency change, cost named).
  Measured: time to first ranked rows per key, CPU per key.
- **R3**: highlight after one typed char on 200 lines. Candidates: (a)
  as now; (b) keep spans per line and rerun the query only over the
  lines the edit or `Tree::changed_ranges` touched; (c) run the query
  on the parse worker and ship spans with the tree, the UI keeping
  mapped old spans meanwhile. Measured: key-path cost, frames until
  colors are right.
- **R4**: the `typing` bench's frame split per component (tab bar,
  panes, gutter, scrollbar, status bar, minibuffer) and `prepare` per
  layer, to name what grew; a fix only if one part stands out.
- **R5**: the cost of capping a grapheme scan at N chars (as Helix and
  others do) and what a capped cluster does to motions, deletes and
  drawing. Candidates: cap at 1 000 / 10 000 chars, or no cap.
- **Real session** (manual, maintainer): `make profile ARGS=<a large
  Rust file>`, type, move, split, search; `:profile` before quitting;
  `make profile-report`. Confirms the bench ranking with real keys.

Out of scope: any product code change; the fixes.

## Sources of truth

- Bench output of 2026-11-14 (numbers above).
- `crates/glyph-editor/src/search.rs` `map_hits`; `editor.rs`
  `queue_find_all`, `highlights`; `picker/rank.rs`; `glyph-syntax`
  `highlights`; `glyph-core` `grapheme.rs`.
- `nucleo` 0.5 docs (`Nucleo`, `Injector`) for R2 (d);
  tree-sitter `Tree::changed_ranges` for R3 (b).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before fixes | Benches and a recommendation per item, no product change | Each candidate moves data structures or work between threads; numbers decide |
| Bench placement | R1, R3 in `typing` (new cases, off the budget check); R2 in `picker`; R4 as extra report lines in `typing`; R5 in `large_file` | Next to the code they measure, as change 087 did |
| Order | R1, R3 (per key on the UI thread), then R2, R4, R5 | Typing latency first |
| Version | Patch, untagged, next free at landing | Tooling (benches) |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-bench/benches/typing.rs`, `picker.rs`, `large_file.rs` | Cases above |
| This plan | Numbers, analysis, recommendations |
| `docs/architecture/testing.md`, `core.md`, `syntax.md` | Bench targets, measured numbers |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md` | Version, entry, row |

## Phase A — R1 and R3

Benches, numbers, recommendation.

## Phase B — R2

Benches, numbers, recommendation.

## Phase C — R4 and R5

Frame split and grapheme cap cost, recommendation.

## Tests

- Benches build in `make ci` (clippy over all targets); unit tests for
  any pure helper a bench adds.

## Definition of done

- Numbers and one recommendation per item in Status; the maintainer's
  choice recorded; follow-up changes listed in the deferral table.
- Version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- Bench prototypes of candidates (b)–(d) are bench-only code; they
  must not leak into the crates.
- R2 (d) adds a dependency with its own threads: name the cost in the
  recommendation, per the dependency rule.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| R2 (d): measure `nucleo`'s `Nucleo` worker | Not measured; (b) and (c) together stand in for it | Measuring it needs a new dependency in the lock file, a dependency change of its own; its worker does narrowing and parallel scoring, which (b)+(c) measure |
| Benches in the three bench files | Candidates of R1 and R3 in a new bench module `benches/research/mod.rs`; R4 as its own case `split_4k` | Keeps `typing.rs` readable; the split wraps every component, which the budget cases must not pay |
| No dependency change | `glyph-bench` dev-dependencies gain `nucleo-matcher` (R2 copy of the ranker) and `tree-sitter` (R3 `Tree::changed_ranges`, not exposed by `glyph-syntax`) | Both already in `[workspace.dependencies]`; no new crate in `Cargo.lock` |
| Unit tests for pure helpers | Each candidate asserted equal to the current code's answer in its bench's setup | Bench targets (`harness = false`) do not run under `cargo nextest`; the asserts run every time the bench does |
| R4 split per tab bar, panes, gutter, scrollbar, status bar, minibuffer | Timed per compositor component (tab bar, panes, minibuffer) by a wrapper; inside the panes by `perf` over the bench | The gutter, scrollbar and status bar are drawn inside `Panes`; timing them apart needs product code |

## Status

Landed 2026-11-14, version 0.5.16 (untagged). The maintainer approved
every recommendation below on 2026-11-14; each fix is its own change.

Host as in [core.md](../../architecture/core.md#measurements) (Xeon
E5-2630 v4, 20 threads), `bench` profile, dev container; RADV (R7 240,
Oland) in the `gui` container with `GLYPH_BENCH_GPU=hardware`. Medians.
The `typing` document is 100 000 lines of this repository's sources.

### R1 — search hits mapped on every edit

`make bench ARGS="--bench typing -- hits_ remap_"`. Hits spread evenly
over the 100 000 lines, one char typed at line 25 (where the `typing`
bench types; worst case for (b)) unless noted.

| Hits | Key, editor (a) | Map alone (a) | (b) chunks, line 25 / middle | (c) 60-line window | (d) keep edit | (d) read window, 1 / 8 edits kept | Frame after the key |
|---|---|---|---|---|---|---|---|
| 0 | 10.8 µs | 0.04 µs | 0.02 / 0.02 µs | 0.05 µs | 0.06 µs | 0.07 / 0.52 µs | 220 µs |
| 1 000 | 29.8 µs | 15.2 µs | 16.1 / 16.3 µs | 0.18 µs | 0.08 µs | 0.23 / 1.2 µs | 225 µs |
| 10 000 | 202 µs | 185 µs | 52 / 37 µs | 0.35 µs | 0.09 µs | 0.46 / 2.5 µs | 240 µs |
| 100 000 | 1 898 µs | 1 778 µs | 371 / 176 µs | 1.4 µs | 0.06 µs | 1.7 / 10.2 µs | 383 µs |

Worker `find_all` over the document, the time mapped hits stay
provisional after a key: `fn ` (6 263 hits) 7.7 ms; `e` (stops at
`HIT_CAP`) 86 ms. While keys come faster than that, every answer is
for an old version and dropped, so hits stay provisional for the whole
burst and every key maps them again.

- (a) is linear at about 18 µs per 1 000 hits: at `HIT_CAP` a typed
  char costs 1.9 ms on the UI thread, half the 4 ms frame target. The
  `typing` bench's 6 263 hits account for its 150–210 µs key.
- Provisional hits have one reader: the pane's `overlapping` for the
  visible lines. The scrollbar hides them, the status bar shows `…`,
  `n` / `N` search the text. So no candidate changes what is shown
  except (c), which drops the hits off its window until the answer
  (8–86 ms; scrolling in that time shows none).
- (b) still pays for every hit after the edit: 0.4 ms at `HIT_CAP`.
- (d) costs a clone of the change set per key, whatever the hit count,
  and each pane read maps the window's hits through the kept edits:
  10 µs with 8 kept at `HIT_CAP`. A worker answer drops the edits.
- Side finding, not R1: each hit drawn costs the frame about 1.6 µs
  (`Rows::spans` per hit; 383 µs against 220 µs with about 100 hits on
  screen).

**Recommendation: (d).** O(1) per key at any hit count, every hit
stays exact while scrolling, and only `Hits::overlapping` changes;
`ranges()` stays the last answer's while provisional (its readers
skip provisional hits). (c) is the fallback if (d)'s read path is
judged too subtle.

### R3 — highlight query after every edit

`make bench ARGS="--bench typing -- highlight_type respan_"`. The
`typing` document opened as `bench.rs` (Rust), one char typed in a
200-line view.

| Measure | Time |
|---|---|
| (a) key, editor (with `input_edits` and the tree edit) | 24.6 µs |
| (a) highlights of the 200 lines after the key (UI) | 1 318 µs |
| Reparse with the edited tree (worker) | 4 674 µs |
| (a) highlights again with the new tree (UI) | 1 402 µs |
| (a) query alone, 200 lines | 1 280 µs |
| (b) query of the edited line alone | 25.6 µs |
| (b) `Tree::changed_ranges` old edited tree to new | 2 899 µs (1 range, 55 bytes) |
| (c) 1 032 shown spans moved through the edit | 2.2 µs |

- (a) costs 2.7 ms of UI time per typed char: the query runs once for
  the edited tree in the key's frame and again when the reparse lands.
- (b): only the edited lines need a query at the key (26 µs); after
  the reparse only `changed_ranges` inside the shown lines, here 55
  bytes. `changed_ranges` itself walks both trees (2.9 ms on 100 000
  lines), so it belongs on the parse worker, shipped with the tree.
  Spans held per line relative to the line start need no shift for
  edits on other lines; a line insert or delete moves the per-line
  list. Scrolling queries only the lines new on screen.
- (c) moves the work off the UI (2 µs per key) but the typed text keeps
  mapped colors until the worker's reparse plus query (about 6 ms,
  several frames), and scrolling still needs a query on the UI or a
  worker round trip with plain text meanwhile.

**Recommendation: (b)**, per-line spans per document, the edited lines
queried at the key, `changed_ranges` computed on the parse worker and
only those ranges queried when the tree lands. Colors stay right in
the key's own frame, as now, at 1–2 % of today's UI cost.

### R2 — picker ranking from scratch on each key

`make bench ARGS="--bench picker -- typed_ score_cpu"`. The query
`mod5fil` typed char by char, seven keys; per key = the run / 7.
Every generated row matches every prefix of `mod5fil`, so narrowing
can drop no row: the worst case for (b). (a) is `picker::rank`; the
others a bench copy of it, checked equal to it on every key.

| Rows | (a) now, 1 / 2 cells | (b) narrowing | (c) 20 threads | (b)+(c) | (c) 4 / 8 threads, 1 cell |
|---|---|---|---|---|---|
| 10 000 | 1.6 / 3.3 ms | 1.5 / 3.1 ms | 1.3 / 1.8 ms | 1.3 / 1.8 ms | 1.2 / 1.3 ms |
| 100 000 | 14.0 / 27.6 ms | 12.3 / 25.4 ms | 4.0 / 6.0 ms | 3.9 / 5.8 ms | 7.1 / 4.4 ms |
| 1 000 000 | 130 / 285 ms | 119 / 272 ms | 32 / 51 ms | 33 / 52 ms | 57 / 44 ms |

CPU for one key (`m`, all rows, one cell): 100 000 rows 5.1 ms on one
thread, 2.6 ms wall and 19.7 ms CPU on 20; 1 000 000 rows 51 ms, 13.7
ms wall and 241 ms CPU on 20 (4.7× the CPU for 3.7× the speed; the 20
are 10 cores with two threads each).

- The ranking already runs on a worker; the UI never waits, the user
  waits for the rows. A list of 100 000 rows takes 14–28 ms per key, a
  million 130–285 ms.
- (c) is the gain: 8 threads give about 3× at 100 000 rows and up,
  20 threads up to 4× at 4.7× the CPU. At 10 000 rows the split gains
  0.3 ms or less.
- (b) saves 5–12 % even here; on real lists, where most rows drop
  after two or three chars, it saves more (not measured).
- (d) `nucleo`'s worker is (b)+(c) with its own thread pool beside
  Glyph's workers and a second ranking state to keep; the numbers above
  are what it would bring, without the dependency.

**Recommendation: (b)+(c)** in `picker::rank`: narrowing when the
query extends the last one (fzf syntax checked: a negated or anchored
last word is not narrowed), scoring split over `min(cores, 8)` scoped
threads from 20 000 rows. Not `nucleo`.

### R4 — the typing frame since change 025

`make bench ARGS="--bench typing -- split_4k full_4k"`, type one char,
4K, full redraw.

| Part | RADV, change 025 | RADV now | lavapipe now |
|---|---|---|---|
| Key | 11 µs | 158 µs | 208 µs |
| Frame | 235 µs | 328 µs | 359 µs |
| `prepare` | 494 µs | 636 µs | 704 µs |
| Draw | 295 µs | 375 µs | 5 748 µs |
| Sum | 1.04 ms | 1.50 ms | 7.02 ms |

Split (RADV, `split_4k type_char`): frame 292 µs = panes `lines` 186,
panes `render` 26, tab bar 4, minibuffer 1, layout and shaping 65.
`prepare` of one layer alone: tab bar (2 lines) 131 µs, panes 542 µs,
minibuffer (empty) 106 µs; all three 525 µs.

- Key: the search hits, which the bench has had since change 046
  (R1).
- Frame: `EditorPane::lines` is two thirds of it. `perf` over the
  bench: per visible line it descends the rope from the root four
  times (`line_content_len`, `line_to_char`, `slice`, `char_to_byte`),
  about 1.7 µs a line on a 100 000-line rope. Gutter and status bar
  lines are 1 % and 0.6 % of the samples.
- `prepare`: about 110 µs whatever the scene, even an empty layer;
  the rest grows with the panes' layer. Not split further here.

**Recommendation:** walk the visible lines with one rope iterator in
`EditorPane::lines` (a local fix, about 150 µs per 4K frame), and a
research step on `prepare`'s fixed cost (quads, images, shapes and
text timed apart). Both stand out; neither is urgent within the
2.5 ms budget.

### R5 — huge grapheme clusters

`make bench ARGS="--bench large_file -- grapheme_"`. A capped step
looks at most N chars: `next_grapheme_boundary` over the slice
`at..at + N`, `prev_` over `at - N..at`.

| Step | Now | Cap 1 000 | Cap 10 000 |
|---|---|---|---|
| Next, middle of the 10 MB cluster | 85 ms | 36 µs | 339 µs |
| Previous, there | 30 ms | 14 µs | 117 µs |
| Next, 1 MB of ordinary text | 0.19 µs | 0.58 µs | 0.63 µs |
| Previous, there | 0.22 µs | 0.66 µs | 0.61 µs |

- Either cap brings the step under the 1 ms budget. On ordinary text
  the slice adds about 0.4 µs; a cap counted inside the scan instead
  of a slice would not.
- A capped cluster is stepped, deleted and selected in pieces of N
  chars: a delete takes N marks and leaves the rest on the same base,
  so the text still draws as one cluster; a cursor can sit inside a
  cluster, which only such text shows. Drawing is unaffected: shaping
  segments the text itself.
- Real clusters are short: emoji sequences about a dozen chars,
  stacked marks ("Zalgo") typically tens to a few hundred.

**Recommendation: cap 1 000**, counted inside the scan: far above real
clusters, 28× under the budget at 10 MB.

### Real session

Not run: the manual session (`make profile` on a large Rust file,
typing, moving, splitting, searching, `:profile`) is the maintainer's.

| Deferred | Why | Where it would go |
|---|---|---|
| R1 fix: hits with the edits since the answer, mapped on read (d) | Approved, a fix of its own | [101](101-hits-mapped-on-read.md) |
| R3 fix: per-line spans, `changed_ranges` on the parse worker (b) | Approved, a fix of its own | [100](100-highlights-per-line.md), after [099](099-highlight-precedence.md) |
| R2 fix: narrowing and scoring on up to 8 threads (b)+(c) | Approved, a fix of its own | [103](103-picker-narrow-and-threads.md) |
| R4 fix: one rope walk in `EditorPane::lines` | Approved, a fix of its own | [102](102-pane-rope-walks.md) |
| R4 research: `prepare`'s fixed cost | Approved, a fix of its own | [105](105-prepare-fixed-cost.md) |
| R5 fix: grapheme steps capped at 1 000 chars | Approved, a fix of its own | [104](104-grapheme-scan-cap.md) |
| 1.6 µs per drawn search hit (`Rows::spans`) | Found here, outside R1–R5 | [102](102-pane-rope-walks.md) |
| Real session with `make profile` | Manual, the maintainer's | — |
