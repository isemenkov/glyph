# Change 305 Implementation Plan — Research: keys that read the whole text

Change request: the maintainer asked for plans to investigate places to
optimize, from the numbers of the `Profile` run 51114309799 (2026-12-22,
`e90d1fe`). Two kinds of keys do work on the UI thread that grows with
the text or the number of cursors.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search) and
[editing-model.md](../../architecture/editing-model.md). Same shape as
change [098](098-profiling-research.md): numbers and one recommendation
per item; every fix is a change of its own.

## Findings to research

| # | Finding | Evidence (profile server) | Where |
|---|---|---|---|
| W1 | Each char typed in a `/` or `?` prompt searches the document on the UI thread, up to 256 MiB of it | `preview_search` calls `search::outcome` directly | `crates/glyph-editor/src/editor/search.rs` |
| W2 | A `/` miss from the first char reads the text twice: to the end, then all of it again after wrapping | 100 MB: `next_miss` 29.3 ms, `all_miss` 14.6 ms; 1 MB: 196 and 98 µs | `find_next` (`glyph-core/src/search.rs`) |
| W3 | A `?` miss costs over four times one pass, since each doubled window reads the one before again | 100 MB: `prev_miss` 67.8 ms; 1 MB: 0.41 ms | `last_match` |
| W4 | One char typed at 10 000 cursors is over a frame in large texts | 1 MB 2.1 ms, 100 MB 12.8 ms, 1 GB 35 ms; 1 000 cursors at 1 GB 1.4–1.6 ms | `ChangeSet` built and applied over the rope |

`core.md` records W2 to W4 on the dev machine and accepts them: change
028 allowed scans on the UI thread up to 0.5 s. That bound predates W1's
question: whether it should hold for each typed char of a prompt.

## Scope recap

- What a user feels: the longest stall per key in the search prompt, by
  text size, for literals and regexes, hits and misses.
- The candidates below measured as prototypes in the benches.

Out of scope: any change to product code; `find_all`, which runs on a
worker; `s`, `S`, `K` and `A-K` prompts beyond recording their cost; the
10 000-cursor cost of drawing and history.

## Sources of truth

- The files above; `crates/glyph-bench/benches/search.rs`,
  `large_file.rs`; "Search" in `core.md`.
- Change 028 for the 0.5 s bound.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before fixes | Benches and a recommendation per item, no product change | Moving the preview to a worker changes what a key shows and when |
| Candidates for W1 | (a) as now; (b) a worker job per typed char, cancelled by the next one, the view moving when it answers; (c) a scan of a bounded size on the UI thread, the rest on a worker | (c) keeps nearby hits instant; what `ret` does before the answer has to be settled for (b) and (c) |
| Candidates for W2 | (a) as now; (b) after wrapping, scan only up to the first match that could not have been found before | A match may cross the start position, so the end of the second scan needs care |
| Candidates for W3 | (a) as now; (b) each window scanned once, plus an overlap; (c) windows of a fixed size | Regexes without a length bound, `^` and matches over lines decide whether (b) is right |
| W4 | Split into building the edits, applying them to the rope and moving the selection; candidates only if one part takes most of it | The profile gives the sum only |
| Worth a fix | A key over 16.7 ms at 100 MB or less, or a W2/W3 fix that at least halves its time with the same results | One 60 Hz frame |
| Experiment | No: research | — |
| Version bump | Next patch, untagged | Tooling (benches) |

## Files created / modified

- `crates/glyph-bench/benches/search.rs`, `large_file.rs`.
- This plan, `docs/architecture/core.md` (numbers), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — The prompt

W1: a query typed char by char at 1, 10, 100 and 256 MB, with a literal,
a case-insensitive one and a regex; hit near, hit far, miss.

## Phase B — The scans

W2 and W3 candidates. Each prototype gives the same match as the present
code on random texts, patterns and starts.

## Phase C — Cursors

W4 split into its parts at 1 000 and 10 000 cursors.

## Tests

- The comparison of phase B, run in the bench file before timing.
- `cargo clippy -p glyph-bench --all-targets`, the two benches run once,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- Numbers and one recommendation for each of W1 to W4; the maintainer's
  choice recorded; fixes listed in the deferral table.
- `core.md` has the new numbers; `Cargo.toml` at the next patch;
  `CHANGELOG.md` with an entry under an `(untagged)` heading; roadmap
  row and status filled.

## Open risks to watch during implementation

- Few people search files of 100 MB. If W1 is fine at 10 MB, the
  recommendation may be to leave it.
- The 1 GB inputs need memory: run those benches alone.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
