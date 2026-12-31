# Change 377 Implementation Plan — A fixed input for the Markdown benches

Change request: `CI` fails on `master`
([53018581793](https://github.com/isemenkov/glyph/actions/runs/53018581793),
commit `2e82b97`) in `ci/test.sh`: "benches include only files of
glyph-bench/fixtures".

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) and change
[252](252-profile-fixed-inputs-confirmed-changes.md).

## What happens now

- The Markdown benches in `frames.rs` include the live `CHANGELOG.md` of
  the repository. Change [373](373-rendered-markdown.md) (`6bb36e7`)
  added them. `CI` first ran on them with the push of `2e82b97`.
- The check is right: the changelog grows with every change, so results
  of two commits would not compare.
- `fixtures/CHANGELOG.md`, a copy that is never updated, exists already
  and `syntax.rs` uses it.
- `CI` stops at the first failure: clippy, the tests, `cargo deny` and
  `cargo vet` have not run on `6bb36e7` and `2e82b97`.

## Scope recap

The Markdown benches of `frames.rs` read `fixtures/CHANGELOG.md`.

Out of scope: the check itself, the fixtures, other benches.

## Sources of truth

- `crates/glyph-bench/benches/frames.rs`, `crates/glyph-bench/fixtures/README.md`.
- `ci/test.sh`, the check of bench inputs.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Input | The existing `fixtures/CHANGELOG.md` | Fixed, a real Markdown file, 2719 lines against 4326 today |
| Alternative: a new copy of today's changelog | Not taken | A second copy of the same file, and `fixtures/` is one snapshot of `9c41789` |
| Alternative: an exception in the check | Not taken | It would allow what the check is there to stop |
| Bench numbers in plan 373 | Stay | A record of that change, taken on the live file |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `crates/glyph-bench/benches/frames.rs`: the path of `CHANGELOG`.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The path

One phase: the path, then version, changelog and status.

## Tests

- `ci/test.sh` passes in the dev container.
- The `markdown` benches of `frames.rs` run once on the fixture.
- `make lint`. The full check is left to `CI`.

## Definition of done

- `ci/test.sh` passes; the benches run.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled; `CI` green.

## Open risks to watch during implementation

- The steps after `ci/test.sh` may fail on `6bb36e7` or `2e82b97` for
  other reasons. `make lint` shows clippy's part before the push; a
  failure of another cause is reported, not fixed unasked.

## Deviations

None yet.

## Status

Implemented 2026-12-31, 0.13.131 (untagged).

- `ci/test.sh`: 339 passed, 0 failed. `make lint`, `make deny` and
  `cargo vet --locked` pass. The full check is left to `CI`.
- The `markdown` benches run on the fixture. Medians on the maintainer's
  machine, as written against rendered: a frame 201 and 326 µs, a line
  scrolled 382 and 524 µs, a char typed 712 and 933 µs.

Nothing deferred.
