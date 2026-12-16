# Change 290 Implementation Plan — Test the typed-command and fixed-key tables of the keymap doc

A test checks that the "Typed commands" table of `docs/keymap.md`
lists exactly the typed commands of `TYPED_COMMANDS` with their
aliases, and that the fixed-key tables list the keys their handlers
take where those keys are data. Change 260 found these tables had
drifted (`:lsp-messages` missing) because only the `[table]` sections
are tested.

Deferred in change [260](260-keymap-doc-gaps.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) and the keymap test of
`crates/glyph-editor/tests/keymap.rs`.

## Scope recap

- Typed commands: names, aliases and the argument column parsed from
  the table and compared with `TYPED_COMMANDS` (name, aliases, `args`).
- Fixed keys: picker actions (`Action { key, .. }` tables per kind) and
  any other fixed-key tables kept as data are compared with their
  rows. Keys matched in `match` arms only stay untested, listed in this
  plan's status.

Out of scope: moving handler keys into data for the sake of the test.

## Sources of truth

- `crates/glyph-editor/src/typed.rs` (`TYPED_COMMANDS`),
  `picker/action.rs`, `docs/keymap.md`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Test change | Keeps the doc true |
| Coverage | Data tables only | Refactoring handlers for a doc test widens scope |
| Version | Next patch, untagged | Tests are code; tooling-level change |

## Files created / modified

- `crates/glyph-editor/tests/keymap.rs`; `docs/keymap.md` if the test
  finds drift.
- `docs/architecture/testing.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Typed commands

Parse and compare, fix drift.

## Phase B — Picker actions

Parse and compare, fix drift.

## Tests

- The new tests pass; removing a row from the doc makes them fail with
  the missing name.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- Both tables tested; drift fixed.
- `CHANGELOG.md` entry under Changed (tests); `Cargo.toml` at the next
  patch, untagged; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The doc's cells combine several keys per row (`a` / `b`); the parser
  must split them as the keymap test does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Typed command argument compared with `args` | Compared by kind only (none, optional `[`…`]`, required), not by its name | The doc names arguments for readers (*file*, *number*), the code for messages (`path`, `line number`) |
| Picker rows compared with the action keys | Every action key must be in its kind's row; a row may list more | Rows also list keys handled in `match` arms (`A-J` / `A-K`, folds, grep options, `esc`) |
| "Any other fixed-key tables kept as data" | `EXPLORER_KEYS` (the explorer's `?` list) equal to the Explorer table's keys but `?`; the dashboard `MENU` keys equal to its "Run that row" keys but `1`–`9` | The two other key tables kept as data; `EXPLORER_KEYS` is the in-app list rather than the handler's keys, still a copy that can drift |

## Status

Done in 0.13.37 (untagged). No drift found: the four tests pass on
the current `docs/keymap.md`; removing a row or key from it fails them
with the missing name. Keys matched in `match` arms only stay
untested: label jump, search and node labels, text objects and
surround, the picker query, row and preview keys and the per-kind
keys beyond `actions()`, the explorer's handler, the dashboard's
movement keys, popups, prompts, questions and the mouse.

| Deferred | Why | Where it would go |
|---|---|---|
