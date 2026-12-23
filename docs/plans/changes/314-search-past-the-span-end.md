# Change 314 Implementation Plan — Searches stay inside their span

Change request: the `CI` run
51342867931 of commit `b3f6cc5` failed in three
tests.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search).

## Scope recap

- `next_finds_the_same_match_in_small_texts` and
  `prev_finds_the_same_match_in_small_texts` (added in `631ed05`) panic
  with `attempt to subtract with overflow` in `regex-cursor` 0.1.5,
  `input.rs:139`. So does the property test of change
  [310](310-empty-matches-skipped.md).
- `workers::tests::an_async_job_arrives` reads the wake count before the
  worker has counted.

Out of scope: a new version or fork of `regex-cursor`.

## Sources of truth

- `regex-cursor` 0.1.5: `literal.rs` (`disambiguate_match`), `input.rs`
  (`get_chunk_end`).
- `crates/glyph-core/src/search.rs` (`input`).
- `crates/glyph/src/workers.rs` (tests).

## Cause

When a literal prefilter finds a candidate near the end of a rope chunk,
`disambiguate_match` advances the cursor until it has the longest
literal's bytes, without checking the span's end. On a chunk that starts
past the end, `span.end - offset` overflows: a panic with overflow
checks (debug builds of the editor included), a wrapped value and bytes
from past the end in a release build. Whether that can change a match in
a release build is not known.

Only a workspace build shows it: there `regex-automata` has its DFA
engine on, which takes this path. `cargo nextest run -p glyph-core` and
`-p glyph-bench` pass.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where to fix | A cursor of our own around `RopeyCursor` that does not advance to a chunk starting past the span's end | Covers every engine and caller. A chunk starting exactly at the end stays readable, as `$` and `\b` look one char ahead. Cutting the text at the end instead would change what they see |
| Bench candidates | The same rule in the cursors of `search_scans` | Their test fails for the same reason |
| Worker test | `wait_for(&wakes, 1)`, as the tests next to it | The result is sent before the wake |
| Report upstream | Ask the maintainer | It publishes in the project's name |
| Experiment | No | A fix |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-core/src/search.rs`, `crates/glyph/src/workers.rs`.
- `crates/glyph-bench/benches/search_scans/mod.rs`.
- `docs/architecture/core.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — The cursor

The wrapper, used by `input`; the bench cursors.

## Phase B — The worker test

## Tests

- By name: a pattern with literals of different length (`b(?:a|\b)`) over
  small chunks with the span ending before the text; `$` and `\b` at a
  span end that is a chunk end.
- The seed the property test of change 310 saved in
  `proptest-regressions/search.txt`.
- `cargo nextest run --workspace` limited to the search and worker tests,
  since a build of one crate does not show the panic.
- `make lint`; the full check is left to `CI`.

## Definition of done

- The three tests and the property test of 310 pass in a workspace build.
- `next_miss`, `prev_miss`, `all_common` within 5 % of before.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- An engine that needs more than one char past the span's end would see
  the text end there; the property test covers `^`, `$` and `\b`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done, 0.13.64 (untagged). The three tests, the property test of 310 with
its saved seed and the new `a_span_end_near_a_chunk_end_changes_no_match`
pass in a workspace build, with the other search and worker tests (129);
`make lint` is clean. The full check is left to `CI`.

Fastest of six alternating runs, before and after:

| Bench | 1 MB | 100 MB |
|---|---|---|
| `next_miss` | 0.418 → 0.420 ms | 67.1 → 67.1 ms |
| `prev_miss` | 0.858 → 0.862 ms | 157.6 → 158.2 ms |
| `all_common` | 0.488 → 0.483 ms | 73.5 → 72.5 ms |

| Deferred | Why | Where it would go |
|---|---|---|
| Report to `regex-cursor` | It publishes in the project's name: the maintainer decides | An issue upstream |
