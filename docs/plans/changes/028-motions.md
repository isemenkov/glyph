# Change 028 Implementation Plan — Motions

Step S18 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support).
Normal and select mode gain the motions phase 2 needs beyond
`h j k l` and line start / end: word and WORD (`w b e`, `W B E`),
find / till a character (`f t F T`), paragraph (`] p`, `[ p`), goto
line and file start / end (`g g`, `G`, `g e`, `:goto`), and the
matching bracket (`m m`). Vertical motion keeps the column it started
from across short lines. Every motion extends in select mode through
the one `motion` path of change 027.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(cursor model, select-mode extend, commands, keymap),
[core.md](../../architecture/core.md#limits) (whole-file limit,
grapheme helpers), [ui.md](../../architecture/ui.md) (pending keys in
the status bar) and changes
[008](008-phase-1-commands.md) (cursor model, `motion_lines`),
[016](016-keyboard-input.md) (count, pending keys),
[022](022-minibuffer-and-commands.md) (typed commands) and
[027](027-multiple-selections-and-select-mode.md) (`motion`,
`cursor::extend`, select mode).

## Scope recap

In scope:

- `glyph-editor`, new `motion` module (pure functions over
  `RopeSlice`) and its commands:
  - Word motions `move_next_word_start` (`w`), `move_prev_word_start`
    (`b`), `move_next_word_end` (`e`) and the WORD forms
    `move_next_long_word_start` / `_prev_long_word_start` /
    `_next_long_word_end` (`W B E`). Graphemes are classed by their
    first char: line break, whitespace, word (alphanumeric or `_`),
    punctuation; WORD joins word and punctuation. In normal mode the
    motion **selects** the span it moved over (Helix: `w` selects to
    before the next word start, `e` to the word end, `b` back to the
    word start); in select mode it extends. Count repeats. Line breaks
    are skipped at the start and never end inside a selection, as in
    Helix.
  - Find / till: `find_next_char` (`f`), `till_next_char` (`t`),
    `find_prev_char` (`F`), `till_prev_char` (`T`). The command waits
    for the next key's character (see Decisions); normal mode selects
    from the cursor to the found grapheme (`f`, inclusive) or to the
    one before it (`t`); select mode extends. Count finds the nth hit.
    `ret` searches for a line break (any of `\n`, `\r\n`, `\r`),
    `tab` for `\t`. No hit: nothing changes, no message.
  - Paragraph: `goto_next_paragraph` (`] p`), `goto_prev_paragraph`
    (`[ p`). A paragraph is a run of non-blank lines plus the blank
    lines after it (Helix). Normal mode selects the span, select mode
    extends; count repeats.
  - Goto: `goto_file_start` (`g g`: line `count` if given, else the
    first line), `goto_line` (`G`: line `count` if given, else the
    last line), `goto_last_line` (`g e`). The cursor goes to the
    first grapheme of the target line (Helix); a count past the end
    clamps to the last line. Typed command `:goto <line>` (alias
    `:g`), 1-based, refusing a non-number.
  - `match_brackets` (`m m`): on `( ) [ ] { }` the cursor goes to the
    matching one, nesting counted, plain text (no syntax tree yet);
    on another grapheme or with no match it fails with `no matching
    bracket`.
  - Sticky column: `move_line_down` / `_up` remember each range's
    grapheme column and reuse it while the selection is the one the
    last vertical motion left; any other change of the selection
    forgets it.
  - Waiting for a character: `Context::char_arg()`, and
    `Context::wait_for_char()` for a command run without one; the
    next key press supplies it. Pending keys show the waiting command's
    keys (`f`); `esc`, a key with a command modifier or a key with no
    printable text cancels.
- `glyph-config`: default keymap rows for the new commands (`[normal]`
  only; `[select]` inherits them).
- Tests (below) and docs: editing-model.md (command table, cursor
  model note that word / find / paragraph motions select in normal
  mode, sticky column, waiting for a character, keymap table),
  config.md (default rows if listed there), ui.md (pending keys while
  waiting), testing.md rows; CHANGELOG, roadmap.

Out of scope:

- Repeat last motion (`A-.`) and other motion state in `Editor`: no
  step needs it yet; deferral table.
- Syntax-aware bracket matching and text objects (`m i`, `m a`): S21.
- Jump list entries for `g g`, `G`, `m m`: S28.
- Visual columns (tab width, wide graphemes) for the sticky column:
  the pane draws one cell per grapheme today; deferral table.
