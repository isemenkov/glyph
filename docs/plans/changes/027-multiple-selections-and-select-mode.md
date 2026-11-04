# Change 027 Implementation Plan — Multiple selections and select mode

Step S17 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support):
the first step of phase 2. Normal mode gains commands that make,
drop, rotate, collapse, flip and split selections, so several ranges
exist for every command to act on, and a third mode, select (`v`),
where motions extend each range instead of moving it. A property test
checks that every range stays on grapheme boundaries in every mode.
The paste rules for several ranges, left open by change 023, are
settled here. Splitting on a regex waits for the regex engine of S19
(see Decisions).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(cursor model, commands, keymap, registers),
[core.md](../../architecture/core.md#selections) (`Selection` normal
form, `map`), [ui.md](../../architecture/ui.md) (pane cursors and
selections, status bar), [config.md](../../architecture/config.md)
(`keymap.toml`) and changes
[004](004-selections-and-transactions.md) (`Selection`),
[008](008-phase-1-commands.md) (cursor model, phase 1 commands),
[010](010-config-and-keymap.md) (keymap resolve),
[016](016-keyboard-input.md) (count and key dispatch) and
[023](023-clipboard-and-primary-selection.md) (registers, `x`, `%`,
longer ranges in normal mode).

## Scope recap

In scope:

- `glyph-editor`:
  - `Mode::Select`. `select_mode` (`v`) enters it from normal mode;
    `normal_mode` (`esc`, and `v` in select mode) leaves it and keeps
    the ranges as they are. Count, register prefix and pending keys
    work as in normal mode. Mode changes seal the history as today.
  - Extending motions: in select mode every motion (`h j k l`, line
    start / end, and every S18 motion later, through the one `motion`
    helper) keeps each range's anchor grapheme and moves its head, so
    the range spans the anchor block to the new cursor block, both
    included, its direction following the cursor.
  - New `select` module with the selection commands:
    - `collapse_selection` (`;`): each range becomes the block at its
      cursor position.
    - `flip_selections` (`A-;`): swap anchor and head of each range.
    - `keep_primary_selection` (`,`): drop every range but the primary.
    - `remove_primary_selection` (`A-,`): drop the primary; the next
      range (wrapping) becomes primary; with one range,
      `cannot remove the only selection`.
    - `rotate_selections_forward` / `_backward` (`)` / `(`): the next
      / previous range (wrapping) becomes primary; count steps.
    - `copy_selection_on_next_line` / `_prev_line` (`C` / `A-C`): add
      a copy of each range on the next / previous line where both its
      anchor and head grapheme columns fit, skipping lines too short;
      a range over several lines moves by its line span; the copy of
      the primary becomes primary; count repeats.
    - `split_selection_on_newline` (`A-s`): each range becomes one
      range per line it covers, without the line breaks; empty pieces
      are dropped, a range that is only breaks stays as it was.
  - Mode rules for existing commands in select mode: `d`, `A-d`, `y`,
    `p`, `P`, `space y/p/P` act on the ranges and return to normal
    mode (Helix); `i`, `a`, `o` enter insert mode as from normal;
    `x`, `%` work and stay in select mode; `u` / `U` stay in select
    mode with the restored ranges snapped to grapheme boundaries.
  - Multi-range paste: when the register holds as many values as the
    selection has ranges, each range gets its own value (in range
    order); otherwise every range gets the values joined, as today.
    System registers hold one value. Same rule for `C-r` in insert
    mode.
  - `replace_with_yanked` (`R`): replace each range with the
    register's value under the same rule, one transaction; the
    replaced text is not yanked; the pasted text becomes the range.
- `glyph-config` / keymap:
  - `[select]` table in `keymap.toml`. The resolved select-mode map
    is the normal-mode map with the `[select]` entries over it (per
    sequence; `""` unbinds), so a user's normal binding also works in
    select mode unless overridden. The overlap, digit and `"` checks
    run on the merged map; errors name the line of the entry that
    caused them.
  - Default rows for the new commands; `[select]` binds `v` to
    `normal_mode`.
- `glyph-ui`: status bar mode `SEL`; when the view has more than one
  range, the right side shows `<primary>/<count>` (1-based, e.g.
  `2/5`) before the position. Block cursors in select mode, as in
  normal mode. Pane drawing already shows every range and both cursor
  colors; no change there beyond the mode match.
