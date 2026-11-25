# Change 204 Implementation Plan — rust-analyzer tests in their own target dir

`lsp::tests::rust_analyzer_reports_and_clears_a_type_error` failed the
first `make ci` after a clean rebuild of the workspace crates (change
202): "timed out waiting for the error to clear after a save" after
61 s. It passed alone in 5.7 s, in the next `make ci` and in three runs
of the whole suite at twice the CPU count in test threads. The
maintainer asked for the best fix of the flaky test.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md) (the real
`rust-analyzer` tests), changes
[036](036-run-the-rust-analyzer-test.md) and [034](034-lsp-foundation.md).

## Scope recap

The dev container sets `CARGO_TARGET_DIR=/home/dev/target`, the
workspace's own target dir. The two tests that start the real
`rust-analyzer` on a temporary `probe` crate
(`rust_analyzer_reports_and_clears_a_type_error`,
`rust_analyzer_hovers_and_completes`) inherit it, so rust-analyzer's
`cargo check` of the probe builds into the workspace's target dir
(`debug/build/probe…` and `flycheck0` are there now) and takes its
build lock. Both tests run at once under nextest, and the lock is held
by whichever check runs first; any other cargo run on the workspace's
target dir (a developer's `make test` beside `make ci`) blocks them
too. The test that waits for a check after a save has 60 s for it while
its first check gets 120 s.

In scope:

- **Own target dir**: both tests give rust-analyzer
  `initializationOptions` `{ "cargo": { "targetDir": "target" } }`
  through the test language config (`initialization-options`), so its
  checks build into `target/` inside the test's temp dir, passed as
  `--target-dir`, which wins over `CARGO_TARGET_DIR`.
- **Equal limits**: the wait for the error to clear after the save
  gets 120 s, as the wait for the first error does: both are a full
  `cargo check` of the probe. A limit only bounds a failing run; a
  passing one ends when the error clears.
- **Docs**: `testing.md` (the real-server tests build in their temp
  dir), `CHANGELOG.md`.

Out of scope:

- A nextest test group running the real-server tests one at a time:
  with their own target dirs they share no lock; kept as the next step
  if the test still fails under `make test-health`.
- Other timing tests: `make test-health` (due 2026-11-28) finds them.

## Sources of truth

- `crates/glyph/src/lsp/tests.rs` (`Fixture::with_args`, both tests).
- rust-analyzer's `cargo.targetDir` setting (a path relative to the
  workspace root, used for `cargo check` and build scripts).
- `docker/dev/Dockerfile` (`CARGO_TARGET_DIR`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a test fix | No user-facing behaviour |
| Isolation | rust-analyzer's `cargo.targetDir` per test | Removes the shared build lock and keeps probe artifacts out of the workspace's target dir; no process-wide env change, which tests on other threads would see |
| Limits | 120 s for the check after the save, as for the first | Same work; the first one already has it |
| Version bump | Next patch, untagged | Tooling/test fix |

## Files created / modified

Created:

- `docs/plans/changes/204-rust-analyzer-test-target-dir.md` (this file)

Modified:

- `crates/glyph/src/lsp/tests.rs`
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`
- `Cargo.toml` (version), `Cargo.lock`

## Phase A — Isolation and limits

1. `Fixture` takes optional initialization options into the language
   config; both rust-analyzer tests pass the target dir.
2. The after-save wait takes 120 s.

## Phase B — Docs

1. `testing.md`, changelog, version, roadmap, plan status.

## Tests

- Both rust-analyzer tests pass and leave no `probe` artifacts or
  `flycheck0` in `/home/dev/target` (checked once after removing the
  ones there now); the probe's `target/` is inside the temp dir.
- The whole suite three times at twice the CPU count in test threads,
  then `make ci`.

## Definition of done

- Both tests build in their own target dir; the after-save limit is
  120 s.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)`: **Fixed** "The rust-analyzer tests
  check their crate in its own target directory instead of the
  workspace's, so they no longer wait on its build lock."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- The setting's key: `cargo.targetDir` in `initializationOptions`
  (nested, without the `rust-analyzer.` prefix); check that the probe's
  `target/` appears in the temp dir.
- The cause is not reproduced: if the isolated test still fails under
  load, the test group above follows as its own change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The two real `rust-analyzer` tests | All three, with `rust_analyzer_goes_to_a_definition_renames_and_formats` | It also checks a `probe` crate in the workspace's target dir; the plan missed it (maintainer approved) |
| `Fixture` takes optional initialization options | `Fixture::rust_analyzer` builds the server with them through `with_server`; `with_args` passes none | One place names the target dir for every real-server test |

## Status

Done in 0.11.50 (untagged). The three tests pass and leave no `probe`
artifacts or `flycheck0` in `/home/dev/target`; the probe's
`target/debug` appeared in the test's temp dir. Of 11 runs of the
whole suite at twice the CPU count in test threads, two failed in other
tests (one each), not the rust-analyzer ones; `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| `a_server_with_markers_starts_in_the_nested_app_and_moves_on_reload` timed out (10 s) once under load | Another test; cause not found | Its own change, or `make test-health` |
| `messages::a_crash_is_kept_with_what_the_server_wrote_and_its_restart_clears_the_mark` once got `cannot write to the server: Broken pipe` before the exit status in the crash message | Another test; write to a dying server races its exit | Its own change, or `make test-health` |
