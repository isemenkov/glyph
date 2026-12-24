# Change 321 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, git log

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 56 in the git log of `glyph-editor`.
Each is killed by a test (**T**), removed with redundant code (**R**),
or excluded as equivalent with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `git/log.rs` | 54 |
| `glyph-editor` `route.rs` | 2 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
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
| Details text | Compare the whole text and its roles for a few commits | One comparison covers all of `details_markup` and `push_patch`; the popup is what the user reads |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

53 **T**, 3 **T, else E**, 0 **E**. A number in brackets counts the
mutants of a row with more than one.

### `git/log.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `<impl PartialEq for SharedGraph>::eq` `:141` → `false` | T, else E | Two handles of one graph are equal, two graphs are not |
| `LogView<'a>::is_empty` `:319` → `false`, → `true`; `LogView<'a>::lanes` `:325` → `0`; `LogView<'a>::graph_row` `:330` → `None`; `LogView<'a>::info` `:340` → `None` (5) | T | The view of a loaded log: its rows, lanes, graph and line information; an empty log has one lane |
| `civil_date` `:364` `+` → `-` | T | 2100-02-28, 2100-03-01 and 1900-03-01 as literal dates |
| `line_text` `:425` `<` → `<=` | T, else E | A ref cut off whole by the width leaves no empty range |
| `Editor::git_log_view` `:449` → `None`, `:450` `==` → `!=` (2) | T | `git_log_view` of the log document and of another one |
| `Editor::git_log_highlight` `:464` → `None`, `:466` `\|\|` → `&&` (2) | T | The highlight of the log's view, of another view and of an empty log |
| `Editor::git_log_highlight` `:474` `==` → `!=`, `:475` `==` → `!=` (2) | T | The highlight follows the cursor and new rows instead of staying the kept one |
| `Editor::open_git_log` `:497` delete field `order` | T | Leaving a file's log keeps the chosen order |
| `Editor::open_git_log_at` `:562` guard → false, `&&` → `\|\|`, `:572` `\|\|` → `&&` (3) | T | A commit opened from elsewhere while a file's log loads, while a log of another repository shows, and with a filter on |
| `Editor::load_log` `:663` `&&` → `\|\|`, `!=` → `==` (2) | T | Going from one file's log to another's starts at the top; reloading the same one keeps the place |
| `Editor::load_log` `:665` `\|\|` → `&&` | T | A reload during the first load still shows the log |
| `Editor::load_log` `:678` `+=` → `*=` | T | A batch of an older load is refused |
| `Editor::git_log_batch_here` `:743` `+` → `*` | T | The lanes of a commit in the third lane without lines |
| `Editor::set_log_text` `:806` `+=` → `*=`; `Editor::fit_git_log` `:1014` `+=` → `*=` (2) | T | A new log text and one fitted to another width raise the document's version |
| `Editor::set_log_text` `:809` `==` → `!=` | T | A reload moves the cursors of the log's views and of no other |
| `Editor::leave_log_at` `:868` `<` → `<=` | T, else E | A line past the reloaded text is not restored |
| `Editor::move_log_commits_here` `:914` `==` → `!=`, `&&` → `\|\|` (3) | T | After commits move, an untouched view goes to the new commit; a moved cursor and another document stay |
| `Editor::queue_log_more` `:1065` `+` → `*` | T | More commits are asked as soon as the last row shown comes near the end |
| `Editor::ask_refs` `:1097` `==` → `!=` | T | A refresh while the log loads asks nothing; a picker still asks |
| `Editor::git_log_refs_here` `:1155` guard → false, guard → true (2) | T | Refs go to the picker that asked and not to one opened since |
| `Editor::resume_refs_picker` `:1173` → `true` | T | `resume_refs_picker` without a log is false |
| `Editor::git_log_details_here` `:1319` → `false`, `:1343` `!=` → `==` (2) | T | Details for the shown commit open the popup; those of another row or load do not |
| `Editor::git_log_details_here` `:1351` `+` → `*`, `:1353` `+` → `-` (2) | T | The popup sits after the refs of a commit with two of them |
| `Editor::switch_from_log` `:1429` `==` → `!=`, `:1440` delete field `current` (2) | T | Switching from the log takes the branch of the same name and kind, not marked current |
| `remap` `:1480` `-` → `+` | T | After the refit the cursor keeps its column on the second line |
| `details_markup` `:1550` → `Default::default()`, `:1553` delete `!`, `:1554` `==` → `!=`, `:1574` delete `!`, `:1587` `>` → `<`, `>` → `==` (6) | T | The details text: no, one and two parents, no files, files, more files |
| `push_patch` `:1595` → `()`, `:1607` guard → true, `:1608` delete arm `FileChange::Renamed`, `:1626` `>` → `<`, `>` → `>=` (5) | T | The patch text: binary, renamed, copied and empty files, and one cut at the limit |
| `git_log_filter` `:1662` → `Ok(())` | T | `git_log_filter` opens the filter |

### `route.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::paste_timeout` `:263` `==` → `!=` | T | A late paste answer goes to the window that waits, not to another one |
| `Editor::git_log_details` `:320` → `true` | T | Details for an unknown load are refused |

## Files created / modified

- Tests: `crates/glyph-editor/tests/git_log.rs`; the module of
  `git/log.rs` for `civil_date`, `line_text`, `remap` and the details
  text.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — The log's view, highlight, dates and details text

## Phase B — Loading, reloading, refs and details answers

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

- All 56 mutants are handled or have a `Deviations` row.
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
| `SharedGraph::eq` `:141`, `line_text` `:425`, `Editor::leave_log_at` `:868` T, else E | T | Each has an input that tells it apart; nothing is excluded, so `.cargo/mutants.toml` is unchanged |
| `Editor::leave_log_at` `:868` through a reload | Called in the module | A reload never leaves the log at a line past its text |
| `Editor::resume_refs_picker` `:1173` is false | The message that the log is not open | The function is internal; the message is what the user sees |
| `Editor::switch_from_log` `:1429`, one mutant | Both `==` of the line checked | The table does not say which one was missed |
| Files of the tests | Also `tests/git_blame.rs`, `tests/git_reword.rs` and `tests/windows.rs` | The helpers for opening a commit from a blame, for rewritten commits and for a second window are there |
| Mutants listed in `mutants.out` of the run | Taken from the table and `cargo mutants --list` | The artifact did not fit on the disk quota; `git/log.rs` has not changed since the run, so the line numbers hold |
| Each mutant applied by its text, then reverted | All behind a runtime switch in one build of a scratch copy, the new tests once per mutant | The working tree never held a mutant |

## Status

Implemented in 0.13.85 (untagged), `CI` pending. All 56 mutants are
handled: 56 T, 0 R, 0 E. With each of them on, at least one test fails;
with none on they pass. The tests of `glyph-editor` pass and `make lint`
is clean; the full check is left to `CI`. No test showed a bug.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
