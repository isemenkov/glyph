# Change 221 Implementation Plan — Mutation runs no longer pay for a server whose baseline fails

Change request: `Mutants` run 46409553631 (2026-11-30, commit
`62dc56c`) rented a Hetzner server, built the dev image and then
stopped in cargo-mutants' baseline (the tests without mutations):
`TIMEOUT [5.032s] glyph-editor::editor
database_grid::rows_stop_at_the_cap`, "the tests fail without
mutations". Nothing was tested; the server's started hour was paid.

Findings:

1. The nextest `mutants` profile kills a test after 5 s. The `CI`
   workflow runs the `ci` profile (60 s), so nothing checks the
   5 s limit before a paid run. The latest CI run already showed
   `rows_stop_at_the_cap` at 7.0 s.
2. A local run of the pure crates under the `mutants` profile
   (dev container, `--no-fail-fast`) timed out five tests:
   `rows_stop_at_the_cap`, `random_keys_keep_the_pending_input_valid`,
   `typing_pairs_keeps_cursors_gaps`,
   `kept_edges_match_fresh_ones_with_a_tree`,
   `narrowing_and_threads_rank_as_from_scratch`; others reach 4.7 s.
   On the server `random_keys_keep_the_pending_input_valid` took
   4.5 s. Five seconds leaves no margin for load or a slower server.
3. `rows_stop_at_the_cap` appends 200 000 rows and three cells of
   128 MiB (cloned), which is most of its 7 s.
4. The `Mutants` workflow starts a server without checking that the
   commit passed `CI`.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing) and
[change 219](219-mutants-cost-cap.md).

## Scope recap

- `up` in `mutants.yml` first checks, on the free runner, the `CI`
  workflow on the dispatched commit: succeeded → go on; still running
  → wait for it (up to 45 min, polled every 30 s); failed, cancelled
  or never run → fail naming the commit and the CI run. No server is
  created before that.
- The `mutants` nextest profile allows 20 s per test instead of 5 s.
- `CI` fails when a test of a pure crate runs longer than 10 s, half
  the mutants limit, naming the tests; so a test too slow for a
  mutation run is caught on push, where the full check runs anyway.
- `rows_stop_at_the_cap` made cheap while still reaching both caps.
- `testing.md`: the new limit, the CI check and the gate.

Out of scope:

- `commands::commands_keep_the_cursor_model` failed once in the
  local run on input `"é\n\né"` (a proptest case CI has not drawn).
  It is a real failure in command code, not timing: its own change.
- Making the other heavy proptests cheaper: under 20 s they pass;
  fewer cases would cut coverage.

## Sources of truth

- Run 46409553631 log; CI run 46409346424 test timings.
- nextest profiles: `slow-timeout = { period, terminate-after }`;
  JUnit output gives each test's time.
- `gh run list --workflow CI --commit <sha> --status success`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Gate on CI | `up` waits for `CI` on the commit and goes on only when it succeeded | Costs a few runner minutes at most; a commit that fails its tests also fails the baseline. Waiting instead of failing lets a run be dispatched right after a push. Dispatching an older, passed commit stays possible |
| Mutants test limit | 20 s (`period = "10s", terminate-after = 2`) | 5 s fails tests that pass; a mutant that hangs costs 15 s more, seconds per run against the hour a failed baseline costs |
| CI budget | Pure-crate tests over 10 s fail `CI` | CI runners are faster than the mutants server (7.0 s vs over 5 s for the same test); half the limit keeps margin |
| How CI measures | JUnit from the `ci` profile, read by a new `ci/slow-tests.sh`, tested in `ci/test.sh` with a fixture; the budget is half the `[profile.mutants]` limit read from `.config/nextest.toml`, and the script fails if that profile gains overrides it does not apply | Uses the run CI already does; no second test run; a changed limit cannot drift from the check |
| `rows_stop_at_the_cap` | Build the big cell once and move it, smallest cell count that crosses `BYTE_CAP`; measure before and after, target under 1 s in CI | Test cost, same coverage of both caps |
| Version bump | Next patch, untagged | Tooling and test fix |

## Files created / modified

- `.github/workflows/mutants.yml`, `ci/hetzner.sh`, `.config/nextest.toml`,
  `docker/ci.sh`, `ci/slow-tests.sh` (new), `ci/test.sh`,
  `ci/testdata/` (JUnit fixture).
- `crates/glyph-editor/tests/database_grid.rs`.
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Gate

`ci/hetzner.sh ci-passed <sha>` (tested in `ci/test.sh` with a fake
`gh`), run by `up` before `ci/hetzner.sh up`: reads the newest `CI`
run of the commit with `gh run list --commit`, waits while it is
queued or in progress, exits 0 only on success.

## Phase B — Limits

`mutants` profile 20 s; `ci` profile writes JUnit; `docker/ci.sh`
runs `ci/slow-tests.sh` on it with the pure crates from
`docker/mutants.sh` and 10 s.

## Phase C — Test

Rewrite `rows_stop_at_the_cap`; time it in the dev container.

## Tests

- `ci/test.sh` (slow-tests fixture: over, under, non-pure crate
  ignored) and shellcheck in the dev container.
- Pure crates under the `mutants` profile, `--no-fail-fast`, in the
  dev container: no timeouts.
- After the maintainer commits and pushes: `CI` passes, then one
  `Mutants` dispatch (scope `changed`) passes its baseline; a dispatch
  on a commit without a green `CI` stops in `up` before a server
  exists.
- Full check left to CI.

## Definition of done

- No server starts for a commit without a green `CI`; mutants limit
  20 s; CI fails on pure-crate tests over 10 s.
- `rows_stop_at_the_cap` under 1 s in CI.
- `Cargo.toml` at the next patch; `CHANGELOG.md` `(untagged)` heading
  with a Fixed entry; roadmap row updated.

## Open risks to watch during implementation

- A `CI` run longer than 45 min fails the gate; the limit is an input
  of the script, raised if CI grows.
- Tests near 10 s in CI may fail the new check at once; each one is
  fixed here or listed under Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `up` checks CI before `ci/hetzner.sh up` | A `ci-passed` job before `up`, 50 min timeout, with the workflow's own token (`actions: read`); `down` skipped when `up` never ran | `up` has a 20 min timeout and the runner token is scoped to runners; with no `up` there is no server to delete |
| `rows_stop_at_the_cap`: one big cell, built once and moved | Three cells of half `BYTE_CAP` as before, but binary (`Cell::Bytes` of zeroed bytes) | A text cell is copied char by char when shown, a binary one shows 16 bytes, and untouched zeroed pages cost nothing; keeps the old check that a row under the cap is still taken |
| — | `ci/test.sh` disables shellcheck SC2031 file-wide | `docker/bench-profile.sh`, sourced in an earlier block's subshell, sets `work`; shellcheck then flags every later use |

## Status

Implemented in 0.12.10 (untagged). `rows_stop_at_the_cap` took
12.3 s locally before and 0.31 s after. The pure crates pass under the
`mutants` profile with no timeout and the `ci` profile's slowest pure
test is under 10 s, except `commands_keep_the_cursor_model`, which
fails on the saved `"é\n\né"` case (deferred below). `ci/test.sh`:
73 passed. The `CI` workflow and a `Mutants` dispatch are left to the
maintainer's push.

| Deferred | Why | Where it would go |
|---|---|---|
| `commands_keep_the_cursor_model` failure on `"é\n\né"` | Command bug, not timing | [Change 223](223-move-text-down-cursor-on-break.md) |
