# Change 289 Implementation Plan — Two flaky language server tests

Two tests of `crates/glyph/src/lsp/` failed once each under load and
were left open: `a_server_with_markers_starts_in_the_nested_app_and_moves_on_reload`
timed out at 10 s (change 204), and
`two_servers_asked_show_as_one_naming_the_one_still_out` failed once in
11 two-CPU runs with no panic text (change 217). This change finds
their causes and fixes them.

Deferred in changes [204](204-rust-analyzer-test-target-dir.md) and
[217](217-crash-message-broken-pipe.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) and
[lsp.md](../../architecture/lsp.md).

## Scope recap

- Reproduce each under load: the two tests alone, 200 runs each, with
  nextest at twice the CPU count in threads and a CPU hog beside them.
- Read the failure: waits on fixed sleeps, polling deadlines, order of
  server messages, a reload racing the server's start.
- Fix the cause in the test (event waits with deadlines instead of
  timing) or, if the product is at fault, in the code, with a test that
  fails without the fix.
- Not reproduced in 200 runs: the test gets its failure message made
  informative (what it waited for, what arrived), the row records it.

Out of scope: the full `make test-health` run (offered separately per
process) and other tests.

## Sources of truth

- `crates/glyph/src/lsp/tests.rs`, `tests/messages.rs`.
- Changes 204, 216, 217 (earlier fixes to these tests' neighbours).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A test fix (or product fix if the cause is there) | Flaky tests hide real failures |
| Reproduction | Targeted stress, not `make test-health` | Faster; the health check stays its own offer |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph/src/lsp/tests.rs`, `tests/messages.rs`; product files
  only if the cause is there.
- `docs/architecture/testing.md` if a waiting helper is added;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Reproduce

Stress runs, failure output recorded in this plan.

## Phase B — Fix

Cause fixed; 200 more runs pass.

## Tests

- Both tests pass 200 stress runs after the fix.
- `cargo nextest run -p glyph` in the dev container, then `make lint`.
  The full check is left to `CI`.

## Definition of done

- Causes named in Status; tests stable under the stress runs.
- `CHANGELOG.md` Fixed entry; `Cargo.toml` at the next patch,
  untagged; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The cause may lie in the fake server's timing; the fix then goes
  there.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A reproduces each failure under the stress runs | 200 stress runs (8 test threads, 4 busy loops, 4 CPUs) passed both tests before the fix; the causes were found by reading the code, each then shown by a test | The races need a thread switch at one exact point; reading found both |
| Fix in the test files, product only if at fault | Both causes are in the product: `lsp/servers.rs`, `lsp.rs`, `lsp/documents.rs`, `activity.rs`; `tests/messages.rs` unchanged | The tests were right; the code raced |
| A test that fails without each product fix | `the_end_of_a_stopped_server_does_not_reach_the_next_on_its_key` (fails without the generation fix); `parts_added_under_a_hold_show_together_though_one_ended` in `activity.rs` for the hold | Which of two server tasks finishes first cannot be forced through `Lsp`, so the hold is tested on the `Group` itself |

## Status

Implemented in 0.13.21 (untagged). Causes:

- `a_server_with_markers_starts_in_the_nested_app_and_moves_on_reload`:
  each `Server` counted its generation from 0, so a server stopped by
  the last reload (every server, its documents found again) and started
  anew on the same key had generation 1 like the old one. When the old
  process's `Ended` arrived after the new server started, it passed the
  generation check and marked the new server stopped: the wait for four
  ready servers ran out. Fixed by numbering starts across the `Lsp`
  (`next_generation`). The same reached users after a configuration
  reload or a project switch that stops and restarts a server on its
  key, and for late answers.
- `two_servers_asked_show_as_one_naming_the_one_still_out`: the
  `starting` group added each server's part just before spawning its
  task; a server ready before the next part was added ended the group,
  so the next started a second activity and `starting a.sh, b.sh` was
  never said (the failure in 0.038 s; the `health` profile hides the
  output). Fixed by `Group::hold`: while held, an ended part stays in
  the label; the four places that start servers hold their group.

Checked locally: both tests 200 stress runs after the fix, all passed;
`cargo nextest run -p glyph` (first run: 644 passed, the three real
`rust_analyzer_*` tests failed at about 120 s under the full crate's
load, output not kept; they passed alone, together, and in a second
full run: 647 passed); `make lint`. The full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| The `rust_analyzer_*` tests timed out once in a full local run of the crate | Not these tests; passed on rerun | `make test-health` |
| The session restore group (`app/file.rs`) adds parts that file reads on workers drop, so a fast read can split it the same way | Other code, not seen failing | Its own change, with `Group::hold` |
