# Change 219 Implementation Plan — Hetzner price cap, mutation runs capped by cost

Change request: bring Locus's Hetzner fixes to glyph. Locus's first
cloud mutation run (2026-11-30) showed two gaps that glyph's copy of the
setup ([change 213](213-cloud-ci.md)) has too:

1. Nothing caps the server price. When the cheap types are sold out,
   `up` takes whatever is left; Locus's first try got a type at 3.7
   times the price.
2. A run is cut off by a fixed time (glyph: the `hours` input, 1–8),
   not stopped when it finishes. Locus's run was cancelled at 1663 of
   1668 mutants.

Mutation runs should go on until they finish, at most about $1 a run,
on a server under an hourly price cap. Listed in
[roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs).

## Scope recap

- `ci/hetzner.sh`:
  - `MAX_PRICE` (EUR per hour net; default 0.05 for `mutants`, 0.10
    for `profile`, none for a named type): only types and locations at
    or under it are tried, best first. When all are sold out, `up`
    waits a minute and tries again, 5 times, then fails without
    creating anything; it never falls back to a dearer type. `types`
    lists those within and over the cap. As Locus's `db21ece`.
  - `MAX_COST` (EUR net per run): when set, each candidate gets
    `floor(MAX_COST / hourly)` hours, at most 24; a candidate that
    cannot afford one hour is skipped. The `deadline` label follows
    the hours of the type created. Without it, the `<hours>` argument
    works as now.
  - `up` outputs `hours`, `job-minutes` (hours × 60 − 10) and
    `price-hourly`.
  - `cost <name> <hourly>`: started hours since the server's `created`
    × hourly price, printed before `down` deletes it.
- `mutants.yml`: the `hours` input goes; new `max-price` (`0.05`) and
  `max-cost` (`0.80`) inputs. The `mutants` job's `timeout-minutes`
  comes from `up`'s `job-minutes`; `down` writes `Server cost: N h × P
  EUR/h = C EUR net` to the job summary.
- `profile.yml`: gets `max-price` (`0.10`); keeps its `hours` input.

Out of scope:

- The repository secrets `HCLOUD_TOKEN` and `RUNNER_TOKEN`: not set
  (`gh secret list` is empty), so the `Hetzner reaper` fails every 3
  hours with "HCLOUD_TOKEN is not set" and no Hetzner run has ever
  started. The maintainer adds them in the repository settings; no
  code change.
- Fixing missed mutants: no cloud run has happened; the first
  complete run's misses go to follow-up changes, a phase per crate.
- Resuming a cut-off run with `cargo mutants --iterate`.

## Sources of truth

- Locus `ci/hetzner.sh` and `.github/workflows/mutants.yml` at
  `db21ece` (price cap, retry) and Locus change 056 (cost cap).
- Glyph `ci/hetzner.sh`, `.github/workflows/mutants.yml`,
  `profile.yml`, `ci/test.sh` (fixture tests).
- GitHub Actions: `timeout-minutes` accepts `needs` expressions;
  self-hosted jobs may run up to 5 days.
- Hetzner billing: each started hour, net price from `hcloud
  server-type list`; `created` from `hcloud server describe -o json`.
- Locus run 46380901350: `cx43` (8 vCPUs, 0.0256 EUR/h), 53 minutes,
  0.0256 EUR net.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Hourly cap | `MAX_PRICE`, 0.05 mutants / 0.10 profile, retry 5 × 1 min, never a dearer type | As Locus; a sold-out cheap type must not mean a 3.7× bill |
| Run limit | Cost per run (`MAX_COST`, default 0.80 EUR net), not hours | Maintainer: run until done, at most $1. `down` deletes the server when the job ends, so a long limit costs nothing on a normal run; it bounds a hung one. 0.80 EUR net stays under $1 with VAT and rate drift |
| Hours ceiling | 24 | A day-long mutation run is broken |
| Job timeout | `hours × 60 − 10` from `up` | Glyph's current margin |
| Reaper deadline | hours + 15 min, as now | Glyph's choice in change 213; with the cost cap the hours already bound the bill |
| `hours` input on `mutants.yml` | Removed | Replaced by `max-cost`; manual dispatch input, not a user API |
| Profile | `max-price` only; `hours` kept | Short runs; the cap guards against sold-out fallbacks |
| Cost report | `down` writes it to the summary | Maintainer asks for each run's price |
| Script tests | `ci/test.sh` cases for the candidate filter (within/over cap) and the hours/minutes from `MAX_COST`, fed fixture `server-type list` JSON | Glyph tests its CI scripts with fixtures |
| Version bump | Patch, `0.12.7` → `0.12.8`, untagged | Tooling; not in the breaking list |

## Files created / modified

- `ci/hetzner.sh`, `ci/test.sh`, `ci/testdata/` (server-type fixture).
- `.github/workflows/mutants.yml`, `profile.yml`.
- `docs/architecture/testing.md` (Cloud runs), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml` (version).

## Phase A — Price cap

`candidates` takes a max and `within`/`over`; `types` prints both;
`up` retries 5 rounds. Fixture tests.

## Phase B — Cost cap and report

`MAX_COST` in `up`, outputs, `cost` command. Fixture tests for the
hours arithmetic.

## Phase C — Workflows and docs

Inputs, timeout from `up`, cost line in `down`; `testing.md`,
changelog, roadmap, version.

## Tests

- `ci/test.sh` and shellcheck in the dev container.
- After the secrets are set and the change is pushed (maintainer
  commits): a `Mutants` dispatch, scope `full`, that finishes and
  shows its cost; a reaper run that passes.
- Full check left to CI.

## Definition of done

- No Hetzner server over `max-price` is created; a mutation run is not
  cut off unless it would cost more than `max-cost`; the summary shows
  the cost.
- `Cargo.toml` at `0.12.8`; `CHANGELOG.md` has `## [0.12.8] - <date>
  (untagged)` with a Changed entry.
- `testing.md` and the roadmap row updated.

## Open risks to watch during implementation

- `fromJSON` of an empty `job-minutes` fails the job before it runs.
- Reaper every 3 h: a server past its deadline may live up to 3 more
  hours (≈ 0.15 EUR at the cap).
- Primary IPv4 is billed apart; the cost line states the server price.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files: `ci/`, workflows, docs | Also `docker/dev/Dockerfile` gains `jq` | The candidate filter is jq; `ci/test.sh` runs it on the fixture in the dev container, which had no jq |
| `up` jobs keep 15 min | 20 min in `mutants.yml` and `profile.yml` | Up to 4 min of sold-out retries plus the 10 min runner wait no longer fit in 15 |
| Prices as Hetzner lists them | `rank` adds 0 to the price | jq 1.7 keeps the literal `0.0400000000`; the arithmetic prints `0.04` in the logs and the cost line on any jq |
| `ci/hetzner.sh` runs its command when started | Runs `main` only when executed, not sourced | `ci/test.sh` sources it to test `rank`, `with_hours` and `billed`, as it does `ci/mutants-due.sh` |

## Status

Implemented in 0.12.8 (untagged). `ci/test.sh` (55 passed) and
shellcheck pass in the dev container; the full check is left to CI. The
cloud run with its cost line waits for the `HCLOUD_TOKEN` and
`RUNNER_TOKEN` secrets.

| Deferred | Why | Where it would go |
|---|---|---|
| Missed-mutant fixes | No cloud run yet | Follow-ups after the first complete run |
| Cost cap for `profile.yml` | Short runs | A later change |
| Resume with `--iterate` | Not needed once runs finish | A later change |
