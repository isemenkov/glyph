# Change 077 Implementation Plan — Dependencies chosen as options

The maintainer asked that plans may use crates the rules held back
(a crate banned in `deny.toml`, such as `tokio`, a crate adding a
duplicate version, a new crate where the existing ones could just about
do) when it is the best option, and that this is a rule for future
plans too. The current rule, "a crate only when std and the existing
ones cannot do the job reasonably", made several plans pick the
nearest-to-hand option for that reason alone: `imara-diff` turned down
in 051 for a third `hashbrown`, a git-dir watcher left out of 056 and
073 as "a new dependency". Change [047](047-best-option-over-simplest.md)
already says less code alone never decides; this extends it to
dependencies.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [process.md](../../process.md#dependencies) and
[047](047-best-option-over-simplest.md).

## Scope recap

In scope:

- `docs/process.md` `## Dependencies`: the first bullet replaced by the
  rule below.
- `CLAUDE.md` `## Dependencies`: the same rule, short.

Out of scope:

- Lifting the `tokio` ban in `deny.toml`: a plan that picks a banned
  crate removes its ban in that change, with the reason.
- Landed plans: records, not rewritten. The planned 056, 059, 060, 073
  and 074 were revised in the same request (060 takes `imara-diff`,
  056 and 073 get an inotify watcher through `rustix`).
- `cargo deny` itself: licenses, advisories and sources stay hard
  gates.

## Sources of truth

- The maintainer's request, 2026-11-07.
- `docs/process.md` `## Choosing between options`, `## Dependencies`;
  `deny.toml` `[bans]`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Rule | A dependency is one of the options and is weighed like the others: users first, then correctness, fit with the architecture, maintenance and size. Std or an existing crate wins when it is as good, not because it is there | "No new crate" as a tie-break drifted into weaker picks (051, 056, 073) |
| Bans and duplicates | A `deny.toml` ban, a duplicate version or a second async runtime is a cost to name in the `Decisions` row, not a veto. A plan picking a banned crate removes the ban in the same change and says why | The maintainer allowed it; the ban's reason (one runtime) still has to be argued against |
| Hard gates | License, advisories, unknown sources stay blocking; an exception needs the maintainer | Legal and security limits are not trade-offs for a plan to make |
| Recording | Unchanged: why the crate, in `workspace.md` or the topic file, and what it pulls | Keeps the tree reviewable |
| Version bump | none | Docs-only change |

## Files created / modified

- Created: `docs/plans/changes/077-dependency-choice.md` (this file).
- Modified: `docs/process.md`, `CLAUDE.md`, `docs/roadmap.md`.

## Phase A — Rule

1. `docs/process.md`, `## Dependencies`, first bullet replaced by:

   > - A dependency is an option like any other and is chosen by
   >   [Choosing between options](#choosing-between-options): the one
   >   that serves users best wins, weighing correctness, fit,
   >   maintenance, size and build time. Std or a crate already in
   >   `[workspace.dependencies]` wins when it is as good, not because it
   >   is already there. A crate banned in `deny.toml`, one adding a
   >   duplicate version, or a second async runtime is a cost to name in
   >   the plan's `Decisions` row, not a veto; a plan that picks a banned
   >   crate lifts the ban in the same change and says why. License,
   >   advisory and source checks stay blocking. Record why each new
   >   crate is used in [architecture/workspace.md](architecture/workspace.md)
   >   or the topic file that uses it, in the same change.

2. `CLAUDE.md`, `## Dependencies`, first two sentences replaced by:

   > Pick dependencies like any option: the best for users wins. Std
   > and existing `[workspace.dependencies]` win only when as good. A
   > `deny.toml` ban, a duplicate version or a second runtime is a
   > cost named in the plan, not a veto; picking a banned crate lifts
   > its ban in that change. License, advisory and source checks stay
   > blocking. Record why in `docs/architecture/workspace.md` or the
   > topic file using it.

## Tests

Docs-only: no check. Relative links in edited files resolve.

## Definition of done

- Rule in `process.md` and `CLAUDE.md`, consistent with each other.
- Roadmap row landed.
- No version bump, no changelog entry.

## Open risks to watch during implementation

- Read as "add crates freely": the rule keeps std and existing crates
  when they are as good, and every new crate is still recorded and
  passes `cargo deny`'s hard checks.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Implemented 2026-11-07. Docs-only: no version bump, no changelog
entry, no check run.

| Deferred | Why | Where it would go |
|---|---|---|
