# Change 101 Implementation Plan — Search hits mapped on read, not on every edit

Change [098](098-profiling-research.md) measured that every edit maps
all shown search hits on the UI thread: about 18 µs per 1 000 hits,
1.9 ms per typed char at `HIT_CAP` (100 000), half the 4 ms frame
target; the `typing` bench's 6 263 hits cost about 120 µs of its key.
While keys come faster than the worker's find-all (8–86 ms), every
answer is dropped as stale, so a burst of typing pays this on every
key. The maintainer approved candidate R1 (d): keep the edits since the
last answer next to its hits and map only the hits a pane reads.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#search).

## Scope recap

In scope:

- `Hits` holds the last answer's ranges and the change sets applied
  since; an edit pushes its change set (a clone) instead of mapping.
- `Hits::overlapping(from, to)` maps the visible window back through
  the kept edits, takes the answer's hits in it and maps them forward,
  dropping those an edit touched, as `map_hits` does now.
- A worker answer replaces ranges and edits; past a fold limit the
  edits are applied once to all ranges and cleared, which bounds the
  read cost.
- The bench prototype of change 098 (`research::Pending`) becomes the
  product code's model; `remap_*` benches stay as the record.

Out of scope: drawing hits (change [102](102-pane-rope-walks.md)), the
worker's find-all, the scrollbar ticks and the count, which already
skip provisional hits.

## Sources of truth

- Change 098 Status, R1: numbers, the readers of provisional hits.
- `crates/glyph-editor/src/search.rs`: `Hits`, `map_hits`,
  `overlapping`, `index_of`; `editor.rs`: the mapping after a
  transaction, `search_result`, `queue_find_all`, `search_hits`.
- Readers: `glyph-ui` `pane.rs` (`overlapping`), `status_bar.rs`
  (`index_of`, `ranges().len()`, both only when not provisional),
  `scrollbar.rs` (skips provisional), `glyph/src/find.rs` tests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kept edits | `Vec<ChangeSet>` in `Hits`, pushed in the editor's post-transaction step where `map_hits` runs now | O(1) per key at any hit count (0.06 µs measured) |
| `overlapping` | Returns `Cow<'_, [Range]>`: borrowed when no edit is kept, owned when mapped | No allocation in the common, settled case; the one reader takes a slice |
| Mapping back | A position after the edits goes to the start (window start) or end (window end) of the text a replacement replaced, so the window only widens | Every hit that can reach the window after the edits is taken, then cut to it after mapping forward |
| `ranges()`, `index_of`, `capped` | Stay the last answer's while provisional, documented so | Their readers skip provisional hits; mapping them all on read would bring the cost back |
| Fold limit | At 32 kept edits the next edit maps all ranges once (today's cost) and clears them | Reads stay under about 40 µs at `HIT_CAP`; 32 keys without an answer means the worker is far behind anyway |
| Version | Patch, untagged, next free at landing | Performance fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/search.rs` | `Hits` with kept edits; `overlapping` mapped on read; back-mapping helper; tests |
| `crates/glyph-editor/src/editor.rs` | Push the edit instead of `map_hits`; fold at the limit |
| `crates/glyph-ui/src/pane.rs` | Takes the `Cow` |
| `docs/architecture/core.md` | Search section: hits mapped on read |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. `search.rs`: kept edits, back-mapping, `overlapping` with tests.
2. Editor: push instead of map, fold, answer clears; pane.
3. Bench `hits_type_char` before and after; docs, version; `make ci`.

## Tests

- Property test: random hits, 1–40 random edits (inserts, deletes,
  replacements, line breaks), random windows: `overlapping` equals
  today's `map_hits` applied edit by edit, then cut to the window. Runs
  past the fold limit.
- Editor: a typed char inside, before and after a hit; undo; a newer
  answer replaces ranges and edits; an answer for an old version is
  still dropped; two views of one document read their own windows.
- Existing search and scene tests unchanged.

## Definition of done

- `hits_type_char` 100 000: key under 50 µs (1 898 µs before), frame
  not slower than before by more than 10 µs; numbers in Status.
- Tests pass; version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- A reader added later that calls `ranges()` on provisional hits would
  see unmapped ranges: the doc comment says so, and the scene test that
  ticks hits stays.
- Cloning a change set with a large insert (a paste) per key: a clone
  is one allocation of the inserted text; measured cheap, and a fold
  bounds how many are kept.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Fold: map all ranges once | The 33 kept edits composed (`ChangeSet::compose`) and every hit mapped once through the result | Mapping edit by edit costs 33 passes, about 63 ms on one key at `HIT_CAP`; composed it is one pass (1.9 ms). A hit an edit touched and a later one restored comes back after the fold; it is a hit again |
| Property test equals `map_hits` edit by edit past the fold | Edit by edit up to the fold, composed across it | Follows from the fold above |
| Files: `search.rs`, `editor.rs`, `pane.rs` | Also `glyph-core` `change.rs`: `map_positions` skips its sort for sorted positions (property test extended); `map_hits` filters in place with one scratch buffer per read | A read through 32 kept edits took 21 µs with an allocation and a sort per edit; now 17 µs, about 0.5 µs per edit |
| Existing search tests unchanged | `tests/search.rs` reads hits through `overlapping` instead of `ranges()` | `ranges()` now stays the last answer's while provisional, as decided |

## Status

Landed 2026-11-14 as 0.5.22 (untagged).

`hits_type_char` (median of 50, typing bench machine), before → after:

| Hits | Key | Frame |
|---|---|---|
| 0 | 12.8 → 13.2 µs | 249 → 253–259 µs |
| 1 000 | 44.0 → 13.0 µs | 325 → 256–259 µs |
| 10 000 | 291 → 13.2–13.7 µs | 365 → 276–288 µs |
| 100 000 | 2 098 → 11.4–14.8 µs | 434 → 392–469 µs |

The frame at 100 000 hits varies by ±40 µs between runs, more than the
10 µs bound, so the read was measured on its own (a temporary bench,
removed): 54 hits in a 60-line window at `HIT_CAP` read through 8, 16
and 32 kept edits in 4.8, 8.6 and 17.2 µs. Over a fold cycle the
median read is under the 10 µs bound; the worst, 32 kept edits, is
17 µs.

| Deferred | Why | Where it would go |
|---|---|---|
