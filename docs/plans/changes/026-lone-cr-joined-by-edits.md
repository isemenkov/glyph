# Change 026 Implementation Plan — Edits never join a lone `\r` with a `\n`

Fix the failing `glyph-editor` proptest `commands_keep_the_cursor_model`
that blocks `make ci` for change 025. Its saved seed shows a real bug,
not a test flaw. An edit that puts a `\n` right after a lone `\r`, or
a `\r` right before a `\n`, makes one `\r\n` break out of two, so the
document loses a line the command meant to keep. The selection then
lands on a line break the cursor model does not allow.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md) (line breaks: `\n`,
`\r\n` and a lone `\r`), [editing-model.md](../../architecture/editing-model.md)
(cursor model, paste), [testing.md](../../architecture/testing.md)
and changes [003](003-rope-and-positions.md) and
[023](023-clipboard-and-primary-selection.md) (pasted breaks take the
document's line ending, a lone `\r` kept).

## Scope recap

The saved seed, traced by hand:

- Text `é a a \r \r\n é 👩‍💻 a é a` (`é` is `e` + U+0301). Lines:
  `éaa` ended by a lone `\r`, an empty line ended by `\r\n`, the rest.
  The first break is a lone `\r`, so the document's line ending is LF.
- `move_line_down` puts the normal-mode block on the empty line's
  `\r\n` (chars 4..6). `yank` stores `\r\n`.
- `insert_register` in normal mode is a `P`: the value ends in a break,
  so it is linewise at the start of line 1 (char 4), converted to LF:
  `\n`. Inserted right after the lone `\r` at char 3, it gives
  `éaa\r\n\r\n…`. Line 0's lone `\r` and the pasted `\n` are now one
  `\r\n`, so the pasted line does not exist: three lines before, three
  after.
- The pasted range 4..5 sits inside the new `\r\n` grapheme; snapping
  makes it 3..5, line 0's break. Line 0 is not empty, so in normal mode
  the block must sit before its break: the check at
  `tests/commands.rs:595` fails.

The same join happens elsewhere, with no test yet:

- Insert mode `enter` at the start of a line that follows a lone `\r`
  in an LF document inserts `\n` after the `\r`, so no new line
  appears.
- Typed or pasted text ending in `\r` right before a `\n`.
- Deleting everything between a lone `\r` and a `\n` (e.g. `d` on the
  only char of a line ended by `\n`, after a lone-`\r` line) joins the
  two breaks and removes one more line than was deleted.

In scope:

- A pure function in `glyph-core` that takes the text and a
  `ChangeSet` and returns one where no edit joins a lone `\r` with a
  `\n`. Where an edit would, the edit also takes the lone `\r` next to
  it and writes the document's line ending in its place, so both
  breaks stay breaks.
- `Editor::apply` (every command, typing and paste) runs it with the
  document's line ending before the history records the change.
- The saved seed committed as
  `crates/glyph-editor/tests/commands.proptest-regressions`, as
  proptest recommends.
- Tests for each case above.

Out of scope:

- Undo, redo, `reload` and `restore`: they apply recorded or loaded
  text exactly (`history.apply` directly, not `Editor::apply`), and
  must stay byte-exact.
- Changing how lone `\r` is treated: it stays a line break (core.md,
  the LSP set) and is still kept by pastes when it is in the pasted
  text.
- Tree-sitter row counts for lone `\r` (S20, core.md).

## Sources of truth

- `crates/glyph-editor/tests/commands.rs:520-640`: the proptest and
  `check`; the seed in `tests/commands.proptest-regressions`.
- `crates/glyph-editor/src/commands.rs`: `paste_from`, `paste_text`,
  `paste_spot`, `convert_line_endings` (lone `\r` kept),
  `cursor_transaction`, `settle`.
- `crates/glyph-editor/src/editor.rs`: `Editor::apply` (line 689),
  `type_text`; `reload` and `restore` use `history.apply` directly.
- `crates/glyph-core/src/change.rs`: `ChangeSet`, `Edit`,
  `from_edits`, `ops`, `map_pos`.
- `ropey` 1.6 with `cr_lines`: `\r\n` is one break, a lone `\r` is a
  break; UAX #29: `\r\n` is one grapheme.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where to fix | At the edit, in one place every command and typed text passes through (`Editor::apply`), not in each command | The join is a property of the resulting text, not of paste: `enter`, typing and deleting hit it too. One guard covers the commands that exist and those to come |
| How | Where an edit's start follows a lone `\r` and its new text (or, for a deletion, the text after it) starts with `\n`, widen the edit to take that `\r` and put the document's line ending in front of the new text. Same at the edit's end for new text ending in `\r` before a `\n`: the edit's `\r` becomes the line ending. Nothing changes when no join would happen | Both breaks stay breaks, so the line count is what the command meant. The lone `\r` next to the edit is the only text touched, and it becomes the ending the document already uses, as pasted breaks do since change 023 |
| Rejected: normalize the selection after paste | Would make the test pass but keep the lost line | Treats the symptom; `enter` and deletion keep the bug |
| Rejected: drop lone `\r` as a line break | Would end the join for good | Contradicts core.md (LSP line set) and needs its own change |
| Rejected: refuse the edit | An error for a normal key press | The user did nothing wrong |
| Function home | `glyph_core::change::keep_breaks(text, &ChangeSet, ending: &str) -> Result<ChangeSet, ChangeError>`, or a name chosen to fit the module | Pure, unit-testable, no editor types; `glyph-core` owns `ChangeSet` |
| Selections | The transaction's selection is mapped through the widened change as today (positions inside the replaced `\r` map to the edit's ends) | `Editor::apply` already maps or takes the transaction's selection; the widened edit only covers one more char |
| Seed file | Commit `tests/commands.proptest-regressions` | Keeps the case re-run first on every machine |
| Version bump | Patch, `0.1.22` → `0.1.23`, untagged | A fix before 1.0; change 025 holds 0.1.22; no tag asked for |

