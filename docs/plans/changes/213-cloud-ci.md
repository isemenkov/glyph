# Change 213 Implementation Plan — Cloud CI, mutation and profiling runs

Change request: the same cloud setup as Locus (its change 055). Run the
full check in the cloud on every push and pull request on Ubicloud
runners; run mutation testing and benchmark profiling on Hetzner Cloud
servers created for one run and deleted after it; a weekly check opens
an issue when a mutation run is due. The cloud `CI` workflow becomes
the check; `make ci` stays available locally, run by the agent only on
request. Releases and `make pkg` stay local.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [process.md](../../process.md),
[testing.md](../../architecture/testing.md) and
[workspace.md](../../architecture/workspace.md).

## Scope recap

In scope:

- **CI (`.github/workflows/ci.yml`)** on push to `master` and on pull
  requests, on `ubicloud-standard-2`: free the runner's disk, build the
  dev image with buildx (layer cache `type=gha`), restore the cargo
  registry and target dir, run the checks of `make ci` with formatting
  checked instead of applied, save the cache on `master` pushes.
  Superseded pull-request runs are cancelled. No secrets in this job.
- **One definition of the check**: the `make ci` steps move into
  `docker/ci.sh` (`--check` checks formatting instead of applying it),
  used by `make ci` and by the workflow, so the two cannot drift.
- **Mutation runs (`mutants.yml`)**, manual dispatch only, on a
  Hetzner server:
  - scope `changed` (default): full runs of the pure crates with
    commits since the commit in `Last run:`; no commit recorded → all
    pure crates;
  - scope `full`: every pure crate;
  - scope `diff`: `--in-diff` against a given base ref.
  `mutants.out/` is uploaded as an artifact; the job summary lists
  missed mutants per crate and the `Last run:` line to record.
- **Due check (`mutants-due.yml`)**, weekly cron: a run is due when
  the last one is 14 or more days old and a pure crate changed since
  its commit. It opens (or updates) one issue "Mutation run due";
  starting the run stays a manual dispatch.
- **Profiling (`profile.yml`)**, manual dispatch, on a dedicated-vCPU
  Hetzner server: base ref (default `master`) and head ref built and
  run back to back on one server; every `glyph-bench` bench, or a
  chosen one, run with divan and recorded with perf. Output as an
  artifact and job summary: a flamegraph per bench for head, a
  differential flamegraph per bench (base → head), a hot-function
  table per bench (top functions by self time with their share), a
  divan table base vs head (median and change).
- **Hetzner launcher (`ci/hetzner.sh`)**, ported from Locus: `install`
  (pinned `hcloud` CLI, checksum verified), `types`, `up` (labelled
  server from the `docker-ce` image, inbound-deny firewall, keyless SSH
  key resource, a just-in-time runner config in cloud-init, server type
  picked from live prices per run), `down`, `reap`. Reaper workflow
  every 3 h deletes `glyph-ci` servers past their `deadline` label.
- **`make deps-check`** also reports the pinned GitHub Actions and the
  `hcloud` and actions-runner pins against their newest tags.
- **Rules and docs**: `CLAUDE.md` and `process.md` change "No GitHub
  CI: `make ci` is the check" to the cloud `CI` workflow being the
  check, and the mutation rule from "only when asked, no due reminders"
  to Locus's due rule (below); `testing.md` gets a "Cloud runs" section
  and `Last run:` gains the commit.

Out of scope:

- Releases, tags, `make pkg`: stay local.
- `make test-mysql` in CI (needs the `mysql` service; stays manual).
- Mutation runs on pull requests; gating pull requests on benchmark
  changes (cloud timings report, they do not fail).
- Profiling the editor itself (`make profile` needs the host Wayland
  session); the cloud runs profile `glyph-bench` only.
- Locus's own setup; zuno.

## Sources of truth

- Locus change 055 (`~/code/locus/docs/plans/changes/055-cloud-ci.md`,
  commits `641ea14`, `1a78125`, `310963b`) and its files:
  `.github/workflows/{ci,mutants,mutants-due,profile,hetzner-reaper}.yml`,
  `ci/hetzner.sh`, `ci/compose.yml`, its deviations (live server-type
  pick, ≥ 8 vCPUs for mutants, `-p` of changed crates, two gha cache
  scopes, disk freeing on Ubicloud).
