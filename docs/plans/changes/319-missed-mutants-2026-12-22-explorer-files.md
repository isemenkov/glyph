# Change 319 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, explorer and files

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 100 in the explorer, file operations,
file icons and visit ranking of `glyph-editor`. Each is killed by a test
(**T**), removed with redundant code (**R**), or excluded as equivalent
with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `explorer.rs` | 34 |
| `glyph-editor` `explorer/edit.rs` | 1 |
| `glyph-editor` `explorer/keys.rs` | 33 |
| `glyph-editor` `explorer/listing.rs` | 5 |
| `glyph-editor` `file_icon.rs` | 9 |
| `glyph-editor` `file_ops.rs` | 14 |
| `glyph-editor` `frecency.rs` | 4 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [322](322-missed-mutants-2026-12-22-pickers.md),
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

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| Key tables | One table per key handler: a key, its modifiers, the text and cursor after it. A key with a modifier it does not take must do nothing | A guard turned to `true` or `false` is a key that works with the wrong modifier or not at all. One table covers a whole handler, also for keys added later |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

99 **T**, 1 **T, else E**, 0 **E**. A number in brackets counts the
mutants of a row with more than one.

### `explorer.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Explorer::hidden` `:517` → `false` | T | `hidden` before and after the toggle |
| `Explorer::is_stale` `:548` delete `!`, `&&` → `\|\|`, `<` → `==` (3) | T | Stale while listing, and with a filter whose ranking is older than the items; not after the ranking came, nor without a filter |
| `Explorer::is_empty_dir` `:554` → `true`; `Explorer::is_empty` `:579` → `false` (2) | T | `is_empty_dir` and `is_empty` for a listed empty directory, one with an error, one with items and one whose filter matches nothing |
| `Explorer::matched` `:586` → `0` | T | `matched` with and without a filter |
| `Explorer::item_of` `:607` `<` → `<=`; `Explorer::row_of` `:614` `<` → `<=`; `Explorer::selected` `:627` `<` → `<=`; `Explorer::select` `:700` `<` → `<=` (4) | T | One past the last row is no item, no row and no selection |
| `Explorer::row_of` `:613` `==` → `!=` | T | After filtering, the row of a kept item |
| `Explorer::preview_scroll` `:664` → `-1`, `:665` `==` → `!=`; `Explorer::set_preview_scroll` `:671` → `()` (3) | T | The preview's scroll is kept for its item and is 0 for another |
| `Explorer::set_room` `:675` → `()` | T | A smaller room scrolls the selection back into view |
| `Explorer::show_selected` `:682` `<` → `==`, `<` → `>`, `:685` `+` → `*`, `-` → `+` (4) | T | Stepping down past the last row shown and up past the first one: exact scroll positions |
| `Explorer::scroll_by` `:716` `+` → `*`, `+` → `-`, `-` → `+` (4) | T | Scrolling moves the selection only as far as the rows shown, also in a list shorter than the window |
| `Explorer::reset` `:753` `+=` → `*=`; `Explorer::replaced` `:809` `+=` → `*=`; `Explorer::append` `:827` `+=` → `*=`, `+=` → `-=`; `Explorer::clear_filter` `:896` `+=` → `*=`, `+=` → `-=` (6) | T | A ranking asked before the items were replaced, added to or unfiltered is refused |
| `Explorer::append` `:826` `&&` → `\|\|`, delete `!` (2) | T | Items that come without a filter do not make the rows stale |
| `Explorer::settle_keep` `:845` `==` → `!=` | T | A path to keep that is not listed yet waits for the next chunk and is dropped at the end |
| `Editor::explorer_text` `:1157` → `true` | T | `explorer_text` without an explorer is false |

### `explorer/edit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::explorer_apply` `:170` delete field `select` | T | After a create or a rename the new path is selected |

### `explorer/keys.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Explorer::accept` `:17` guard → true | T | Opening a directory in a split does nothing |
| `Explorer::key` `:39` guard → false, guard → true, `:40` guard → false, `:41` guard → false (4) | T | `Shift` with the arrows and page keys scrolls the preview; without it they move the selection |
| `Explorer::key` `:46` guard → false, guard → true, delete `-`, `:51` guard → false, `&&` → `\|\|`, `==` → `!=` (6) | T | `Up`, `Ctrl-u` in the rows and in the filter |
| `Explorer::row_key` `:89` guard → true | T | One `g` does not go to the top, `g g` does |
| `Explorer::filter_key` `:118` guard → false, `:126` `&&` → `\|\|`, `:128` guard → true, `:130` guard → true, `:131` guard → false, guard → true, `:132` guard → false, `:133` guard → true, `:135` guard → true, `:136` guard → false (10) | T | The filter's key table: each key with and without its modifier, then the text and the cursor |
| `Explorer::edit_key` `:148` guard → false, `:151` guard → false, `:153` guard → true, `:154` guard → false, guard → true, `:155` guard → true, `:156` guard → false, `:157` guard → false, `:158` guard → false (9) | T | The name line's key table, the same way |
| `Editor::explorer_step` `:283` `>` → `<`, `:284` `\|\|` → `&&` (2) | T | `Esc` with marks clears them, with files taken forgets them, with neither closes |