## Files created / modified

Created:

- `docs/plans/changes/026-lone-cr-joined-by-edits.md` (this file)
- `crates/glyph-editor/tests/commands.proptest-regressions` (already
  on disk, untracked; committed with this change)

Modified:

- `crates/glyph-core/src/change.rs`: the function and its unit tests.
- `crates/glyph-editor/src/editor.rs`: `Editor::apply` runs it.
- `crates/glyph-editor/tests/registers.rs`, `tests/commands.rs` (or
  the file each case fits): case tests below.
- `Cargo.toml`: version `0.1.23`; `Cargo.lock`.
- `CHANGELOG.md`: `0.1.23` section, `Fixed`.
- `docs/architecture/core.md`: line breaks note that an edit never
  joins a lone `\r` with a `\n`.
- `docs/architecture/editing-model.md`: the paste line ending rule
  gains the same sentence.
- `docs/architecture/testing.md`: `glyph-core` and `glyph-editor` rows.
- `docs/roadmap.md`: row for this change; row 025 to `landed` once
  `make ci` is green.

## Phase A — `glyph-core` function

1. The function over a `ChangeSet` and the old text, as decided.
2. Unit tests (below).

## Phase B — Editor

1. `Editor::apply` calls it with the document's line ending before
   `history.apply`.
2. Case tests through commands and keys; the proptest with its seed.

## Phase C — Docs and checks

1. core.md, editing-model.md, testing.md, `CHANGELOG.md`, plan status,
   roadmap rows (026, and 025 to `landed`).
2. `df -h /`, `make ci`, clear the incremental cache.
3. Mutation testing: this adds one function to a pure crate, not a
   module and no large rewrite, so no diff run is due. `make mutants`
   stays on request.

## Tests

