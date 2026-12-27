# Change 335 Implementation Plan — Profile runs confirm changes before recording

Change request: the maintainer asked for an analysis of the last
`Profile` run and plans from it. The run (51587877268, 2026-12-24,
`e90d1fe` → `87bad1f`) confirmed nothing: "32 of 32 candidate changes
were not timed again in full."

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and change
[252](252-profile-fixed-inputs-confirmed-changes.md).

## What happened

The job had 2 hours and stops confirming 100 minutes in, at 14:27:41.
Timing ended at 14:27:45, so not one confirming run started.

| Step | Time |
|---|---|
| Image | 2 min |
| `perf` of head, about 11 min of it building | 39 min |
| `perf` of base, about 10 min of it building | 31 min |
| Timing, four runs per bench | 29 min |
| Latency budgets | 3.5 min |
| Confirming | 0 min |

- The base's flamegraphs only show where a change comes from, yet they
  are recorded for every bench before it is known that one changed.
- Benches of candidates settled long ago still run: `remap_*` and
  `respan_*` of change [098](098-profiling-research.md), and the
  `typed_*` variants in `picker`, up to 1.2 s a sample. `picker` alone
  takes about 13 of the 100 minutes.
- `server_keys` is new since the base. The run warns twice that timing it
  in base failed, which reads like an error and is none.

What the 32 candidates suggest (two runs per tree, not confirmed): `?`
misses −76 to −78 %, `/` misses −48 %, `grep` `capped_end` −62 % and
`batch` −35 %, `diagnostics_rows` −31 %, as changes 302, 303 and 312
meant; slower: `long_line_swatches_frame_4k` +17 %, `preview_parse` of
JSON +6 to +10 %, though only tests changed in `glyph-syntax`.

## Scope recap

- The workflow times, then confirms, then records; the base is recorded
  only for benches with a confirmed change.
- Settled candidates leave the benches.
- A bench the base does not have is not timed there.

Out of scope: a longer default run (it costs more, and is not needed when
the order is right); what the benches still kept measure; starting a run.

## Sources of truth

- The log and artifact of run 51587877268.
- `.github/workflows/profile.yml`, `docker/bench-profile.sh`,
  `ci/test.sh`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Order | Timing, confirming, `perf` of head, `perf` of base, budgets | What the run is for comes first; what is cut off when time runs out is the least needed |
| Time for confirming | Ends 40 min before the job's timeout instead of 10 | Head's `perf` took 28 min without building, the budgets 3.5 |
| `perf` of base | Benches with a confirmed change only, each only while time is left | Saves up to 20 min; without a change the differential flamegraph shows noise |
| List of those benches | New `bench-profile.sh changed <base> <head>`, from the rows `compare` uses | One definition of "confirmed" |
| Run without base timings, one bench or the same code | As now | Nothing to confirm |
| Settled candidates | Removed: `remap_*`, `respan_*` with `benches/research/`; of `typed_*` all but what the picker does now | Their numbers are in their plans; the product has benches of its own |
| Missing benches | The base's own `list` decides, no warning | Not a failure |
| Alternative: `hours` 3 by default | Rejected | One more billed hour per run for the same result |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.github/workflows/profile.yml`, `docker/bench-profile.sh`,
  `ci/test.sh`.
- `crates/glyph-bench/benches/typing.rs`, `picker.rs`;
  `benches/research/` deleted if nothing else uses it.
- `docs/architecture/testing.md`, `render.md` and `editing-model.md`
  where they name a removed bench.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — `bench-profile.sh`: `changed`, with its tests

## Phase B — The workflow's order and times

## Phase C — Settled candidates removed

## Tests

- `ci/test.sh`: `changed` lists a bench with a confirmed change once, and
  none with only noise, small or unconfirmed ones; a bench missing in the
  base is left out.
- `actionlint`, `zizmor`, `shellcheck`, `cargo clippy -p glyph-bench
  --all-targets`, `make lint`; the full check is left to `CI`.

## Definition of done

- A `Profile` run of 2 hours, started by the maintainer or on their word,
  times every candidate again in full, or says how many it could not.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- 32 candidates in 10 benches are 80 confirming runs; `large_file`
  and `search` build large inputs each time. If they do not fit, the
  largest changes should be confirmed first.
- The last successful run is the next base. This one counts as
  successful, so its candidates are only confirmed by a run with base
  `e90d1fe` given by hand.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Of the benches in `picker`, the `typed_*` candidates removed | `score_cpu_split` removed too, and `glyph-bench`'s dependencies on `nucleo-matcher` and `tree-sitter` | It timed the same candidate's copy of the ranker, not the product; nothing else used the two crates |
| Confirming ends 40 min before the timeout | 15 min when one bench is named | One bench takes a few minutes to record; with 40, a run of 1 hour would never confirm |
| Only `perf` of base stops when time runs out | `perf` of head too, bench by bench; neither starts in the last 10 min | A slow server would otherwise run into the timeout and lose the comparison |
| — | `compare` runs when recording failed, and skips the differential flamegraph of an empty recording | Recording now comes after the timings, which must not be lost with it |

## Status

Implemented 2026-12-27; the `Profile` run of the definition of done waits
for the maintainer's word (2 hours, base `e90d1fe`).

| Deferred | Why | Where it would go |
|---|---|---|
| Cause of `long_line_swatches_frame_4k` +17 % and JSON parsing +6 to +10 % | Not confirmed; the second has no code change behind it, as in change [306](306-research-unexplained-numbers.md) | A change of its own once a run confirms them |