- `:<number>` shorthand for `:goto`: deferral table.
- Motions in insert mode and in the minibuffer prompt.

## Sources of truth

- Helix `helix-core/src/movement.rs` (`move_next_word_start` and
  siblings, `word_move`, `reached_target`, `move_next_paragraph`),
  `helix-core/src/chars.rs` (`CharCategory`, `char_is_word`),
  `helix-term/src/commands.rs` (`find_char`, `goto_line`,
  `goto_file_start`, `goto_last_line`, `match_brackets`),
  `helix-core/src/match_brackets.rs` (plain-text fallback) and
  `helix-term/src/keymap/default.rs`, for comparison only. Helix is
  MPL-2.0 and Glyph MIT-only (change
  [018](018-mit-only-license.md)): behaviour is reimplemented and test
  cases are written as our own tables, no code is copied.
- Existing code: `glyph_editor::{commands::motion, cursor::{extend,
  place, clamp, motion_lines}, input::Pending, typed}`,
  `glyph_core::grapheme`, the cursor-model property test in
  `crates/glyph-editor/tests/commands.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Normal-mode result of word, find and paragraph motions | **Select the span** (Helix), not a block at the target. `h j k l`, line start / end, goto and `m m` still give a block | "Select, then act" (editing-model.md): `w d` deletes a word, `t ) d` up to a paren. Without it every action needs `v` first. The cursor model already allows longer ranges in normal mode (change 023) |
| One motion path | `motion` gains a sibling `span_motion(ctx, f)` where `f` returns the new `Range` from the old one; normal mode takes the range, select mode calls `cursor::extend(old, cursor_position(new))`. Both live in `commands.rs`; the pure functions in the new `motion.rs` | Keeps 027's rule that select-mode extension happens in one place; pure functions testable without an editor |
| Grapheme classes | First char of the grapheme: line break, whitespace, word (`char::is_alphanumeric` or `_`), punctuation (everything else); WORD = not whitespace / break | Helix rule; first char keeps `e` + U+0301 and ZWJ clusters whole, as every other motion |
| Character argument | Command-driven: a command run with no `char_arg` calls `ctx.wait_for_char()`; `Editor` stores the waiting command with its count and register in `Pending`, and the next key's printable text (first char) re-runs it with the char. No `Command` field, no keymap flag | Works the same from the keymap, palette and `:`; commands stay stateless (the state is input's, like the `"` prefix); no change to the 40 command definitions |
| `f` across lines | Searches past the line end to the text end (`F` to the start), like Helix | `f ret` reaches the next break; verified against Helix source during Phase B, a difference goes to Deviations |
| Find match unit | A grapheme matches when it equals the typed char as a string; `ret` matches any line-break grapheme | `f e` must not land inside `e` + U+0301; `\r\n` is one grapheme |
| Scan bound | Find, paragraph and bracket scans stop after `WHOLE_FILE_LIMIT` bytes from the cursor and count as no hit | A miss on a 1 GB file would block the UI thread for seconds; 256 MiB is the one-pass bound core.md already sets (about 0.5 s worst case) |
| Sticky column | `View` keeps `Option<(Selection, Vec<usize>)>`: the selection a vertical motion left and the wanted grapheme column per range. A vertical motion reuses the columns when the view's selection equals the stored one, else recomputes and stores. Nothing else clears it | Invalidation needs no hook in every command: any other selection change makes the comparison fail. Grapheme columns match how the pane draws today |
| Goto target | First grapheme of the line, block cursor; count is the 1-based line, clamped | Helix; `count_given()` already tells a count from none |
| `:goto` | Typed command `goto` (alias `g`), argument required, `not a line number: <arg>` for anything else, `0` treated as 1 | Goto by number without a count prefix; the typed-command table takes it as is |
| Bracket pairs | `()`, `[]`, `{}` only, plain-text scan, quotes not matched | Without a syntax tree quotes and `<>` are ambiguous; S21 replaces the scan where a tree exists |
| Keys | `w b e W B E f t F T`, `] p`, `[ p`, `g g`, `G`, `g e`, `m m` in `[normal]`; select inherits | Helix defaults; none of these keys is bound today |
| Module | New `crates/glyph-editor/src/motion.rs` (classes, word / find / paragraph / bracket functions); commands registered in a `motion::BUILTIN` list chained in `builtin()` like `select::BUILTIN` | `commands.rs` is at 781 lines; motions are a group of their own |
| Version | Patch, 0.1.24 → 0.1.25, untagged | New commands, bindings and a typed command, backwards compatible; existing keys keep their behaviour (sticky column only changes `j`/`k` across short lines, which had no column to keep before) |
| Mutation testing | Diff run over `glyph-editor` (new module) | process.md: a plan adding a module to a pure crate names a diff run |
| Dependencies | None | std, `glyph-core` and `unicode-segmentation` (already used) cover it |