- `glyph-core` unit tests: inserting `\n` right after a lone `\r` (LF
  and CRLF endings); inserting text ending in `\r` right before `\n`;
  deleting the text between a lone `\r` and a `\n`; an edit on both
  sides at once; no change when the `\r` is part of `\r\n`, when the
  edit is not next to the `\r`, and for edits that already join
  nothing; several edits in one set; the result applied gives the
  expected text and line count.
- `glyph-editor`: the seed's steps as a `case` test (linewise `P` on
  the line after a lone `\r` adds a line); insert mode `enter` at the
  start of a line after a lone `\r` adds a line; `d` of the only char
  between a lone `\r` and `\n`; undo of each restores the text
  exactly.
- `proptest` `commands_keep_the_cursor_model` passes with the saved
  seed; one more property in it: a linewise paste raises the line
  count by the pasted lines, if it fits the existing generator without
  a rewrite (otherwise recorded as deferred).

## Definition of done

- The seed passes; the case tests pass; no lone `\r` join through
  `Editor::apply`.
- Root `Cargo.toml` version `0.1.23`; `CHANGELOG.md` has
  `## [0.1.23] - <date> (untagged)` with a `Fixed` entry: an edit
  next to a lone `\r` no longer joins it with a `\n` into one line
  break (paste, `enter`, typing, delete).
- core.md, editing-model.md, testing.md updated.
- `make ci` green; incremental cache cleared.
- Plan status filled; roadmap rows 026 `landed`, 025 `landed`.

## Open risks to watch during implementation

- Widening an edit changes its range; selections from commands that
  set the transaction's selection by absolute position (paste) must
  still land on the pasted text. The case tests check that.
- Two edits in one set that both touch the same lone `\r` (one ending
  at it, one starting after it) must not both take it.
- Multi-cursor typing inserts the same text at many spots; each spot
  is checked on its own.
- The history's merge of typed text into one undo step must still
  merge after a widened edit.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `keep_breaks` returns the widened change set | It returns the fix on the edited text; `Editor::apply` composes it, and `change::map_kept` maps the selection through it | The transaction's own selection is in the edited text's positions and must move with the fix; `Selection::map` put a range end before a replaced `\r` (a linewise `P` lost its `\n`) |
| Only the lone `\r` next to the edit is touched | With an LF ending, the lone `\r`s right before it become `\n` too | `\r\r` + `\n` would join again once the second `\r` is `\n` |
| — | A `\r` or `\n` that was half of a `\r\n` before the edit is left alone | The edit split or rebuilt that pair; no line is lost |
| Fix the saved seed only | Also: a value ending in a lone `\r` pastes linewise (`paste_text`) | `make ci` found a second seed (yank a lone-`\r` line, `p`), failing on master too; folded in with the maintainer's go-ahead |
| New case tests only | Two `backspace_and_delete` cases changed (`\re\n` minus `e` now `\n\n`) | They expected the join this change removes |
| `tests/editor.rs` untouched | Its string model applies `keep_breaks`; its saved seeds (`tests/editor.proptest-regressions`) committed | `Editor::apply` now fixes raw edits, so the model must too; the seeds cover the CRLF fix |
| Case tests in `tests/registers.rs` or `tests/commands.rs` | Seed, `enter`, `d` and typing in `tests/commands.rs`; lone-`\r` linewise paste in `tests/registers.rs` | Where each fits |

## Status

Planned 2026-11-04. Landed 2026-11-04: `keep_breaks` and `map_kept`
in `glyph-core`, run by `Editor::apply`; lone-`\r` values paste
linewise; both saved seeds pass; `make ci` green. No mutation diff
run (one function pair in a pure crate; skipped this session on
request).

| Deferred | Why | Where it would go |
|---|---|---|
| Proptest property: a linewise paste raises the line count by the pasted lines | Needs an oracle for per-range register values and several cursors on one line, a rewrite of the generator | A later `glyph-editor` test change |
