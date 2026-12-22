# Change 264 Implementation Plan — Extend the selection by the line above

`X` selects each cursor's whole line and, pressed again, extends the
selection by the line above, as `x` does downwards. Selecting a block
of lines from its last line today means moving to its first.

Was under "Not yet a command" in [keymap.md](../../keymap.md); its keys
are reserved under "Planned keys" there.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands)
and `extend_line_below`.

## Scope recap

- `extend_line_above`, normal key `X`: a range that is not whole lines
  becomes its whole lines; a range of whole lines grows by one line
  upwards. A count grows by that many lines. The range's head is at its
  start, so the view follows the top.
- The end stays where it is: `x` then `X` selects the line below and
  above together. `X` then `x` grows the end and turns the head to it.
- Normal mode only, like `extend_line_below`; stops at the first line.

Out of scope: shrinking a line selection (`x` and `X` only grow).

## Sources of truth

- Helix `extend_line_above`.
- `crates/glyph-editor/src/commands.rs`: `extend_line_below`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, not an experiment | Maintainer's answer |
| Key | `X` | Shift is the reverse form of the letter (design rule 3); free; Helix binds nothing by default |
| Name | `extend_line_above` | Helix's name, pairs with `extend_line_below` |
| Head | At the start | The cursor shows the line that grows, so the view follows it |
| Shared code | One function for both directions | The whole-line test and line ends are the same |
| Version | Next patch, untagged | A new feature, backwards compatible |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (command, registry entry,
  `extend_line_below` sharing its code),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (normal table, row off "Planned keys"),
  `docs/architecture/editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.
  `crates/glyph-bench/fixtures/commands.rs` is a frozen benchmark input
  and stays as it is.

## Phase A — Command and key

The command with unit tests, its registry entry, key and docs.

## Tests

- `X` on a cursor selects its line, head at the start; again adds the
  line above; `3X` adds three; on the first line it stays.
- `x X` and `X x` grow both ends as described; several cursors whose
  lines meet merge as `x` does.
- The last line without a line break and an empty document.
- `extend_line_below`'s tests still pass.
- The keymap test that `keymap.md` lists exactly the default bindings.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `X` extends as above.
- `CHANGELOG.md` has an Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `extend_line_below` builds forward ranges; after `X`, `x` turning the
  head to the end must not lose the start.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Whole-line test unchanged from `extend_line_below` | The empty last line counts as a whole line too | Otherwise `X` from the end cursor would never leave it; `x` there is unchanged. The first `X` on any empty line already adds the line above, as `x` does below |
| Tests in `glyph-editor` and `glyph-config` | Also the binding counts in `tests/keymap.rs` and the count in three `glyph-ui` palette snapshots (252 to 253) | They count the bindings and commands |

## Status

Planned. Done 2026-12-22, 0.13.39 (untagged). Not tried in the GUI;
the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
