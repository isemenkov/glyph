# Change 316 Implementation Plan — The CI cache stops keeping old builds

Change request: `CI` run 51507851102 (`e6c67c3`, 2026-12-24) ended with
`No space left on device` on the runner. Fix the cause before other
work.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs).

## What happened

No test failed: the runner's own log could not be written any more and
the job's log is lost. The runner had built the dev image; every later
step is without a result.

| Disk of the last green run (51108305761, 2026-12-22) | Size |
|---|---|
| Whole disk | 82 GB |
| Used after freeing the preinstalled toolchains | 30 GB |
| Cached `target/`, unpacked | 41 GB |
| Cached cargo registry | 0.8 GB |
| Free at the end | 7 GB |

`target/` only grows. Each change bumps the workspace version, so the
workspace crates are built into new files, and the job saves them next
to the old ones for the next run. Changes 298 and 299 then added tools
to the dev image, which took part of the last 7 GB.

## Scope recap

- The saved cache holds the dependencies' builds, not the workspace's.
- The next run starts without the present 41 GB.
- The job's log shows the free disk before and after the restore.

Out of scope: a larger runner, the `Coverage` workflow (it saves no
cache), the caches of the Hetzner jobs, `docker/ci.sh`.

## Sources of truth

- Logs of runs 51108305761 (green) and 51342867931; the annotation of
  run 51507851102.
- `.github/workflows/ci.yml`; `cargo clean --help` in the dev container
  (`--workspace`: "Clean artifacts of the workspace members").

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What is dropped before saving | `cargo clean --workspace` in the dev container, besides `incremental/` | A version bump makes the workspace's builds useless for the next run anyway; the dependencies are what the cache is for |
| The present cache | New key prefix `cargo-deps-`, without falling back to `cargo-` | Restoring the old one is what fills the disk, so it cannot be cleaned after the restore |
| Dependencies' old builds | Stay until the prefix changes; the job prints the size | They grow only with a dependency bump. The printed size shows when it matters |
| Alternative: no fallback key | Not taken | `Cargo.lock` changes with every version bump, so nothing would ever be restored |
| Alternative: a larger runner | Not taken | Costs more on every run and only delays the next time |
| Alternative: remove more preinstalled software | Not taken | The cache would grow into that space too |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.github/workflows/ci.yml`.
- `docs/architecture/testing.md` (Cloud runs, the `CI` row).
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Workflow

The clean step before the save, the new prefix in `key` and
`restore-keys`, `df -h /` before and after the restore.

## Phase B — Docs, version

## Tests

- `docker compose run --rm dev cargo clean --workspace --dry-run`
  names only workspace crates.
- `actionlint` and `zizmor` on the workflow, then `make lint`.
- The first `CI` run on `master` builds everything and saves the new
  cache; the second restores it. Both logs give the sizes.

## Definition of done

- Two `CI` runs in a row are green, the second one from the new cache,
  with 20 GB or more free at its end.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled.

## Open risks to watch during implementation

- The clean step runs as the container's user on the bind-mounted
  directory; it must find the same `CARGO_TARGET_DIR` as the check.
- A run that changes no version, such as a docs-only one, builds the
  workspace crates again where it could reuse them now. The two runs
  show how long that takes.
- The first run without a cache takes longest; its limit is 120
  minutes.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done, 0.13.74 (untagged). Before it landed, the failed job was started
again on 2026-12-24, as the process asks for runner failures, and ended
the same way after three minutes.

Two green `CI` runs in a row on 2026-12-24:

| Run | Commit | Cache restored | Cache saved | Free at the end |
|---|---|---|---|---|
| 51581504370 | `d475e00` | none | 394 MB | 46 GB |
| 51583783286 | `3294bac` | 394 MB, from `d475e00` | 394 MB | 46 GB |

The first took 12 min 45 s.

- `cargo clean --workspace --dry-run` in the dev container names the 13
  workspace crates and nothing else.
- In an empty target directory, a build of `glyph-core`, the clean step
  and a second build compiled only `glyph-core` again.
- `actionlint`, `zizmor`, `typos`, `lychee`, `taplo`, `cargo deny`,
  `cargo vet` and `make lint` are clean.

Nothing deferred.
