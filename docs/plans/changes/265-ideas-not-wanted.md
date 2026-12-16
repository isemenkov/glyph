# Change 265 Implementation Plan — Ideas not wanted

The maintainer decided on 2026-12-12 not to build four ideas the docs
still offer: a debugger (DAP), an embedded terminal, a theme picker
with live preview and middle-click paste of the primary selection. The
docs say so, so no later plan picks them up.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[scope.md](../../architecture/scope.md#feature-priorities).

## Scope recap

- `scope.md`: DAP and the embedded terminal move from **Could** to
  **Not**; **Not** also names the theme picker and middle-click paste.
- `roadmap.md`: phase 4 drops DAP.
- Landed plans that deferred these (009, 049, 117, 179) stay as they
  are: a landed plan is a record. Their rows in `scope.md` are what
  later plans read.

Out of scope: any code. `:theme` and the clipboard keys stay.

## Sources of truth

- The maintainer's answers in this session.
- Deferral tables of changes 049, 117 and 179.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Docs only | No code changes |
| Where | `scope.md` **Not** list | Current truth lives in `docs/architecture/`; plans read it |
| Version | None (docs-only) | Markdown alone skips the bump and changelog |

## Files created / modified

- `docs/architecture/scope.md`, `docs/roadmap.md`.

## Phase A — Docs

The two edits above.

## Tests

None (Markdown only). Relative links checked by hand.

## Definition of done

- `scope.md` lists the four ideas under **Not**; phase 4 no longer
  names DAP; roadmap row and status filled.

## Open risks to watch during implementation

- None.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `scope.md` and `roadmap.md` only | `implementation-plan.md` phase 4 also drops DAP and the embedded terminal | It still offered both |

## Status

Done. `scope.md` lists the four ideas under **Not**; phase 4 of
`roadmap.md` and `implementation-plan.md` no longer names DAP.

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
