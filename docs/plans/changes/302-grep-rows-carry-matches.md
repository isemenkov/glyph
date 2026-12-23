# Change 302 Implementation Plan — Grep rows carry their match

Change request: the maintainer asked for places to optimize, from the
last `Profile` run (51114309799, 2026-12-22, `d674d48` → `e90d1fe`).
`grep/batch`, 512 matches taken on the UI thread, went from 379 to
613 µs (+62 %, all four confirming runs apart; 399 µs on 2026-11-30).
Its input is generated in the bench, so the fixtures of change 252 play
no part.

- **Cause.** Change 282 added `GrepState::found`, a
  `HashMap<Spot, GrepMatch>` that `A-R` reads. Each match clones its
  `Spot` (a path and a selection, two allocations) and hashes the path.
  Every search pays this, also when nothing is replaced. In the head
  flamegraph the insert is 27 % of `grep_result`.
- **The end of a search.** `capped_end`, 10 000 rows, takes 6.9 ms on
  the UI thread: every `Item` is cloned with its cells, and
  `sort_by_cached_key` copies each path for its key.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) and change
[301](301-grep-long-lines.md), which should land first: both change
`GrepMatch`.

## Scope recap

- A grep row's target holds its match; `found` goes away.
- Sorting the rows at the end copies no text.

Out of scope: rows, order, preview, marks and replace as users see
them; ranking; the cells of other pickers beyond their type.

## Sources of truth

- `crates/glyph-editor/src/grep.rs`, `replace_files.rs`, `pickers.rs`,
  `picker/item.rs`, `picker/mod.rs` (`append`, `replace_items`).
- `Profile` artifacts of run 51114309799 and run 46418350890.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the match lives | `Target::Match(Arc<Located>)` with `Located { spot, found }` | The match moves with its row through sorting, freezing and marking, with no lookup; a clone is a reference count |
| Alternative: build the map on `A-R` | No | Recomputing each `Spot` then reads documents that may have changed since the search, so a match could be lost |
| Two matches with one `Spot` | Both kept | The map keeps the last one only; it can happen when a line is clamped to a shorter open document |
| Reading a target's spot | `Target::spot() -> Option<&Spot>`, used where `Spot`, `Mark` and `Symbol` are matched today | A new variant must not be missed by jump, preview, `C-q` or resume |
| Cells | `Item::cells` from `Box<[Cell]>` to `Arc<[Cell]>` | Cells do not change once built, and cloning an item is then two reference counts; also helps the other pickers that clone items |
| Sort key | Path borrowed from the row's cell, line and column from the match | Same order as today, which is by the shown path; no copy and no parsing of `<line>:<col>` |
| Experiment | No: performance of core behaviour | — |
| Version bump | Next patch, untagged | Performance fix, nothing visible changes |

## Files created / modified

- `crates/glyph-editor/src/grep.rs`, `replace_files.rs`, `pickers.rs`,
  `panels.rs`, `picker/item.rs`, and the other places that match on
  `Target::Spot`.
- `crates/glyph-ui/src/picker.rs` (a test changes a cell in place).
- `crates/glyph-editor/tests/grep.rs`, `tests/replace_files.rs`,
  `tests/navigation.rs`.
- `docs/architecture/editing-model.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Match in the target

`Target::Match`, `Target::spot`, `A-R` from the targets, `found`
removed.

## Phase B — Sort without copies

`Arc<[Cell]>`, borrowed sort keys. Measure `capped_end` after each of
the two; `Arc<[Cell]>` stays only if it helps.

## Tests

- `A-R` on marked rows and on all rows, after the final sort, and on
  frozen rows ranked by a query.
- Jump, splits, preview, `C-q` to Locations and `space .` from a grep
  row.
- Two matches with one `Spot` are both offered for replacing.
- Rows in the same order as before for paths with `-`, `/` and `.`.
- `cargo nextest run -p glyph-editor -p glyph-ui`, then `make lint`.
  The full check is left to `CI`.
- `grep` and `picker` benches before and after in the dev container,
  runs taken in turns. After the push, a `Profile` run is the
  maintainer's to start.

## Definition of done

- `grep/batch` back at or under its time before change 282 (379–408 µs
  on the profile server, or −35 % in the dev container).
- `capped_end` at most 4 ms on the profile server, or −40 % in the dev
  container; a miss is reported with the new breakdown.
- `picker` benches not slower beyond their noise.
- `editing-model.md` no longer names `found`; `Cargo.toml` at the next
  patch; `CHANGELOG.md` with a Changed entry under an `(untagged)`
  heading; roadmap row and status filled.

## Open risks to watch during implementation

- `Items::position` finds a row by comparing targets. Two matches with
  one `Spot` must differ, so the comparison includes the match.
- `Arc<[Cell]>` adds a reference count per row to the file picker's
  lists of up to a million files; watch `typed_*` and `rank_*`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Comparing targets includes the match | `Located` compares spot, line and start column, not the line's text or the match's end | A resumed or retyped search keeps the selection as before when the line's text or the match's length changed; matches clamped to one place still differ |
| `Target::spot()` wherever spots are matched | Used by the preview; jump, `C-q` and `A-J` / `A-K` name `Target::Match` in their own match | They take the spot by value, or leave out marks or symbols today, which must stay so |
| Only the sort changes at the end of a search | `Picker::reorder_items` also keeps the column widths | `replace_items` measured every cell of the same rows again: with the sort and `Arc<[Cell]>` alone `capped_end` was 30 % faster, with this 49 % |
| `cut_line` untouched | It copies the text after the match as slices, not char by char | It was a third of `grep_result`; without it `batch` was 31–33 % faster, short of the goal |
| — | A closed grep picker keeps no rows to resume | Grep searches again on resume; the rows now hold the matched lines, which would stay in memory |
| — | The review of a replace uses `Target::Match` too | Dropping one of two changes with one `Spot` dropped both |
| `tests/navigation.rs` changes | Unchanged | Its spots are not grep rows |

## Status

Done, 0.13.58 (untagged). `cargo nextest run -p glyph-editor -p glyph-ui`
passes (2582 tests) and `make lint` is clean; the full check is left to
`CI`. Medians in the dev container, runs taken in turns:

| Bench | Before | After | |
|---|---|---|---|
| `grep/batch` | 834 µs | 521 µs | −37 % |
| `grep/capped_end` | 11.7 ms | 6.0 ms | −49 % |

`capped_end` by step: the match in the target alone changed nothing, the
borrowed sort alone was slower (13.8 ms, the cells cloned in sorted
order), `Arc<[Cell]>` with it 8.4 ms, so it stays. The `picker` benches
(`typed_*`, `rank_*`) are not slower. The times on the profile server
wait for a `Profile` run.

| Deferred | Why | Where it would go |
|---|---|---|
