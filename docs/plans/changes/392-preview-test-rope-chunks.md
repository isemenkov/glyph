# Change 392 Implementation Plan — The preview test and tiny rope chunks

Change request: fix `CI`, which failed on `3424a43` (run 53262276280) with
6046 tests passed and 1 failed,
`app::tests::files::a_file_under_the_picker_is_previewed`, after its 20 s
limit.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) and change
[391](391-app-file-tests-on-ci.md), whose report named the cause.

## What happens now

- The report of the failed wait shows the preview there, with its text and
  parsed. So Glyph is right and the check of the test is not.
- The test looks for `previewed` in the `Debug` text of the pane. `ropey`
  prints a rope there as a list of its chunks.
- `glyph-core` and `glyph-syntax` turn on `ropey/small_chunks` for their tests.
  A run of the whole workspace builds all crates with it, and a chunk then
  has at most 9 bytes: `"fn previe", "wed() {}\n"`. The word is never in it.
- With `-p glyph` the feature is off and the test passes, which is why more
  than 3200 local runs of change 391 never failed.

## Scope recap

The test compares the text of the preview, not how it is printed.

Out of scope: the picker and its preview; `small_chunks`, which is wanted.

## Sources of truth

- `ropey` 1.6.1: `Debug for Rope` in `src/rope.rs`, `test_constants` in
  `src/tree/mod.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| The check | A helper of the harness gives the text of the preview as a `String`, used by the test and by the report | Does not depend on chunks |
| Other tests | Search the tests for `Debug` texts of ropes, fix those found | The same mistake would fail the same way |
| Experiment | No | Tests only |
| Dependencies | None | |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `crates/glyph/src/app/tests/{harness,files}.rs`.
- `docs/architecture/testing.md`: a run with `-p` has other chunks than `CI`.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The check

The helper, the test, the search for others.

## Tests

- The test fails before and passes after with the features of `CI`: `cargo
  nextest run -p glyph -p glyph-core` with a filter for this test.
- It passes with `-p glyph` alone.
- The tests of `glyph`'s binary, then `make lint`.

## Definition of done

- The test passes with and without `small_chunks`; `CI` is green after the
  push.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap row
  and status filled.

## Open risks to watch during implementation

- None known.

## Deviations

- `crates/glyph/src/app/tests/pointer.rs` changed too. The search found one
  more such check, in `the_wheel_scrolls_a_picker_and_its_preview`. It never
  failed: `line`, which it looked for, is also the name of a field of the
  preview. It now waits for the text of the file.

## Status

Done, but for the run on `CI`. Landed as 0.14.11 (untagged).

With the chunks of `CI` (`-p glyph -p glyph-core`) the test failed before, with
the report of `CI`, and passes now, as do all 979 tests of `glyph`'s binary. Both
changed tests pass with `-p glyph` alone. `make lint`'s checks pass.

| Deferred | Why | Where it would go |
|---|---|---|
| A green `CI` | It runs on a push | Right after the push |
