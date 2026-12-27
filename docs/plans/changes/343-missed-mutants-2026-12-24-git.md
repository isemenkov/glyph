# Change 343 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, git

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 70 in the git code of
`glyph-editor`. Each is killed by a test (**T**), removed with redundant
code (**R**), or excluded as equivalent with its reason (**E**), as in
change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `git.rs` | 1 |
| `glyph-editor` `git/blame.rs` | 6 |
| `glyph-editor` `git/commit.rs` | 4 |
| `glyph-editor` `git/conflict.rs` | 6 |
| `glyph-editor` `git/diff.rs` | 7 |
| `glyph-editor` `git/diff_split.rs` | 12 |
| `glyph-editor` `git/log.rs` | 15 |
| `glyph-editor` `git/reword.rs` | 5 |
| `glyph-editor` `git/stash.rs` | 1 |
| `glyph-editor` `git/status.rs` | 5 |
| `glyph-editor` `git/sync.rs` | 4 |
| `glyph-editor` `git/tree.rs` | 4 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [342](342-missed-mutants-2026-12-24-explorer-pickers.md),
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

63 **T**, 3 **T, else E**, 3 **E**, 1 **T, else R**.
A number in brackets counts the mutants of a row with more than one.

### `git.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::ask_git` `:223` guard → false | T | A document that loses its path is forgotten by git, once |

### `git/blame.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `BlameState::leave` `:105` → `()` | T | A blame popup asked for in one project does not open in the next |
| `age` `:148` `<` → `<=`, `:149` `<` → `<=` (2) | T | 30 days are 1 month, 365 days 1 year |
| `Editor::ask_blame` `:235` `==` → `!=` | T | A blame already asked for this version is not asked twice, one for another is |
| `Editor::ask_blame` `:244` `+=` → `*=` | T | A second blame has another number, and the first one's answer is ignored |
| `Editor::settle_blame` `:406` guard → false | T | Resting on a line shows the note after the delay, however often the editor settles |

### `git/commit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `CommitState::leave` `:94` → `()`, `:95` delete field `seq` (2) | T | After leaving a project its commit is forgotten and a late answer matches nothing |
| `Editor::commit_message_opened` `:292` delete `!` | T | The message file opened a second time while its document is open keeps that document |
| `Editor::commit_saved` `:338` `&&` → `\|\|` | T | A message of another kind stays when the commit's file is saved |

### `git/conflict.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `OperationOutcome::ran` `:282` → `false`, → `true` (2) | T | `ran` of each outcome |
| `git_conflict_next` `:556` `-` → `+`, `-` → `/` (2) | T | A count past the last conflict goes to the last one |
| `line_start` `:584` `<` → `<=` | E | The start of the line past the last one is the text's end too |
| `resolve` `:641` `-` → `+` | T | Three conflicts resolved at once: the selections after them |

### `git/diff.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `map_hunks` `:417` delete field `base` | T, else R | The group's lines in the base are the hunk's own, so the field goes; T if a test finds a difference |
| `hunk_starts` `:733` `-` → `+`, `-` → `/` (2) | T, else E | A deletion at the text's end; E as the line was already kept below the count |
| `range_lines` `:745` `>` → `>=` | T | A cursor at a line's start stages its own line, also at the text's start |
| `write_index` `:1200` `&&` → `\|\|` | T | Unstaging in a repository without commits removes the entry only when nothing is left in it |
| `Editor::queue_base_parse` `:1496` `&&` → `\|\|` | T | The base is parsed again after its language changed, and after its text did |
| `Editor::git_diff_tick` `:1601` `>` → `>=` | T | A diff due now runs now |

### `git/diff_split.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Aligner<'_>::equal` `:201` `<` → `<=`, `:207` `<` → `>`, `:208` `+` → `*`, `-` → `+`, `:209` `+` → `*` (5) | T | Wrapped lines first, in the middle and last in an equal stretch: the rows on both sides |
| `fillers` `:256` `-` → `+` | E | Unchanged stretches are equally long on both sides, so the other operand of `min` gives the length |
| `Editor::open_diff_split` `:409` delete field `height`, `:410` delete field `width` (2) | T | The base view opens as high and as wide as the current one |
| `Editor::open_wanted_splits` `:581` `\|\|` → `&&` | T | A split wanted for a document its view no longer shows, and one for a view already paired, does not open |
| `Editor::refresh_base` `:645` delete field `read_only` | T | The base stays read-only after it was refreshed |
| `Editor::place_fillers` `:709` `\|\|` → `&&` | T, else E | Sides that did not change are not aligned again; E if only time shows it |
| `Editor::move_follower` `:801` `-` → `/` | T | The follower of a cursor below its last line goes to the last line |

