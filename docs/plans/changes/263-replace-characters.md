# Change 263 Implementation Plan — Replace characters with `r`

`r` followed by a character replaces each character of each selection
with that character: on a cursor, the one under it. Vim, Helix and
Kakoune all have it on `r`; Glyph's `r` is free in normal mode, and
`R` already replaces selections with the register.

Was under "Not yet a command" in [keymap.md](../../keymap.md); its keys
are reserved under "Planned keys" there.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands)
and the character wait that `f`, `t` and surround use
(`Context::wait_for_char`).

## Scope recap

- `replace_char`, normal key `r`: waits for the next key; the character
  it types replaces every grapheme of every range. Line breaks inside a
  range stay. `esc` or a key that types nothing cancels.
- The ranges cover the replaced text after; the mode stays (select mode
  stays select). One undo step. Refused in a read-only document. No
  count: the selection sets how much is replaced.
- While waiting, the status bar shows the pending `r`, as for `f`.

Out of scope: replacing with a line break (`r ret`) and a replace mode
that types over text (Vim's `R`, which Glyph's `R` already is not).

## Sources of truth

- Helix `replace` (`helix-term/src/commands.rs`): graphemes replaced,
  line breaks kept.
- `crates/glyph-editor/src/command.rs`: `wait_for_char`, `char_arg`.
- `crates/glyph-editor/src/edit/surround.rs`: `surround_add` as the
  pattern of a command waiting for a character.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, not an experiment | Maintainer's answer; a core letter in Vim, Helix and Kakoune |
| Key | `r` in `[normal]` | Free; matches `R` (design rule 3); `r` in the git log and explorer is in their own tables |
| Name | `replace_char` | `replace` is already the typed `:replace` |
| Count | Ignored | The selection gives the extent, as in Helix and Kakoune; Vim's `3rx` is `3l` then `r` here |
| Unit | Graphemes, one character each | `é` as `e` plus a combining mark becomes one character, not two |
| Line breaks | Kept | Replacing a multi-line selection must not join its lines |
| Version | Next patch, untagged | A new feature, backwards compatible |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (command and registry entry),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (normal table, row off "Planned keys"),
  `docs/architecture/editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Command and key

The command with unit tests, its registry entry, key and docs.

## Tests

- `r x` on a cursor replaces one character; on `abc` gives `xxx`; on a
  two-line selection keeps the line break; on a combined grapheme gives
  one `x`; on a CRLF document keeps `\r\n`.
- Several selections in one undo step; select mode stays.
- `r esc` changes nothing and clears the pending key.
- Read-only document refused.
- The keymap test that `keymap.md` lists exactly the default bindings.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `r` replaces as above.
- `CHANGELOG.md` has an Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A wide character (CJK) replacing narrow ones changes the line's
  width; columns of other cursors move, which is expected.
- The block cursor over a line break: `r` on it must replace nothing
  rather than the line break.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Unit tests in `commands.rs` | Editor tests in a new `crates/glyph-editor/tests/replace_char.rs`, one more for `.` repeating `r x` | The behaviour goes through keys, the wait and undo; the editor tests drive those |
| `r ret` out of scope | `r ret` (a typed line break) changes nothing, as `esc` | Out of scope as a replacement; cancelling keeps the text safe |
| Files listed | Also `tests/keymap.rs` (binding counts), `tests/commands.rs` (command list), `tests/labels.rs` and the three `glyph-ui` palette snapshots (`245` to `246` commands) | Every command and binding is counted there |
| Not named | Binding `r` takes it out of the safe jump labels: auto-jump now labels with `q` and `z`; `editing-model.md` and the changelog say so | Safe labels are the `jump-labels` keys unbound in normal mode, read from the live keymap |

## Status

Done in 0.13.31 (untagged). `cargo nextest run -p glyph-editor -p
glyph-config` and `-p glyph-ui` pass in the dev container; `make lint`
clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
