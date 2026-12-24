# Change 323 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, language servers and popups

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 118 in `lsp/` and the popups of
`glyph-editor`. Each is killed by a test (**T**), removed with redundant
code (**R**), or excluded as equivalent with its reason (**E**), as in
change [227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `lsp/code_lens.rs` | 4 |
| `glyph-editor` `lsp/colors.rs` | 1 |
| `glyph-editor` `lsp/completion.rs` | 1 |
| `glyph-editor` `lsp/completion_style.rs` | 12 |
| `glyph-editor` `lsp/diagnostic.rs` | 2 |
| `glyph-editor` `lsp/format.rs` | 1 |
| `glyph-editor` `lsp/hierarchy.rs` | 6 |
| `glyph-editor` `lsp/inlay_hints.rs` | 3 |
| `glyph-editor` `lsp/inlays.rs` | 3 |
| `glyph-editor` `lsp/inline_diagnostics.rs` | 14 |
| `glyph-editor` `lsp/semantic.rs` | 8 |
| `glyph-editor` `lsp/server_messages.rs` | 2 |
| `glyph-editor` `lsp/signature.rs` | 2 |
| `glyph-editor` `lsp/symbols.rs` | 11 |
| `glyph-editor` `lsp/workspace_edit.rs` | 4 |
| `glyph-editor` `popup.rs` | 14 |
| `glyph-editor` `popup/complete.rs` | 18 |
| `glyph-editor` `popup/hover.rs` | 1 |
| `glyph-editor` `popup/menu.rs` | 6 |
| `glyph-editor` `popup/signature.rs` | 5 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [322](322-missed-mutants-2026-12-22-pickers.md),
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
  exists: `lsp/code_lens.rs:176` `LensState::replace`,
  `lsp/inlays.rs:91` `move_anchored`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| Stale answers | For each answer handler: one answer right in everything but the number, one but the document, one but the version | `\|\|` → `&&` survives where a test changes all of them at once |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

108 **T**, 5 **T, else E**, 5 **E**. A number in brackets counts the
mutants of a row with more than one.

### `lsp/code_lens.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LensState::holds` `:131` `\|\|` → `&&` | T | A state with only a list, and one with only an ask, holds something |
| `LensState::clear` `:136` delete field `stamp`, `+` → `*`; `LensState::replace` `:176` `+=` → `*=` (3) | T | Clearing and replacing lenses raise the stamp, also from 0 and twice in a row |

### `lsp/colors.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::queue_document_colors` `:540` `\|\|` → `&&` | T | Turned off while an ask is out, and with colors shown, each alone: both are forgotten |

### `lsp/completion.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `accept_edits` `:379` `<` → `<=` | T | A second cursor exactly as far from the start as the word is long |

### `lsp/completion_style.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Shown::highlight` `:162` `<` → `<=` | T, else E | A highlight that ends where the label starts gives no range |
| `kind_name` `:217` delete arm `9`, `:219` delete arm `24` (2) | T | The names of kinds 9 and 24 |
| `is_ident` `:228` `\|\|` → `&&` | T | Names starting with a letter, `_` and `$` |
| `rust_analyzer` `:318` `==` → `!=`, `:342` `<` → `<=`, `<` → `>`, `:362` guard → true, `:376` `&&` → `\|\|` (5) | T | rust-analyzer labels: `pub fn`, a variant with and without fields, a label that is no name, a constant whose detail starts otherwise |
| `gopls` `:400` delete arm `5`, `:406` delete arm `6` (2) | T | gopls fields and variables |
| `intelephense` `:444` `\|\|` → `&&` | T | intelephense labels of another kind, and ones that are no name |

### `lsp/diagnostic.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `step` `:161` `%` → `+` | T | `] d` after the last diagnostic goes to the first |
| `docs_at` `:225` `+` → `*` | T | The documentation link of an empty diagnostic at a line's end |

### `lsp/format.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::write_all` `:358` `\|\|` → `&&` | T | `:wa` skips a document without a path and a read-only one, each alone |

### `lsp/hierarchy.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `HierarchyView::title` `:107` → `""` | T | The titles of the four views |
| `Hierarchy::unloaded_roots` `:230` → `vec![0]`; `Hierarchy::loading` `:236` → `false`; `Editor::hierarchy_level` `:537` delete `!` (3) | T | The rows not loaded yet are asked for; the spinner stops when the last answer came, not before |
| `Hierarchy::insert` `:276` `+` → `*` | T | The selection below a row that gets children moves down by their number |
| `Hierarchy::items` `:303` `>` → `>=` | T | One call shows no count, two show `×2` |

### `lsp/inlay_hints.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::set_inlay_hints` `:222` `!=` → `==` | T | Setting the same value keeps the toggle, another one drops it |
| `Editor::inlay_hints_toggled` `:232` → `Some(true)` | T | The toggle before and after it is used |
| `Editor::hints_deadline` `:356` → `None` | T | The deadline is the earliest one due |

### `lsp/inlays.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `move_anchored` `:91` `\|\|` → `&&`; `Inlays::edited` `:187` `\|\|` → `&&` (2) | E | The early return only skips work: nothing to move, or a change that moves nothing |
| `move_anchored` `:100` guard → true | T, else E | A hint at the text's end when text is added there |

### `lsp/inline_diagnostics.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Row::push` `:137` `&&` → `\|\|` | T | Two pieces of one role with text between them stay two spans |
| `split_word` `:221` `<` → `<=` | T, else E | A word that fills the row exactly gives no empty part |
| `wrap` `:241` `>` → `>=` | T | Spaces at a row's start are dropped |
| `wrap` `:247` `+` → `-`, `+` → `*`, `:256` `+=` → `*=` (3) | T | Words that fill the row exactly, and one cell more, after two and more spaces |
| `pieces` `:308` `>` → `>=` | T | The first part of the origin has no space before it |
| `layout` `:342` guard → true | T | Two diagnostics in different columns keep two lines |
| `layout` `:356` `>` → `>=` | T | A message of exactly the most rows is not cut |
| `ellipsize` `:392` `>` → `>=` | T, else E | A message cut where no cell is left |
| `Editor::sync_view_diagnostics` `:488` `\|\|` → `&&` | T | Turned off with only the key, and with only rows left: both go |
| `Editor::sync_view_diagnostics` `:542` `\|\|` → `&&`, `==` → `!=` (2) | T | Hints at the start of a wrapped row, before and after the text |
| `Editor::end_of_line_diagnostics` `:610` `<` → `<=` | T | Of two diagnostics as severe, the first one is shown |

### `lsp/semantic.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `SemanticState::set` `:135` `>` → `>=`; `SemanticState::edited` `:217` `>` → `>=` (2) | T | A token that ends at the text's end, and one that ends at its line's end after an edit |
| `SemanticState::at` `:260` `<` → `<=` | T | The position right after a token is not on it |
| `SemanticState::holds` `:270` delete `!`, → `false` (2) | T | A state with only an ask holds something, an empty one does not |
| `content_end` `:281` `-` → `/`, `<` → `<=` (2) | E | A line has one break of at most two chars, so there is no third to strip |
| `Editor::queue_semantic_tokens` `:349` `!=` → `==` | T | A second edit moves the ask later, waiting on the same text does not |

### `lsp/server_messages.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:28` `*` → `+` | T | The limit is 16384 bytes |
| `Editor::mark_server_message` `:354` → `()` | T | A marked message is marked |

### `lsp/signature.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `parameter_bytes` `:52` guard → true | T | An empty parameter label marks nothing |
| `SignatureHelp::markup` `:110` `>` → `>=` | T | One signature shows no count, two show `1/2` |

### `lsp/symbols.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `kind_capture` `:116` delete arm `14 \| 16 \| 17 \| 21` | T | The capture of every symbol kind |
| `Outline::is_empty` `:213` → `true` | T | `is_empty` of an outline with symbols |
| `<impl Folds for Outline>::forget_folds` `:424` → `()`; `Editor::forget_folds` `:942` → `()` (2) | T | Folds forgotten for a document and in the open outline |
| `Editor::document_symbols_result_here` `:777` `&&` → `\|\|` | T | An answer with another number, and one while the tree is asked, are refused |
| `Editor::take_symbols` `:844` `==` → `!=` | T | An empty list from the server falls back to the tree only when the server gave it |
| `Editor::ask_workspace` `:980` `==` → `!=` | T | A new query keeps the number of the last answer shown of its own picker |
| `Editor::note_workspace_query` `:1020` `+` → `-`; `Editor::workspace_tick` `:1037` `>` → `==` (2) | T | The query is asked at its due time: not before, and also when a tick comes late |
| `Editor::workspace_symbols_result_here` `:1058` `>` → `<`, `:1072` delete `!` (2) | T | Answers newer than the last ask are refused; a failure stops the spinner only when none is waited for |

### `lsp/workspace_edit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::prepare_rename_result_here` `:215` `&&` → `\|\|`; `Editor::rename_result_here` `:284` `&&` → `\|\|` (2) | T | A rename answer with another number, and one for the other step, are refused |
| `Editor::drop_edit` `:548` `&&` → `\|\|` | T | A dropped edit closes the documents it opened, not shown or changed ones |
| `replace_message` `:800` `>` → `>=` | T | The message without unsaved files says nothing of them |

### `popup.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Popups::is_open` `:357` → `false` | T | `is_open` for each kind of popup |
| `Popups::asked` `:362` → `true` | T | An answer nothing waits for is not asked for |
| `edits_within` `:433` `+` → `*`, `:441` `<` → `<=`, `<` → `==`, `<` → `>` (5) | T | Deletions before, up to, across, after and at the end of the word being completed: which close the menu |
| `Editor::scroll_popup` `:503` `-` → `+` | T | Hover scrolls to its last row and no further |
| `Editor::tick` `:562` `&&` → `\|\|` | T | The pause ends after insert mode was left: nothing is asked |
| `Editor::popup_target_key` `:625` guard → false | T | `Enter` on a commit's file opens it |
| `Editor::popups_land` `:829` `==` → `!=`, `:834` `==` → `!=`, `:888` `==` → `!=` (3) | T | An edit in another document leaves the popups open; one in theirs closes them |
| `Editor::settle_popups` `:932` `&&` → `\|\|` | T | A path menu closes when the word it started at is left |

### `popup/complete.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::ask_completion` `:85` guard → false, `:91` guard → false, `:92` guard → false, guard → true (4) | T | Asking again for an incomplete list, with a menu and with only an ask open, keeps its start and whether it was asked by hand |
| `Editor::completion_result_here` `:140` `&&` → `\|\|` | T | A completion answer with another number, and for another document, is refused |
| `Editor::completion_result_here` `:154` `<` → `<=` | T | Path completion at the end of the text |
| `Editor::listed_items` `:321` `&&` → `\|\|`, `:322` `&&` → `\|\|`; `Editor::path_dir_result_here` `:384` `&&` → `\|\|`; `Editor::show_path_items` `:419` `&&` → `\|\|` (4) | T | Listings of another view, document or directory are not shown, each alone |
| `Editor::word_items` `:491` `+` → `*` | T, else E | Words of the cursor's own line, below the rows shown |
| `Editor::word_items` `:495` `<` → `>` | T | The word under the cursor is not offered to itself with the cursor in its middle |
| `Editor::word_items` `:502` `&&` → `\|\|` | T | Documents without words and the focused one add no source |
| `Editor::word_items` `:507` `<` → `<=`, `:508` `&&` → `\|\|` (2) | T | A word that appears once here is offered when another document has it, and when it appears twice |
| `Editor::resolve_result_here` `:693` `\|\|` → `&&` | T | A resolve answer with another number, list or document is refused, each alone |
| `Editor::resolve_result_here` `:698` `&&` → `\|\|` | T | A resolved item with the same detail is not styled again |
| `Editor::accept_completion` `:743` `&&` → `\|\|` | T | A snippet item is put in as plain text only when snippets are off |

### `popup/hover.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::hover_failed_here` `:186` `\|\|` → `&&` | T | A hover failure with another number, and for another document, is ignored |

### `popup/menu.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Menu::scroll` `:74` → `0`; `Menu::query` `:80` → `"xyzzy"` (2) | T | `scroll` and `query` of an open menu |
| `Menu::server_items` `:150` → `Vec::leak(Vec::new())`, → `Vec::leak(vec![Default::default()])`, `:151` `+` → `*` (3) | T | The server's items between path and word items |
| `Menu::step` `:239` `<` → `<=` | E | At the first row shown both branches keep the scroll |

### `popup/signature.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `SignaturePopup::active` `:33` → `0`, → `1` (2) | T | The third signature is the active one |
| `Editor::signature_result_here` `:88` `\|\|` → `&&` (2) | T | A signature answer with another number, document or version is refused, each alone |
| `Editor::signature_result_here` `:97` `\|\|` → `&&` | T | One that comes after insert mode ended, or after the focus moved, is not shown |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `lsp.rs`, `popups.rs`,
  `word_completion.rs`, `path_completion.rs`, `completion_style.rs`,
  `hierarchy.rs`, `symbols.rs`, `semantic_tokens.rs`,
  `inline_diagnostics.rs`, `inlay_hints.rs`, `inlays.rs`,
  `code_lens.rs`, `colors.rs`, `server_messages.rs`; the modules of
  private functions.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Popups and completion

## Phase B — Diagnostics, hints, lenses, tokens

## Phase C — Symbols, hierarchy, rename, formatting, messages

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

- All 118 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Changes 307 to 309 rewrote parts of `lsp/semantic.rs`,
  `lsp/code_lens.rs` and `lsp/inlays.rs` after the tested commit.
- A stale answer taken as current puts text at the wrong place. A
  failing test there is a bug: stop and report it.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `move_anchored` `:91` E | Gone | The function was rewritten since: it returns early when no edit touches the text |
| `move_anchored` `:100` T, else E | E, now the first of two such guards in `map_anchored`; the second is tested | At the text's end the second position of the pair is never read. The guard that reads it drops a hint there, which the test shows |
| `content_end` `:281` `-` → `/` E | T | On a blank `\r\n` line it leaves the `\r` in, so a token there would show |
| `step` `:161` T | R: the `%` is gone | The sum it goes into is taken by the length again, so no input tells it apart |
| `Editor::write_all` `:358` T | R: the check is gone; a test of a read-only document added | `save_document` refuses both kinds of document already, and the refusal names them in the message |
| `ellipsize` `:392` and `split_word` `:221` T, else E | T | A text without width loops forever with the mutant; an empty word gets an empty part |
| `docs_at` `:225` at a line's end | A position past the text's end, with an empty diagnostic on the blank last line | Within the text an empty diagnostic there is under the cursor and found first |
| `rust_analyzer` `:342`: a variant with and without fields | The labels `true` and `true(…)` | The grammar colors every other name alike in both patterns |
| `Editor::sync_view_diagnostics` `:488`: only the key, and only rows left | Only the key | Rows are never set without the key |
| Tests of private functions in their modules | `hierarchy.rs` and `completion_style.rs` need none; `popup/complete.rs`, `lsp/format.rs` and `lsp/workspace_edit.rs` get their first; two more files, `tests/git_log.rs` and `tests/navigation.rs` | The public API shows the difference there, or the helpers are in those files |
| Each mutant applied by its text, then reverted | All mutants behind a runtime switch in a scratch copy, one build, the new tests once per mutant | The working tree never held a mutant |

## Status

Implemented in 0.13.81 (untagged), `CI` pending. All 118 mutants are
handled: 111 T, 2 R, 4 E, 1 gone before. With each of the 111 switched
on, at least one of the new tests fails or, for the one that loops
forever (`ellipsize` `:392`), runs out of time; with none on they pass.
With each of the 4 on, all tests of `glyph-editor` pass. No test showed
a bug. The tests of `glyph-editor` pass and `make lint` is clean; the
full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
