# Change 320 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, git

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 86 in the git code of `glyph-editor`,
without the log ([321](321-missed-mutants-2026-12-22-git-log.md)). Each
is killed by a test (**T**), removed with redundant code (**R**), or
excluded as equivalent with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `git.rs` | 2 |
| `glyph-editor` `git/branch.rs` | 3 |
| `glyph-editor` `git/commit.rs` | 1 |
| `glyph-editor` `git/commit_files.rs` | 5 |
| `glyph-editor` `git/conflict.rs` | 5 |
| `glyph-editor` `git/diff.rs` | 14 |
| `glyph-editor` `git/diff_split.rs` | 22 |
| `glyph-editor` `git/explorer.rs` | 2 |
| `glyph-editor` `git/reword.rs` | 2 |
| `glyph-editor` `git/stash.rs` | 1 |
| `glyph-editor` `git/status.rs` | 8 |
| `glyph-editor` `git/sync.rs` | 16 |
| `glyph-editor` `git/tree.rs` | 5 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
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
| Late answers | One test per state: ask, leave the project, ask again, give the first answer: it is refused | The kept `seq` exists for exactly this, and no test does it |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

78 **T**, 5 **T, else E**, 3 **E**. A number in brackets counts the
mutants of a row with more than one.

### `git.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `GitState::clear` `:151` `+=` → `*=`, `+=` → `-=` (2) | T | Leaving a repository with conflicts shown raises their serial by one |

### `git/branch.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `BranchState::leave` `:161` delete field `seq` | T | A branch answer asked before leaving the project is ignored after it |
| `Editor::accept_branch_rename` `:411` `\|\|` → `&&` | T | Renaming a branch to nothing and to its own name asks nothing, each alone |
| `Editor::list_branches_again` `:510` `+` → `*` | T | After deleting a branch the next row is selected, for the first, a middle and the last one |

### `git/commit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::git_commit_message` `:148` guard → true | T | The kept comment is used only while its message document is open |

### `git/commit_files.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `CommitFilesState::leave` `:122` → `()` | T | Leaving the project forgets the commit's files, keeps its folds and refuses late answers |
| `CommitFilesState::next` `:130` → `0`, → `1`, `+=` → `*=` (3) | T | Two asks in a row get different numbers, and the first answer is ignored |
| `Editor::commit_file_here` `:348` `+=` → `*=` | T | A commit file's base raises the generation, so its changes are worked out again |

### `git/conflict.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Document::sync_conflicts` `:339` `+=` → `*=`, `+=` → `-=` (2) | T | Conflicts that go away raise the serial by one |
| `git_conflict_prev` `:565` `<` → `==` | T | `[ x` from inside, between and on the start of conflicts |
| `range_lines` `:575` `>` → `<` | T | A cursor and a selection over two conflicts, resolved |
| `resolve` `:641` `-` → `+` | T | Resolving two conflicts at once selects each one's kept text |

### `git/diff.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Changes::compute` `:312` `+` → `-` | T | Changes against the index are found line by line, not as one block as when the time is up |
| `line_edits` `:568` `<` → `<=`, `<` → `==` (2) | T, else E | Two edits on neighbouring lines and two on the same line |
| `range_lines` `:746` `-` → `/` | T | The lines of a selection that ends at a line's start |
| `reverts` `:957` `<` → `<=`, `:958` `\|\|` → `&&`, `:959` `\|\|` → `&&` (3) | T | Reverts that overlap, touch, start together, and two empty ones at one place |
| `git_revert_hunk` `:1018` `!=` → `==` | T | Reverting in normal and in insert mode leaves a block and a bar cursor |
| `change_blocks` `:1296` `==` → `!=` | T, else E | A hunk that becomes staged is drawn as staged |
| `old_rows` `:1327` `+=` → `*=`, `+=` → `-=` (2) | T | The colors of the second and third deleted row in a hunk |
| `Editor::queue_base_parse` `:1488` `+=` → `-=`; `Editor::base_parse_result` `:1539` `+=` → `-=` (2) | T | The serial rises when a base tree is dropped and when one comes, from 0 |
| `Editor::base_parse_result` `:1533` `&&` → `\|\|` | T | A base tree of an older generation and one of another language are refused, each alone |

### `git/diff_split.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `DiffSplits::leave` `:139` → `()` | T | Splits wanted before leaving a project do not open after it |
| `Aligner<'_>::pair` `:178` `+` → `-` | T | Blocks on the base side below the first rows are lined up |
| `fillers` `:256` `-` → `+` | T | A changed hunk after an equal stretch: exact filler rows |
| `beside` `:314` `<` → `<=` | E | On the paired row itself nothing is left to step: both ways give the other side's row |
| `replacement` `:338` `==` → `!=` | T | The new base text is put in as one small change, so a cursor before it stays |
| `Editor::open_diff_split` `:393` guard → false | T | The base of a commit's file is named `parent` |
| `Editor::want_diff_split` `:445` `==` → `!=` | T | Asking for the split already open does nothing; asking for the other base swaps it |
| `Editor::beside_base` `:457` → `None` | T | `beside_base` for the base view and for the text's view |
| `Editor::close_base_view` `:523` `&&` → `\|\|` | T | Closing the split from a third window leaves the focus there |
| `Editor::open_wanted_splits` `:597` delete `!` | T | A wanted split that cannot open shows the changes in the text instead |
| `Editor::move_follower` `:801` `-` → `+` | T, else E | The follower of a cursor on the last line |
| `Editor::follows_beside` `:846` → `false`, `!=` → `==`, `:847` `&&` → `\|\|` (3) | T | The view beside follows, the focused one does not, and neither does an unrelated one |
| `Editor::shown_changes` `:914` `<` → `<=` | T | A hunk starting at the first line under the view is not shown |
| `Editor::shown_changes` `:935` `==` → `!=` | T | Staged and unstaged changes are told apart |
| `uneven_lines` `:945` → `vec![0]`, → `vec![1]`, → `vec![]`, `:946` `&&` → `\|\|`, `:950` `+` → `*`, `+` → `-` (6) | T | Lines with blocks and, only when wrapping, lines with inlays, one at the text's end among them |