### `explorer/listing.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::explorer_list_failed_here` `:128` `\|\|` → `&&` (2) | T | A failure of another explorer's, of an older listing's or of a deep listing's is ignored, each alone |
| `Editor::explorer_files_failed` `:180` → `false`, `:183` `!=` → `==` (2) | T | A failed deep listing of this explorer ends it and says so; one of another is refused |
| `Editor::explorer_ranked` `:198` guard → true | T | A ranking for a closed explorer's id is refused |

### `file_icon.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `by_extension` `:216` delete arm `b"json" \| b"jsonc" \| b"json5"`, `:221` delete arm `b"ts" \| b"mts" \| b"cts"`, `:223` delete arm `b"vue"`, `:225` delete arm `b"css"`, `:227` delete arm `b"c" \| b"h"`, `:228` delete arm `b"cpp" \| b"hpp" \| b"cc" \| b"cxx" \| b"hh"`, `:229` delete arm `b"go"`, `:230` delete arm `b"lua"`, `:231` delete arm `b"php"` (9) | T | A table of every extension and its icon |

### `file_ops.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `FileOp::doing` `:86` → `""` | T | The label of each kind of operation |
| `progress` `:173` → `String::new()` | T | `progress` at the start, in the middle, past the end and of an empty batch |
| `FileOps::leave` `:335` → `()`, `:336` delete field `next` (2) | T | Leaving a project during a batch: its late answer is ignored and the next batch gets a new id |
| `Editor::file_ops_label` `:372` → `None`, → `Some((0, String::new()))` (2) | T | `file_ops_label` names the running batch and its id |
| `Editor::file_question` `:379` → `None`, → `Some("")`, → `Some("xyzzy")` (3) | T | `file_question` with the explorer asking, and not asking |
| `Editor::file_ops_resolved_here` `:444` `&&` → `\|\|` | T | A resolve answer for another batch, or for one already running, is ignored |
| `Editor::file_ops_done_here` `:560` guard → true | T | A failure that is not about the trash asks nothing |
| `Editor::file_ops_done_here` `:576` delete field `updated` | T | After the question about the trash, the message still counts the files updated before it |
| `Editor::typed_path` `:846` guard → false | T, else E | `~` alone gives the home without a slash after it; E if only paths are compared |
| `outcome_message` `:908` `==` → `!=` | T | One and two special files skipped |

### `frecency.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:19` `*` → `+` | T | The weight one second before and after an hour, in seconds |
| `score` `:101` `*` → `/` | T | Three visits score three times one |
| `Frecency::seed` `:116` `&&` → `\|\|`, `>` → `>=` (2) | T | Visits with a count of 0, below 0 or not a number are not read |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `explorer.rs`, `file_ops.rs`,
  `leave_project.rs`; the modules of `file_icon.rs` and `frecency.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `explorer.rs`, `explorer/listing.rs`, `explorer/edit.rs`

## Phase B — `explorer/keys.rs`: the key tables

## Phase C — `file_ops.rs`, `file_icon.rs`, `frecency.rs`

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
| `Explorer::scroll_by` `:716` second `-` → `+` (column 79) T | R: `.min(self.len() - 1)` is gone | The selected row is always below the row count, so the clamp to the rows shown never needs it. No input tells the mutant apart |
| `Explorer::clear_filter` `:896` (2) T | R: the generation is no longer raised there | Without a filter nothing is ranked, and typing the next one raises it. Only the number changed |
| `Editor::file_ops_done_here` `:576` T | R: `stage` and `updated` of the batch asked about are gone | The answer to the question takes only the operations, the notes and the row to select. A batch of deletes asks no server either, so it has no files updated to count |
| `Editor::typed_path` `:846` T, else E | R: the arm for `~` alone is gone | `normalize` rebuilds the path, so the slash after the home never shows. A test compares the text of the path |
| A ranking asked before the rows were replaced, added to or unfiltered is refused | The tests check that a new ranking is asked for and that the rows are stale until then | `take_ranking` refuses only a ranking newer than the newest one asked for or not newer than the one shown. An older one is taken, and after the rows were replaced it marks the wrong ones until the next ranking comes: with the filter `b` over `alpha`, `beta`, a refresh to `beta`, `bold` shows `bold` alone. Reported, its own change |
| A script applies each mutant by its text and reverts it | All mutants behind a runtime switch in a scratch copy, one build, the new tests once per mutant | The working tree never held a mutant |
| Phase D: `cargo mutants --list` | Not run | No **E**, so nothing is excluded |

## Status

Implemented in 0.13.79 (untagged), `CI` pending. All 100 mutants are
handled: 95 T, 5 R, 0 E. With each of the 95 switched on, at least one
of the new tests fails; with none on they pass. The tests of
`glyph-editor` pass and `make lint` is clean; the full check is left to
`CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Refusing a ranking asked before the explorer's rows were replaced | New behaviour, out of scope | A change of its own |
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
