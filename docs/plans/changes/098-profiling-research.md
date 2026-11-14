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

## Status

Planned 2026-11-14, waiting for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| The fixes R1–R5 | Need the numbers and the maintainer's choice | One change each after this one |
