# Change 324 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, rows, panels and mouse

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 100 in the rows, wrapping, layout,
panels, mouse and tags of `glyph-editor`. Each is killed by a test
(**T**), removed with redundant code (**R**), or excluded as equivalent
with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `layout.rs` | 5 |
| `glyph-editor` `line_spans.rs` | 3 |
| `glyph-editor` `mouse.rs` | 12 |
| `glyph-editor` `panels.rs` | 11 |
| `glyph-editor` `panels/dock.rs` | 3 |
| `glyph-editor` `panels/locations.rs` | 1 |
| `glyph-editor` `panels/panel.rs` | 24 |
| `glyph-editor` `panels/problems.rs` | 4 |
| `glyph-editor` `rows.rs` | 16 |
| `glyph-editor` `tag.rs` | 9 |
| `glyph-editor` `view.rs` | 2 |
| `glyph-editor` `wrap.rs` | 10 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [322](322-missed-mutants-2026-12-22-pickers.md),
  [323](323-missed-mutants-2026-12-22-lsp-popups.md),
  [325](325-missed-mutants-2026-12-22-editor-core.md).
- The 8 819 mutants the run did not reach: change
  [326](326-resume-mutants-after-new-commits.md) makes it possible to
  finish it.
- New behaviour. A test that shows a bug is reported and gets its own
  change.

## Sources of truth

- `mutants.out` of run 51114372209: `missed.txt`, and each mutant's
  patch under `diff/`.
- The code at `e90d1fe`, whose line numbers the tables use. Later
  changes moved some lines, so a mutant is found by its function and
  text.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| Key table | The panel filter's keys as one table, as in change [319](319-missed-mutants-2026-12-22-explorer-files.md) | The same reason |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

78 **T**, 7 **T, else E**, 15 **E**. A number in brackets counts the
mutants of a row with more than one.

### `layout.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LayoutRoom::units` `:119` `*` → `/` | T | Cells to units with cells of 8 by 16 |
| `Layout::candidates` `:501` `>` → `>=` | T | A window that touches only at a corner is no neighbour |
| `weigh` `:568` `/` → `*` | T, else E | Weights with a common factor keep their shares, exact numbers |
| `weigh` `:571` `>` → `>=` | E | At the limit itself the scale is 1 |
| `split_in` `:701` `+` → `*` | E | Both parts get the same weight, so their order does not show |

### `line_spans.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LineSpans::fill` `:58` `>` → `>=` | T | A line of exactly the limit is highlighted |
| `LineSpans::collect` `:123` guard → false | E | The byte is looked up instead of carried on: the same one |
| `LineSpans::collect` `:123` `==` → `!=` | T | Highlights after a line that is not kept |

### `mouse.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `line_at` `:96` `<` → `<=` | E | Past the last line `line_to_char` gives the text's end too |
| `Editor::drag_lines` `:427` → `Ok(false)`, → `Ok(true)`, `:430` `-` → `/`, `:436` `>=` → `<` (4) | T | `drag_lines` up, down, past the text's end and past a line's end: the selection and whether it moved |
| `Editor::scroll_view` `:463` `<` → `<=` | E | Zero rows forward and backward are the same row |
| `Editor::scroll_view_to` `:525` `-` → `+` | T, else E | Scrolling a wrapped view past the last line |
| `Editor::scroll_view_top` `:558` `<` → `<=`, `:560` `>` → `>=` (2) | T, else E | A cursor on the first and on the last row kept in view does not move |
| `Editor::scroll_view_top` `:581` `==` → `!=` (2) | T | Scrolling another view in insert mode does not end the undo step |
| `Editor::scroll_view_top` `:589` `&&` → `\|\|` | T | Scrolling that merges two cursors settles the selection |

