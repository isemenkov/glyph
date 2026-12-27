# Change 345 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, rows, layout and panels

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 51 in the rows, wrapping,
highlighting, layout, panels, mouse and tags of `glyph-editor`. Each is
killed by a test (**T**), removed with redundant code (**R**), or
excluded as equivalent with its reason (**E**), as in change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `code_block.rs` | 1 |
| `glyph-editor` `dashboard.rs` | 1 |
| `glyph-editor` `editor/highlight.rs` | 5 |
| `glyph-editor` `editor/rows.rs` | 3 |
| `glyph-editor` `layout.rs` | 6 |
| `glyph-editor` `line_blocks.rs` | 3 |
| `glyph-editor` `line_spans.rs` | 1 |
| `glyph-editor` `mouse.rs` | 4 |
| `glyph-editor` `panels.rs` | 2 |
| `glyph-editor` `panels/locations.rs` | 1 |
| `glyph-editor` `panels/panel.rs` | 2 |
| `glyph-editor` `panels/problems.rs` | 3 |
| `glyph-editor` `rows.rs` | 4 |
| `glyph-editor` `tag.rs` | 5 |
| `glyph-editor` `view.rs` | 1 |
| `glyph-editor` `wrap.rs` | 9 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [342](342-missed-mutants-2026-12-24-explorer-pickers.md),
  [343](343-missed-mutants-2026-12-24-git.md),
  [344](344-missed-mutants-2026-12-24-lsp-popups.md),
  [346](346-missed-mutants-2026-12-24-editor-core.md).
- The summary job that failed: change
  [347](347-mutation-verdicts-without-logs.md).
- New behaviour. A test that shows a bug is reported and gets its own
  change.

## Sources of truth

- `missed.txt` of both parts of run 51617556717, and each mutant's patch
  under `diff/`. The parts expire on 2026-12-28; the tables below name
  every mutant, so the plan does not need them.
- The code at `92d57da`, whose line numbers the tables use. Later changes
  move lines, so a mutant is found by its function and text.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code around each mutant, not yet run | Every mutant is applied during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good. This run caught four exclusions that were such guesses |
| **T, else R** | Write the test; remove the field when nothing reads it | cargo-mutants 27.1.0 does not apply `exclude_re` to `delete field` |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| How mutants are applied | In a scratch copy behind a runtime switch, as change 325 did | The working tree never holds a mutant, and one build serves all but those in constants |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

36 **T**, 8 **T, else E**, 7 **E**.
A number in brackets counts the mutants of a row with more than one.

### `code_block.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Sigs::splice` `:1045` `+` → `*` | T, else E | A scan state kept at the edited line itself; E if only speed shows it |

### `dashboard.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Dashboard::key` `:164` guard → true | T | `Ctrl-Tab` moves nothing, `Shift-Tab` goes up |

### `editor/highlight.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::set_server_diagnostics` `:139` → `Ok(())`, `:143` `!=` → `==`, `:146` delete field `server` (3) | T | Diagnostics of two servers in one document: each replaces only its own |
| `highlight_lines` `:316` `>` → `==`, `>` → `>=` (2) | T | Lines of exactly the limit, and well over it |

### `editor/rows.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::rewrap` `:41` → `()` | T | A new measure puts the cursor's line back on screen and the view to its left edge |
| `Editor::set_blocks` `:130` `+` → `-` | T | A view whose top is inside a line, below a block that changes its height |
| `Editor::set_inlays` `:228` `&&` → `\|\|` | T | New hints move a wrapped view only when its cursor is shown, an unwrapped one never |

### `layout.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Gaps::between` `:92` `>` → `>=` | T | Gaps that take exactly the room are kept |
| `LayoutRoom::least` `:131` `*` → `/` | T | The least width with cells of 8 pixels |
| `least` `:629` `-` → `+`, `-` → `/` (2) | T | The least size of three views side by side counts two gaps |
| `normalize` `:785` `+` → `*`, `:790` `+=` → `*=` (2) | T | A split in the middle of a split of the same direction joins it: order and shares of all views |

### `line_blocks.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LineBlocks<T>::replace` `:54` `>` → `>=` | T | Replacing lines while no block is kept |
| `LineBlocks<T>::replace` `:54` `>` → `>=` | T, else E | A run that starts right where a block does |
| `LineBlocks<T>::range` `:119` `<` → `<=` | E | A block that starts at the end has no row before it |

### `line_spans.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LineSpans::collect` `:126` `+` → `*` | E | The next line's first byte is looked up instead of carried on: the same one |

### `mouse.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `line_at` `:96` `+` → `*` | E | The start of the line past the last one is the text's end too |
| `with_added` `:150` `==` → `!=` | T | A range added with one end of an existing one is a range of its own |
| `top_within` `:291` `>` → `>=` | E | At the same top both branches keep it |
| `Editor::click_line` `:372` `-` → `/` | T | A click past the last line takes the last line |

