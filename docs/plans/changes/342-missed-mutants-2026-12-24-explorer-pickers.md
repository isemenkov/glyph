# Change 342 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, explorer, files and pickers

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 76 in the explorer, file
operations, visit ranking, pickers and replacing in files of
`glyph-editor`. Each is killed by a test (**T**), removed with redundant
code (**R**), or excluded as equivalent with its reason (**E**), as in
change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `explorer.rs` | 8 |
| `glyph-editor` `explorer/edit.rs` | 2 |
| `glyph-editor` `explorer/entry.rs` | 1 |
| `glyph-editor` `explorer/keys.rs` | 5 |
| `glyph-editor` `explorer/rows.rs` | 1 |
| `glyph-editor` `file_ops.rs` | 6 |
| `glyph-editor` `frecency.rs` | 6 |
| `glyph-editor` `picker/filter.rs` | 1 |
| `glyph-editor` `picker/item.rs` | 1 |
| `glyph-editor` `picker/mod.rs` | 15 |
| `glyph-editor` `picker/pattern.rs` | 1 |
| `glyph-editor` `picker/preview.rs` | 2 |
| `glyph-editor` `picker/rank.rs` | 2 |
| `glyph-editor` `picker/tree.rs` | 6 |
| `glyph-editor` `pickers.rs` | 13 |
| `glyph-editor` `projects.rs` | 2 |
| `glyph-editor` `replace_files.rs` | 4 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [343](343-missed-mutants-2026-12-24-git.md),
  [344](344-missed-mutants-2026-12-24-lsp-popups.md),
  [345](345-missed-mutants-2026-12-24-rows-panels.md),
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

62 **T**, 5 **T, else E**, 9 **E**.
A number in brackets counts the mutants of a row with more than one.

### `explorer.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Explorer::height` `:644` delete `!` | T | The height while creating a file is one row less, while renaming it is not |
| `Explorer::show_selected` `:684` `<` → `<=` | E | At the first row shown both branches keep the scroll |
| `Explorer::take_ranking` `:858` `\|\|` → `&&`, `>` → `<` (2) | T | A ranking older than the shown one, and one newer than the last asked, are refused |
| `Explorer::ask_again` `:866` → `()` | T | After `ask_again` the ranking not yet shown is asked for once more |
| `Editor::list_placed_explorer` `:1023` `!=` → `==` | T | A resumed explorer lists its folder only when the listing is not done |
| `Editor::explorer_text` `:1153` → `false`, `:1157` `&&` → `\|\|` (2) | T | Text goes to the filter and to an edited name, not to the rows; a control char goes nowhere |

### `explorer/edit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::explorer_apply` `:158` guard → false | T | Renaming to the same name ends the edit without an operation |
| `Editor::explorer_paste` `:263` delete field `select` | T | After pasting, the pasted entry is selected |

### `explorer/entry.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `natural_cmp` `:33` `&&` → `\|\|` | T | `a1` and `ab`, both ways round |

### `explorer/keys.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Explorer::key` `:37` guard → false, `:43` guard → true, `:54` guard → false, guard → true (4) | T | The key table: each key with and without its modifier |
| `Explorer::row_key` `:94` guard → false | T | `h` in the deep view leaves it, without it goes up |

### `explorer/rows.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `widen` `:12` → `()` | T | The columns are as wide as their widest cells |

### `file_ops.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::will_rename_result_here` `:489` `&&` → `\|\|` | T | An answer of the servers for another operation, and one after the edits began, is ignored |
| `Editor::move_focused_file` `:768` `&&` → `\|\|` | T | The note to save first comes only with a copy of a modified file |
| `Editor::move_focused_file` `:778` delete field `notes` | T | The same note reaches the message |
| `Editor::typed_prefill` `:826` guard → false | T | The prompt of `:explorer-move` holds the path, that of another command does not |
| `outcome_message` `:872` guard → true | T | One operation done of two names the count |
| `outcome_message` `:893` `>` → `>=` | T | Nothing done says nothing of updated files |

