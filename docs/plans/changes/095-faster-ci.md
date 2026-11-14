# Change 095 Implementation Plan — Faster `make ci` and a test health check

The maintainer asked for `make ci` to run `cargo fmt`, for the
pipeline as a whole to be made the best it can be, and for a project
rule: every two weeks, offer an analysis of the tests (options to make
them faster, flaky tests, and so on), run only when confirmed. Measured
2026-11-14 in the dev container (20 threads, 31 GiB):

| Step | Warm | After touching `glyph-core` |
|---|---|---|
| `cargo fmt --all --check` | 2 s | — |
| `cargo clippy` | 1 s | 11 s |
| nextest build | 0 s | 25 s |
| nextest run | 12 s | 12 s |
| doc tests | 2 s | 1 s |
| `cargo deny check` | 1 s | — |

The test run is bound by one test:
`clipboard::tests::sixteen_megabytes_both_ways` takes 11.2 s, the next
three (rust-analyzer LSP tests) 8–9 s, all others under 5 s. The
16 MiB go through `ropey` and `wayland-client` built at `opt-level =
0`. With dependencies at `opt-level = 1` the same test takes 0.12 s,
the rust-analyzer ones about 6 s, `read_then_save_round_trips`
3.2 → 0.9 s, `a_raised_stop_ends_the_parse_early` 3.6 → 0.9 s.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope:

- `make ci` formats (`cargo fmt --all`) instead of checking, then runs
  the rest. `make lint` keeps `--check`, so it never writes.
- `--locked` on the cargo steps of `make ci` (clippy, nextest, doc
  tests), so a `Cargo.lock` out of date with `Cargo.toml` (a version
  bump without `cargo update`) fails instead of being rewritten.
- `[profile.dev.package."*"] opt-level = 1` in the root `Cargo.toml`:
  dependencies optimized in debug builds and tests; workspace crates
  stay at `opt-level = 0`.
- `make test-health` (`docker/test-health.sh`, `RUNS ?= 10`): times
  each `make ci` step, runs the whole nextest suite `RUNS` times at
  twice the CPU count in test threads, and prints a report: tests that
  failed in some runs but not all (flaky) or in all (broken), with
  their failure counts and first message; the 15 slowest tests by
  median time; the run's total time per pass. It changes nothing.
- The rule, in `docs/process.md` (full) and `CLAUDE.md` (short copy):
  at session start, when `Last checked:` under `## Test health check`
  in `docs/architecture/testing.md` is 14 or more days old, say that
  the check is due and ask; run `make test-health` only on a yes.
  Then analyze the report together with the code (timing asserts,
  sleeps, slow setup, build settings), report flaky and slow tests
  and the options to fix or speed them with a recommendation, and set
  the date (a date-only edit, no plan). Each fix is its own change
  with a plan, flaky tests first. A no skips it for that session.
- `Last checked: 2026-11-14` there, for the analysis behind this plan
  and 094.

Out of scope: running steps in parallel (fmt, docs and deny together
take about 5 s; not worth the interleaved output), nextest retries
(they hide flakes; change [094](094-hung-formatter-test-wait.md) fixes
the one found), a different linker (Rust 1.99 on
`x86_64-unknown-linux-gnu` already links with `rust-lld`), shorter
rust-analyzer tests (they run the real server).

## Sources of truth

- The measurements above (`time` per step; nextest durations from the
  `make ci` log; the opt-level run in a separate target directory,
  since removed).
