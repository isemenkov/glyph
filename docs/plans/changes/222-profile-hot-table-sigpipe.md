# Change 222 Implementation Plan — Profile runs survive a long hot-function list

Change request: `Profile` run 46409688104 (2026-11-30, commit
`62dc56c`) rented a Hetzner server, profiled head's benches and
failed right after printing `large_file`'s hot-function table
(`Process completed with exit code 1`). Base was never profiled, no
comparison was written; the server's hours were paid for nothing.

Cause, reproduced on a 200 000-line folded file: `hot_table` in
`docker/bench-profile.sh` pipes `sort` into `head -n 15`. `head`
exits after 15 lines; when the sorted list is larger than the pipe
buffer, `sort` dies of SIGPIPE (141), `pipefail` makes the function
fail and `set -e` stops the script. Small benches fit the buffer,
which is why `ci/test.sh` (three-function fixture) and earlier runs
passed; `large_file` has enough distinct functions to overflow it.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs).

## Scope recap

- `hot_table` takes the first rows inside the last `awk` (`NR <=
  rows`) instead of `head`, so nothing closes the pipe early.
- The perf-events error message (line 70) reads its first line with
  `awk` too: same pattern, same failure on a long error.
- `ci/test.sh`: a `hot_table` case over a generated folded file far
  larger than a pipe buffer, checking exit status and row count.

Out of scope:

- Keeping head's results when base fails, or the reverse: the
  workflow already warns and goes on when base fails; head failing
  stays an error.
- Gating `Profile` on a green `CI` (change 221 does it for `Mutants`):
  profiling a commit whose tests fail is a valid use.

## Sources of truth

- Run 46409688104 log.
- Local reproduction: `hot_table` under `set -euo pipefail` and
  `inherit_errexit` exits 141 on a large input.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | Limit rows in `awk`, not `head` | Reads the whole input, so no SIGPIPE; one process fewer |
| Test | Generated input in `ci/test.sh`, not a fixture file | A file large enough to overflow the pipe would bloat `ci/testdata/` |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `docker/bench-profile.sh`, `ci/test.sh`.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Script

`hot_table` and the perf error line without `head`.

## Tests

- New `ci/test.sh` case fails before the fix, passes after; the whole
  `ci/test.sh` and shellcheck in the dev container.
- After the maintainer commits and pushes: one `Profile` dispatch with
  `bench` `large_file` reaches its comparison.
- Full check left to CI.

## Definition of done

- No `| head` left in `docker/bench-profile.sh`; the large-input test
  passes.
- `Cargo.toml` at the next patch; `CHANGELOG.md` `(untagged)` heading
  with a Fixed entry; roadmap row updated.

## Open risks to watch during implementation

- None known.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Implemented in 0.12.11 (untagged). The new `ci/test.sh` case (50 000
distinct functions) failed with 141 before the fix and passes after;
`ci/test.sh` (75 passed) and shellcheck pass in the dev container. The
`Profile` dispatch on `large_file` waits for the maintainer's push; the
full check is left to CI.

| Deferred | Why | Where it would go |
|---|---|---|
