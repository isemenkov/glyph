# Change 260 Implementation Plan — Keymap doc gaps

The maintainer asked to check `docs/keymap.md` against the code and
update it where needed. The `[table]` sections are guarded by
`the_keymap_doc_lists_every_default_binding` and match. The fixed keys
and typed commands have no test; checking them against the code found
three gaps, all from change 194 (`lsp_messages`).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [194](194-lsp-messages.md), [143](143-keymap-after-119.md).

## Analysis

| Section | Code | Doc | Finding |
|---|---|---|---|
| Typed commands | `typed.rs`: `lsp-messages`, no alias, no argument | missing | Every other typed command is listed |
| Typed commands | `typed.rs`: `grep` takes `ArgKind::Optional("text")`; without one it opens the empty project search | `grep` *text* | Written as required; `write` and `theme` use `[*…*]` for optional |
| Pickers, actions | `picker/action.rs`: `SERVER_MESSAGES` = `ret` copy; `pickers.rs` copies the row's text and closes | no row for `space L` | Every other picker kind has a row |

Checked and matching: picker query keys and `RESERVED`, prefixes, every
other picker kind's actions, `A-J` / `A-K` (`files_step`), fold and
group keys, explorer (`explorer/keys.rs`), dashboard (`dashboard.rs`),
`:` line paste (`editor/prompt.rs`), the four "Not yet a command" items
(still no such command).

## Scope recap

In scope (`docs/keymap.md` only):

- Typed commands: a `lsp-messages` row after `lsp-restart`; `grep`
  [*text*].
- Picker actions: a `Language servers (space L) | ret copy the row's
  text` row.

Out of scope: tests for the fixed-key tables (no keymap holds them;
each lives in its own handler), any key change.

## Sources of truth

- `crates/glyph-editor/src/typed.rs`,
  `crates/glyph-editor/src/picker/action.rs`,
  `crates/glyph-editor/src/pickers.rs`.
- Plan 194 ("`ret` copies it to the system clipboard").

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Picker row name | "Language servers (`space L`)" | What the picker lists, as other rows name theirs |
| `grep` argument | `[*text*]` | Optional in code; the table's notation for optional |
| Experiment or core | Neither | Docs fix, no feature |
| Version bump | None | Markdown alone: no bump, no changelog |

## Files created / modified

Created: this plan.

Modified: `docs/keymap.md`, `docs/roadmap.md`.

## Phases

1. `keymap.md`: the three edits.
2. Plan status, roadmap row.

## Tests

None run: Markdown alone (process check table: none).
`the_keymap_doc_lists_every_default_binding` reads only the `[table]`
sections, which this change does not touch.

## Definition of done

- `keymap.md` lists `:lsp-messages`, `grep` with an optional argument
  and the `space L` picker's `ret`.
- No version or changelog line (docs-only).
- Roadmap row `done`.

## Open risks to watch during implementation

None.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done. The three edits are in `keymap.md`; no deviations.

| Deferred | Why | Where it would go |
|---|---|---|
| A test for the fixed-key and typed-command tables | They are spread over handlers; the typed table could be checked against `TYPED_COMMANDS` | Its own change |
