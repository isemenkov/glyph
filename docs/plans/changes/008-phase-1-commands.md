# Change 008 Implementation Plan — Phase 1 commands

Step S07 of the [implementation plan](../../implementation-plan.md#editor-state-and-commands):
the first built-in commands of `glyph-editor`, run through the
`Editor` / `Context` of change [007](007-editor-documents-views-modes.md).
Grapheme-safe `h j k l`, line start / end, `i a o`, `Esc`, delete,
backspace, newline, undo and redo, plus typing text in insert mode.
The change fixes the cursor model (block in normal mode, gap in insert
mode) that `core.md` leaves to commands. Tested as text + selections +
command → text + selections, no window.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md),
[core.md](../../architecture/core.md),
[testing.md](../../architecture/testing.md), changes
[003](003-rope-and-positions.md), [004](004-selections-and-transactions.md),
[005](005-undo-tree.md) and [007](007-editor-documents-views-modes.md).

## Scope recap

In scope:

- Cursor model: normal-mode block ranges, insert-mode gap cursors, the
  clamp rules between them, in a new `cursor` module.
- Commands (Helix-style names): `move_char_left`, `move_char_right`,
  `move_line_down`, `move_line_up`, `goto_line_start`,
  `goto_line_end`, `insert_mode`, `append_mode`, `open_below`,
  `normal_mode`, `delete_selection`, `delete_char_backward`,
  `delete_char_forward`, `insert_newline`, `undo`, `redo`.
- `Editor::insert_text(text, now)`: typed text at every cursor.
- `Editor::with_builtin_commands()` and `commands::builtin()`.
- Every command acts on every range of the selection, though phase 1
  input only makes one.
- Count for motions, undo and redo.
- Test notation for text + selections; unit and property tests.
- `editing-model.md`, `core.md`, `testing.md`, `implementation-plan.md`
  updated.

Out of scope:

- Default key bindings: S08, which owns the keymap format and its
  built-in defaults (see decision "Bindings").
- Sticky column for `j k`, display-width columns (tabs, wide chars),
  word and other motions: S18.
- `O`, `I`, `A`, `c`, `x`, `r`, yank / paste: S17, S18, S15.
- Select mode and extending motions: S17.
- Document line ending for `o` and newline (always `\n` here): S13.
- Auto-indent on newline: S21.
- Insert-mode bindings for arrows: S11 (the motions already work on
  gap cursors).

## Sources of truth

- [editing-model.md](../../architecture/editing-model.md): select then
  act, multiple selections as the base case, commands apply effects
  through `Context`.