### `frecency.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `merge` `:77` `>` → `>=` | T, else E | A list exactly at the limit keeps its order |
| `age` `:92` `>` → `>=`, `Frecency::visit` `:138` `>` → `>=` (2) | T | A sum of exactly 10000 does not age the visits |
| `Frecency::visit` `:133` `>` → `>=` | T, else E | A visit of a path known with a count of 0 |
| `Frecency::visit` `:138` `+` → `*`, `+` → `-` (2) | T | The visit that takes the sum past 10000 ages the others |

### `picker/filter.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `words` `:38` delete `!` | T | An escaped backslash before a space ends the word |

### `picker/item.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `widen` `:480` `<` → `<=` | E | Resizing to the length there changes nothing |

### `picker/mod.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `PickerKind::label` `:382` delete arm `Self::Grep{..}`, `:384` delete arm `Self::Prefixes` (2) | T | The titles of the grep and the prefix picker |
| `Picker::jump_run` `:842` `-` → `+`, `-` → `/`, `Picker::skip_context` `:876` `-` → `+`, `-` → `/` (4) | E | The selection is always below the row count, so `min` never picks the other side; `skip_context`'s exclusion names another column |
| `Picker::skip_context` `:884` `+` → `*` | T | Going up from a context row that is not the first |
| `Picker::set_files_root` `:1116` guard → true | T | A file picker that has a root keeps it |
| `Picker::set_front` `:1231` `<` → `<=` | T | An item one past the last is not put in front |
| `Picker::height` `:1290` → `0`, → `1` (2) | T | The height is the one set |
| `Picker::settle_pending` `:1437` `&&` → `\|\|` | T | A resume whose marks never came is forgotten when the items are done |
| `Picker::reorder_items` `:1474` `+=` → `*=` | T | Items in a new order are ranked again |
| `Picker::select` `:1595` `<` → `<=` | T | A click below the last row selects nothing |
| `Picker::scroll_by` `:1612` `>=` → `<` | T | Scrolling up onto a context row selects the row above it, down the row below |

### `picker/pattern.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `needs_chars` `:81` `&&` → `\|\|` | T, else E | An exact atom with an upper-case letter, and a fuzzy one; E if only speed shows it |

### `picker/preview.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:15` `*` → `+` | T | The limit is 1048576 bytes |
| `header_names_at` `:248` `&&` → `\|\|` | T | `--- ` and `+++ ` without `@@` are no diff header |

### `picker/rank.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ranked_on` `:186` `<` → `<=`, `:190` `-` → `/` (2) | E | At the limit nothing is cut; one place later leaves the same items before it |

### `picker/tree.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Tree::insert_children` `:87` `>` → `>=` | T, else E | `insert_children` under a node; its contract says that node has none, so no parent is `at` |
| `Tree::has_children` `:116` → `true` | T | `has_children` of a leaf |
| `Tree::set_folded` `:126` guard → true | T | Folding a folded node changes nothing |
| `Folds::unfold` `:345` `&&` → `\|\|` | T | Unfolding while a search is on, and past the last node, does nothing |
| `Folds::fold_all` `:357` delete `!` | T | Folding all folds only nodes with children |
| `TreeView::node_of` `:427` `<` → `<=` | T | A target one past the last node has none |