- Tests (below) and docs: editing-model.md (modes, cursor model in
  select mode, command table, paste rule, keymap table, select
  keymap merge), config.md (`[select]`), ui.md (status bar), core.md
  (seal note already names select mode: checked), testing.md rows;
  implementation-plan.md S17 / S19 rows; CHANGELOG, roadmap.

Out of scope:

- Regex selection: `select_regex` (`s`), `split_selection` (`S`),
  `keep_selections` / `remove_selections` (`K` / `A-K`): S19, with the
  regex engine (Decisions).
- Word, paragraph, find-char and other motions: S18 (they extend in
  select mode for free through `motion`).
- `A-p` (paste every value at every range), `trim_selections` (`_`),
  `align_selections` (`&`), `merge_selections` (`A-minus`),
  `ensure_selections_forward` (`A-:`): no step needs them yet;
  deferral table.
- Mouse: adding a range with a click: S31.
- Selections in the minibuffer prompt.

## Sources of truth

- Helix `helix-term/src/commands.rs` (`select_mode`, `exit_select_mode`,
  `collapse_selection`, `flip_selections`, `keep_primary_selection`,
  `remove_primary_selection`, `rotate_selections`,
  `copy_selection_on_line`, `split_selection_on_newline`,
  `replace_with_yanked`, `paste_impl` value-per-range rule) and
  `helix-core/src/selection.rs` (`Range::put_cursor` with `extend`),
  `helix-term/src/keymap/default.rs` (select-mode map built from the
  normal one), for comparison only.
- Existing code: `glyph_core::Selection` (normal form, primary kept
  through merges), `glyph_editor::{commands::{motion, settle,
  paste_text}, cursor, input, keymap::MODES, Mode}`,
  `glyph_ui::{status_bar, pane}`, the cursor-model property test in
  `crates/glyph-editor/tests/commands.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Regex split | **Departs from the step order:** `s` / `S` / `K` / `A-K` move from S17 to S19; S17 keeps the non-regex selection commands. implementation-plan.md S17 and S19 rows are rewritten once approved | S19 decides the regex engine (`regex-cursor` vs `regex-automata`) and needs a prompt over a rope; doing it here means taking that dependency decision a step early, and S17's goal (several ranges to act on, select mode) is met without it |
| How select mode extends | One `motion` helper: in `Mode::Select` it calls a new `cursor::extend(text, range, pos)` instead of `cursor::place`. No `extend_*` twin commands | Every S18 motion extends with no extra command or binding; one place to test. Helix's twin commands exist because its keymap names them; ours resolves by mode |
| Extend rule (blocks) | Anchor block = the grapheme at the anchor side of the range (`from` for forward, the grapheme before `to` for backward). New cursor block at `pos`. Range = from `min(anchor block start, pos)` to `max(anchor block end, block end at pos)`; head on the cursor side. At the end cursor the block is empty and the range ends at the text end | Matches Helix `put_cursor(extend)`; a range never loses its first grapheme when the cursor crosses the anchor |
| Select-mode keymap | Merged at resolve: normal map, then `[select]` entries over it; checks on the merged map | Helix behaviour; users rebind a key once for both modes; one default row (`v`) instead of a copied table |
| Leaving select mode | `normal_mode` keeps the ranges (no settle); actions `d`, `y`, `p`, `P`, `R`, `space y/p/P` and their `A-` / register variants return to normal mode | Helix; `v j j y` then normal mode with the line range still visible |
| Settling in select mode | After undo / redo / a mapped edit: ranges kept, ends snapped out to grapheme boundaries (`from` back, `to` forward); an empty range becomes the block at its position | A restored selection keeps its extent, unlike normal mode which re-makes blocks |
| Paste with several values | Equal counts: value `i` to range `i` (range order); else all values joined with line breaks to every range (unchanged) | Clearer than Helix's "repeat the last value" for uneven counts; keeps 023's behaviour for one value or one range, so not breaking |
| `remove_primary_selection` on one range | Error `cannot remove the only selection` (message, no change) | A selection is never empty |
| Selection count in the status bar | `2/5` when more than one range; nothing for one | Without it several ranges off-screen are invisible; Helix shows `5 sels` |
| Module | New `crates/glyph-editor/src/select.rs` for the selection commands; `commands.rs` keeps motions, edits and pastes and registers them | `commands.rs` is at 627 lines; the new commands are a group of their own |
| Version | Patch, 0.1.23 → 0.1.24, untagged | New mode, commands, bindings and `[select]` table, backwards compatible; existing commands keep their behaviour in normal and insert mode |
| Mutation testing | Diff run over `glyph-editor` and `glyph-config` (new module, mode, keymap merge) | process.md: a plan adding a module to a pure crate names a diff run |
| Dependencies | None | std and `glyph-core` cover it |

## Files created / modified

Created:

- `crates/glyph-editor/src/select.rs`
- `crates/glyph-editor/tests/select.rs`
- `docs/plans/changes/027-multiple-selections-and-select-mode.md`
  (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`
