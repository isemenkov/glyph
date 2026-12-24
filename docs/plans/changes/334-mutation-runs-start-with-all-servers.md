# Change 334 Implementation Plan — Mutation runs start only with all servers

Change request: a mutation run on several servers tests nothing unless
every server is there; otherwise the job fails.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and change
[329](329-full-mutation-runs-on-several-servers.md).

## What happens now

Each part creates its own server and starts testing at once. On
2026-12-24 two full runs with `servers` 3 (51587793063, 51589923264) got
two `cx43` each. The third failed after five tries and about five
minutes, while the other two were already working on a run that could not
become complete. Both were cancelled by hand.

- The reason was `shared core limit exceeded (resource_limit_exceeded)`:
  the Hetzner project allowed 16 shared vCPUs but not 24. Waiting does
  not help against that, yet `up` retries it like a sold-out type.
- `auto` may give one part a `cx53` (16 vCPUs), which uses up the limit
  alone, where two `cx43` would have fitted.

## Scope recap

- All servers of a run are created and online before any part tests.
- One missing: all are deleted, the job fails and names the reason.
- A limit of the project is not retried like a sold-out type.

Out of scope: fewer parts when fewer servers come (the maintainer chose
to fail), a part that fails later while testing (the others go on and it
is resumed, as now), raising the limit, starting a run.

## Sources of truth

- Logs of runs 51587793063 and 51589923264.
- `mutants.yml`, `mutants-part.yml`, `ci/hetzner.sh`, `ci/test.sh`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where servers are created | One job `up` in `mutants.yml` for all parts; the parts need it | One place knows whether all came. A matrix of `up` jobs would overwrite each other's outputs |
| Command | `ci/hetzner.sh up` with `SERVERS` set creates `<name>-0` to `<name>-<n-1>`; without it, one server `<name>` as now | `Profile` and `Fuzz` stay as they are |
| Server type | The same for all parts: a type that cannot give all servers is given up, its servers deleted, and the next type tried | Equal parts end together, and a `cx53` cannot block two `cx43` |
| Sold out (`resource_unavailable`) | Tried again after a minute, 5 times, as now | It passes |
| Project limit (`resource_limit_exceeded`) | The next type is tried; when only the limit stopped every type, fail at once, with Hetzner's message and the advice to use fewer `servers` or raise the limit | It does not pass by waiting |
| Online | Tests start when every runner is online; one that is not within 10 minutes fails the job | A created server without a runner tests nothing |
| Deleting | `up` deletes all of its servers when it fails. Each part still deletes its own when it ends. A last job `cleanup`, always run, deletes any that are left | A run cancelled between `up` and the parts would leave servers until the reaper comes |
| Resuming | The same rule for the unfinished parts | They are the servers of that run |
| Recommended `servers` | 2, with `max-cost` 1.25 (24 h each, about 21 h needed), until the limit is 24 or more vCPUs | 3 cannot start in this project now |
| Alternative: split by the servers that came | Rejected by the maintainer | |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `ci/hetzner.sh`, `ci/test.sh`, `.github/workflows/mutants.yml`,
  `.github/workflows/mutants-part.yml`.
- `docs/architecture/testing.md`, `docs/process.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `ci/hetzner.sh`: several servers or none, and its tests

## Phase B — Workflows: `up` before the parts, `cleanup` after them

## Phase C — Docs, version

## Tests

`ci/test.sh`, with stand-ins for `hcloud` and `gh`:

- All servers come: all names, one type, one set of outputs.
- The last one is sold out in every try: failure, none left.
- The limit stops the third: failure without waiting, none left, the
  message names the limit.
- The limit stops the second `cx53`: both servers become `cx43`.
- One runner never comes online: failure, none left.
- Without `SERVERS`: one server with the plain name, as now.

Then `shellcheck`, `actionlint`, `zizmor`, `make lint`; `CI` after the
push.

## Definition of done

- No part starts unless every server is online.
- No server is left after a failed or cancelled start.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Hetzner bills a started hour for each server that is created and then
  deleted, 0.03 to 0.05 EUR, on top of `max-cost`.
- The first servers wait idle for the last one, some minutes of their
  hours.
- Real servers are only tried with the next approved run.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Hetzner bills one started hour more for a deleted server | Up to five times that per server when the last one stays sold out: every try creates the others again | Follows from giving a type up at once and trying 5 times |
| Not named | A server created again gets a new runner config | One works once, and the deleted server may have used it |
| Not named | `job-minutes` is less by the minutes between the first server and the last | The first server's hours run from its own creation |
| Not named | Servers of one type may be in different locations, at one price | More chance to get all; one price keeps the cost right |
| `up` outputs as now | Without `runner-id`, and only once every runner is online | Nothing read it; a failed start has nothing to give |
| `down` deletes one server | With `SERVERS` all of them | `cleanup` needs it |
| Not named | `summary` runs only when `up` succeeded | Without servers there is nothing to sum up |

## Status

Implemented 2026-12-24, 0.13.91 (untagged); `CI` green on `8d6bb00`.

- `ci/test.sh` passes with the new cases (298 checks); `shellcheck`,
  `actionlint`, `zizmor`, `typos`, `lychee`, `cargo deny` and `make
  lint` are clean.

| Deferred | To |
|---|---|
| The workflow on real servers, with a cancelled start | The next approved mutation run |