## Files created / modified

Created:

- `crates/glyph-editor/src/motion.rs`
- `crates/glyph-editor/tests/motions.rs`
- `docs/plans/changes/028-motions.md` (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`
- `crates/glyph-editor/src/commands.rs` (`span_motion`, sticky column
  in the vertical motions), `command.rs` (`Invocation::char`,
  `char_arg`, `wait_for_char`), `input.rs` (waiting state), `editor.rs`
  (key dispatch for the waiting command), `view.rs` (column memory),
  `cursor.rs` (column helpers if `motion_lines` needs splitting),
  `typed.rs` (`:goto`), `error.rs` (`no matching bracket`, `not a line
  number`), `lib.rs`
- tests in `crates/glyph-editor/tests/` (`commands.rs` property test
  gains the new commands and a random char argument, `keys.rs`,
  `prompt.rs`, `keymap.rs`)
- `crates/glyph-config/src/default_keymap.toml`
- `crates/glyph-ui/src/status_bar.rs` only if the waiting state needs
  its own rendering (expected: shows through `Pending`'s `Display`)
- `docs/architecture/editing-model.md`, `ui.md`, `testing.md`,
  `config.md` (if it lists default keys); `docs/roadmap.md`;
  `CHANGELOG.md`

## Phase A — Character argument

`Invocation::char`, `Context::char_arg` / `wait_for_char`, the waiting
state in `Pending` (count and register kept, shown in `Display`,
cancelled by `esc`, command modifiers, keys without text, mode and
focus changes), dispatch in `Editor::key`.

## Phase B — Motion functions

`motion.rs`: grapheme classes; word / WORD start, end, previous start
with count; find / till both ways with count and the scan bound;
paragraph next / previous; bracket match with nesting and the bound.
Unit tests per function.

## Phase C — Commands and sticky column

`span_motion` in `commands.rs`; the word, find and paragraph commands;
goto commands and `match_brackets` through `motion`; column memory in
`View` used by `move_line_down` / `_up`; `:goto`.

## Phase D — Keymap

Default rows; keymap tests that every new name resolves and select
mode inherits them.

## Phase E — Docs

Architecture files, testing rows, CHANGELOG, roadmap row, plan status.

## Tests

- `motion.rs` unit tests: class of `_`, digits, letters of other
  scripts, punctuation, space, tab, `\r\n`; tables of `(text, range,
  count) → range` for every word motion over words, punctuation runs,
  mixed WORDs, leading and trailing whitespace, line breaks (start of
  line, end of line, empty lines, `\r\n`), combining marks and ZWJ
  emoji, text start and end; find / till hits, misses, count past the
  last hit, `t` next to the target, line-break targets, a cluster not
  matched by its base char; paragraph over blank-line runs, text
  without blank lines, at the ends, `\r\n` text; brackets nested,
  mixed kinds, unmatched, on a non-bracket, at both text ends.
- `tests/motions.rs` (key level): `w d` deletes a word, `3w`, `e`,
  `b` in normal and select mode (`v w w` extends from the anchor,
  `v w b` crosses it); `f x`, `2f x`, `t x`, `F x`, `T x`, `f ret`,
  `f esc` cancelling, `f C-a` cancelling, `"a 2f x` keeping register
  and count, a mode change while waiting; `] p` / `[ p` with counts;
  `g g`, `5 g g`, `G`, `5G`, `999G` clamped, `g e`; `m m` both ways,
  nested, error message on no match; `j` through a short line back to
  the long column, the column dropped after `l`, an edit or a mouse
  free selection change, per range with several ranges; `:goto 3`,
  `:g 3`, `:goto x` refused, `:goto 0`.
- Property test (`tests/commands.rs`): the new commands join the
  random command set (find with a random char); every range stays on
  grapheme boundaries in every mode, and normal-mode ranges from
  motions satisfy the relaxed check of change 027.
- Prompt tests: completion lists `goto`.
- A unit test that a scan stops at the bound (bound made a parameter
  of the pure function, the command passes `WHOLE_FILE_LIMIT`).
- Diff mutation run over `glyph-editor` after approval; missed mutants
  get tests in this change, equivalent ones an `exclude_re` with a
  reason.

## Definition of done

- Every command and binding above works in normal and select mode;
  insert mode unchanged.
- `make ci` green; incremental cache cleared.
- Diff mutation run done (after approval) with no unexplained misses.
- Version 0.1.25 in `Cargo.toml`; `CHANGELOG.md` section
  `## [0.1.25] - YYYY-MM-DD (untagged)` with Added (word, WORD,
  find / till, paragraph, goto and bracket motions, `:goto`) and
  Changed (`j` / `k` keep the column across short lines).
- editing-model.md, ui.md, testing.md (and config.md if needed),
  roadmap row updated; plan status filled.

## Open risks to watch during implementation

- Helix word-motion edge cases (selection starting on whitespace, on
  a line break, count running into the text end) are intricate; each
  case the tables pin must be checked against Helix behaviour, and
  where Glyph's cursor model differs (blocks on breaks, the end
  cursor) the difference goes to Deviations.
