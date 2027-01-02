# Change 391 Implementation Plan — Two app tests that failed on CI

Change request: fix `CI`, which failed on `f1e364e` (run 53256540078) with
6045 tests passed and 2 failed, both in
`crates/glyph/src/app/tests/files.rs` after the 20 s limit.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md). The run was the first on `CI`
with the tests of `1dc902d`.

## What happens now

- `a_file_being_saved_is_not_moved`: a race in the test. `:write` saves on
  a worker, and `:explorer-move` first looks up its target on another one.
  Glyph refuses the move only if the save still runs when that answer is
  taken. When the save ends first, the move is right to go on, and the
  test waits for a message that never comes. Reproduced once in 81 runs
  with random delays in the workers, with the message of `CI`.
- `a_file_under_the_picker_is_previewed`: cause not found. It passed in
  more than 3200 runs: alone, on two busy CPUs, and with random delays in
  the workers, in the UI thread and in both. The failure on `CI` does not
  say whether the file was listed, ranked, asked for or read.

## Scope recap

- The first test decides the order itself.
- A wait that fails says how the picker and its preview stand, so that the
  next failure of the second test names its cause.

Out of scope: how Glyph saves, moves and previews; retries or a longer
limit, which would hide the second failure.

## Sources of truth

- `crates/glyph/src/app/file.rs` (`resolve_file_ops`, `start_file_ops`),
  `crates/glyph/src/app/tests/harness.rs` (`until`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Order of save and move | The harness can hold back the end of a save until the test lets it go | The save then always runs when the move is checked, on any machine |
| Alternative: accept either result | Not taken | The refusal would no longer be tested |
| Second test | Report the picker's query, rows, whether it is stale or walking, and the preview in the failure of every wait | A fix without a cause would be a guess |
| Experiment | No | Tests only |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `crates/glyph/src/app/tests/harness.rs`: holding back saves, the report.
- `crates/glyph/src/app/tests/files.rs`: the first test.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The order of save and move

Hold back the save, check the refusal, let it go, check that it ends.

## Phase B — What a failed wait says

The picker and its preview in the message of `until`.

## Tests

- Both tests repeated for about a minute, with and without delays in the
  workers: the first never fails.
- The report seen once by making a wait fail on purpose, not kept.
- The tests of `glyph`'s binary, then `make lint`.

## Definition of done

- The first test passes whichever of the two workers ends first.
- `CI` is green on the pushed commit, or the second test fails with a
  report that names where it stopped.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled.

## Open risks to watch during implementation

- The second test may fail on `CI` again. Its report then leads to a
  change of its own, which may be in Glyph and not in the test.

## Deviations

- `crates/glyph/src/app.rs` changed too: `woken` hands the results it takes
  to a new `take_results`, which the harness calls without the saves it holds.
  Glyph does the same as before. Giving the other results back to the workers
  would have left a moment in which a save could slip through.
- The test also waits for the save to have ended before it moves the file, so
  it always runs the order that failed on `CI`.
- `docs/architecture/testing.md` names both helpers.

## Status

Done, but for the run on `CI`. Landed as 0.14.10 (untagged).

Each test repeated for a minute, four at a time: the first 340 times, and 280
with delays of up to 60 ms around every blocking job; the second 696 and 348
times. None failed, so the cause of the second failure is still unknown.

| Deferred | Why | Where it would go |
|---|---|---|
| A green `CI`, or a report of the second test | It runs on a push | Right after the push |
| The cause of the second failure | Not reproduced | A change of its own, once the report names it |
