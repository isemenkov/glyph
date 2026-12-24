# Change 329 Implementation Plan — Full mutation runs on several servers

Change request: from the analysis of the mutation run of 2026-12-22: a
full run does not fit into the 24 hours one server may live.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and changes
[258](258-mutation-server-for-12-hours.md) and
[326](326-resume-mutants-after-new-commits.md), which lands first.

## What happens now

A full run needs about 48 h on a `cx43`, about 41 h with change
[328](328-slow-tests-last-in-mutation-runs.md). The larger `cx53` was
sold out on 2026-12-10 and 2026-12-22. One server then means a cut-off
run, a second approval and a second day.

| Servers (`cx43`, with 328) | Time, estimated | Cost, net |
|---|---|---|
| 1, resumed once | about 41 h | about 1.05 EUR |
| 2 | about 21 h | about 1.05 EUR |
| 3 | about 14 h | about 1.10 EUR |

## Scope recap

- A new workflow input `servers`, 1 to 4, default 1.
- One summary over all parts, with one verdict.
- A part that is cut off or fails can be resumed alone.

Out of scope: which mutants run (change
[327](327-mutants-of-changed-functions.md)), other cloud providers,
larger or dearer server types, starting a run.

## Sources of truth

- cargo-mutants 27.1.0: `--shard k/n`, `--sharding`; `--shuffle` acts
  within a shard.
- `mutants.yml`, `docker/mutants.sh`, `ci/mutants-due.sh`,
  `ci/hetzner.sh`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Split | `--shard k/n --sharding round-robin` | Neighbouring mutants cost about the same, so the parts end together; the default split gives one server all of the cheap crates |
| Servers | A job matrix, one server per part, each created and deleted by its own jobs | A failed part leaves the others running |
| `max-cost` | For the whole run, divided by the servers | The cap must not grow with the number of servers |
| `min-hours` | Checked against each server's share | Else a server could start that cannot finish |
| Records | `run.json` gets the part, `k/n`; one artifact per part | A part must never be read as a full run |
| Verdict | A last job joins the parts and refuses parts of another commit, seed or scope, and a missing part | `Last run:` may only be printed when every mutant has a verdict |
| Controls | Judged over all parts together | A part alone has too few in most crates |
| Resume | Only the parts without a complete result get a server | Paying for finished parts again gains nothing |
| "One run at a time" | One workflow run, still one at a time; `testing.md` says so | The rule is about shared `mutants.out/`, which the parts do not share |
| Default | 1 | The scope `changed` needs no more |
| Alternative: only resume (326) | Kept for `servers` 1 | Works, but takes days and an approval each time |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.github/workflows/mutants.yml`, `docker/mutants.sh`,
  `ci/mutants-due.sh`, `ci/hetzner.sh` (names per part), `ci/test.sh`.
- `docs/architecture/testing.md`, `docs/process.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Parts and their joining, in the scripts

## Phase B — Workflow

## Phase C — Docs, version

## Tests

- `ci/test.sh`: three complete parts joined; one part missing, cut off,
  of another commit, of another seed; controls that void the run only
  when counted together; the cost shared between servers.
- The parts of `--list` over 3 shards together are the full list, each
  mutant once.
- `actionlint`, `zizmor`, `shellcheck`, then `make lint`.
- On real servers only with the next approved full run.

## Definition of done

- A run over several parts gives the summary one run would give.
- No server is left when a part fails or the workflow is cancelled.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- With more servers it is likelier that one is sold out. The part then
  fails and is resumed; the others count.
- Hetzner limits the servers and vCPUs of a project. Look the limit up
  before choosing 4 as the most.
- Hetzner bills started hours, so each server costs up to an hour more.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `mutants.yml` alone | Also a new `mutants-part.yml`, called once per part | Jobs of one matrix wait for all of the matrix before them: one sold-out server would hold up or stop the others |
| Not named | A resumed part runs without `--shard`; the other parts' mutants go into `previously_caught.txt` | cargo-mutants removes the caught mutants before it takes the shard, so the part would test other mutants |
| One artifact per part | Those are kept 3 days; the last job joins them into `mutants.out`, which `resume` reads | One id is enough to resume, also after a second cut-off, and finished parts are carried along |
| Records: the part | Also the list of all parts' mutants, `whole.txt` | Shows a missing part and parts of another list |
| `max-cost` divided by the servers | By the servers of this workflow run, so a resumed run divides it by the unfinished parts | Only those cost anything |
| Not named | Resuming a run with a verdict on every mutant is refused, for one server too | Nothing is left to test |
| Not named | `servers` is not read when resuming | The parts are those of the run |

## Status

Implemented, 0.13.89 (untagged); `CI` pending.

- `ci/test.sh` passes with the new cases (276 checks); `shellcheck`,
  `actionlint`, `zizmor`, `typos`, `lychee`, `cargo deny` and `make
  lint` are clean. One `zizmor` finding is ignored with its reason: it
  wants the `$/` form of a local workflow, which `actionlint` refuses.
- `docker/mutants.sh` was tried with a stand-in for the run itself, over
  the 1 685 mutants of two crates: three parts, one cut off twice and
  resumed, one started only when resuming, give the summary of one run,
  and their lists together are the full list.
- `resume-point` still takes the artifact of run 51114372209, from
  before this change, as one part.
- Hetzner's documentation gives 5 servers per project as the default
  limit, so 4 stays the most. This project's own limits, and any limit
  on vCPUs, were not looked up: they show only in its console.

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
| The workflow on real servers, with cancelling and a failed part | The next approved full run |
| The project's limits in the Hetzner console | The maintainer, before a run on several servers |
