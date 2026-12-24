# Change 330 Implementation Plan — Research: what makes one mutant faster

Change request: from the analysis of the mutation run of 2026-12-22:
measure the settings that may speed up a mutation run but whose gain is
not known.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## What is known

From run 51114372209 (`cx43`, 8 vCPUs, two jobs with four test threads),
in hours over both jobs:

| Part | Hours | Per mutant of `glyph-editor`, mean |
|---|---|---|
| Building | 19.6 | about 10 s |
| Tests of caught mutants | 19.7 | 12.2 s |
| Tests of missed mutants | 8.2 | 36.5 s |

- `rustc` works on one crate, so a job may leave part of its four vCPUs
  idle while it builds. Not measured.
- Each test is a process of its own behind `docker/test-limit.sh`. That
  script costs about 7 ms a test on the maintainer's machine, idle; on
  the server the median test takes 43 ms.

## Scope recap

One measurement of five settings and a recommendation. A setting worth
taking becomes a change of its own.

Out of scope: test order (change
[328](328-slow-tests-last-in-mutation-runs.md)), fewer property test
cases and shorter time limits, which would weaken the answer.

## Sources of truth

- `outcomes.json` and `log/` of run 51114372209.
- `docker/mutants.sh`, `docker/test-limit.sh`, `.cargo/config.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Settings | As now; 3 jobs; 4 jobs with 2 test threads; no debug information; the wrapper as a small compiled program | Each has a reason to help and leaves the tests as they are |
| Sample | The same 200 or so mutants of `glyph-editor` for each, unshuffled, with controls among them | The same work, so the times can be compared |
| Condition for taking one | 10 % or more off the whole time, and the same verdict for every mutant | A faster run with other verdicts is a wrong one |
| Where | One `cx43`, all settings in turn, the first one again at the end | The usual server; the repeat shows how much it varies |
| Approval | The measurement is a mutation run and starts only after its own approval | Rule of `docs/process.md`. About 4 h, about 0.10 EUR |
| Memory | Four jobs need 12.5 of the server's 13.7 GiB; a killed process ends the setting | Killed processes give false verdicts |
| Experiment | No | Research |
| Version bump | None if only this plan changes; else next patch, untagged | Docs only |

## Files created / modified

- This plan (results), `docs/roadmap.md`. The measuring scripts stay out
  of the repository.

## Phase A — Prepare

The sample and the five settings, tried with two mutants each in the
local container.

## Phase B — Measure, after approval

## Phase C — Results and recommendation

## Tests

- Every setting gives the same verdicts as the first one.
- The two measurements of the present settings differ by less than 5 %;
  else the sample is too small.

## Definition of done

- A table of time and verdicts per setting, and a proposal for each
  setting to take, with its plan.
- Roadmap row and status filled.

## Open risks to watch during implementation

- A shared server varies with its neighbours; hence the repeat.
- Gains do not add up: more jobs and a cheaper wrapper use the same idle
  time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| 200 or so mutants picked by name | Every 72nd mutant of `glyph-editor`, controls included (`--shard 69/72 --sharding round-robin`): 201 mutants, 6 of them controls | cargo-mutants 27.1.0 applies neither `--re` nor `--exclude-re` to its "delete field" mutants, so names cannot pick a sample; of the 72 shards this one has the most controls |
| The settings tried with mutants of any crate | Tried with two of `glyph-config` | Its build is short; the trial checks the scripts, not the times |
| Settings compared by the whole time | By the time without the first 24 mutants, the same ones in every setting; the whole time is given too | Each job first compiles every dependency, once: nothing in a run of thousands of mutants, minutes in one of 200 |
| Scripts outside the repository | On a branch of their own that is deleted after the measurement, never merged | A server is only reachable through a workflow |

## Status

Phase A done: scripts, sample and compiled wrapper ready. Phase B waits
for its approval; on 2026-12-24 the maintainer chose not to run it now.

The compiled wrapper sets the same limits as `docker/test-limit.sh` and
takes 2.7 ms a call instead of 11 ms on the maintainer's machine, under
load.