### `git/explorer.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `GitMark::of_entry` `:39` `\|\|` → `&&` (2) | T | The mark of an entry renamed or copied, in the index and in the worktree |

### `git/reword.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::is_reword_path` `:241` → `true` | T | A path that is no reword message |
| `Editor::reworded` `:329` `==` → `!=` | T | After rewording in the last document the dashboard comes; with another one open it does not |

### `git/stash.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `StashOutcome::ran` `:73` → `true` | T | `ran` for every outcome |

### `git/status.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `StatusState::leave` `:106` → `()`, `:107` delete field `seq`, `:108` delete field `folds` (3) | T | Leaving the project clears the status, keeps its folds and refuses late answers |
| `by_path` `:133` `==` → `!=` | T | A path listed as untracked and as changed, in both orders |
| `Editor::stop_status_picker` `:318` → `()` | T | A failed status stops the picker's spinner |
| `Editor::write_stage` `:616` guard → true, `&&` → `\|\|`, `:619` `>` → `>=` (3) | T | The message of staging and unstaging nothing: with a pattern, with conflicts, with both and with neither |

### `git/sync.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Answer::as_bytes` `:96` → `Vec::leak(vec![0])` | T | The bytes of an answer |
| `SyncState::leave` `:158` delete field `seq` | T | A sync answer asked before leaving the project is ignored after it |
| `Editor::displace_question` `:275` → `()` | T | A question put aside by another prompt is asked again |
| `Editor::question_key` `:312` guard → true, `:317` guard → true, `:318` guard → true, `:319` guard → true, `:320` guard → true, `:321` guard → true, `:322` guard → true, `:323` guard → true, `:325` guard → false, `:326` guard → false, `:328` guard → true, `&&` → `\|\|` (12) | T | The question line's key table: each key with and without its modifier, then the text and the cursor |
| `Editor::ssh_question_held` `:380` `&&` → `\|\|` | T | A question is held only while none is open and one waits |

### `git/tree.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `letter_style` `:62` guard → false | T | A conflict of kind `AA` is drawn as a conflict, not as added |
| `<impl Leaf for ChangeFile>::sums` `:219` → `Some(Default::default())` | T | A file has no sums |
| `ChangeTree::set_files` `:346` `+` → `*` | E | The end is set again after the folder's files are added |
| `ChangeTree::flatten` `:425` `+` → `*` | E | The same: the end is set again after the folder's content |
| `ChangeTree::files_of` `:529` `+` → `*` | T, else E | The files of a target that is no folder |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `git.rs`, `git_branch.rs`,
  `git_commit.rs`, `git_commit_files.rs`, `git_conflict.rs`,
  `git_diff_split.rs`, `git_hunks.rs`, `git_inline.rs`, `git_reword.rs`,
  `git_stage.rs`, `git_stash.rs`, `git_status.rs`, `git_sync.rs`,
  `leave_project.rs`; the modules of private functions.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `diff.rs`, `diff_split.rs`

## Phase B — `conflict.rs`, `status.rs`, `tree.rs`, `explorer.rs`

## Phase C — `sync.rs`, `branch.rs`, `commit.rs`, `commit_files.rs`, `reword.rs`, `stash.rs`, `git.rs`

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

- All 86 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Whether a late answer is refused after leaving a project is about data
  of one repository shown in another. A failing test there is a bug:
  stop and report it.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `change_blocks` `:1296` and `ChangeTree::files_of` `:529` T, else E | E | The staged flag is part of a key only, so its negation tells the same hunks apart. Every row `node_of` finds has a node, so the end without one is never used |
| `line_edits` `:568` (2) and `Editor::move_follower` `:801` T, else E | T | `line_edits` is tested on its own. The follower's text is shorter than its line when the view is scrolled after the changes to a new base came and before its text is put in |
| `DiffSplits::leave` `:139`: splits wanted before leaving do not open after it | The test looks at the wanted splits themselves | They are for views that are gone, so none would open without `leave` either; it only frees them at once |
| `Editor::displace_question` `:275`: a question put aside is asked again | The test also checks that a held ssh question is told while a picker is open | The question is asked again without it too; only what is told differs |
| Tests in `git.rs`, `git_stage.rs` and `leave_project.rs` | In the file of each state; `activity.rs` for the two about held questions | The helpers they need are there |
| A script applies each mutant by its text and reverts it | All mutants behind a runtime switch in a scratch copy, one build, the new tests once per mutant | The working tree never held a mutant |

## Status

Implemented in 0.13.80 (untagged), `CI` pending. All 86 mutants are
handled: 81 T, 0 R, 5 E. With each of the 81 switched on, at least one
of the new tests fails or, for the one that loops forever
(`old_rows` `:1327` `*=`), runs out of time; with none on they pass.
With each of the 5 on, all tests of `glyph-editor` pass. No test showed
a bug. The tests of `glyph-editor` pass and `make lint` is clean; the
full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
