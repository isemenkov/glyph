# Change 322 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, pickers

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 84 in the pickers, grep and replacing
in files of `glyph-editor`. Each is killed by a test (**T**), removed
with redundant code (**R**), or excluded as equivalent with its reason
(**E**), as in change [227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `grep.rs` | 11 |
| `glyph-editor` `picker/item.rs` | 3 |
| `glyph-editor` `picker/mod.rs` | 29 |
| `glyph-editor` `picker/preview.rs` | 6 |
| `glyph-editor` `picker/rank.rs` | 3 |
| `glyph-editor` `picker/tree.rs` | 8 |
| `glyph-editor` `pickers.rs` | 15 |
| `glyph-editor` `replace_files.rs` | 9 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [323](323-missed-mutants-2026-12-22-lsp-popups.md),
  [324](324-missed-mutants-2026-12-22-rows-panels.md),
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
- Already rewritten since, so checked first for whether the mutant still
  exists: `replace_files.rs:234` `Editor::accept_replacement`,
  `replace_files.rs:240` `Editor::accept_replacement`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| Key table | The picker's keys as one table, as in change [319](319-missed-mutants-2026-12-22-explorer-files.md) | The same reason |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

74 **T**, 3 **T, else E**, 7 **E**. A number in brackets counts the
mutants of a row with more than one.

### `grep.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `GrepState::leave` `:72` → `()`, `:73` delete field `options` (2) | T | Leaving the project closes the grep but keeps its options |
| `cut_line` `:98` `-` → `+`, `:99` `>` → `>=` (2) | T | A line of exactly the limit is not cut, one char more is, with indentation before it |
| `Editor::grep_tick` `:214` `>` → `>=` | T | The search runs at its due time, not one tick later |
| `Editor::refresh_line_picker` `:463` `>` → `>=` | T | `:line` in an empty text and in one that ends in a break |
| `Editor::refresh_line_picker` `:475` `-` → `+`, `-` → `/`, `:481` `+` → `*`, `+` → `-` (4) | T | `:line:column` on the last line and past a line's end |
| `Editor::open_prefix` `:543` `!=` → `==` | T | A prefix typed over another picker keeps the rest of the query |

### `picker/item.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Column::shrink` `:216` delete field `cut`; `Column::inline_icon` `:265` delete field `icon`; `Column::right` `:273` delete field `align` (3) | T | The columns' cut, icon and alignment |

### `picker/mod.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `<impl fmt::Display for PickerId>::fmt` `:52` → `Ok(Default::default())` | T | The text of a picker id |
| `PickerKind::label` `:385` delete arm `Self::Symbols{..}`, `:386` delete arm `Self::WorkspaceSymbols{..}` (2) | T | The labels of both symbol pickers |
| `Order::row` `:468` `<` → `<=` | T, else E | The row of an item next to skipped ones |
| `Picker::change_tree` `:682` guard → true | T | A mark hidden by two folds in a row comes back once |
| `Picker::pinned_at` `:736` `<` → `<=` | T | No header is pinned past the last row |
| `Picker::jump_group` `:771` `-` → `/` | T | Jumping back from no group goes to the last one |
| `Picker::step_file` `:792` `-` → `+`; `Picker::skip_context` `:880` `-` → `/` (2) | E | The selection is always below the row count, so `min` never picks the other side |
| `Picker::set_kind` `:973` `+=` → `*=`; `Picker::append` `:1395` `+=` → `*=` (2) | T | A ranking from before the kind changed or the rows were replaced is refused |
| `Picker::widths` `:1110` → `Vec::leak(Vec::new())` | T | The column widths of the rows |
| `Picker::set_last` `:1267` `<` → `==`, `<` → `>` (2) | T | Moving the last item, in front and with scores, keeps each score with its item |
| `Picker::show_selected` `:1361` `<` → `<=` | E | At the first row shown both branches keep the scroll |
| `Picker::settle_pending` `:1438` delete `!` | T | A selection to restore waits for the chunk that has it |
| `Picker::set_query` `:1493` `>` → `==`, `>` → `>=` (2) | T | A query set with the cursor in the middle |
| `Picker::start_walking` `:1515` → `()` | T | `start_walking` shows the spinner |
| `Picker::narrow` `:1529` → `None` | T, else E | The next ranking request starts from the last matches; E if only its speed shows it |
| `Picker::scroll_by` `:1608` `-` → `+`, `-` → `/` (2) | T | Scrolling a list shorter than the window |
| `Picker::key` `:1691` guard → true, `:1764` guard → true, `:1768` guard → true, `:1769` guard → true (4) | T | The picker's key table: each key with and without its modifier |
| `Picker::key` `:1701` `&&` → `\|\|`, `:1714` `&&` → `\|\|` (2) | T | `Alt-j` and `Alt-J` in a picker with and without groups or files |
| `Picker::key` `:1733` guard → true | T | A frozen grep refuses the case toggle |

### `picker/preview.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:13` `*` → `+`, `*` → `/` (2) | T | The limit is 8388608 bytes |
| `Cache::color` `:143` `&&` → `\|\|` | T | Colors go to the preview of that path and kind only |
| `PreviewBody<'_>::highlights` `:192` → `vec![]` | T | A text preview with a tree has highlights |
| `diff_line` `:227` `<` → `<=`, `:232` `>` → `>=` (2) | T | A patch's first line, one starting with `+` among them |

### `picker/rank.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `rank_after` `:126` `<` → `<=`, `<` → `>`; `score_split` `:307` `<=` → `>` (3) | E | One thread or many give the same ranking; only speed differs |

### `picker/tree.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Tree::insert_children` `:86` `>` → `>=` | E | A node's parent comes before it, so the node at `at` has no parent to move |
| `Tree::insert_children` `:87` `>` → `==`, `+` → `*` (2) | T | Children put in before a nested folder move its rows' parents |
| `Folds::unfold` `:345` `<` → `<=` | T, else E | Unfolding past the last row does nothing |
| `Folds::fold_all` `:361` delete `!` | T | Unfolding all forgets the kept folds, folding all does not |
| `TreeView::node_of` `:423` `<` → `<=`, `<` → `==`, `<` → `>` (3) | T | The outline finds a symbol's row, and none for one past the end |

### `pickers.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `system_now` `:36` → `0`, → `1` (2) | T | The system clock is past 2020 |
| `PickerState::leave` `:94` → `()`; `Editor::forget_previews` `:224` → `()` (2) | T | Leaving a project and `forget_previews` read previews again |
| `Editor::picker_preview_on` `:141` → `true` | T | `picker_preview_on` after the toggle |
| `Editor::buffer_cells` `:307` `==` → `!=` | T | The buffer picker counts errors and warnings apart |
| `Editor::set_picker_room` `:706` `>` → `==`, `>` → `>=` (2) | T | `set_picker_room` says whether it asked for a preview |
| `Editor::send_picker_rows` `:1010` delete arm `PickerKind::Grep{..}` | T | Rows sent from a grep are titled `grep` |
| `Editor::scroll_picker` `:1373` `!=` → `==` | T | Scrolling the explorer says whether anything moved |
| `Editor::picker_preview` `:1606` guard → false | T | An empty directory's preview says `empty` |
| `Editor::queue_diff` `:1808` `+=` → `*=`; `Editor::queue_commit_preview` `:1844` `+=` → `*=`; `Editor::queue_stash_preview` `:1875` `+=` → `*=` (3) | T | A preview answer from before the last ask is refused, for a diff, a commit and a stash |
| `history_query` `:2031` delete arm `PickerKind::Grep{frozen:Some(text), ..}` | T | A frozen grep is remembered by its pattern |

### `replace_files.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `review_note` `:102` `>` → `>=` | T | The note about opening files at the limit and one file past it |
| `Editor::ask_replacement` `:186` `\|\|` → `&&` | T | Without a pattern and without matches, each alone, there is nothing to replace |
| `Editor::ask_replacement` `:194` `==` → `!=` | T | `1 file` and `2 files` in the prompt |
| `Editor::accept_replacement` `:234` guard → false | T | Matches replaced by the same text are no changes |
| `Editor::accept_replacement` `:240` `+=` → `*=`, `+=` → `-=`, `:244` `>` → `<`, `>` → `==`, `>` → `>=` (5) | T | Two matches not found again are counted in the message; with none the text stays the same |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `picker.rs`, `picker_actions.rs`,
  `picker_preview.rs`, `grep.rs`, `replace_files.rs`,
  `leave_project.rs`; the modules of `picker/mod.rs`, `picker/tree.rs`
  and `picker/preview.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `picker/`

## Phase B — `pickers.rs`, `grep.rs`, `replace_files.rs`

Each phase: write the tests, apply each mutant by its text, see the
right test fail, revert it.

## Phase C — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then `make
  lint`. The full check is left to `CI`.

## Definition of done

- All 84 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Changes 301 and 302 rewrote parts of `grep.rs`, `replace_files.rs` and
  `picker/item.rs` after the tested commit.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `cut_line` `:99` T | E | With exactly 300 chars left the last place to cut from is the start, so nothing is cut either way |
| `Order::row` `:468` T, else E | E | An item among the skipped ones returned before |
| `Picker::pinned_at` `:736`: past the last row | A header is pinned with two rows shown | The mutant is in the check of the height |
| `Picker::jump_group` `:771` T | R: the arms for no group are gone | The first row of a git status is always a header, so there is always a group |
| `Picker::scroll_by` `:1608` (2) T | R: `.min(self.len() - 1)` is gone | The selection is below the row count already, so the bound never moves it |
| `Picker::change_tree` `:682`: a mark hidden by two folds | A mark folded away and restored | Two folds in a row never list a mark twice; a restore does |
| `Picker::set_kind` `:973`, `Picker::append` `:1395`: the old ranking is refused | A new ranking is asked for | An old ranking is taken by both; see the bug in the status |
| `Picker::settle_pending` `:1438`: a selection to restore | Marks to restore | The mutant is in the check of the marks |
| `Picker::narrow` `:1529`, `Folds::unfold` `:345` T, else E | T; E | The request for the ranking carries the matches; there is no node past the last |
| `GrepState::leave` `:72` through the API | In its module | Every search resets the counts, so only the options show |
| `Folds::fold_all` `:361`, `Editor::send_picker_rows` `:1010`, `Editor::scroll_picker` `:1373` T | No new test | Tests added since the run fail with them |
| Files of the tests | Also the modules of `grep.rs`, `pickers.rs`, `picker/item.rs` and `lsp/symbols.rs`, and `tests/` `explorer.rs`, `git_status.rs`, `git_commit_files.rs`, `git_stash.rs`; `picker_actions.rs` not | The difference shows there, or the helpers are there |
| An entry per **E** | The entries also cover three mutants the run did not report: `/` in `step_file`, `+` in `skip_context`, `==` in `rank_after` | The same operators, equivalent for the same reason |
| Each mutant applied by its text, then reverted | All but five behind a runtime switch in a scratch copy, the new tests once per mutant; those five, in constants, in three more builds of the copy | The working tree never held a mutant |

## Status

Implemented in 0.13.84 (untagged), `CI` pending. All 84 mutants are
handled: 71 T, 3 R, 10 E. With each of the 71 on, at least one test
fails; with none on they pass. With the 10 and the 3 more the exclusions
cover on, all tests of `glyph-editor` pass. `cargo mutants --list`
leaves out those 13 and no others. The tests of `glyph-editor` pass and
`make lint` is clean; the full check is left to `CI`.

A bug found, not fixed here: a ranking asked for before a picker's rows
were replaced is still taken when it arrives after. It names rows by
their number, so until the next ranking arrives the picker can show rows
that do not match the query.

| Deferred | Why | Where it would go |
|---|---|---|
| The late ranking over replaced rows | A behaviour change | Its own change |
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
