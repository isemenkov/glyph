# Change 030 Implementation Plan — Mutation run fixes

`make mutants` does not do what [testing](../../architecture/testing.md#mutation-testing)
and [process](../../process.md#mutation-testing) say, and cannot finish
a full run in a sitting. Found while starting the first full run on
2026-11-04 and checked against Locus, whose change 015 hit the same
problems and fixed them in `cargo xtask mutants`:

- It mutates `--workspace` (2864 mutants, the binary, renderer and UI
  included); process.md says the pure crates only.
- The dev image sets `CARGO_TARGET_DIR=/home/dev/target`, which
  cargo-mutants inherits: every worker's copy of the tree builds into
  the shared target volume. With `--jobs` above 1 the workers test each
  other's builds, not their own mutant; with one job each mutant
  rebuilds over the normal build's cache.
- The nextest `mutants` profile (fail-fast, 5 s per test) is never
  selected: nothing sets `NEXTEST_PROFILE`, so hung mutants wait for
  cargo-mutants' own timeout.
- One job only: at about 12 s per mutant the workspace run takes about
  10 hours on the 20-core host.
- Memory cap 80 % of the host's; the maintainer asked for 90 %.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md#mutation-testing),
[process.md](../../process.md#mutation-testing) and
[workspace.md](../../architecture/workspace.md).

## Scope recap

In scope:

- `docker/mutants.sh`, run by `make mutants` in the `mutants` service:
  - `cargo mutants -p glyph-core -p glyph-editor -p glyph-config -p
    glyph-lsp -p glyph-syntax` plus the make `ARGS`;
  - `CARGO_TARGET_DIR` unset, so each worker builds in the `target/`
    of its own copy under `/tmp`;
  - `NEXTEST_PROFILE=mutants`, `NEXTEST_TEST_THREADS` = cpus / jobs;
  - `--jobs` by default the smallest of cpus / 4, the memory limit /
    one worker's peak and the free `/tmp` space / one worker's copy,
    between 1 and 8; a `--jobs` or `-j` in `ARGS` wins;
  - refuses to run without a cgroup memory limit unless
    `--no-memory-limit` is given;
  - refuses to start unless every job's copy fits with 2 GiB spare, and
    stops the run with SIGINT (cargo-mutants keeps `mutants.out/`) when
    `/tmp` falls under 1 GiB free;
  - after the run, the number of processes the memory limit killed
    (`oom_kill` in `memory.events`), and the exit code explained
    (missed, timeout, baseline failure).
- `Makefile`: `MUTANTS_MEM_PERCENT ?= 90`, runs the script.
- Docs: testing.md mutation section (crates, limits, how to run),
  process.md (default share), `CHANGELOG.md`.

Out of scope:

- Fixing missed mutants: the first full run after this change gets its
  own follow-up change.
- An `xtask` crate like Locus's: Glyph has none; a new crate and
  `anyhow` for one script is more than the job needs.
- Making mutation runs part of `make ci`.

## Sources of truth

- Locus `xtask/src/mutants.rs` and its testing.md "Mutation testing"
  section (2026-10-31): the target-dir bug, job bound, disk guard,
  memory check, OOM count.
- cargo-mutants 27.1 book: `--jobs`, `-p`, exit codes (0 ok, 2 missed,
  3 timeout, 4 baseline failed), SIGINT keeps `mutants.out/`;
  `NEXTEST_PROFILE` and `NEXTEST_TEST_THREADS` from the nextest docs.
- Cgroup v2: `memory.max` (`max` when unlimited), `memory.events`
  (`oom_kill`).
- `docker-compose.yml` `mutants` service, `docker/dev/Dockerfile`
  (`CARGO_TARGET_DIR`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Crates | The five pure crates of process.md, by `-p` | What the docs promise; the binary, renderer and UI are I/O and pixels, where a survivor mostly means "not observable by a test" |
| Target dir | `env -u CARGO_TARGET_DIR` for cargo-mutants | Each copy needs its own target dir for parallel jobs to test their own mutant; also keeps the run off the shared build cache |
| Where the logic lives | POSIX `sh` script `docker/mutants.sh`, run inside the container | Needs cgroup files and `/tmp` of the container; no new crate or dependency. Locus's xtask is the model |
| Jobs | min(cpus / 4, memory / worker peak, (free − 2 GiB) / worker disk), clamped 1..8; worker peak and disk measured on this host during this change, plus 25 % | Same bound as Locus; CPU / 4 leaves each job's build and nextest threads room |
| Memory share | 90 % of `MemTotal` | Asked by the maintainer; no swap stays, so a runaway mutant is still killed |
| Version | Next patch, untagged | Tooling fix |

## Files created / modified

Created:

- `docker/mutants.sh`
- `docs/plans/changes/030-mutation-run-fixes.md` (this file)

Modified:

- `Makefile`: `mutants` target, default share.
- `Cargo.toml`, `Cargo.lock`: version.
- `CHANGELOG.md`, `docs/architecture/testing.md`, `docs/process.md`,
  `docs/roadmap.md`.

## Phase A — Script and make target

- Script as in the scope; `make mutants ARGS="--list"` lists only the
  pure crates' mutants.
- One sample run over `glyph-editor` alone with `--jobs 1`, watching
  peak memory (`memory.peak`) and the copy's size under `/tmp`, to set
  the per-worker constants.

## Phase B — Docs

- testing.md: crates, limits, defaults, measured numbers; process.md
  share; changelog; plan status; roadmap row.

## Tests

- `make mutants ARGS="--list"`: only `glyph-core`, `glyph-editor`,
  `glyph-config` mutants (lsp and syntax are empty).
- Without a memory limit (`docker compose run --rm dev sh
  docker/mutants.sh --list`): refused with the message; with
  `--no-memory-limit` it lists.
- The sample run of Phase A gives a baseline and caught mutants, and
  the normal target volume is not touched (its `debug/` mtime
  unchanged).
- Package metadata check: `cargo update --workspace --offline`, `make
  deny`. No Rust code changes, so no `make ci`.

## Definition of done

- `make mutants` mutates the pure crates only, in parallel jobs each
  with its own target dir, under the nextest `mutants` profile, with
  memory and disk guards.
- Version one patch up, `## [x.y.z] - <date> (untagged)` with a Fixed
  entry for the mutation run.
- Docs, plan status and roadmap row updated.

## Open risks to watch during implementation

- `glyph-editor` proptests may run longer than the 5 s per-test limit
  of the `mutants` profile; if the baseline fails on it, add an
  override for that binary as Locus did for its invariants proptest.
- `/tmp` in the container is the overlay root, on the host's root
  disk: the disk bound uses its free space.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| POSIX `sh` script | `bash` (`set -euo pipefail`, arrays) | Arguments pass through to cargo-mutants and the crate list builds as arrays without word-splitting tricks |
| Version one patch up, changelog entry in the same change | Landed in commit 54b2090 without a bump or entry; the Fixed line went to 0.3.8, the first version that shipped the script, when the plan was closed on 2026-11-22 | The bookkeeping was missed at landing; the maintainer chose to record it in 0.3.8 rather than bump again for Markdown alone |
| Override in the `mutants` nextest profile if a proptest exceeds 5 s | None | The baseline's only timeout was the big-file search test, made fast in 0.3.8 instead |

## Status

Planned 2026-11-04, approved 2026-11-04 (the maintainer approved the
work of this session in advance), landed 2026-11-08 in commit 54b2090,
shipped as 0.3.8 (untagged). Docs and status recorded 2026-11-22 (see
Deviations). The sample run over `glyph-editor` set one worker at
3200 MiB peak memory and 1600 MiB of `/tmp`, each with 25 % added; the
full run of 2026-11-08 used the script, its missed mutants went to
0.3.10.

| Deferred | Why | Where it would go |
|---|---|---|
| Missed mutants of the first full run | A separate change per process.md | Follow-up change after the run |
