# Change 358 Implementation Plan — Mutation runs with a job per two CPUs

Change request: from the measurement of change
[330](330-research-mutation-run-speed.md#results): mutation runs take
about a fifth less time with four jobs than with two on the usual
server.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## What happens now

`docker/mutants.sh` starts one job per four CPUs, two on a `cx43` with
8 vCPUs, each with four test threads. Four jobs with two test threads
each took 20.1 min for the sample instead of 25.5, with the same verdict
for all 200 mutants and no process killed by the memory limit.

The full run of 2026-12-24 took 18.4 and 16.8 h on two servers; a fifth
less would be about 14.5 and 13 h.

## Scope recap

- One job per two CPUs, within the limits for memory and disk.
- The run says how much memory it used at most.

Out of scope: the compiled test wrapper and builds without debug
information (under 10 %, change 330), other server types.

## Sources of truth

- Run 52148397516 and the results in change 330.
- `docker/mutants.sh`: `cpus_per_job`, `worker_memory`, `worker_disk`,
  `max_jobs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Jobs | `cpus_per_job=2` | 21.5 % less time measured |
| Alternative: `--jobs 4` in the workflow only | Not taken | Other server types and local runs would keep the slower setting |
| Memory per job | Stays 3200 MiB | Gives four jobs in the server's 13.7 GiB. A fifth would not fit, so the limit still holds |
| Memory used | The end of the run prints the peak of the container (`memory.peak`) beside the limit | The measurement did not record it; four jobs may come within 1.2 GiB of the limit |
| Local runs | Change too: up to 8 jobs from 16 CPUs on | The number of test threads in all stays the same; `ARGS="--jobs N"` still wins |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `docker/mutants.sh`, `ci/test.sh`.
- `docs/architecture/testing.md` (CPUs / 2, the peak line),
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this
  plan.

## Phase A — Jobs and the peak line

The number of jobs is worked out in a function that `ci/test.sh` can
call with CPUs, memory and disk.

## Tests

- `ci/test.sh`, jobs for: 8 CPUs, 13.7 GiB → 4; 8 CPUs, 7 GiB → 2;
  2 CPUs → 1; 32 CPUs, 64 GiB → 8; little disk → fewer; `--jobs 3` → 3.
- A cgroup without `memory.peak` prints no peak and does not fail.
- `docker compose run --rm dev ci/test.sh`, then `make lint`. The full
  check is left to `CI`. No mutation run: the next due one shows the
  gain.

## Definition of done

- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The sample was `glyph-editor` alone, 200 mutants. A long run may meet
  a higher peak: a killed process gives false verdicts, and the run
  already says when that happens.
- Two test threads per job: the longest test took 15.5 s of its 20 s
  limit, as with four threads. Change
  [357](357-slow-semantic-token-test.md) lowers that and should land
  first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The peak is `memory.peak` | The highest of `anon + shmem + kernel - slab_reclaimable` from `memory.stat`, read every second | `memory.peak` counts the file cache: a container with a limit of 1 GiB showed 1 GiB after writing 1.5 GB to `/tmp`, with 0.5 MiB in processes. Asked; the maintainer wants the best option |
| Test: a cgroup without `memory.peak` | Without `memory.stat`, and one without `anon` | Follows from the above |

## Status

Implemented 2026-12-28, 0.13.107 (untagged).

- `ci/test.sh` passes (339 checks), `make lint` is clean. The full check
  is left to `CI`, not run yet: nothing is pushed.
- `docker/mutants.sh` ran to its end with a stand-in for `cargo` under
  a 13.7 GiB limit: two jobs on 4 CPUs, three with `--jobs 3`, and a
  peak of 1.2 GiB for a process of 1.2 GiB beside 3 GB of file cache.
- No mutation run: the next due one shows the time gained and the peak
  with four jobs.

Nothing deferred.
