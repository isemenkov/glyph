# Change 267 Implementation Plan — Indent and dedent with `>`, `<` and `S-tab`

`>` indents the lines of each selection one step and `<` dedents them,
with a count for more steps; in insert mode `S-tab` dedents the
cursor's line. Today only `A-h` / `A-l` (moving text) indent, and
insert mode has no dedent.

Deferred in changes [131](131-move-text.md) and
[211](211-insert-mode-tab.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#indentation) and
`edit/indent.rs`.

## Scope recap

- `indent` (`>`): every line a range touches, blank ones aside, gets
  `count` indentation units at its start (the document's detected unit:
  a tab or N spaces).
- `unindent` (`<`): every touched line loses up to `count` units of
  leading whitespace; a tab counts as one unit, spaces up to the unit
  width.
- `unindent` in insert mode (`S-tab`): the same for each cursor's
  line, the cursor staying on its text.
- Ranges keep covering the same text. One undo step; in insert mode it
  joins the insert's step. Read-only refused.

Out of scope: reindenting by the indent queries (`=` formats through
the server), and changing `A-h` / `A-l`.

## Sources of truth

- Helix `indent` / `unindent`; Vim `>` `<` and `i_CTRL-D`.
- `crates/glyph-editor/src/edit/indent.rs`: `IndentUnit`, `detect`.
- `crates/glyph-editor/src/edit/move_text.rs`: indenting selected lines
  sideways.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `>` / `<` in `[normal]`, `S-tab` in `[insert]` | Free; the keys of Vim, Helix and Kakoune; `S-tab` is the reverse of `tab` |
| Names | `indent`, `unindent` | Helix's names |
| Blank lines | Not indented | No trailing whitespace |
| `A-h` / `A-l` | Kept | They move a selection inside a line too; `>` `<` only indent |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/edit/indent.rs` (the two commands),
  `src/commands.rs` (registry), `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands and keys

The commands with unit tests, registry, keys and docs.

## Tests

- `>` on two lines with spaces and with tabs; `3>`; blank lines kept
  empty; `<` with fewer spaces than a unit removes those; `<` on an
  unindented line changes nothing.
- Two selections on one line indent it once.
- `S-tab` in insert mode keeps the cursor on its character and joins
  the insert's undo step.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `>`, `<` and insert `S-tab` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Mixed tabs and spaces in one line's indentation: `<` removes from
  the start whatever makes up one unit; recorded if it reads wrong.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The two commands in `edit/indent.rs` | The commands there; the line shifting of `move_text_left` / `_right` split out of `move_text.rs` as `shift_lines` (ranges kept) and `shift_changes` (the edits) and called by both | One implementation of indenting lines instead of a copy; `A-h` / `A-l` behave as before |
| `indent` acting on selections in insert mode | Both commands act on the line of each cursor in insert mode | Symmetry with `unindent`'s `S-tab`; `indent` has no insert key |
| — | `tests/commands.rs`, `tests/keymap.rs` counts and `tests/prompt.rs` (`u` `tab` no longer completes to `undo` alone, now `und`) updated | New command names and bindings |

## Status

Done: version 0.13.26 (untagged). `cargo nextest run -p glyph-editor
-p glyph-config` and `make lint` pass; the full check is left to `CI`.
The open risk (mixed tabs and spaces) behaves as planned: `<` takes a
leading tab as one unit, else up to the unit's width of spaces.

| Deferred | Why | Where it would go |
|---|---|---|
