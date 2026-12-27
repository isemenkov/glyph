# Change 347 Implementation Plan — Mutation verdicts without the logs

Change request: plans from the last mutation run. The full run of
2026-12-24 (51617556717) tested everything in 18.5 hours on two servers,
then its last job could not download the results. The run shows as
failed, has no summary and no `mutants.out` artifact.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#parts) and change
[329](329-full-mutation-runs-on-several-servers.md).

## What happened

The job `summary` found both artifacts and stopped after 5 minutes:
"Artifact download failed after 5 retries."

| Artifact | Zipped | Unpacked | Of it `log/` | Files in `log/` |
|---|---|---|---|---|
| `mutants-part-0` | 270 MB | 3.1 GB | 3.0 GB | 8 963 |
| `mutants-part-1` | 274 MB | 3.2 GB | 3.1 GB | 8 963 |

- `gh run download` got both the next day, so they were whole.
- The likely cause, not proven: the action unpacks both at once while
  downloading, on `ubuntu-slim` with its one CPU, too slowly for the
  connection. Its log names no reason.
- The summary reads the logs for one thing: the failed tests of each
  mutant, for "Tests to check".
- The parts are kept 3 days. Unnoticed over a holiday, 35 server hours
  are lost.

The results were joined by hand with `ci/mutants-due.sh join` and
`summary`: the run holds and is complete.

## Scope recap

- The artifacts a verdict needs hold no logs and are small.
- The logs stay available, in artifacts of their own.
- A failed summary can be run again for two weeks.

Out of scope: which mutants run, the servers, what the summary says.

## Sources of truth

- `.github/workflows/mutants.yml`, `mutants-part.yml`;
  `ci/mutants-due.sh` (`lone_tests`, `join_parts`); `docker/mutants.sh`.
- cargo-mutants 27.1.0: which files `--iterate` reads.
- `actions/download-artifact` v8: how it retries and times out.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Failed tests | `docker/mutants.sh` writes them from the logs to `mutants.out/failed-tests.txt`, also when the run was cut off; `lone_tests` reads that file, and the logs when it is missing | The one thing the summary needs from 6 GB of logs. Earlier runs can still be read |
| Artifacts of a part | `mutants-part-<i>` without `log/`, `diff/` and `debug.log`; these in `mutants-logs-<i>` | The verdict no longer depends on moving gigabytes. The logs are for looking up one mutant |
| Kept | Both 14 days | A failed summary can wait for the maintainer |
| `mutants.out` | Without logs too; `resume` reads it | `--iterate` goes by the lists of caught and unviable mutants. Checked before the logs go |
| Alternative: a larger runner for the summary | No | Treats the symptom, costs more, and the size grows with the mutants |
| Alternative: run the download again on failure | No | Five retries failed already |
| Running only the summary again | `testing.md` gives the command, `gh run rerun --job <id>` | `--failed` also runs the parts again, which exit with 2 for missed mutants, and so new servers |
| Exit code of a part | Missed mutants no longer fail a part; a run that does not hold or has no baseline still does | A part always misses some, so red says nothing, and `--failed` then runs only what failed |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `docker/mutants.sh`, `ci/mutants-due.sh`, `ci/test.sh`,
  `.github/workflows/mutants.yml`, `.github/workflows/mutants-part.yml`.
- `docs/architecture/testing.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `failed-tests.txt` and the summary from it

## Phase B — Artifacts and exit code in the workflows

## Phase C — Docs, version

## Tests

- `ci/test.sh`: the summary of a run with logs equals that of the same
  run with `failed-tests.txt` only, whole and in parts, also when
  resumed; a part with missed mutants passes, one without a baseline
  fails.
- The parts of run 51617556717, while they exist: the same summary from
  the small files, "Tests to check" included.
- A cut-off run without `log/` goes on with `--iterate`, on the small
  workspace of `ci/test.sh`.
- `shellcheck`, `actionlint`, `zizmor`, then `make lint`. On real servers
  only with the next approved run.

## Definition of done

- The verdict artifact of a part of run 51617556717 is under 10 MB
  zipped (4.4 MB as a `tar.gz` without `log/`, `diff/` and `debug.log`).
- `testing.md` describes the artifacts, how long they are kept and how to
  run the summary alone again.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The parts of the run expire on 2026-12-28. After that the size and the
  equal summary are checked on made-up logs.
- `resume` must still read a `mutants.out` artifact from before this
  change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `docker/mutants.sh` writes `failed-tests.txt` | The part's workflow writes it again before the upload | A part whose money is spent is killed, maybe before the script gets there |
| Not named | The part takes `ci/` and `docker/` of the workflow's own commit beside the checkout | A resumed part checks out the earlier commit, whose scripts lack the new commands |
| Not named | The job `summary` leaves logs out of `mutants.out` too, after saving the failed tests of earlier parts | A run resumed from before this change still brings its logs |
| Missed mutants no longer fail a part | Nor do timed out ones; a part cut off still fails. `ci/mutants-due.sh tested` decides by the verdicts, `make mutants` itself exits as before | A timeout is a verdict too, and `make` hides the exit code |
| `--failed` then runs only what failed | `testing.md` names `resume` for a failed part | Its server is gone, and running the part again creates none |

## Status

Implemented 2026-12-27, 0.13.92 (untagged); `CI` pending.

- The parts of run 51617556717: 4.6 MB zipped each instead of 270 MB, and
  the summary from them is byte for byte the one from the logs, "Tests to
  check" included.
- `ci/test.sh` passes with the new cases (313 checks), a run without
  `log/` going on with `--iterate` among them.
- The upload patterns were checked with `@actions/glob` on a made-up
  `mutants.out/` with parts and earlier runs.

| Deferred | Why | Where it would go |
|---|---|---|
| The workflow on real servers | Mutation runs start only on approval | The next run |