- `docs/process.md` (the check table), `docs/architecture/testing.md`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| fmt in `make ci` | `cargo fmt --all`, then the checks | Asked; a formatting slip no longer stops the run, and the diff shows what it changed |
| `make lint` | Unchanged (`--check`) | A read-only check stays available |
| `--locked` | On clippy, nextest and doc tests in `make ci` | A stale lock file is a mistake to report, not to fix silently |
| Dependency opt-level | `1` for `"*"` in `profile.dev` | 16 MiB test 11.2 s → 0.12 s; the run goes from about 12 s to about 7 s, and `make run` (a debug build) gets faster dependencies too. Cost: a cold dependency build is slower (measured 97 s for `glyph`'s tree) and happens once per dependency change; stepping into dependencies in a debugger is worse, but their debug info is already off |
| Level `1`, not `2`/`3` | `1` | It removes the bottleneck; higher levels cost more compile time for little more |
| Test health check | `make test-health`, offered every 14 days at session start, run on a yes | Asked; a script makes the runs repeatable and the numbers comparable between checks; it takes minutes (ten suites plus timing), so unlike `make deps-check` it asks first |
| Stress load | Twice the CPU count in test threads | The flake found here showed up under load; doubling it without other load reproduced it once in ten runs |
| Flaky versus broken | Failed in some runs / in all runs | Both are reported; neither is retried |
| A schedule outside the session | No | The check needs the dev container on this machine; a cloud routine could not run it |
| Version | Patch, `0.5.9`, untagged | Tooling |

## Files created / modified

| File | Change |
|---|---|
| `Makefile` | `ci`: `cargo fmt --all`; `--locked`; `test-health` target |
| `docker/test-health.sh` | New: the timing, the runs and the report |
| `Cargo.toml` | `opt-level = 1` for dependencies; `0.5.9` |
| `Cargo.lock` | `0.5.9` |
| `docs/architecture/testing.md` | `make ci` formats; dependency opt-level and why; `## Test health check` with `Last checked:` |
| `docs/process.md` | The full rules: `make ci` formats, `make lint` checks; the test health check |
| `CLAUDE.md` | Short copy of the test health check rule |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, `0.5.9` section, status |

## Phase A — Pipeline

1. `Makefile` and the profile; `make ci` from a cleared incremental
   cache, timed per step against the table above.
2. `docker/test-health.sh` and the target; one `make test-health`,
   its report recorded in the status.
3. Rule, docs, changelog, version, roadmap, status; `make ci` again.

## Tests

- `make ci` passes; the test run's time and its slowest tests
  recorded in the plan's status.
- `make test-health` with `RUNS=2` reports a test made to fail once
  (a local, uncommitted change) as flaky, then the real run.

## Definition of done

- `make ci` passes, formatting first and with `--locked`.
- Version `0.5.9`, `CHANGELOG.md` `## [0.5.9] - <date> (untagged)`
  under **Changed**: "`make ci` formats the code before checking it,
  fails on a stale `Cargo.lock`, and builds dependencies optimized, so
  the tests run faster." and **Added**: "`make test-health` times the
  checks, runs the tests ten times under load and reports flaky and
  slow tests."
- Docs, roadmap row and plan status filled.

## Open risks to watch during implementation

- The first build after the profile change rebuilds every dependency
  (a few minutes, more disk in the target volume): disk checked
  before.
- A test whose timing depended on slow dependencies could change
  behaviour; the stress run of 094 is repeated once.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `opt-level = 1` in the root `Cargo.toml` | In `.cargo/config.toml`, under the existing `[profile.dev.package."*"]` with `debug = false` | One place for the dev profile; asked, the maintainer chose the best option |
| Files: `Makefile`, script, profile | Also `.config/nextest.toml`: profile `health` (no fail-fast, quiet output, JUnit report) | The report reads per-test times and failures from nextest's JUnit file |
| `docker/test-health.sh` reads nothing from the workspace | It reads the JUnit file from the workspace's `target/nextest/health/` and removes it, and `target/` when empty, on exit | nextest keeps its store under the workspace's `target/`, not `CARGO_TARGET_DIR` |
| Test run about 12 s → 7 s | 12 s → 9 s | Alone the 16 MiB clipboard test takes 0.13 s, but in the full suite it still takes 4.6–6 s: under 20–40 threads it is CPU-bound with the rest; the rust-analyzer tests (7–8 s) now bound the run |

## Status

Landed 2026-11-14 in 0.5.9 (untagged).

- Cold `make ci` after the profile change (target `debug/` emptied
  first, so the old artifacts did not double the disk use): 2 min 49 s,
  passed. Warm: 18.8 s total; nextest 2157 passed, 2 skipped, 9.1 s
  (was about 12 s). Slowest: the three rust-analyzer tests 6.9–8.2 s,
  `git_commands_change_the_watched_dirs` 4.8 s, the 16 MiB clipboard
  test 4.7 s (0.13 s alone).
- `make test-health RUNS=2` with a local test failing in one run only
  (removed afterwards) listed it as flaky, 1 of 2, with its assertion
  message and location.
- `make test-health` (10 runs, 40 test threads): no flaky or broken
  tests (the 094 stress case passes in all ten); runs 9.2–10.3 s;
  steps fmt 2.0 s, clippy 0.4 s, build 0.6 s, nextest 9.3 s, doc tests
  1.5 s, deny 1.6 s. Slowest medians: rust-analyzer hovers 8.3 s,
  definitions 7.5 s, clipboard 6.0 s, git watched dirs 4.8 s.

| Deferred | Why | Where it would go |
|---|---|---|
