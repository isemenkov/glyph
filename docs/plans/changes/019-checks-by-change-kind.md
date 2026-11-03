# Change 019 Implementation Plan — Checks by change kind

The maintainer asked for project rules on when tests run: today the
process exempts only config-only changes from `make ci`, so docs-only
changes and package-metadata changes (such as change
[018](018-mit-only-license.md)) still call for a full build and test
run that cannot fail on what they touch. The rules now pick the check
from what the change touches, and run it once per change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [process.md](../../process.md#building-and-testing) and
[testing.md](../../architecture/testing.md).

## Scope recap

In scope:

- `docs/process.md` `## Building and testing`: a table mapping what a
  change touches to the check it runs, replacing the config-only
  sentence; `make ci` runs once when the change is done, narrow
  commands while working.
- `CLAUDE.md`: the same rule, short.
- `docs/architecture/testing.md`: one line pointing at the table where
  it names `make ci`.
- Change 018: status and roadmap row move from "`make ci` pending" to
  landed, its check now being `make deny`.

Out of scope:

- `Makefile` targets: `make deny` and `make test` exist already.
- Mutation testing and dependency-check rules.
- Which changes need a plan or a version bump.

## Sources of truth

- `Makefile` targets `ci`, `test`, `lint`, `deny`.
- `docs/process.md` change kinds: config-only, docs-only.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Docs-only (Markdown alone: `docs/`, `README.md`, `CHANGELOG.md`, `CLAUDE.md`) | no check, no build | Nothing compiled or checked reads Markdown. |
| Config-only | no check, no build (unchanged) | Already the rule. |
| Package metadata alone (`[workspace.package]` or `[package]` fields: version, license, description, repository; no dependency, feature or lint table) and repository files (`LICENSE`) | `cargo update --workspace --offline` if the version moved, then `make deny` | Only the lock file and `cargo deny` read these fields. |
| Rust code, doc comments, dependencies, features, lint tables, toolchain, `.cargo/`, `.config/nextest.toml` | `make ci` | Anything the compiler, clippy or nextest reads. |
| When `make ci` runs | once, when the change is done | While working, narrow commands (`docker compose run --rm dev cargo nextest run -p <crate>`, `make lint`); the full run is the final check, not one per edit or phase. |
| Mixed change | strongest row it touches | One check covers the rest. |
| Disk-space rule and incremental-cache clearing | apply only to changes that build | No build, no cache to clear. |
| Version bump | none | Docs-only change. |

## Files created / modified

- Modified: `docs/process.md`, `CLAUDE.md`,
  `docs/architecture/testing.md`, `docs/roadmap.md`,
  `docs/plans/changes/018-mit-only-license.md` (status, deviation).

## Phase A — Rules

1. `docs/process.md`: table and the "once per change" rule; drop the
   standalone config-only sentence; scope the disk and cache rules to
   building changes.
2. `CLAUDE.md`: matching short form.
3. `testing.md`: link to the table.

## Phase B — Change 018 record

Status: landed, check `make deny` (run, `licenses ok`); deviation row
reworded; roadmap row `landed`.

## Tests

Docs-only: no check. Relative links in edited files resolve.

## Definition of done

- Table in `process.md` and `CLAUDE.md`, consistent with each other.
- Change 018 and 019 rows landed in the roadmap.
- No version bump, no changelog entry.

## Open risks to watch during implementation

- A metadata edit that is not metadata (e.g. `[lints]`, `features`,
  `build`): the table lists those under `make ci`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Landed 2026-11-03. Table in `process.md` and its short form in
`CLAUDE.md`; `testing.md` links to it; change 018 recorded as landed
with `make deny` as its check.

| Deferred | Why | Where it would go |
|---|---|---|