- [core.md "Selections"](../../architecture/core.md#selections): gap
  indices, "block-cursor and one-grapheme-wide rules belong to
  commands (S07)"; [Graphemes](../../architecture/core.md#graphemes)
  for the boundary helpers; [History](../../architecture/core.md#history)
  for what undo restores.
- Vim `h j k l`, `0`, `$`, `i a o` for the normal-mode rules (cursor
  on line content); Helix `Esc` (cursor stays); Helix `helix-term`
  `commands.rs` and its `#[|]#` test notation, MPL-2.0: read for shape
  only, nothing copied.
- No new dependency: std, `glyph-core`, `proptest` (dev, present).

## Decisions

### Cursor model

| Decision | Proposal | Why |
|---|---|---|
| Normal mode | Each range a cursor commands leave covers exactly one grapheme, the *block*: `[p, next_grapheme_boundary(p))`. `p` is on line content; on a line break only when the line has no content. On the empty last line (empty text, or text ending in a break) the cursor is the *end cursor* `point(len_chars)`, the only empty range normal mode allows | Select then act: `delete_selection` on a block deletes the char under the cursor, as Helix `d` / Vim `x`. Clusters (`e` + U+0301, ZWJ emoji, `\r\n`) are one block. Rule holds for what S07 commands produce; S17 extending motions make longer ranges |
| Insert mode | Each cursor an empty range (gap); text goes in at the gap | Typing and backspace act at a point; no "before or after the block" question |
| Lines | Rope lines as they are: the empty line after a final break is a line, reachable with `j` and shown (VS Code, Emacs), not hidden as in Vim | Same line numbers as `ropey`, LSP and Tree-sitter, so S20 / S22 need no off-by-one rule; `o` on the last line of a text without a final break lands on that line, and `Esc` there has a place to stay. Vim hides it only because it strips the final line ending, which S13 keeps instead |
| Cursor position of a range | Gap: its head. Block or longer range: the grapheme at its head side (`prev_grapheme_boundary(head)` when forward, `head` when backward) | One rule reads any range, also one mapped from another view or restored by undo |
| `Esc` (`normal_mode`) | Gap at `p` → block on the grapheme after `p`; only when `p` is at the content end of a line with content, block on the grapheme before it; on the empty last line the end cursor | The cursor moves only when it must leave the line break: `i` then `Esc` is identity (Vim moves left, a known wart), as in Helix, whose interaction model Glyph follows |
| `i` / `a` | `insert_mode`: gap at the block start. `append_mode`: gap at the block end; on an empty line's break, at its start; on the end cursor, at the text end | `a` at the line end appends to the line, not to the next one |
| `o` | `open_below`: insert `\n` at the end of each cursor line's content, gap after it, insert mode | Vim `o`; one transaction for all cursors |
| `h l` | Move by graphemes within the line content, stop at its ends; count steps | Vim; crossing lines is `j k` / later motions |
| `j k` | Keep the grapheme column, clamp to the line's last content grapheme (normal) or its content end (insert); count lines; stop at first / last line | Display-width and sticky column need S10 / S18 |
| `0` / `$` | `goto_line_start`: first grapheme; `goto_line_end`: last content grapheme (normal) or content end (insert) | Vim `0` / `$` |
| Normalising after undo / redo | `undo` / `redo` commands run in normal mode and re-clamp the restored selection to blocks with `set_selection` | History restores the selection before the step, which for typed text is an insert-mode gap |
| Where | `cursor.rs`: pure functions over `RopeSlice` (`cursor_pos`, `block_at`, `gap_to_block`, `line_content_end`, `motion_lines`), unit tested alone | Commands stay short; S17 / S18 reuse them |

### Commands

| Decision | Proposal | Why |
|---|---|---|
| Typing | `Editor::insert_text(&str, now) -> Result<bool, EditorError>`: in insert mode inserts at the cursor position of every range of the focused view (a block, e.g. after focus moved during insert mode, is read through `cursor_pos`, never replaced) and leaves gaps after the text; no registry entry, no seal. Outside insert mode or with empty text: nothing, `Ok(false)` | Typed text is data, not a command name; the keymap (S11) sends unbound text events here. Not sealing keeps typing one undo step until a pause or command. A stray text event in normal mode must not break the block rule or edit; no new error variant needed |
| Deletes | `delete_selection` (normal): delete each range, then block at its start. `delete_char_backward` / `_forward` (insert): delete the grapheme before / after each gap, nothing at the text start / end | A block on an empty line covers its break, so `d` there joins lines (Helix) |
| Newline | `insert_newline`: `\n` at each gap | Line ending of the document comes with S13 |
| Undo / redo | `undo` / `redo`: `count` steps, stop early at root / leaf, then normalise | Vim `3u` |
| Multi-range | All commands use `Transaction::change_by_selection` / `Selection::transform`, never only the primary | Multi-selections are the base case; free now, needed in S17 |
| Registration | `commands::builtin() -> impl Iterator<Item = Command>`; `Editor::with_builtin_commands()`; `Editor::new()` keeps an empty registry | 007 tests and test-only commands keep an empty registry; the binary takes the built-ins |
| Bindings | Not in this change; S08 builds the default keymap from these names and checks them against the registry | 007 put "default bindings" in S07, but no keymap type exists before S08; a binding table here would be thrown away. Changes the step list (`implementation-plan.md` S07 / S08 rows) |
| Errors | No new variant; commands propagate `EditorError` from `Context` | Every failure is an internal bug (bad transaction), already covered |
| Version bump | Patch, `0.1.7` → `0.1.8`, untagged | New backwards-compatible code before 1.0; not reachable from the binary yet; no tag asked for |

### Tests

| Decision | Proposal | Why |
|---|---|---|
| Notation | Test-only parser / printer in `crates/glyph-editor/tests/common/`, used by the integration tests: `#[`…`]#` the primary range, `#(`…`)#` others, `\|` marks the head; `#[\|]#` a gap. `"he#[l\|]#lo"` is a block on the first `l`. `cursor.rs` unit tests use plain char indices | Readable cases; same idea as Helix, own code. Text with `#[` is not needed in tests |
| Case form | `case(mode, before, command, after)` runs one command on a fresh editor and compares the printed text + selection | One line per case, as the S07 definition of done asks |

## Files created / modified

Created:

- `crates/glyph-editor/src/cursor.rs`
- `crates/glyph-editor/src/commands.rs` (built-in commands, `builtin()`)
- `crates/glyph-editor/tests/common/mod.rs` (notation)
- `crates/glyph-editor/tests/commands.rs` (cases, property test)
- `docs/plans/changes/008-phase-1-commands.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.8`; `Cargo.lock`.
- `crates/glyph-editor/src/lib.rs`: modules, re-exports.
- `crates/glyph-editor/src/editor.rs`: `insert_text`,
  `with_builtin_commands`.
- `docs/architecture/editing-model.md`: "Cursor model" and "Built-in
  commands" sections.
- `docs/architecture/core.md`: "Selections" points to the cursor model.
- `docs/architecture/testing.md`: `glyph-editor` row, notation.
- `docs/implementation-plan.md`: S07 without bindings, S08 builds the
  default keymap.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.8` section.

## Phase A — Cursor model

1. `cursor.rs` functions; version `0.1.8`.
2. Unit tests on ASCII, multi-byte, clusters, `\r\n`, lone `\r`,
   empty lines, empty text, text with and without a final break.
   `make test`.

## Phase B — Test notation

1. Parser / printer, round-trip unit tests, `case` helper.

## Phase C — Commands

1. Motions, mode commands, deletes, newline, undo / redo,
   `insert_text`, `builtin()`, `with_builtin_commands()`.
2. Case tests per command; property test. `make test`.

## Phase D — Docs and checks

1. `editing-model.md`, `core.md`, `testing.md`,
   `implementation-plan.md`; `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci`.
3. Diff mutation run (new modules in a pure crate) after approval;
   skipped this session by the maintainer, so the row stays
   `implemented, mutation run pending`.
4. Clear the incremental cache.

## Tests

Case tests (`tests/commands.rs`), each in both a plain and a
multi-byte / cluster variant where it matters:

- `h l`: move one grapheme; stop at line start / last content
  grapheme; over `e` + U+0301, a ZWJ emoji and a flag in one step;
  count 3; on an empty line no move.
- `j k`: keep the grapheme column; clamp on a shorter line; to and
  from empty lines; stop at first / last line; onto the empty last
  line as the end cursor and back; `\r\n` and lone `\r` lines; count.
- `0 $`: on content, on an empty line, on the last line without a
  break, on the empty last line.
- `i a`: gap at block start / end; `a` on an empty line stays before
  its break; empty text.
- `o`: middle line, last line without a break, empty text; two
  cursors give two new lines in one undo step.
- `Esc`: gap mid-line → block after it; gap at line start → block
  at it; gap at the content end → block before it; gap on an empty
  line → its break; gap on the empty last line → end cursor; `i`
  then `Esc` is identity; `a`, typing, `Esc` leaves the block on the
  char after the typed text inside a line, on the last typed char at
  the line end.
- `d`: one grapheme, a cluster, an empty line's break (lines join),
  the last grapheme of the text (block moves back), the end cursor
  and empty text (no change, no history entry).
- Backspace / delete in insert mode: inside a line, across `\r\n`
  (both chars), at text start / end (no change).
- Newline and `insert_text`: at one and two gaps; at a block left by
  a focus change (inserted before it, gap after the text);
  `insert_text` in normal mode and with empty text returns false and
  changes nothing; typing then a
  pause gives two undo steps, typing within the pause one.
- `undo` / `redo`: after insert-mode typing and `Esc` the restored
  selection is a block; count 2; at root / leaf no error.
- Two ranges for every command: both move / edit, one transaction.
- `with_builtin_commands()` registers every name once; each has a
  non-empty doc line.

Unit tests (`cursor.rs`): every function on the inputs of Phase A.
Notation tests: parse → print round-trip, gap / forward / backward /
multi-range, malformed input panics in the test helper only.

Property test (`proptest`, `tests/commands.rs`): generated text
(multi-byte, clusters, mixed breaks), a random sequence of built-in
commands, `insert_text` and mode switches with random counts:

- after every step every range lies on grapheme boundaries and in
  bounds;
- in normal mode every range is a block per the rules (or
  the end cursor on the empty last line); in insert mode every
  range is a gap;
- undo until the root restores the original text.

Checks: `make ci` (`df -h /` first); diff mutation run deferred (see
Phase D).

## Definition of done

- `glyph-editor` registers the sixteen commands above through
  `with_builtin_commands()` and exposes `Editor::insert_text`; no
  panics on any input.
- All listed tests pass.
- `editing-model.md`, `core.md`, `testing.md`, `implementation-plan.md`
  updated and agreeing on the cursor model and where bindings live.
- Root `Cargo.toml` version `0.1.8`; `CHANGELOG.md` has
  `## [0.1.8] - <date> (untagged)` with an `Added` entry for the
  phase 1 commands and typing.
- `make ci` green; `cargo deny` passes; incremental cache cleared.
- Plan status filled, roadmap row `implemented, mutation run pending`
  (or `landed` once a diff run passes).

## Open risks to watch during implementation

- Other views' selections are mapped by `Editor` and may stop being
  blocks (a block whose char another view deleted becomes empty).
  Commands read any range through `cursor_pos`, so this is harmless;
  if S10 needs blocks for drawing, normalise on focus then.
- `j k` without a sticky column loses the column through short lines;
  accepted until S18.
- Grapheme stepping inside a huge cluster is slow (core.md limits);
  `h l` inherit it until the scan cap lands.
- `delete_selection` joining lines on an empty line differs from Vim
  `x`; recheck when `x` / `c` land (S17).
- Each integration test file compiles `tests/common` on its own, so
  helpers one file does not use need `#[allow(dead_code)]`, as in
  `glyph-core`'s `tests/common`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `cursor.rs`: `cursor_pos`, `block_at`, `gap_to_block`, `line_content_end`, `motion_lines` | Also `clamp`, `line_last`, `place` (`place(.., Normal)` is `gap_to_block`), `normalize`, `append_gap`, `char_left`, `char_right` | One clamp rule serves `Esc`, motions and settling after edits; the plan's names were a sketch |
| Cursors after an edit not specified beyond "gap after the text" / "block at its start" | Edits settle cursors: blocks re-made in normal mode; in insert mode a gap left inside a grapheme moves to the boundary after it (inserts) or before it (deletes) | Typing `e` before a combining mark or deleting between `\r` and `\n` joins graphemes; the property test's boundary rule needs this |
| Insert-mode commands outside insert mode not specified | `insert_newline` and the char deletes also work in normal mode and leave blocks | Any registered command can be run in any mode; the block rule must hold |
| `o` one transaction | `open_below` switches to insert mode before its edit, so it and the typing after it are one undo step | Vim `o` + text undoes as one; found while writing the two-cursor case |
| Notation round-trip tests | In `tests/commands.rs`; the editor helper in `tests/common` is `setup` | `editor` clashed with local bindings in tests |

## Status

Planned 2026-11-02. Open decisions settled 2026-11-02 (maintainer:
"make the best"): Helix-style `Esc` that moves only off a line
break, the empty last line kept as a line with an end cursor,
`insert_text` a no-op outside insert mode, bindings moved to S08.
Implemented 2026-11-02 as `0.1.8` (untagged): sixteen built-in
commands, `Editor::insert_text`, the cursor model; `make ci` green.
Diff mutation run pending.

| Deferred | Why | Where it would go |
|---|---|---|
| Default bindings | Need the keymap type | S08 |
| Sticky / display-width column | Needs view state and render widths | S18, S10 |
| Document line ending on newline | Needs file loading | S13 |
| Diff mutation run | Skipped this session by the maintainer | Next session with mutation testing |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
