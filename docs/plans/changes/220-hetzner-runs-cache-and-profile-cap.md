# Change 220 Implementation Plan — Hetzner runs survive a cache outage; profile price cap fits dedicated types

Change request: the first Hetzner dispatches after
[change 219](219-mutants-cost-cap.md) (2026-11-30, commit `fd79c3a`)
all failed:

1. `Mutants` 46406815357 and `Profile` 46407552766: the dev image
   built, then "Build the dev image" failed exporting to the GitHub
   Actions cache, which was down (`failed to parse error response 400:
   <h2>Our services aren't available right now</h2>`). A cache that
   cannot be written failed a run that had everything it needed.
2. `Profile` 46407438010: `up` found no type under the default
   `max-price` 0.10 (`no x86 server type of profile orders at 0.10
   EUR/h net or less; over it: ccx23/hel1 0.117 ccx23/fsn1 0.1378
   ccx23/nbg1 0.1378 ccx23/ash 0.1402 ccx23/hil 0.1402 ccx23/sin
   0.1739`). The cheapest 4-dedicated-vCPU type costs more than the
   default allows, so a default dispatch can never start. The rerun
   with `max-price` 0.15 got `ccx23` in `hel1`.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs).

## Scope recap

- `cache-to` of the dev image build gains `ignore-error=true` in
  `mutants.yml`, `profile.yml` and `ci.yml` (push builds), so a cache
  outage costs a slower next build, not the run. `cache-from` already
  only warns.
- `profile` default `MAX_PRICE` 0.10 → 0.15 in `ci/hetzner.sh`
  (`default_max_price`, usage text) and the `max-price` input default
  of `profile.yml`.
- `docs/architecture/testing.md` Cloud runs: the new default.

Out of scope:

- `mutants` default cap (0.05): its runs found types under it.
- `ci/test.sh` `rank profile 0.10` fixture cases: they pass the cap
  explicitly and test the filter on fixture prices, not the default.

## Sources of truth

- Runs 46406815357, 46407438010, 46407552766 (logs above).
- `docker/build-push-action` / BuildKit `gha` cache exporter:
  `ignore-error=true` makes an export failure a warning.
- Live `hcloud server-type list` prices from run 46407438010.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Cache export failure | `ignore-error=true` on every `cache-to` | The cache only speeds up later builds; Locus has had it since its cloud CI |
| `ci.yml` too | Yes | Same exporter, same outage would fail the full check on push |
| Profile cap | 0.15 EUR/h net | Above `ccx23` in every EU and US location (0.117–0.1402), so a sold-out `hel1` still finds one; excludes `sin` (0.1739). The maintainer's rerun used 0.15. A 2 h default run costs at most 0.30 EUR net |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `.github/workflows/mutants.yml`, `profile.yml`, `ci.yml`.
- `ci/hetzner.sh`.
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Cache export

`ignore-error=true` on the three `cache-to` values.

## Phase B — Profile cap

Default and usage text in `ci/hetzner.sh`, input default in
`profile.yml`, `testing.md` lines (input table, Cloud runs).

## Tests

- `ci/test.sh` and shellcheck in the dev container.
- After the maintainer commits and pushes: a `Profile` and a
  `Mutants` dispatch with default inputs reach their main job.
- Full check left to CI.

## Definition of done

- No `cache-to` without `ignore-error=true`; the profile default is
  0.15 in script, workflow and docs.
- `Cargo.toml` at the next patch; `CHANGELOG.md` has its `(untagged)`
  heading with a Fixed entry; roadmap row updated.

## Open risks to watch during implementation

- Hetzner prices move; a later rise past 0.15 fails `up` with the same
  clear message, and `max-price` can be raised per dispatch.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Implemented in 0.12.9 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