- `crates/glyph-editor/src/mode.rs`, `commands.rs`, `cursor.rs`,
  `input.rs`, `keymap.rs`, `editor.rs`, `error.rs`, `lib.rs`; tests in
  `crates/glyph-editor/tests/` (`commands.rs` property test, `keys.rs`,
  `keymap.rs`, `registers.rs`)
- `crates/glyph-config/src/default_keymap.toml`, `keymap.rs` (if the
  `[select]` table needs parsing changes)
- `crates/glyph-ui/src/status_bar.rs`, `pane.rs`; UI snapshot tests
- `docs/architecture/editing-model.md`, `config.md`, `ui.md`,
  `testing.md`; `docs/implementation-plan.md` (S17, S19 rows);
  `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Select mode

1. `Mode::Select`; every `match` on `Mode` updated; `select_mode`;
   `normal_mode` from select keeps ranges.
2. `cursor::extend`; `motion` extends in select mode; settle rule for
   select mode.
3. Count and `"` prefix in select mode (`input`).
4. Mode rules of existing commands (actions return to normal mode).

## Phase B — Selection commands

`select.rs`: collapse, flip, keep / remove primary, rotate, copy to
next / previous line, split on newline; registered with the builtins.

## Phase C — Paste rule and `R`

Value-per-range paste in `paste_text` callers and `C-r`;
`replace_with_yanked`.

## Phase D — Keymap

`select` in `MODES`; merged select map in `Keymap::resolve` with
checks and line numbers; default rows.

## Phase E — UI

Status bar `SEL` and `n/m`; pane mode match; snapshots.

## Phase F — Docs

Architecture files, implementation-plan rows, testing rows, CHANGELOG,
roadmap row.

## Tests

- `glyph-editor` (`tests/select.rs`, unit tests in `cursor.rs` and
  `select.rs`):
  - `v l l` selects three graphemes; `v l l h h h` crosses the anchor
    and keeps the anchor grapheme; `v j` keeps the column; `v` over a
    ZWJ emoji, a flag, `e` + U+0301 and `\r\n` never splits one; at the
    end cursor; `3l` in select mode.
  - `esc` and `v` from select keep the ranges; `v d` deletes and is in
    normal mode; `v y` yanks and is in normal mode; `v i` inserts at
    the start; `v u` keeps select mode.
  - `;`, `A-;` (cursor position moves to the other end), `,`, `A-,`
    (primary moves, single-range error message), `(` `)` with count
    and wrapping.
  - `C` / `A-C`: column kept, short lines skipped, first / last line
    adds nothing, multi-line range moves by its span, count, primary
    is the copy; merged when a copy overlaps an existing range.
  - `A-s`: range over three lines → three ranges without breaks;
    CRLF; range of only a break; empty lines inside dropped.
  - Every edit command on three ranges is one transaction and one undo
    step (`d`, `p`, typed text after `i`).
- `tests/registers.rs`: `y` on three ranges then `p` on three ranges
  pastes one value each; on two ranges pastes the joined text at
  both; `R` with equal and uneven counts; `R` on read-only refused;
  `C-r` with equal counts.
- `tests/commands.rs` property test: steps gain `v`, `esc`, the new
  commands, `x`, `%`, `R`; `check` asserts every range's ends lie on
  grapheme boundaries in every mode, plus the normal / insert cursor
  model as today (normal-mode ranges longer than a block allowed only
  when a selection command made them).
