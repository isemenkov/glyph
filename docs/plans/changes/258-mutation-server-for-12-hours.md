# Change 258 Implementation Plan — Mutation runs get a server for at least 12 hours

Change request: for mutation testing, get a server that may run at least
12 hours. The last full run (48493720635, 2026-12-10) got one for 8
hours and was cut off at 7 763 of 15 098 mutants.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and change
[219](219-mutants-cost-cap.md).

## What happened

`up` gives each server type `floor(max-cost / hourly price)` hours and
takes the first type that can be created. A dearer type therefore gets
fewer hours, and nothing sets a lower limit. On 2026-12-10, with
`max-price` 0.10 and `max-cost` 0.80, every `cx53` and `cx43` was sold
out and `cpx42` was left:

| Type | vCPUs | EUR/h net | Hours for 0.80 | Hours for 1.20 | vCPU-hours for 1.20 |
|---|---|---|---|---|---|
| `cx53` | 16 | 0.0473 | 16 | 24 (ceiling) | 384 |
| `cx43` | 8 | 0.0256 | 24 (ceiling) | 24 (ceiling) | 192 |
| `cpx42` | 8 | 0.0945 | **8** | 12 | 96 |

The full run of 2026-11-30 finished on a `cx53` in 12 started hours
(0.5676 EUR). Change 253 estimates 220 to 330 vCPU-hours for the next
one.

## Scope recap

- `ci/hetzner.sh up`: `MIN_HOURS` drops every type that `MAX_COST`
  cannot pay for that many hours. When none is left it fails before
  creating anything and names the `MAX_COST` that would be enough.
- `mutants.yml`: new input `min-hours`, default 12; default `max-cost`
  from 0.80 to 1.20.

Out of scope:

- `profile.yml`: it asks for fixed hours.
- The hourly cap (`max-price`, 0.05) and the five tries when sold out.
- Resuming a cut-off run: change
  [253](253-mutation-runs-without-replayed-seeds.md).
- Starting a run. It needs its own approval.

## Sources of truth

- Logs of runs 48493720635 and 46418282178: candidates, prices, hours,
  cost.
- `ci/hetzner.sh` (`with_hours`, `cmd_up`),
  `.github/workflows/mutants.yml`, `ci/test.sh`,
  `ci/testdata/server-types.json`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling, not an experiment | No feature or behaviour of Glyph changes |
| Meaning of "at least 12h" | The server may live 12 or more started hours. It is still deleted as soon as the run ends | A short run costs no more than now |
| Lower limit | `MIN_HOURS`, whole hours from 1 to 24; workflow input `min-hours`, default 12, for every scope and for a named type | An input, so a short `diff` run can lower it |
| No type qualifies | Fail before creating a server, naming the `MAX_COST` the cheapest type needs | Failing at once costs nothing; the 8 hour run cost 0.756 EUR and did not finish |
| Default `max-cost` | 1.20 EUR net | **Raises the limit of about $1 a run set in change 219.** 24 h of `cx53` cost 1.135 EUR and cover the whole 253 estimate, where 0.80 buys 256 vCPU-hours. 12 h of `cpx42` cost 1.134 EUR. It is a ceiling: a run like 2026-11-30 still costs 0.57 |
| Alternative: keep 0.80 | Not recommended | Works, but `cpx42` is then never taken, and a `cx53` may stop before the end |
| Alternative: hours first, `max-cost` ignored | Not taken | No cost cap at all |
| Alternative: a lower limit in vCPU-hours | Not taken | Closer to the work to be done, but not what was asked, and the work differs by scope |
| Default `max-price` | Stays 0.05 | `cpx42` costs twice as much per hour as a `cx53` for half the vCPUs. Taking it stays a choice made at dispatch |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `ci/hetzner.sh`, `ci/test.sh`.
- `.github/workflows/mutants.yml`.
- `docs/architecture/testing.md` (Cloud runs), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Script

`with_hours` takes `MIN_HOURS` (unset: 1, as now). `up` checks the
value, refuses it without `MAX_COST`, and prints the failure message.
Usage text.

## Phase B — Workflow and docs

The input, `MIN_HOURS` in the `up` step, the new default; `testing.md`,
changelog, roadmap, version.

## Tests

- `ci/test.sh`, `with_hours` with the prices of 2026-12-10:
  - 0.80 and 12: `cx53` 16 h and `cx43` 24 h stay, `cpx42` is dropped.
  - 1.20 and 12: `cx53` 24 h, `cx43` 24 h, `cpx42` 12 h.
  - A type that affords exactly 12 h stays.
  - `MIN_HOURS` unset: the present cases are unchanged.
- `ci/test.sh`, `up`: 0, 25 and text are refused, as is `MIN_HOURS`
  without `MAX_COST`; when no type qualifies, the message names the
  needed `MAX_COST` and no server or runner is created (fake `hcloud`
  and `gh`).
- `make lint`. The full check is left to `CI`.
- The next approved mutation run shows 12 or more hours in its `up` log.

## Definition of done

- A mutation run never starts on a server that may live under
  `min-hours`.
- `testing.md` describes `min-hours` and the new default.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)` with a Changed entry; roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- 12 hours do not mean a finished run: `cpx42` gives 96 vCPU-hours and
  `cx43` at most 192, both under the estimate for a full run. Only a
  `cx53` is expected to finish one; the others need `resume` from 253.
- The job stops 10 minutes before the server's hours end, so 12 hours
  leave 11 h 50 min. The run of 2026-11-30 took 11 h 51 min.
- 253 changes the same workflow and the same part of `testing.md`, and
  its text names the 0.80 default. Whichever lands second is adjusted.
- A change of Hetzner's prices can leave no type that qualifies. The
  message then says what to set.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `up` names the needed `MAX_COST` | Rounded up to whole cents | The exact product, such as 0.3072, is not a handy value to enter |

## Status

Done 2026-12-11 in 0.13.20 (untagged).

- `ci/test.sh` passes with the new cases (151 checks), `shellcheck` on
  `ci/*.sh`, `make lint` and `make deny` are clean. The full check is
  left to `CI`.
- Not yet seen on a real server: the next approved mutation run shows
  the hours in its `up` log.

| Deferred | Why | Where it would go |
|---|---|---|
| Waiting longer than five tries for a sold-out `cx53` | Not asked; a failed start costs nothing and can be dispatched again | A later change |