### `panels.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::panel` `:192` → `None` | T | `panel` of an open panel |
| `Editor::set_panel_settings` `:223` `!=` → `==` | T | A new size setting resizes only its own side |
| `Editor::place_panels` `:250` delete `!` | T | The focus leaves a panel that is hidden and stays in one shown |
| `Editor::panel_key` `:456` `==` → `!=`, `:461` `!=` → `==` (2) | T | A key the filter does not know goes to its fallback; moving the selection previews it, typing does not |
| `Editor::panel_open_selected` `:563` `==` → `!=` | T | Opening from the locations sets the current one, from the problems does not |
| `Editor::step_location` `:631` guard → true, `:632` `-` → `/`, `%` → `+`, `%` → `/` (4) | T | The first step through the locations, forward and back, with counts 1, 2 and the length |
| `Editor::scroll_panel` `:693` → `false` | T | `scroll_panel` says whether a panel is there |

### `panels/dock.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Dock::drawn` `:114` → `Some((0, 0))`, → `Some((1, 1))` (2) | T | `drawn` before and after a frame |
| `Dock::remove` `:133` `==` → `!=` | T | Removing one of two panels leaves the other |

### `panels/locations.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::spot_file` `:48` → `(String::new(), None)` | T | The group and the path of an open and of a closed file |

### `panels/panel.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `<impl fmt::Display for PanelId>::fmt` `:21` → `Ok(Default::default())`; `PanelKind::title` `:52` → `""` (2) | T | The text of a panel id and the titles |
| `PanelList::shown` `:185` → `vec![]`, `:186` `+` → `-`; `PanelList::row_at` `:199` delete `!` (3) | T | The rows shown of a scrolled list, with open and closed groups |
| `PanelList::set_groups` `:297` `+` → `*` | T | The counts of errors and warnings |
| `PanelList::select_index` `:356` `-=` → `+=`, `-=` → `/=` (2) | T | Selecting an entry of the third group |
| `PanelList::page` `:390` delete `-` | T | A page up |
| `PanelList::filter_key` `:503` guard → true, `:504` delete `-`, `:507` guard → false, `:513` guard → true, `:514` guard → false, guard → true, `:516` guard → false, `:517` guard → false, `:518` guard → true, `:519` guard → false, `:520` guard → false, `:521` guard → true (12) | T | The panel filter's key table: each key with and without its modifier, then the text and the cursor |
| `PanelList::filter_key` `:526` `!=` → `==` | T | Moving in the filter keeps the rows, changing it filters them again |
| `PanelList::keep_in_view` `:661` `<` → `<=`, `:663` `>` → `>=` (2) | E | At the margin itself the scroll worked out is the present one |

### `panels/problems.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::problem_groups` `:33` guard → false, `==` → `!=` (2) | T | A group is built again after its diagnostics or path changed and is the same one otherwise (`Arc::ptr_eq`) |
| `Editor::problem_group` `:57` `>` → `>=` | T | An empty diagnostic covers one grapheme |
| `column_in_line` `:124` `==` → `!=` | T | The column after a letter with a combining mark |

### `rows.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `RowMap::virtual_row` `:340` `<` → `>` | T | Rows after the last line, with blocks inside the text too |
| `ViewRows<'a>::gap` `:476` `>` → `==`, `:490` `&&` → `\|\|` (2) | T | The gap at, before and after the last line, between two blocks and beside one |
| `ViewRows<'a>::units_between` `:506` `>` → `>=` | T | The units from a row to itself are one row's |
| `ViewRows<'a>::breaks` `:602` `<` → `<=` | T, else E | The breaks of the line past the last one |
| `ViewRows<'a>::breaks` `:614` `+` → `-`, `:616` `-` → `+`; `ViewRows<'a>::line_start` `:634` → `1` (3) | T | Hints on the third line of a wrapped text: where its rows break |
| `ViewRows<'a>::last` `:731` `-` → `+` | T | `last` with three rows after the last line |
| `ViewRows<'a>::clamp` `:752` `-` → `/` | T | A position past a line's blocks is cut to its last row |
| `ViewRows<'a>::distance` `:824` `<` → `<=` | E | At the target the rest is 0 and the loop ends |
| `ViewRows<'a>::distance` `:830` `>` → `==` | T | `distance` over a limit, by one line and by several rows at once |
| `ViewRows<'a>::text_row_until` `:887` `==` → `!=` | T | The next text row upward across a block of two rows |
| `ViewRows<'a>::text_rows_from` `:910` `<` → `<=`, `:918` `>` → `>=` (2) | T | Rows moved past the last and before the first one |
| `ViewRows<'a>::pos_at_x` `:949` `+` → `*` | T | A click past the end of the last row of a wrapped line |