### `panels.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `panel_page_down` `:794` → `Ok(())`, `panel_page_up` `:800` → `Ok(())` (2) | T | A page down and up in a panel |

### `panels/locations.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::set_locations` `:64` `==` → `!=` | T | Places of two files in turns: two groups |

### `panels/panel.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `PanelList::height` `:254` → `0`, → `1` (2) | T | The height is the one set |

### `panels/problems.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::problem_group` `:57` `>` → `<` | T | A problem over a word, and an empty one, covers its text |
| `column_in_line` `:124` `-` → `+` | E | It only takes the slower way, which counts the same column |
| `column_in_line` `:124` `-` → `+` | T, else E | A column after wide chars and a combining mark on a later line |

### `rows.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `RowMap::is_empty` `:267` → `true` | T | `is_empty` with and without blocks |
| `ViewRows<'a>::gap` `:489` `<` → `<=` | T, else E | The gap above the end of the text |
| `ViewRows<'a>::gap` `:497` `-` → `+` | T | Two block ends and two starts at one line: never over the most gaps |
| `ViewRows<'a>::forward` `:794` `+=` → `-=` | T | Moving forward past the last line of a text with rows below it |

### `tag.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Scan<'_>::after` `:66` `&&` → `\|\|` | T | A comment that holds `-` and a value that holds the start of its end marker |
| `Scan<'_>::token` `:91` `\|\|` → `&&` | T | `<!DOCTYPE html>` and `<?xml ?>` before an element |
| `Scan<'_>::token` `:131` `+=` → `*=`, `+=` → `-=` (2) | T | Spaces between `=` and the value |
| `Scan<'_>::token` `:142` guard → false | T | `<br / >` closes itself |

### `view.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `FollowX::followed` `:115` `>` → `>=` | E | With both sides equal the value set is the one there |

### `wrap.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `graphemes` `:73` `+` → `*` | E | The next boundary is past any position before the text's end |
| `inlay_width` `:89` `+` → `-` | T | A tab in a hint |
| `breaks` `:161` `+` → `*` | T | A hint that belongs to a wide cluster's end wraps with it |
| `breaks` `:168` `+` → `-`, `:169` `+` → `-` (2) | T | Tabs after a hint, and in a hint after a char |
| `breaks` `:174` guard → true, `>` → `>=`, `:182` `>` → `>=`, `:198` `>` → `>=` (4) | T, else E | A blank that starts a row, a char wider than the row, and a cursor cell after either: no row is broken twice |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `code_blocks.rs`, `dashboard.rs`,
  `inline_diagnostics.rs`, `mouse.rs`, `panels.rs`, `rows.rs`,
  `scroll.rs`, `splits.rs`, `wrap.rs`; the modules of `layout.rs`,
  `line_blocks.rs`, `rows.rs`, `tag.rs` and `wrap.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Rows, wrapping, layout

## Phase B — Panels, mouse, tags, highlighting

Each phase: write the tests, see the right one fail with each mutant on
and all pass with none on.

## Phase C — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 51 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Widths are `f32`. The tests use cell widths that add up exactly.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A tag's test: `<!DOCTYPE html>` and `<?xml ?>` before an element | `<!x <a>` and `<?x <a>`, a `<` inside | Without a `<` inside, the mutant reads the same tokens |
| `Editor::click_line` `:372`: a click past the last line | A `shift` click there | A plain click past the end takes the last line either way |
| `normalize` `:785` `+` → `*`: a split in the middle | The split and its siblings of unequal weights | With equal weights the shares are not computed there |
| `LineBlocks<T>::replace` `:54`, a run that starts where a block does | T, by the lines each block has | The values are the same; the lines go into the block before |
| Files of the tests | Also `code_block/tests.rs`, `editor/tests.rs` and the module of `panels/problems.rs`; `tests/` `rows.rs`, `scroll.rs` and `splits.rs` not | The difference shows there, or the helpers are there |
| Every **E** mutant alone leaves the crate's tests passing | The 11 in two sets, those of one expression in different sets | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.103 (untagged); `CI` has not run on it yet. All 51
mutants are handled: 40 T, 11 E. Of the 8 **T, else E**, 4 are T
(`Sigs::splice`, `LineBlocks<T>::replace`, `column_in_line` and `breaks`
`:182`) and 4 are E (`ViewRows<'a>::gap` `:489`, `breaks` `:174` twice and
`:198`). With each T mutant on, at least one new or extended test fails,
the two of `Scan<'_>::token` `:131` by never ending; with none on they
pass. With the E mutants on, the crate's tests pass. `cargo mutants
--list` leaves out those 11 and no others. The tests of `glyph-editor`
pass and `make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
