# Change 224 Implementation Plan — Profile runs that compare something and say what is noise

Change request: the maintainer asked to act on the last `Profile`
run, 46418350890 (2026-11-30, 1 h 10 min on the server, success).
Its findings:

- Base and head were the same commit, `9c41789`. The workflow's
  defaults (base `master`, head the dispatched commit) give that on
  every dispatch from `master`, and since change 213 changes reach
  `master` without pull requests, so a default dispatch profiles one
  commit twice and pays for the second half of the run.
- With nothing changed, the divan table still shows changes up to
  +99.9 % (`large_file` `line_1g/from_line_col`), +89.5 %
  (`cluster_10m/to_utf16`) and −41 % (`line_1g/grapheme_prev`). The
  table has no way to tell such noise from a real change: one divan
  run per tree, the whole base tree after the whole head tree
  (about 35 min apart).
- `[libc.so.6]` is the first or second row of 14 of the 17
  hot-function tables, with up to 44.5 % of self time (`git_graph`),
  37.8 % (`grep`) and 30.7 % (`symbols`): the dev image has no libc
  symbols, so `memcpy`, `memmove`, `malloc` internals and friends
  cannot be told apart and the tables cannot point a follow-up at a
  cause.
- `[perf-<pid>.map]` leads `text` (31.7 %) and `typing` (35.4 %):
  lavapipe's JIT-compiled shaders, which have no symbols by nature;
  the name with a pid reads like a broken lookup.

No product hot spot is acted on here: with libc unnamed and the
change column untrustworthy, a performance change picked from this
run would rest on guesses. The next run after this change is the
input for those.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and change
[213](213-cloud-ci.md).

## Scope recap

- `profile.yml` resolves base and head to commits first. Same commit:
  head alone is profiled, the summary says the two are one commit and
  shows head's hot tables and timings without a change column.
- The `base` input defaults to empty, meaning head's parent
  (`<head>~1`); a named ref works as before.
- Timings move out of the per-tree profiling step into their own step
  after it: per bench, divan runs four times in the order base, head,
  head, base on the already-built binaries. `compare` takes each
  tree's two medians, shows their mean, the change, and a noise
  column (the larger relative gap between a tree's two runs); a
  change within twice the noise reads `+8.1 % (noise)`.
- `docker/bench-profile.sh` gains a `timings <bench> <out> <suffix>`
  mode (divan only, no perf, no build when the binary is current) and
  `compare` reads `<stem>.divan.txt` and `<stem>.divan.2.txt`.
- Dev image installs `libc6-dbg`, so perf names libc's functions.
- The hot table shows `[perf-<pid>.map]` as `[JIT code]`.
- `ci/test.sh` cases for the two-run medians, the noise mark and the
  JIT label; `docs/architecture/testing.md` describes the new flow.

Out of scope:

- `large_file`'s nanosecond benches that run one iteration per sample
  (`from_line_col`, `to_utf16`, … with `iters` = `samples`), where the
  timer's resolution dominates: a bench change of its own, listed in
  the deferral table.
- perf's "lost N chunks" warnings (at most 12 chunks of 187 953
  events in this run): too few to move a table.
- Acting on the hot functions themselves: follow-up changes from the
  next run.

## Sources of truth

- Run 46418350890: job log, artifact `profile`, `summary.md`.
- `.github/workflows/profile.yml`, `docker/bench-profile.sh`,
  `docker/dev/Dockerfile`.
- Change 213's decision that changes go to `master` without pull
  requests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Same commit | Profile head once, no change column | The second half of the run measured nothing; halves its cost |
| Default base | Empty = head's parent | With no pull requests, `master` equals the dispatched commit; the parent compares the last change, the common case. A named ref still compares a longer range |
| Noise | Two timing runs per tree, interleaved base/head/head/base per bench, noise column, changes within 2× noise marked | Same-commit run showed up to ±100 %; interleaving puts both trees under the same machine state; the two runs of one tree measure that state's spread on that very bench |
| Timing order | Own step after profiling, not inside each tree's run | Interleaving needs both trees built; perf runs stay as they are |
| libc symbols | `libc6-dbg` in the dev image | Debian's debug package perf reads from `/usr/lib/debug/.build-id`; no code change |
| JIT row | Label `[JIT code]` | Cannot be symbolized; the label says what it is |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.github/workflows/profile.yml`, `docker/bench-profile.sh`,
  `docker/dev/Dockerfile`, `ci/test.sh`, `ci/testdata/` (two divan
  tables per tree for the compare case).
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Script

`timings` mode; `compare` with two runs per tree, mean, noise column
and mark, head-only summary when base is absent; `[JIT code]` label.

## Phase B — Workflow and image

Ref resolution and same-commit skip, empty base as parent, timings
step in base/head/head/base order, `--timings` dropped from the
profiling step; `libc6-dbg` in the dev image.

## Tests

- `ci/test.sh`: compare over fixture tables gives the mean of two
  medians, the noise value and the `(noise)` mark at and past the 2×
  line; head-only compare has no change column; the JIT label.
- `ci/test.sh` and shellcheck in the dev container; `make lint` for
  the workflow if it checks YAML.
- In the dev container: `perf record` of one small bench, then the
  hot table names a libc function instead of `[libc.so.6]`.
- After the maintainer commits and pushes: one `Profile` dispatch
  with `bench` `large_file` and defaults (head's parent as base).
- Full check left to CI.

## Definition of done

- A default dispatch from `master` compares head with its parent; a
  dispatch with base equal to head profiles once.
- The divan table has a noise column and marks changes within it.
- No `[libc.so.6]` row in a hot table built in the new image.
- `testing.md` describes the flow; `Cargo.toml` at the next patch;
  `CHANGELOG.md` `(untagged)` heading with Changed and Fixed entries;
  roadmap row updated.

## Open risks to watch during implementation

- Four timing runs per bench lengthen a full run against base and
  head; if the `hours` default (2) gets tight, raise it in this
  change and record it.
- `libc6-dbg` matches the image's libc only while both come from the
  same Debian snapshot; a version skew would leave libc unnamed
  again, so the in-container perf check stays in the tests.
- A head whose parent predates `bench-profile.sh` or a bench: base
  fails as today, warned, head alone.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `timings <bench> <out> <suffix>` | `timings <bench> <out-dir> <run>`, run `1` or `2` | A run number names the file (`.divan.txt`, `.divan.2.txt`) without passing an empty argument for the first |
| Base failure warned, head alone | Also skips base's timing runs once base's profiling failed | Its build failed; timing it four times would only fail again |

## Status

Implemented in 0.12.13 (untagged). `ci/test.sh` (79 passed) and
shellcheck in the dev container; in the rebuilt dev image a `grep`
bench profile names `_int_malloc`, `malloc_consolidate` and
`__memcpy_avx_unaligned_erms_rtm` instead of `[libc.so.6]`, and
`timings grep profile 2` writes `grep.divan.2.txt`. The `Profile`
dispatch and the full check are left to CI after the push.

| Deferred | Why | Where it would go |
|---|---|---|
| `large_file` nanosecond benches at one iteration per sample | Bench design, not the profile run | A follow-up bench change |
| Hot spots of the next run (`database_grid::one_line`, `git_diff` interning, `labels` sort, …) | Need named libc rows and trustworthy changes first | Follow-up performance changes |
