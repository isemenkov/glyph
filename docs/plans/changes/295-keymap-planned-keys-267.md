# Change 295 Implementation Plan — Landed keys out of "Planned keys"

Change 267 landed `>` / `<` and insert `S-tab` and added them to the
keymap tables of [keymap.md](../../keymap.md), but left their rows in
"Planned keys", which lists only keys of changes not yet landed.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[267](267-indent-and-dedent.md).

## Scope recap

- `docs/keymap.md`: remove the two "Planned keys" rows of change 267.
- Change 267's plan stays as it is: a landed plan is a record.

Out of scope: any code; other rows of the table, which belong to
changes still planned.

## Sources of truth

- `docs/keymap.md`: "Each moves into the tables above when its change
  lands".
- `crates/glyph-config/src/default_keymap.toml`: `>`, `<`, `S-tab`
  bound.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Docs only | No code changes |
| Version | None (docs-only) | Markdown alone skips the bump and changelog |

## Files created / modified

- `docs/keymap.md`, `docs/roadmap.md`.

## Phase A — Docs

The two rows removed.

## Tests

None (Markdown only).

## Definition of done

- "Planned keys" has no row of a landed change; roadmap row and status
  filled.

## Open risks to watch during implementation

- None.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done.

| Deferred | Why | Where it would go |
|---|---|---|