### `git/log.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `GitLog::shows_head_of` `:300` `==` → `!=` | T | The log is loaded again after a rewrite only when `HEAD` was one of the commits moved |
| `LogView<'a>::commit` `:335` → `None` | T | `commit` of a row and past the last |
| `cut` `:378` `>` → `>=` | T | A text cut to 0 chars is empty |
| `line_text` `:415` `*` → `+` | E | The gap is two bytes, and 2 × 2 is 2 + 2 |
| `now_seconds` `:442` → `-1`, → `0`, → `1` (3) | T | The log's ages come from the editor's clock |
| `Editor::open_git_log_at` `:567` delete field `order` | T | Opening the log at a commit keeps the order chosen |
| `Editor::git_log_batch_here` `:741` `+` → `*`, `:742` `+` → `*`, `+` → `-` (3) | T | The lanes of a row with a segment, and with a cut, right of its commit |
| `Editor::fit_git_log` `:990` `\|\|` → `&&` | T | A width of 0 lays out nothing, and the same width does not again |
| `Editor::fit_git_log` `:1020` `==` → `!=` | T | Fitting the log moves the selection in its views and leaves others alone |
| `Editor::git_log_repo` `:1087` → `None` | T | The log's repository is given back |
| `Editor::resume_refs_picker` `:1177` `&&` → `\|\|` | T | No refs picker resumes for a log without a repository or without its document |

### `git/reword.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `RewordOutcome::done` `:90` → `false`, → `true` (2) | T | `done` of each outcome |
| `RewordState::leave` `:122` → `()`, `:123` delete field `seq` (2) | T | As for the commit, after leaving a project |
| `Editor::reword_message_opened` `:250` delete `!` | T | As for the commit, for the message file opened twice |

### `git/stash.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `StashState::leave` `:104` → `()` | T | A stash asked for in one project is not answered in the next |

### `git/status.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `StatusState::leave` `:109` delete field `positions` | T | The place in the status panel is kept over leaving a project |
| `by_path` `:133` guard → true | T | A path listed twice, both times tracked, keeps the first entry |
| `Editor::open_status_rows` `:475` delete `!` | T | Opening files says nothing; opening a deleted one says so |
| `Editor::open_beside_base` `:497` delete `!` | T | Too narrow a view refuses the comparison, one already compared does not |
| `Editor::write_stage` `:620` guard → true | T | Staging nothing says "nothing to stage" |

### `git/sync.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::prompt_shown` `:233` → `false`, → `true`, `:235` `==` → `!=` (3) | T | A question waits while its prompt is shown and opens again when it is not |
| `Editor::drop_questions` `:289` delete `!` | T | Dropping one asker's questions keeps the others' |

### `git/tree.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `letter_style` `:63` delete arm `Some('A')`, `:65` delete arm `Some('D' \| 'U')` (2) | T | The styles of all status letters |
| `ChangeTree::key_of` `:457` guard → true | T | A file of a commit in another repository has no row |
| `<impl Folds for ChangeTree>::forget_folds` `:752` → `()` | T | Unfolding all forgets the folds, so a folder that comes back is open |

## Exclusion to remove

`change_blocks` `==` → `!=` (`git/diff.rs`, column 33) is excluded, as
the flag "only tells the kept rows of staged hunks from the others'".
`every_old_row_of_a_hunk_has_its_own_colors` fails with it, so it is no
equivalent mutant. The entry and its comment go.

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `git.rs`, `git_blame.rs`,
  `git_commit.rs`, `git_conflict.rs`, `git_diff_split.rs`,
  `git_hunks.rs`, `git_log.rs`, `git_reword.rs`, `git_stage.rs`,
  `git_stash.rs`, `git_status.rs`, `git_sync.rs`, `leave_project.rs`;
  the modules of `git/`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Blame, commit, reword, stash, sync: state and late answers

## Phase B — Diff, side-by-side views, conflicts

## Phase C — Log, status and tree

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

- All 70 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Ages in the log and the blame depend on the clock. The tests set it.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `BlameState::leave` `:105` T | E | Documents and views get new ids in the next project, so a popup or rest kept from the last one matches nothing |
| `fillers` `:256` E | T | The mutant is in the loop over the hunks, not after it, and hunks with uneven stretches between them tell it apart |
| The exclusion of `change_blocks` goes | It stays, for its line alone | It covered two mutants at column 33. The test fails with the one that compares the cache key (`:1288`); with the staged flag (`:1296`) negated, all tests pass and the reason given holds |
| `by_path` `:133`: the first entry is kept | The later entry is kept | So the code does it |
| `commit_message_opened` `:292`, `reword_message_opened` `:250`: opened a second time | Also opened again after the first closed | The other half of the condition |
| `write_index` `:1200`: something is left in the index | Nothing is left, with a file at `HEAD` | Without a commit the whole file is one hunk, so unstaging leaves nothing |
| `write_stage` `:620` through the picker | In the module | The picker runs no action without a row |
| `git diff` touches no code besides tests and **R** | Also the hint inlay of the `diff_split` tests is a function | Two tests use it |
| Files of the tests | `leave_project.rs` not | The tests of leaving are beside those of what is left |

## Status

Implemented in 0.13.100 (untagged); `CI` has not run on it yet. All 70
mutants are handled: 63 T, 1 R (`map_hunks`: the hunk's own `base` is the
group's, checked with 20 000 random edit sequences), 6 E. The 3 **T,
else E** are all E (`hunk_starts` twice, `place_fillers`). With each
T mutant on, at least one new or extended test fails; with none on they
pass. With the E mutants on, the crate's tests pass. `cargo mutants
--list` leaves out those 6 and shows the cache key mutant of
`change_blocks` again, nothing else. The tests of `glyph-editor` pass and
`make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