- Glyph: `Makefile` (`ci`, `mutants`, `deps-check`), `docker/mutants.sh`
  (pure crate list, job sizing), `docker-compose.yml`,
  `docker/dev/Dockerfile`, `.config/nextest.toml` (`ci`, `mutants`
  profiles), `crates/glyph-bench/Cargo.toml` (divan benches),
  `[profile.profiling]` in `Cargo.toml`.
- Hetzner Cloud API / `hcloud` docs; GitHub REST
  `generate-jitconfig`; Ubicloud runner docs; `inferno` docs.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Change kind | Tooling, not an experiment | No editor behaviour changes |
| CI runner | `ubicloud-standard-2` | Locus kept it; ~5× cheaper per minute than GitHub-hosted |
| CI check | `docker/ci.sh --check` in the dev image: `cargo fmt --check`, clippy, nextest `ci` profile, doc tests, `cargo deny`, shellcheck and script tests | `make ci` formats in place, which CI must not; one script keeps local and cloud the same |
| Heavy runs | Hetzner server per run, deleted after; type picked from live `hcloud server-type list` prices at `up` | As Locus: billed only while it exists; fixed types went stale or unorderable |
| Mutation server | x86, ≥ 1 GiB per vCPU, ≥ 8 vCPUs, lowest price per vCPU-hour; input overrides | As Locus; `docker/mutants.sh` sizes jobs from cores, memory and disk |
| Profiling server | Cheapest x86 with 4 dedicated vCPUs, same server for base and head | Shared vCPUs give noisy timings |
| Launcher | Own script with the official `hcloud` CLI, pinned | No third-party action sees the Hetzner or runner token |
| Runner registration | Just-in-time config from a fine-grained token (Administration: write on `glyph` only) | One ephemeral runner per job |
| Hetzner names | Label, firewall and SSH key `glyph-ci`; servers `glyph-ci-<run>-<attempt>` | Locus's reaper and glyph's never touch each other's servers in a shared project |
| Stray servers | `if: always()` down job, job timeouts, reaper every 3 h | Hetzner bills powered-off servers |
| Dev image cache | `type=gha`, scopes `glyph-dev` (Ubicloud) and `glyph-dev-hetzner` | Ubicloud serves the Actions cache from storage Hetzner runners do not reach |
| CI cargo cache | `ci/compose.yml` override binds registry, git and target to `$CI_CACHE`; incremental dropped before save | Named volumes cannot be cached by the workflow |
| Script language | Bash in `ci/` (and `docker/ci.sh`), shellchecked, with `ci/test.sh` fixture tests; no new xtask crate | Glyph's tooling is Make and shell (`docker/mutants.sh`, `docker/test-health.sh`); an xtask crate would be a second tooling style. Parsing (divan output, folded stacks, `testing.md`) is line-oriented and fits awk |
| Due rule | Locus's: due when `Last run: YYYY-MM-DD (<commit>)` is 14 or more days old and a pure crate changed since that commit; said at session start; every run only after approval | Maintainer: same as Locus. Replaces glyph's "no due reminders" |
| Locus's other due triggers (before a tag, after a toolchain or cargo-mutants bump) | Not adopted | Glyph's rule excludes them and the request named the cloud setup; say if they should come too |
| Pure crate list | `docker/mutants.sh` stays the one list (8 crates); `process.md` is corrected to it | `process.md` lists 6 and misses `glyph-remote` and `glyph-sql` |
| Profiling tooling | New `docker/bench-profile.sh` and a `bench-profile` compose service (dev image + `PERFMON`); `linux-perf` and `inferno` (cargo-binstall, pinned) added to the `dev` stage | The perf tools live only in the `gui` stage, which needs Wayland |
| Bench symbols | `CARGO_PROFILE_BENCH_DEBUG=line-tables-only` for recorded runs; divan timings from a separate run without perf | perf sampling skews divan times; symbols give named frames |
| Local `make ci` | Kept; agent runs it only on request; local checks are narrow container commands and the report says the full check is left to CI | Maintainer choice, as Locus |
| Version bump | Next patch, untagged | Tooling; not in the breaking list |

