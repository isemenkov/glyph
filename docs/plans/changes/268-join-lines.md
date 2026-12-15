# Change 268 Implementation Plan — Join lines with `J`

`J` joins the lines of each selection, or a cursor's line with the
next, into one line with a single space where each line break and the
next line's indentation were. `A-J` does the same and selects the
inserted spaces. Vim, Helix and Kakoune have it; Glyph has no command.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands).

## Scope recap

- `join_selections` (`J`): for each range, every line break inside it
  (or, for a range on one line, the break at its line's end) and the
  whitespace around it become one space. No space when the next line
  is empty or starts with `)`, `]` or `}`; trailing whitespace of the
  joined line goes too.
- A count joins that many lines below a cursor.
- `join_selections_space` (`A-J`): the same, then the ranges select the
  inserted spaces, for changing them.
- One undo step. Read-only refused. The last line joins nothing.

Out of scope: removing comment markers of the joined line.

## Sources of truth

- Helix `join_selections`, `join_selections_space`; Vim `J`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `J`, `A-J` in `[normal]` | Free; Helix's keys |
| Names | `join_selections`, `join_selections_space` | Helix's names |
| No space before a closing bracket | Yes | Vim's rule; joining `foo(\n  a\n)` gives `foo( a)` otherwise |
| Count | Lines below a cursor | As Vim; a selection already says which lines |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (two commands, registry),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands and keys

The commands with unit tests, registry, keys and docs.

## Tests

- Cursor on `a` over `a\n    b` gives `a b`; selection over three lines
  gives one; before an empty line and before `)` no space; CRLF breaks.
- `3J`; the last line unchanged; several cursors on adjacent lines.
- `A-J` selects each inserted space.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `J` and `A-J` join as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Two cursors on consecutive lines join overlapping breaks; they must
  merge into one edit, not fail.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Commands in `commands.rs` | In a new `crates/glyph-editor/src/edit/join.rs` (`edit::join`), registered in `commands.rs`; `code-map.md` names it | As `edit/comment.rs` and `edit/indent.rs`: line edits live under `edit/`, `commands.rs` holds the registry |
| Count "as Vim" | `3J` joins the cursor line and the 3 lines below it; plain `J` is one below. A count on a range over several lines changes nothing | The scope text and the Decisions row disagreed; the maintainer asked for the best: a count of lines below matches the scope and `x`'s count, with no `1J` = `2J` special case |
| Not named | No space either when the joined line has no text yet (an empty or blank first line) | Otherwise joining an empty line gives a line starting with a space; Vim does the same |
| Not named | `join_selections_space` in insert mode maps the gaps as `join_selections` | Ranges over the spaces would break insert mode's gap cursors (found by the cursor-model property test) |
| Not named | A space followed by a combining mark is selected with it | Ranges snap out to grapheme boundaries (found by the cursor-model property test; its seed is kept in `proptest-regressions/commands.txt`) |
| Unit tests in `commands.rs` | Editor tests in a new `crates/glyph-editor/tests/join.rs`, one more for `.` repeating `J` | The behaviour goes through keys, counts and undo; the editor tests drive those |
| Files listed | Also `edit.rs`, `tests/keymap.rs` (binding counts), `tests/commands.rs` (command list), `docs/architecture/code-map.md` and the three `glyph-ui` palette snapshots (`246` to `248` commands) | Every command and binding is counted there |

## Status

Done in 0.13.32 (untagged). `cargo nextest run -p glyph-editor -p
glyph-config` and `-p glyph-ui` pass in the dev container; `make lint`
clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
