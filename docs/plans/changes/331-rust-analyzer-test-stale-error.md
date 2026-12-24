# Change 331 Implementation Plan — The rust-analyzer test without rust-analyzer's own errors

`CI` run 51517490566 (`f3cf762`) failed on one test of 4 282:
`lsp::tests::rust_analyzer_reports_and_clears_a_type_error`, "timed out
waiting for the error to clear after a save" after 121 s. The same
failure led to change [204](204-rust-analyzer-test-target-dir.md),
which took the shared build lock away and raised the limit; this is
another cause.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md).

## Cause

rust-analyzer reports the type error twice: from its own analysis
(source `rust-analyzer`) and from `cargo check` (source `rustc`).
`update_diagnostics` in its `main_loop.rs` runs its own semantic
analysis only while `last_op_result().is_none()` for the build data and
the proc macros, against the comment above it ("have finished fetching
the build data once"). So it stops for good once the project is loaded:

- An own error published before that is withdrawn only if the edit is
  analysed before it too. Otherwise it stays, whatever is edited or
  saved.
- The test edits as soon as any error shows, so it fails when the own
  error comes just before loading ends.

Seen on 2026-12-24 with rust-analyzer 1.100.0 driven by a small LSP
client without Glyph, in the dev container: of 12 runs with the edit at
chosen moments, two published an own error and got the edit after
loading. Both kept the error for the 18 s watched, although `cargo
check` passed. None of the 12 logs has a semantic result after loading.
The `CI` log does not show the source of its error, so that it was this
one is inferred.

The sources of 1.98.0, 1.99.0 and 1.100.0 have `is_none()`, the one of
`beta` has `is_some()`.

## Scope recap

The real rust-analyzer of the tests gives errors from `cargo check`
only, which it does withdraw.

Out of scope:

- Working around it in Glyph: the server says the error is there, and
  Glyph cannot tell that it is stale. Users of these rust-analyzer
  versions see it in every editor until they update.
- Bumping the toolchain, which has its own change when the fixed version
  is stable.
- The slow semantic token test (deferred in change
  [328](328-slow-tests-last-in-mutation-runs.md)).

## Sources of truth

- `crates/glyph/src/lsp/tests.rs` (`Fixture::rust_analyzer`).
- rust-analyzer's `main_loop.rs` and `diagnostics.rs` at `0ef1bc3`, and
  its setting `diagnostics.enable`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | `diagnostics = { enable = false }` in the initialization options of `Fixture::rust_analyzer` | The error then has one source, and the test still checks a real server's error arriving and clearing. Tried with the same client: 8 of 8 runs clear, with the edit at the same moments |
| Alternative: edit only once the project is loaded | Not taken | An own error from before loading would never clear, so it would fail more often |
| Alternative: a longer limit or a retry | Not taken | The error never clears, however long the wait |
| The other two rust-analyzer tests | Get the setting too | They read no errors, and share the fixture |
| Experiment | No | A test fix |
| Version bump | Next patch, untagged | Test fix |

## Files created / modified

- `crates/glyph/src/lsp/tests.rs`.
- `docs/architecture/testing.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — The setting

`Fixture::rust_analyzer` passes the setting beside `cargo.targetDir`,
with a comment giving the reason: these versions never withdraw their
own errors once the project is loaded.

## Phase B — Docs, version

## Tests

- The three rust-analyzer tests, three times each, three at once.
- `make lint`. The full check is left to `CI`.

## Definition of done

- The three tests pass in every run.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The first error now always waits for loading and the first `cargo
  check`: 15 to 21 s on the maintainer's machine, where it sometimes
  came after 2 s. The limit is 120 s.

## Deviations

None.

## Status

Implemented, 0.13.77 (untagged); `CI` pending. The three rust-analyzer
tests passed in each of three runs, three at once (the type error test
in 10 to 11 s), and `make lint` is clean.

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
