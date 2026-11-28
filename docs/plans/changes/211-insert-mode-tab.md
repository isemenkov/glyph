# Change 211 Implementation Plan — Tab in insert mode

The maintainer reports that `tab` in insert mode inserts nothing. The
`[insert]` keymap has no `tab` binding, and an unbound key types its
text only when that text is printable (`input::printable`); `\t` is a
control character, so the key is dropped. Space works because it is
printable. The fix adds an `insert_tab` command, bound to `tab` in
insert mode, that inserts one indentation step of the document's indent
unit at every cursor.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(indent unit, insert mode), [config.md](../../architecture/config.md)
(keymap), changes [134](134-snippet-tabstops.md) (snippet `tab`) and
the completion popup's `tab` accept.

## Scope recap

In scope:

- **Command `insert_tab`** (insert mode, editing): at every cursor of
  the focused view, a tab when the document's indent unit is `Tab`;
  with `Spaces(n)`, spaces up to the next multiple of `n` display
  columns (tabs before the cursor counted at the tab width), so `tab`
  lines text up on indent stops like the indentation `ret` produces.
- **Binding**: `tab = "insert_tab"` in `[insert]` of the default
  keymap. The completion menu (accept) and an active snippet session
  (next stop) keep taking `tab` first, as today.
- **Snippets**: `insert_tab` counts as a replacing command, so with a
  placeholder selected it types over it, like typed text.
- **Docs**: `editing-model.md` (insert-mode `tab`), `config.md` keymap
  defaults if listed, `CHANGELOG.md`, roadmap.

Out of scope:

- `S-tab` dedent in insert mode, and indenting selected lines with
  `tab` (normal mode `tab` stays `jump_forward`).
- A config key to force tabs or spaces; the detected unit decides.
- Typing other control characters as text.

## Sources of truth

- `crates/glyph-editor/src/input.rs`: `printable`, the insert-mode
  `Action::Type` fallback.
- `crates/glyph-editor/src/editor.rs`: `type_text` (cursor insert via
  `pairs::transaction`, `take_placeholder`, unsealed undo merging).
- `crates/glyph-editor/src/indent.rs`: `IndentUnit`;
  `crates/glyph-editor/src/move_text.rs`: `unit_width`,
  `ctx.tab_width()`.
- `crates/glyph-editor/src/popup.rs`: completion and snippet `tab`
  handling before the keymap.
- `crates/glyph-editor/src/snippet.rs`: `REPLACING`.
- `crates/glyph-config/src/default_keymap.toml`: `[insert]`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | A fix: a basic editing key that does nothing today; asked as a bug ("make the best") |
| What `tab` inserts | The document's indent unit: `\t` in tab-indented files, spaces in space-indented ones | Keeps a file's indentation consistent; matches what `ret` already inserts |
| Spaces: fixed `n` or to next stop | To the next multiple of `n` display columns | Aligns text on indent stops from any column, as VS Code, Vim `softtabstop` and Zed do |
| Instead: let `\t` pass `printable` in insert mode | No | Always a literal tab, ignoring the file's indentation; mixes tabs into space-indented files |
| Undo | Same as typed text: not sealed, merges with typing | `tab` is part of typing |
| Multiple cursors | Each cursor gets its own width from its own column | Each cursor lands on its next stop |
| Version bump | Next patch, untagged | Fix; the new default binding only fills a key that did nothing |

## Files created / modified

- `crates/glyph-editor/src/indent.rs`: `insert_tab` command and the
  width helper, unit tests.
- Command registration where insert-mode editing commands live
  (alongside `insert_newline`).
- `crates/glyph-editor/src/snippet.rs`: `insert_tab` in `REPLACING`.
- `crates/glyph-config/src/default_keymap.toml`: `[insert] tab`.
- `crates/glyph-editor/tests/indent.rs`: key-level tests.
- `.dev/config/keymap.toml` commented copy, if it lists the defaults.
- `docs/architecture/editing-model.md`, `docs/architecture/config.md`
  (if it lists insert keys), `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Command

- `insert_tab`: refuses on a read-only document like typing
  (`writable`), takes a selected placeholder, builds one insert per
  cursor (tab, or `n - col % n` spaces), applies unsealed, cursors after
  the inserted text. Outside insert mode it does nothing.

## Phase B — Binding and snippets

- `tab = "insert_tab"` in `[insert]`; `insert_tab` in `REPLACING`.

## Tests

- Tab-indented document: `tab` inserts `\t` at the cursor, mid-line too.
- `Spaces(4)` document: at column 0 four spaces; at column 2 two; at
  column 4 four; after a leading `\t` (tab width 4) at column 4 four.
- `Spaces(2)` document: two spaces at column 0.
- Two cursors on different columns each reach their own next stop.
- Typing `a`, `tab`, `b` then one undo removes all three (one step).
- Completion menu open: `tab` accepts, inserts no tab (existing test
  kept passing or added).
- Snippet session: `tab` moves to the next stop; with the last stop
  passed, `tab` inserts indentation.
- Read-only document: `tab` changes nothing.
- Keymap: default `[insert]` maps `tab` to `insert_tab`.

## Definition of done

- `tab` in insert mode inserts the indent step; completion and snippet
  `tab` unchanged.
- `make ci` passes.
- Version raised one patch in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with a Fixed line (`tab` in
  insert mode inserts indentation).
- `editing-model.md` and the roadmap row updated.

## Open risks to watch during implementation

- Users who bound `tab` in `[insert]` themselves keep their binding
  (user keymap wins); check no conflict error arises from a prefix.
- Display column of a cursor after wide graphemes: count columns the
  same way the renderer does for tabs; wide chars count as their width
  if a helper exists, else as one, recorded in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Keymap defaults in `config.md` if listed | Row added to `docs/keymap.md` instead | `config.md` lists no insert keys; `docs/keymap.md` holds the default bindings, and a test checks it lists every one |
| New key-level tests only | Three existing snippet tests (`tab` after the session ends, with the experiment off) changed to expect the indent step | They asserted the old behaviour, `tab` inserting nothing |
| — | Registry, keymap and palette counts raised by one (`BUILTIN` length, test lists, three `glyph-ui` palette snapshots) | One more command and binding |
| Wide graphemes counted if a helper exists | Each char counts its `unicode-width` width (combining marks zero) | `unicode-width` is already a `glyph-editor` dependency |

## Status

Done in 0.12.1 (untagged). `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| `S-tab` dedent in insert mode | Not asked; separate behaviour | Own change |