### `pickers.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::take_picker` `:213` delete arm `PickerKind::Grep{..}` | T | A resumed grep starts without the old matches |
| `Editor::resumed_prefix` `:689` → `()` | T | A picker opened by a prefix and resumed still has it |
| `Editor::picker_items_here` `:754` `>` → `>=` | T | An item with a score of 0 is not put in front |
| `Editor::picker_ranked_here` `:784` guard → true | T | A ranking for a picker already replaced is refused |
| `Editor::send_picker_rows` `:1010` delete arm `PickerKind::Locations{title}`, `:1011` delete arm `PickerKind::Jumps` (2) | T | The title the locations panel takes from a locations and a jumps picker |
| `Editor::open_in_splits` `:1049` `>` → `>=` | T | Files that all fit into splits give no message |
| `Editor::scroll_picker` `:1383` `!=` → `==` | T | Scrolling says whether anything moved |
| `Editor::preview_of` `:1422` guard → true | T | The preview of an open document that is not focused shows the place it was left at |
| `Editor::picker_preview` `:1577` `&&` → `\|\|` | T | A match range past the text, and one on another line than its own, is not marked |
| `Editor::queue_preview` `:1748` guard → true | T, else E | The text of a folder's preview gets no colors |
| `Editor::queue_commit_preview` `:1846` `&&` → `\|\|`, `Editor::queue_colors` `:1912` `&&` → `\|\|` (2) | T | The same path from another commit, and another path, are asked for again |

### `projects.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ProjectAt::is_remote` `:40` → `false`, → `true` (2) | T | `is_remote` of both kinds |

### `replace_files.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `replaced` `:81` `&&` → `\|\|` | T | A line with two matches gets the replacement of its own |
| `review_note` `:91` `>` → `<` | T | The note counts skipped matches, and says nothing of none |
| `Editor::forget_replacement` `:191` → `()` | T | After the prompt is closed, an answer changes nothing |
| `Editor::accept_replacement` `:219` guard → false | E | The line's rope is built again: the same one |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `explorer.rs`, `file_ops.rs`,
  `files.rs`, `picker.rs`, `picker_actions.rs`, `picker_preview.rs`,
  `replace_files.rs`; the modules of `explorer/`, `frecency.rs`,
  `picker/` and `projects.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Explorer, file operations, visits

## Phase B — Pickers and previews

## Phase C — Replacing in files

Each phase: write the tests, see the right one fail with each mutant on
and all pass with none on.

## Phase D — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 76 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The previews and rankings come from workers. The tests answer the
  requests themselves and wait on no thread.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `PickerKind::label` `:382` T | R: the arm is gone | `Picker::title` builds the title of a grep itself, so nothing read it |
| `Editor::picker_items_here` `:754` T | E | Items scoring 0 go after the other front ones in item order, where they stand anyway |
| `words` `:38`: an escaped backslash before a space | An escaped space in a filter | Without any escape a backslash pair ends at the space too; the pair is checked beside it |
| `replaced` `:81`: a line with two matches | A match longer than what the query finds there | Only edits inside the match's range are looked at, so another match of the line is never one of them |
| `Editor::queue_commit_preview` `:1846`: also the same path from another commit | Another path of the same commit | One picker shows one commit |
| `Editor::take_picker` `:213`, `Editor::picker_ranked_here` `:784`, `Editor::forget_replacement` `:191` | Tested in their modules | A resumed grep searches again whatever was kept, a ranking is routed to the window of its picker first, and only the prompt gives an answer |
| Files of the tests | Also `tests/` `git_commit_files.rs`, `grep.rs` and `navigation.rs`, and the modules of `lsp/hierarchy.rs`, `pickers.rs` and `replace_files.rs`; `files.rs` not | The difference shows there, or the helpers are there |
| Every **E** mutant alone leaves the crate's tests passing | The 13 in two sets, those of one expression in different sets | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.101 (untagged); `CI` has not run on it yet. All 76
mutants are handled: 62 T, 1 R, 13 E. Of the 5 **T, else E**, 2 are T
(`needs_chars`, `queue_preview`) and 3 are E (`merge`, `Frecency::visit`,
`insert_children`). Where the table's line and operator fit a second
mutant (`outcome_message`, `header_names_at`), it was checked too. With
each T mutant on, at least one new or extended test fails; with none on
they pass. With the E mutants on, the crate's tests pass. `cargo mutants
--list` leaves out those 13 and no others. The tests of `glyph-editor`
pass and `make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