### `tag.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Scan<'_>::after` `:64` `-` → `+` | T, else E | A comment that ends past the range searched |
| `Scan<'_>::token` `:86` `+` → `*`, `:89` `+` → `*`, `:92` `+` → `*` (3) | T | A comment, a CDATA block and a declaration that are not at the text's start |
| `Scan<'_>::token` `:134` `+` → `*` | T | `<a b='>'>`: the quoted bracket ends no tag |
| `Scan<'_>::token` `:148` `+` → `*`, `+` → `-` (2) | E | Between the slash and the bracket no tag starts |
| `enclosing` `:181` `<` → `<=` | E | At the end no char is left to look at |
| `enclosing` `:182` `-` → `+` | T, else E | A tag past the end of the range searched |

### `view.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `FollowX::followed` `:118` `<` → `<=` | E | With both sides equal the value set is the one there |
| `View::text_width` `:259` → `0.0` | T | `text_width` of a view with a width |

### `wrap.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Measure::width` `:56` `>` → `>=` | T | A tab width of 0 gives 0, not NaN |
| `inlays_width` `:97` `+` → `-` | T | A tab in the second hint before a character |
| `inlay_on_row` `:125` `<` → `<=` (2) | E | Both ends are handled before |
| `breaks` `:148` `-` → `+`, `-` → `/` (2) | T | A line exactly as wide as the view does not wrap; one cell more does |
| `breaks` `:161` `==` → `!=` | T | A hint after the last grapheme of a row stays on it |
| `breaks` `:169` `+` → `*` | T | A tab in a hint after a wide character |
| `<impl Clone for WrapCache>::clone` `:257` → `Default::default()` | E | The mutant is the code itself |
| `WrapCache::breaks` `:301` `>=` → `<` | T | In the module: the cache is emptied when it is full and only then |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `rows.rs`, `wrap.rs`, `scroll.rs`,
  `mouse.rs`, `splits.rs`, `panels.rs`, `surround.rs`; the modules of
  `wrap.rs`, `layout.rs`, `tag.rs` and `line_spans.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `rows.rs`, `wrap.rs`, `line_spans.rs`, `view.rs`

## Phase B — `panels/`, `panels.rs`

## Phase C — `mouse.rs`, `layout.rs`, `tag.rs`

Each phase: write the tests, apply each mutant by its text, see the
right test fail, revert it.

## Phase D — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then `make
  lint`. The full check is left to `CI`.

## Definition of done

- All 100 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `weigh` `:568`, `Editor::scroll_view_to` `:525`, `Editor::scroll_view_top` `:558`, `:560` T, else E | T | Weights over the limit once multiplied; a last line of several rows; a selection wider than a cursor, which a move would shrink |
| `ViewRows::breaks` `:602` T, else E | E | The line past the last one is empty and never wraps |
| `Scan::after` `:64` T, else E | E | A match is checked to lie before the end, so chars read past it never start one |
| `enclosing` `:182` T, else E | E | A `<` at or past the end is read as no tag, and the scan ends after it |
| Files of the tests | Also `tests/code_blocks.rs` and the modules of `rows.rs`, `panels/dock.rs`, `panels/panel.rs` and `panels/problems.rs`; `tests/` `rows.rs`, `scroll.rs`, `splits.rs` and `surround.rs` not | The difference shows there, or the helpers are there |
| Each mutant applied by its text, then reverted | All behind a runtime switch in a scratch copy, the new tests once per mutant | The working tree never held a mutant |
| Every **E** mutant alone leaves the crate's tests passing | The 18 on together, in two sets where one function has two | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.86 (untagged), `CI` pending. All 100 mutants are
handled: 82 T, 18 E, no R. Where the table's line and operator fit more
than one mutant, each of them was checked, 107 in all. With each of the
89 that are not **E** on, at least one new test fails; with none on they
pass. With the 18 on, all tests of `glyph-editor` pass. `cargo mutants
--list` leaves out those 18 and no others. The tests of `glyph-editor`
pass and `make lint` is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