- `tests/keymap.rs`, `tests/keys.rs`: select map inherits a normal
  user binding; `[select]` override and `""` unbind; overlap between a
  `[select]` entry and an inherited normal sequence reported with the
  select line; digits and `"` rejected in `[select]`; `3"ay` in select
  mode; every built-in command has a binding (existing test).
- `glyph-ui`: status bar snapshots for `SEL`, `2/5`, single range.
- Diff mutation run over this change (after approval); missed mutants
  get tests in this change.

## Definition of done

- Phases A–F implemented; `make ci` passes in the dev container.
- Diff mutation run done and its missed mutants covered or excluded
  with a reason.
- Version 0.1.24 in `Cargo.toml`; `CHANGELOG.md` section
  `## [0.1.24] - YYYY-MM-DD (untagged)` with Added (select mode,
  selection commands, `R`, `[select]` keymap table, status bar
  selection count) and Changed (paste with as many values as ranges
  pastes one each).
- editing-model.md, config.md, ui.md, testing.md,
  implementation-plan.md, roadmap row updated; plan status filled.
- Incremental cache cleared.

## Open risks to watch during implementation

- The property test's normal-mode model check today assumes blocks
  after motions; select-mode ranges and `C` copies must not trip it,
  and the relaxed check must still catch a range off a grapheme
  boundary.
- `copy_selection_on_next_line` on a range ending at a line break
  (from `x`): its head column is the line start of the next line;
  Helix behaviour to be matched and pinned by a test.
- Keymap merge: an error caused by an inherited normal binding (not by
  a `[select]` line) must name the normal line, not report twice.
- Auto primary selection fires on every rotate (`)`) since the
  primary range changes; acceptable, but watch for a burst of
  `SetSelection` requests with a held key repeat.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Diff mutation run over `glyph-editor` and `glyph-config` | Not run | Skipped this session on the maintainer's request; deferred below |
| Select map: `[select]` entries over the normal map, overlap is an error on the select line | Same, and a built-in `[select]` entry that overlaps a user's normal binding gives way to it instead of failing | Otherwise a user normal binding such as `"v x"` would fail on a built-in line the user cannot edit |
| `[select]` merged through `KeymapFile::merge` like the other modes | Resolved in `Keymap::resolve` from the built-in and the user `[select]` tables directly; `glyph-config` unchanged | `merge` drops a user unbinding with no built-in binding of that sequence in `[select]`, so `""` could not unbind an inherited normal key |
| `copy_selection_on_*` as Helix: a column that fits takes the grapheme there | A grapheme of content needs content at its column; only a grapheme that was at a content end lands on the break of a line with content | Helix would leave a one-grapheme block on such a break, outside the normal-mode cursor model |
| Pasted text becomes the range | A pasted range of one grapheme is re-made as the cursor there | The property test found `R` with a lone `\r\n` leaving a block on the break of a line with content; for valid blocks nothing changes |
| `select_mode` from normal mode | From insert mode it settles the gaps into blocks first | The command also runs from `:`; select mode starts from blocks |
| `3"ay` in select mode in `tests/keys.rs`, register tests only in `tests/registers.rs` | The select-mode key cases live in `tests/select.rs` | One file per feature, same helpers |
| `glyph-ui/src/pane.rs` mode match | Unchanged | Pane only asks whether the mode is insert; select draws blocks already |

## Status

Planned 2026-11-04. Implemented 2026-11-04: `Mode::Select`,
`cursor::extend`, the `select` module, value-per-range paste and `R`,
the merged select keymap, `SEL` and `n/m` in the status bar. Tests
pass (`glyph-editor`, `glyph-config`, `glyph-ui`, `glyph`), the cursor
property test also at 50 000 cases; its new seed is saved. Landed
2026-11-04: `make ci` green (716 tests, `cargo deny` ok).

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over this change | Skipped this session on request | Next mutation run (`make mutants ARGS="--in-diff mutants.diff"` or the weekly full run) |
| `s`, `S`, `K`, `A-K` (regex selections) | Need the regex engine decided in S19 | S19 |
| `A-p`, `_`, `&`, `A-minus`, `A-:` | No step needs them yet | A follow-up change when asked |
| Click to add a range | Mouse support | S31 |