## Files created / modified

- Created: `.github/workflows/ci.yml`, `mutants.yml`,
  `mutants-due.yml`, `profile.yml`, `hetzner-reaper.yml`;
  `ci/hetzner.sh`, `ci/compose.yml`, `ci/mutants-due.sh` (due check,
  changed-crate list, summary of `mutants.out/`), `ci/pins.sh`,
  `ci/test.sh` with `ci/testdata/`; `docker/ci.sh`,
  `docker/bench-profile.sh`.
- Modified: `Makefile` (`ci` via `docker/ci.sh`, `deps-check` adds
  `ci/pins.sh`, `mutants` accepts `ARGS="--changed-since last"` through
  `docker/mutants.sh`, new `bench-profile`), `docker/mutants.sh`
  (`--changed-since <rev|last>` restricts `-p` to changed crates),
  `docker/dev/Dockerfile` (`linux-perf`, `inferno`, `shellcheck`),
  `docker-compose.yml` (`bench-profile` service).
- Docs: `CLAUDE.md`, `docs/process.md`, `docs/architecture/testing.md`,
  `docs/architecture/workspace.md`, `docs/roadmap.md`, `CHANGELOG.md`;
  `Cargo.toml` version.

## Phase A — One check script, CI on Ubicloud

`docker/ci.sh` with the `make ci` steps and `--check`; `make ci` calls
it. `ci.yml` and `ci/compose.yml` as in Locus, running
`docker compose run --rm -T dev docker/ci.sh --check`. Disk freed
first (Locus's first run left 6.8 GiB). Push to a branch and open a
pull request to see it green.

## Phase B — Hetzner launcher and reaper

Port `ci/hetzner.sh` with the `glyph-ci` names and a new keyless SSH
public key; `hetzner-reaper.yml`. Check with a dispatch that runs only
`docker info` (temporary, deleted after) once the secrets exist.

## Phase C — Mutation runs and due check

`docker/mutants.sh --changed-since`; `ci/mutants-due.sh` (`due`,
`changed`, `summary`); `mutants.yml`, `mutants-due.yml`. The job runs
`make mutants` on the server, so the memory cap and disk checks apply
unchanged. `Last run:` becomes `Last run: 2026-11-08` + commit when
known; without one the `changed` scope runs every pure crate.

## Phase D — Profiling runs

Dev image gets `linux-perf` and `inferno`; `docker/bench-profile.sh`
(`--all` or one bench, `--hot`, `--timings`, `compare <base> <head>`);
`bench-profile` service; `make bench-profile`; `profile.yml` checks
out base and head into two trees on one server with
`kernel.perf_event_paranoid` lowered, profiles both, compares.

## Phase E — Pins, rules, docs

`ci/pins.sh` (workflow `uses:` and script `*_VERSION` pins against
`git ls-remote --tags`) in `make deps-check`; `CLAUDE.md`,
`process.md` (check, mutation rule, crate list), `testing.md`
("Cloud runs": workflows, secrets, server choice, costs),
`workspace.md` (pinned tools); version and changelog.

## Tests

- `ci/test.sh` (run by `docker/ci.sh`): `Last run:` parsing (date and
  commit, date only), due decision (age × changed crates), path →
  pure crate mapping, divan table parsing and base/head change,
  hot-table aggregation from a folded-stack sample, workflow and
  script pin parsing.
- shellcheck over `ci/*.sh` and `docker/*.sh`.
- `CI` green on a pull request; locally only the narrow checks of the
  new scripts (`docker compose run --rm dev ci/test.sh`, shellcheck).
- One dispatch of each Hetzner workflow once the secrets exist: a
  `diff` mutation run and a single-bench profiling run; afterwards
  `hcloud server list -l glyph-ci` is empty and a reaper dry run lists
  nothing.

## Definition of done

- [ ] Phases A–E implemented (done); `CI` green on a pull request (pending).
- [ ] Each Hetzner workflow dispatched once; no server left (or listed
  as pending on the secrets).
- [x] Root `Cargo.toml` at the next patch; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with `### Added` (cloud CI,
  mutation, due-check and profiling workflows, `make bench-profile`)
  and `### Changed` (mutation due rule, `make deps-check` reports
  workflow and launcher pins, `make ci` runs shellcheck and script
  tests).
- [x] `CLAUDE.md`, `process.md`, `testing.md`, `workspace.md` and the
  roadmap row updated.
- [x] Old images and containers removed after the image rebuild;
  incremental cache cleared.

## Open risks to watch during implementation

- **Maintainer setup**: secrets `HCLOUD_TOKEN` (Hetzner project token,
  read/write) and `RUNNER_TOKEN` (fine-grained, Administration: write
  on `glyph`); the Ubicloud GitHub App installed for `glyph`. Nothing
  cloud-side runs until they exist.
- Glyph's suite needs more disk and time than Locus's (rendering
  snapshots, PostgreSQL and MariaDB tests in the container). A 120 min
  timeout and the disk freeing may not suffice on `standard-2`;
  measure the first runs.
- Headless rendering tests use Mesa's lavapipe; a different CPU on the
  runner may change PNG references beyond tolerance.
- Tests that start PostgreSQL / MariaDB need writable `/tmp` and enough
  shared memory in the container on the runner.
- Actions cache 10 GB limit: dev image layers and the target dir
  compete; trim the cached target to `deps/` if it evicts.
- perf in a Hetzner VM may lack hardware PMU events; fall back to
  `cpu-clock`.
- Hetzner bills started hours; job timeouts sit just under hour
  boundaries.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Dev image gets `linux-perf` and `inferno` | Also `rustfilt` 0.2.1 (cargo-binstall, pinned) | The Bash scripts need a demangler for Rust's symbols in `perf script` output; Locus does it inside its xtask with `rustc-demangle` |
| `docker/bench-profile.sh` keeps each recording | `.data` deleted after its stacks are collapsed unless `--keep-data`; `perf script` piped, not written | Dwarf recordings of every bench on both trees would fill the server's disk |
| Every `glyph-bench` bench | The divan benches (calling `divan::main`); `large_file_memory` and `preview_walk` left out | Those two print their own tables and read `--min-time 1` as a filter |
| `profile.yml` runs each tree's compose file and script | Head's `docker-compose.yml` and `docker/bench-profile.sh` for both trees; a failing base run is a warning, head alone in the comparison | A base from before this change has neither the `bench-profile` service nor the script |
| `ci/mutants-due.sh` and `docker/mutants.sh` share the list | `ci/mutants-due.sh` reads the `crates=(...)` line of `docker/mutants.sh` | Sourcing the script would run it |
| `Last run:` gains the commit when known | Date kept alone; the format and reading of the commit added | The commit the 2026-11-08 run tested is not recorded (the date was set on 2026-11-13); the next run records it |
| `ci.yml` on push to `master` and on pull requests, superseded pull-request runs cancelled | On push to `master` and `workflow_dispatch`; no `pull_request` trigger; a newer push waits | The first push ran the same commit twice, once for its pull request and once for `master`. Maintainer: never both; changes go to `master` without pull requests |
| `CI` green on a pull request; Hetzner workflows dispatched once | Not done yet | Needs a commit and push, which wait for the maintainer; the Hetzner secrets do not exist yet |
| Locally narrow checks of the new scripts | `shellcheck -x` and `ci/test.sh` (40 checks) in the rebuilt dev image, `docker/mutants.sh --changed-since` argument handling, `ci/pins.sh`, `cargo update --workspace --offline`, `make deny`; no local `make ci` or bench-profile run | The full check is the `CI` workflow |

## Status

Implemented (`5a383fa`, trigger fixed after it). Pending: `CI` green on `master`, the
Hetzner secrets (`HCLOUD_TOKEN`, `RUNNER_TOKEN`), the Ubicloud app for
`glyph`, one dispatch of each Hetzner workflow and a reaper dry run.

| Deferred | Why | Where it would go |
|---|---|---|
| `make test-mysql` in CI | Needs the `mysql` service on the runner | Own change |
| Locus's tag / toolchain-bump mutation triggers | Not requested for glyph | Own change if wanted |
