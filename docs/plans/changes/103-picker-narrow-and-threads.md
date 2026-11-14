# Change 103 Implementation Plan — Picker ranking: narrowing and scoring on threads

Change [098](098-profiling-research.md) R2 measured the picker's
ranking per key at 14 / 28 ms for 100 000 one- / two-cell rows and
130 / 285 ms for 1 000 000, on one worker thread, from scratch on every
key. Scoring split over 8 threads gave about 3×; narrowing (scoring
only the last query's matches when the query extends it) saved
5–12 % on generated rows that all match, more on real lists. The
maintainer approved R2 (b)+(c): both, in `picker::rank`, not `nucleo`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers),
[concurrency.md](../../architecture/concurrency.md).

## Scope recap

In scope:

- `Ranked` gains every matched item's index (`matched: Arc<[usize]>`)
  and the query and item count it was ranked for.
- `Request::RankPicker` gains `narrow: Option<Narrow>`: the shown
  ranking's matches, query and item count, sent when the new query
  extends that query and narrowing is valid for it (below).
- `picker::rank` scores the narrowed set plus the items appended since
  (the file walk adds items while the user types), else all items.
- Scoring splits into equal chunks on `min(available_parallelism, 8)`
  scoped threads from 20 000 items; below that one thread as now.
- The explorer's ranking uses the same request; it passes its own
  shown ranking the same way.

Out of scope: preview, walking, the ranker's coalescing of requests
(`Ranker` in the binary, unchanged); match scoring rules; `nucleo`.

## Sources of truth

- Change 098 Status, R2: numbers, the bench copy (`benches/picker.rs`
  `Ranker`) checked equal to `picker::rank`.
- `crates/glyph-editor/src/picker/rank.rs`, `picker/mod.rs`
  (`wanted_ranking`, `take_ranking`), `pickers.rs` (`queue_ranking`),
  `explorer.rs` (`queue_explorer_ranking`), `request.rs`;
  `crates/glyph/src/walk.rs` (`RankJob`).
- `nucleo-matcher` 0.3.1 `Pattern::parse`: fzf syntax (`'`, `^`, `$`,
  `!`, `\` escapes, words matched separately).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| When narrowing is valid | The new query starts with the old one, and the old one has no `!`, does not end in `$` or `\` | Extending a word or adding a word only removes matches; a negation, a suffix anchor or an escape followed by more text can add them. Smart case and smart normalization only get stricter with more chars |
| Items appended since | Always scored | The walk appends while the user types; the narrowed set covers only the items ranked before |
| Thread count and threshold | `min(available_parallelism, 8)` from 20 000 items to score, after narrowing | 8 threads gave 3× at 100 000 rows and more threads little; below 20 000 the gain is under 0.3 ms |
| Threads | `std::thread::scope` inside the rank job, one `Matcher` per thread | No pool to keep; the job already runs on a worker, which waits for its scope |
| Order | Chunks scored in order and concatenated, then the same select, sort and indices as now | Results identical to one thread, ties included |
| Not `nucleo` | Recorded in Decisions of change 098 | Same gains without a second ranking state and thread pool |
| Version | Patch, untagged, next free at landing | Performance fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/picker/rank.rs` | `Narrow`, matched indices, chunked threaded scoring; tests |
| `crates/glyph-editor/src/picker/mod.rs`, `pickers.rs`, `explorer.rs`, `request.rs` | Narrowing sent with the request |
| `crates/glyph/src/walk.rs` | `RankJob` carries it to `rank` |
| `crates/glyph-bench/benches/picker.rs` | `rank_*`, `typed_a_now` through the new signature; the copy stays the record of 098 |
| `docs/architecture/editing-model.md` | Pickers: ranking narrows and splits |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. `rank` with narrowing and threads, tests against the unchanged one
   (kept in the test module as the oracle).
2. Picker, explorer and request plumbing; binary job.
3. `typed_a_now` before and after (10 000 to 1 000 000 rows); docs;
   `make ci`.

## Tests

- Property test: random rows (ASCII and not, one and two cells),
  random query sequences typed and erased, including `!`, `'`, `^`,
  `$`, `\` and spaces: every key's ranking equals the oracle's from
  scratch, with and without items appended between keys, at 1 and 8
  threads.
- Narrowing refused for the invalid cases above (unit tests).
- Existing picker and explorer tests unchanged.

## Definition of done

- `typed_a_now` per key, one cell: 100 000 rows under 6 ms (14 ms
  before), 1 000 000 under 50 ms (130 ms before); numbers in Status.
- Tests pass; version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- Eight scoring threads beside a running parse or walk on a laptop:
  the cap is 8 and short lists stay on one thread; the profile's
  `picker rank` job time shows it in a real session.
- `matched` for a million rows is 8 MB per shown ranking: one is kept
  per picker; if it shows in memory, `u32` indices halve it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Ranked` gains `matched`, the query and the item count | `Ranked::narrow: Narrow { query, items, matched }`, the `Items` copy (a few `Arc`s) in place of the count; narrowing needs `Items::extends` (same chunks, more appended) | A count cannot tell appended items from replaced ones: an answer for the items before a replace (resumed file list, explorer relist) can still be taken, and narrowing from it would keep wrong matches until the query stops extending |
| Narrowing sent when the new query extends the shown one | The shown ranking's `Narrow` always sent; `rank_after` checks the query and the items | One check, in the function the property test covers; sending costs a few `Arc` clones |
| `picker::rank` gains narrowing | `rank(items, query, kind, cap)` unchanged (from scratch, threaded); `rank_after(…, before: Option<&Narrow>)` narrows | Callers without an earlier ranking (panel filter, tests) keep their call |
| `concurrency.md` unchanged | "Pure crates spawn no threads" now allows scoped threads joined before the call returns | The rule contradicted the plan's scoped threads in `glyph-editor`; maintainer asked for the best option: the call stays plain for its caller, no API split across crates |
| Bench `typed_*` checks compare `Ranked` | They compare rows and total; `typed_a_now` ranks each key after the last and prints per-key times | `Ranked` now carries `narrow`, which the copy does not build |

## Status

Done 2026-11-14, 0.5.24 (untagged).

`typed_a_now` (query `mod5fil` typed key by key, mean per key over the
seven keys, dev container, 8 threads):

| Rows | One cell | Before (098) | Two cells | Before (098) |
|---|---|---|---|---|
| 10 000 | 2.5 ms | — | 3.1 ms | — |
| 100 000 | 4.4 ms | 14 ms | 6.5 ms | 28 ms |
| 1 000 000 | 35 ms | 130 ms | 62 ms | 285 ms |

| Deferred | Why | Where it would go |
|---|---|---|
