# Change 262 Implementation Plan — Delete the word or line start in insert mode

In insert mode `C-w` deletes the word before each cursor and `C-u`
everything from the cursor back to the line's first non-blank
character, as in Vim, Helix and a shell. Glyph's prompts already have
both keys; the text does not, so `C-w` and `C-u` do nothing there.

Was under "Not yet a command" in [keymap.md](../../keymap.md); its keys
are reserved under "Planned keys" there.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands)
and the word classes of `edit/motion.rs`.

## Scope recap

- `delete_word_backward`, insert key `C-w`: from each cursor, skips
  the spaces and tabs before it, then deletes back over one run of one
  word class (letters, digits and `_`, or punctuation), as `b` would
  move. Never crosses a line break, except when the cursor is at the
  line's start: then it deletes the line break, as `backspace` does.
- `delete_to_line_start`, insert key `C-u`: deletes from each cursor to
  the line's first non-blank character; when the cursor is at or before
  it, to the line's start; at the line's start, the line break.
- Both work on every cursor, snap to graphemes and join the insert's
  undo step, as `backspace` does. Overlapping deletions of two cursors
  merge. In normal and select mode they do nothing (they are insert
  commands only, like `insert_tab`).

Out of scope: the prompts' `C-w`, `A-backspace` / `C-backspace`, and
deleting the word after the cursor.

## Sources of truth

- Vim `i_CTRL-W`, `i_CTRL-U` with `backspace=indent,eol,start`.
- Helix `delete_word_backward`, `kill_to_line_start`.
- `crates/glyph-editor/src/edit/motion.rs`: `class_of`, `Class`.
- `crates/glyph-editor/src/commands.rs`: `delete_char_backward`,
  `edit_cursors`, `settle_cursors`.
- `crates/glyph-editor/src/line.rs`: the prompts' `delete_word_back`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, not an experiment | Maintainer's answer; habit from Vim, Helix and shells |
| Keys | `C-w`, `C-u` in `[insert]` | Free there, the same keys as the prompts; unbound `C-` keys type nothing, so no behaviour changes |
| Word | The word classes of `w` / `b`, not whitespace | In code `foo.bar` deletes `bar` first, as Vim and Helix; the prompts keep whitespace words, which fit paths and queries |
| `C-u` and indentation | Stops at the first non-blank character first | Keeps the indentation on the first press, as Helix and Vim |
| At the line's start | Deletes the line break | As `backspace`, Vim with `backspace=eol` and Helix |
| Auto-pairs | Not applied | A deleted `(` before a lone `)` is the user's word, not an empty pair |
| Names | `delete_word_backward`, `delete_to_line_start` | Match `delete_char_backward` |
| Version | Next patch, untagged | A new feature, backwards compatible |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (two commands and registry
  entries; the word scan from `motion.rs` if it fits there),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (insert table, rows off "Planned keys"),
  `docs/architecture/editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands and keys

The two commands with unit tests, registry entries, keys, docs.

## Tests

- `C-w` after `foo.bar` deletes `bar`, then `.`, then `foo`; after
  `foo   ` deletes the spaces and `foo`; on an indented blank prefix
  deletes the indentation; at a line's start joins the lines.
- `C-u` in `    let x|` leaves `    |`, again leaves `|`, again joins.
- Several cursors, one of them in the other's word: one deletion, no
  error. A combined grapheme is never split.
- Typing `abc C-w` then `esc` and `u` undoes the whole insert.
- Normal mode: nothing changes. Read-only document refused.
- The keymap test that `keymap.md` lists exactly the default bindings.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `C-w` and `C-u` work in insert mode as above.
- `CHANGELOG.md` has an Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A key binding in `[insert]` may shadow `C-w` / `C-u` handling that a
  popup (completion, signature help) does on its own; check both
  popups still behave.
- Window managers or the GUI layer may catch `C-w`; check the key
  reaches the editor.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.13.27 (untagged). Both commands share one helper in
`commands.rs` that merges overlapping deletions; the word scan uses
`motion::step` and `motion::first_nonwhitespace`. Popups pass `C-w` and
`C-u` on to the keymap in insert mode (hover, which takes `C-u`, closes
on the key that enters insert mode). Whether a GUI layer or window
manager catches `C-w` was not checked outside the tests.

| Deferred | Why | Where it would go |
|---|---|---|
