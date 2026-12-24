# Change 326 Implementation Plan — A cut-off mutation run can be resumed after new commits

Change request: from the analysis of the mutation run of 2026-12-22
(run 51114372209): it was cut off after half its mutants and can no
longer be resumed.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing) and changes
[253](253-mutation-runs-without-replayed-seeds.md) and
[258](258-mutation-server-for-12-hours.md).

## What happened

- The run was a full one on `e90d1fe`. Every `cx53` was sold out, so it
  got a `cx43` (8 vCPUs, two jobs) and was cut off after 23 h 50 min
  with 8 765 of 17 584 mutants tested, about 370 an hour.
- Its verdicts hold, so the summary says: resume it on commit
  `e90d1fe`. But `resume` compares the run's commit with the one the
  workflow was started on, and a workflow starts on a branch or a tag.
  `master` moved on within a day. Without a branch or a tag on the old
  commit there is no way to follow the summary's advice.
- Without a complete run, `Last run:` stays at 2026-11-30, and the scope
  `changed` tests nearly everything again.

## Scope recap

With `resume` the workflow tests the commit of the run it goes on with,
whatever `master` is at. The summary's advice then holds as written.

Out of scope:

- Starting a run: it needs its own approval.
- The cost limits, the server types and waiting for a sold-out `cx53`.
- The missed mutants: changes 317 to 325.

## Sources of truth

- `.github/workflows/mutants.yml`; `ci/mutants-due.sh` (`resumable`,
  `verdict_line`, `run_field`); `docker/mutants.sh`, which takes commit
  and seed from the checked-out `HEAD`.
- `mutants.out/run.json` of run 51114372209.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Commit of a resumed run | Read from the artifact's `run.json` in the `ci-passed` job and passed on; the `mutants` job checks it out | The only commit the verdicts can be added to |
| Which commits are taken | 40 hex digits, and an ancestor of the dispatched commit, else the workflow stops before a server exists | The commit comes from a file, and the server runs its code |
| `CI` gate | Asked for the resumed commit, not the dispatched one | It is the one tested. `e90d1fe` passed `CI` on 2026-12-22 |
| Scope | Read from `run.json` for `full` and `changed`; refused when the input says otherwise | A wrong scope fails today only on the server, after it is paid for |
| Scripts used | `ci/` of the dispatched commit in the jobs on GitHub's runners, the resumed commit's own on the server | The run goes on under the rules it began with |
| Alternative: a temporary tag on the old commit | Not taken | Works today without a change, but tags are releases here, and it has to be remembered each time |
| Alternative: test the current commit and keep verdicts of unchanged functions | Not taken | A verdict depends on all tests and code it runs, not on its function alone |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.github/workflows/mutants.yml`.
- `ci/mutants-due.sh`: a command that prints the commit and scope of a
  run to resume, after checking them; `ci/test.sh`.
- `docs/architecture/testing.md`: the `Mutants` row, and a sentence on
  the run of 2026-12-22 next to the one of 2026-12-10.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Script and its tests

## Phase B — Workflow, docs, version

## Tests

- `ci/test.sh`: the commit and scope of a run; no `run.json`; a commit
  that is no hash; one that is no ancestor (in a small repository of the
  test); another scope than the input's; a `partial` run.
- `actionlint`, `zizmor`, `shellcheck`, then `make lint`.
- On the artifact of run 51114372209: the command prints `e90d1fe…` and
  `full`.
- On a real server only with the next approved run.

## Definition of done

- A dispatch on `master` with `resume` 51114372209 would check out
  `e90d1fe` and pass every check before the server.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## After it lands

Finishing the run is a separate decision of the maintainer. 8 819
mutants are untested and the missed ones are tested again, about 9 700
in all:

| Server | Time | Cost, net |
|---|---|---|
| `cx53` | about 13 h, if twice the vCPUs give twice the speed | about 0.66 EUR |
| `cx43` | about 26 h, so one more resume | about 0.70 EUR |

The artifact is kept until 2027-03-22. If half the mutants gave 808
missed ones, the other half will give about as many.

## Open risks to watch during implementation

- The old commit's image and workflow parts must still work together:
  the `dev` stage exists in both Dockerfiles.
- Missed mutants tested again on `e90d1fe` stay missed there, even when
  changes 317 to 325 have landed. The follow-up plan compares with
  `master` first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Not named | The summary step on the server passes the tested commit as `GITHUB_SHA` | The summary names that variable's commit; after a resumed run is cut off again it would name the dispatched one. Set in the workflow, it also corrects the older commit's script |
| Scope read for `full` and `changed` | A `partial` run is taken as `diff` | The only scope of the workflow that is recorded as `partial`; its `base` is not recorded, so the server still compares the list of mutants |

## Status

Implemented, 0.13.75 (untagged); `CI` pending.

- `ci/test.sh` passes with the new cases (206 checks); `shellcheck`,
  `actionlint`, `zizmor`, `typos`, `lychee`, `cargo deny` and `make
  lint` are clean.
- On the artifact of run 51114372209, `resume-point` prints
  `e90d1fe9cf3af20c4909d57af670e3d822bf28c7` and `full`, and refuses the
  scope `changed`; `ci/hetzner.sh ci-passed` accepts that commit.

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
| The workflow on a real server | The next approved resumed run |
