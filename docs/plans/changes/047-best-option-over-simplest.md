# Change 047 Implementation Plan — Best option over simplest

The maintainer asked for a project rule: when a plan or an
implementation has to choose between options, it takes the best one,
not the simplest, and asks when it cannot tell which is best. Change
[046](046-gutter-scrollbar-tab-bar.md) was first drafted with several
"simpler" picks (relative numbers in insert mode, no same-name tab
labels, no scrollbar ticks) that the maintainer sent back.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [process.md](../../process.md#questioning-decisions).

## Scope recap

In scope:

- `docs/process.md`: a new section `## Choosing between options`
  after `## Questioning decisions`, with the rule below.
- `CLAUDE.md`: the same rule, short, after `## Question decisions`.

Out of scope:

- Rewriting earlier plans' decisions; landed plans are records.
- Scope rules: what a step covers stays with the implementation plan
  and the step's plan.

## Sources of truth

- The maintainer's request, 2026-11-06.
- `docs/process.md` `## Questioning decisions`, `## Plan format`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What "best" means | The option that serves users best within the step's scope: correct in edge cases, fits the architecture, holds up as the code grows; cost and complexity weigh in, but "less code" or "fewer cases" alone never decides | Simplest-first drifts into options that are redone later |
| Scope creep | The rule picks between options for what the step covers; it does not widen the step. Work outside it goes to the deferral table | Keeps steps reviewable |
| When unsure | Ask, naming the options, the trade-off and a recommendation; do not pick the simple one as a fallback | The maintainer decides close calls |
| Explicit "minimal" | When the maintainer asks for a minimal or quick change, that wins | The rule is a default |
| In the plan | The `Decisions` table's `Why` says why the pick beats the other options, not only that it is simpler | Makes the trade-off reviewable |
| Version bump | none | Docs-only change |

## Files created / modified

- Modified: `docs/process.md`, `CLAUDE.md`, `docs/roadmap.md`.

## Phase A — Rule

1. `docs/process.md`, new section:

   > ## Choosing between options
   >
   > When a plan or an implementation chooses between options (a
   > behaviour, a default, a data structure, an edge case handled or
   > not), take the best one for the users within the step's scope,
   > not the simplest: correct in the edge cases, fitting the
   > architecture, holding up as the code grows. Cost and complexity
   > weigh in, but less code or fewer cases alone never decides. The
   > rule chooses within the scope; it does not widen it, and work
   > outside it goes to the plan's deferral table. A `Decisions` row
   > says why its pick beats the others. When it is not clear which
   > option is best, ask the maintainer, naming the options, the
   > trade-off and a recommendation, instead of falling back to the
   > simple one. A request for a minimal or quick change wins over
   > this rule.

2. `CLAUDE.md`, after `## Question decisions`:

   > ## Best option, not simplest
   >
   > Between options, take the best for users within the step's
   > scope, not the simplest; less code alone never decides. Do not
   > widen the scope. Unsure which is best: ask, with the options and
   > a recommendation. A request for a minimal change wins.

## Tests

Docs-only: no check. Relative links in edited files resolve.

## Definition of done

- Rule in `process.md` and `CLAUDE.md`, consistent with each other.
- Roadmap row landed.
- No version bump, no changelog entry.

## Open risks to watch during implementation

- "Best" read as "most features": the scope sentence and the deferral
  table guard against it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-06, approved and implemented 2026-11-06. Docs-only:
no version bump, no changelog entry.

| Deferred | Why | Where it would go |
|---|---|---|