- A normal-mode span that ends on a line break of a line with content
  would break the cursor model; the property test must catch it.
- The waiting state must not swallow the key after a cancelled wait,
  and a paste replay (change 023) arriving while waiting must not
  feed it.
- Sticky column compares whole selections on every `j`/`k`: cheap for
  normal counts, but watch a selection of thousands of ranges.
- `f` past line ends might feel wrong next to Vim habits; kept as
  Helix unless the maintainer says otherwise.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `G`, `g e` and a count past the end go to the last line | The last line with content when the text ends with a line break (the empty line after it is skipped) | Helix does the same (`goto_line_without_jumplist`, `goto_last_line_impl`); landing on the end cursor of the empty last line is rarely wanted |
| `m m` fails with `no matching bracket` | With several ranges, those on a bracket with a match move and the others stay; the error comes only when no range has a match | The plan did not say what several ranges do; failing all for one miss would make `m m` useless with multiple selections |
| Pending shows the waiting command's keys | Also its name when it was run without keys (`:find_next_char`) | Otherwise the status bar would show nothing while waiting |
| `Context` unchanged apart from `char_arg` / `wait_for_char` | `Context::new` takes the registered command's name, `Pending` keeps the keys of the binding being run | `wait_for_char` needs to know which command to run again and which keys to show |
| `cursor.rs` column helpers only if needed | `cursor::lines_to_column` added; `motion_lines` kept for the cursor unit tests | The sticky column needs the move to a given column |
| Wait tests in `tests/keys.rs` | In `tests/motions.rs` with the other motion key tests; the existing completion test types `goto_li`, since `goto` now has more matches | One file for the change's key-level tests |

## Status

Planned 2026-11-04. Implemented 2026-11-05: the `motion` module with
16 commands, `span_motion`, the character wait in `Pending`, the sticky
column in `View`, `:goto`, default bindings. Word, find / till (also
`ret` and the till rule for an adjacent target) and paragraph behaviour
checked against the Helix source (`movement.rs` `range_to_target`,
`reached_target`, paragraph functions; `commands.rs` `find_char`,
`find_char_line_ending_motion`, `goto_line_without_jumplist`): `f`
searches past line ends as planned. Landed 2026-11-05: `make ci` green
(752 tests, `cargo deny` ok).

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over `glyph-editor` | Skipped this session on request | Next mutation run (`make mutants ARGS="--in-diff mutants.diff"` or the weekly full run) |
| `A-.` repeat last motion | Needs motion state in `Editor`; no step needs it yet | A follow-up change when asked |
| Visual columns (tabs, wide graphemes) for `j`/`k` | The pane draws one cell per grapheme today | With tab rendering / soft wrap |
| `:<number>` shorthand | Needs a parser rule for a bare number | A follow-up change when asked |
| Syntax-aware `m m`, text objects | Need the syntax tree | S21 |
| Jump list for goto and `m m` | Jump list | S28 |
