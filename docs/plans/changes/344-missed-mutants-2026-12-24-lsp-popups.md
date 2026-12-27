# Change 344 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, language servers and popups

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 84 in `lsp/` and the popups
of `glyph-editor`. Each is killed by a test (**T**), removed with
redundant code (**R**), or excluded as equivalent with its reason
(**E**), as in change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `lsp/code_lens.rs` | 2 |
| `glyph-editor` `lsp/colors.rs` | 2 |
| `glyph-editor` `lsp/completion_style.rs` | 3 |
| `glyph-editor` `lsp/diagnostic.rs` | 1 |
| `glyph-editor` `lsp/format.rs` | 2 |
| `glyph-editor` `lsp/hierarchy.rs` | 2 |
| `glyph-editor` `lsp/inlay_hints.rs` | 5 |
| `glyph-editor` `lsp/inlays.rs` | 6 |
| `glyph-editor` `lsp/inline_diagnostics.rs` | 8 |
| `glyph-editor` `lsp/semantic.rs` | 1 |
| `glyph-editor` `lsp/symbols.rs` | 8 |
| `glyph-editor` `lsp/workspace_edit.rs` | 9 |
| `glyph-editor` `popup.rs` | 12 |
| `glyph-editor` `popup/complete.rs` | 16 |
| `glyph-editor` `popup/hover.rs` | 3 |
| `glyph-editor` `popup/menu.rs` | 2 |
| `glyph-editor` `popup/signature.rs` | 2 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [342](342-missed-mutants-2026-12-24-explorer-pickers.md),
  [343](343-missed-mutants-2026-12-24-git.md),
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

68 **T**, 10 **T, else E**, 6 **E**.
A number in brackets counts the mutants of a row with more than one.

### `lsp/code_lens.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LensState::edited` `:139` `\|\|` → `&&` | T, else E | An edit without lenses, and an identity change with some |
| `Editor::queue_code_lenses` `:521` `&&` → `\|\|` | T | Lenses of an older version, and with an ask out, are not resolved |

### `lsp/colors.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ColorState::edited` `:250` `==` → `!=` | E | Lines dropped are only scanned again; the guard's `true` and `false` are excluded already |
| `scan_line` `:399` `>` → `>=` | T | A line of exactly the limit has its colors |

### `lsp/completion_style.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Shown::colors` `:187` `<` → `<=` | T, else E | A name that only touches a colored span gets its own color |
| `rust_analyzer` `:331` guard → true | T | A label with a space is not colored as a field |
| `lua_language_server` `:428` `\|\|` → `&&` | T | A label that is no name, and one with text after its parentheses, stays as it is |

### `lsp/diagnostic.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `docs_at` `:225` `>` → `>=` | T | A diagnostic that ends where the line starts is not on it |

### `lsp/format.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::format_source` `:178` guard → true | T | A server without formatting is not asked |
| `Editor::quit_after_saves` `:338` `\|\|` → `&&` | T | Quitting by force and then without still quits by force |

### `lsp/hierarchy.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Hierarchy::items` `:322` delete `!` | T | The name matches the filter, that of a context row does not |
| `Editor::hierarchy_roots` `:422` guard → false | T | An answer after the cursor moved opens nothing and says so |

### `lsp/inlay_hints.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `HintState::replace` `:145` `>` → `>=` | T, else E | Hints asked for up to exactly the text's end, then text typed there |
| `HintState::holds` `:171` `\|\|` → `&&`, delete `!`, → `true` (3) | T | Whether hints are held: none, only asked, and there |
| `Editor::queue_inlay_hints` `:299` `!=` → `==` | T | A second edit moves the time hints are due, settling again does not |

### `lsp/inlays.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `move_anchored` `:98` `+` → `*`, `<` → `<=`, `<` → `==`, `:99` `+` → `*` (4) | T, else E | Inlays one and two chars before and after an edit; E where one more is mapped to the same place |
| `map_anchored` `:141` `<` → `<=` | E | At the text's end the second position is never read, the reason of the exclusion next to it |
| `Inlays::set` `:213` guard → false | T, else E | Setting no inlays for a source that has none keeps nothing |

### `lsp/inline_diagnostics.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `split_word` `:212` `+` → `*` | E | The next boundary is past any position before the text's end |
| `split_word` `:214` `>` → `>=` | T | A wide char in a room of one cell starts no empty part |
| `wrap` `:274` `==` → `!=` | T | A long word cut over rows, then a short one: it goes on the last row |
| `ellipsize` `:397` `+=` → `*=` | T | A cut row with two pieces is no wider than the room |
| `by_line` `:419` `<` → `>` | T | Diagnostics below the lines shown are left out, those on the last one not |
| `Editor::sync_view_diagnostics` `:542` `>` → `<` | T | The column of a diagnostic on a wrapped row that starts with a hint |
| `Editor::sync_view_diagnostics` `:561` `\|\|` → `&&`, delete `!` (2) | T | Rows go when the last diagnostic does, and nothing is set when there were none |

### `lsp/semantic.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `SemanticState::edited` `:174` `\|\|` → `&&` | T, else E | An edit without tokens, and an identity change with some |

### `lsp/symbols.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `SymbolSource::name` `:66` → `""`, → `"xyzzy"` (2) | T | The names of both sources |
| `Outline::find` `:292` `+` → `*` | E | The symbol itself is one level too high to match |
| `Outline::reveal` `:319` → `()` | T | Showing a symbol in two folded parents unfolds both |
| `Outline::items` `:379` delete `!` | T | The name matches the filter, that of a context row does not |
| `flatten` `:479` `+` → `*` | E | The end is set again once the children are added, and nothing reads it before |
| `Editor::take_symbols` `:844` `&&` → `\|\|` | T | No symbols from the server without a syntax tree are kept; from the tree they are kept too |
| `Editor::ask_workspace` `:997` `==` → `!=` | T | Asking for workspace symbols starts the walk of their own picker only |

### `lsp/workspace_edit.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::code_actions_result_here` `:342` `&&` → `\|\|` | T | Code actions of an earlier ask, and those listed already, are refused |
| `Editor::edit_pending` `:454` → `false` | T | `edit_pending` while an edit waits for its files |
| `Editor::hidden_opened` `:513` `&&` → `\|\|` | T | A file not waited for, and one open before, are not added to the opened ones |
| `Editor::settle_edit` `:589` `>` → `>=` | T | An edit without changes says no line changed |
| `Editor::settle_edit` `:639` `>` → `>=` | T | The message without unsaved files does not name them |
| `Editor::keep_unchanged` `:670` guard → true | T | Two lines of one file, one changed since the search: only it is left out |
| `Editor::keep_unchanged` `:670` guard → false | E | The line is compared again, with the same result |
| `Editor::apply_to_document` `:796` delete `!`, `:798` `+=` → `*=` (2) | T | An edit to a document no view shows raises its version by one, an empty one does not |

### `popup.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Popups::size` `:340` → `(0, 0)`, → `(0, 1)`, → `(1, 0)`, → `(1, 1)` (4) | T | The size is the one set |
| `edits_within` `:434` `+=` → `*=` | T | Two deletions, the second one outside the range |
| `Editor::scroll_popup` `:511` `-` → `+` | T | The menu scrolls no further than its last rows |
| `Editor::popup_target_key` `:622` guard → true, `:625` guard → true (2) | T | The key table of the blame and the file popup: `y`, `ret` and others |
| `Editor::popup_key` `:716` `-` → `+` | T | Going back from the first of three signatures |
| `Editor::popups_land` `:839` `&&` → `\|\|`, `:854` `&&` → `\|\|`, `:873` `==` → `!=` (3) | T | An edit in another view, or in another document, closes the menu or leaves it; one before its word moves it |

### `popup/complete.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::ask_completion` `:84` guard → true, `:85` guard → true, `:91` guard → true (3) | T | A new ask while a menu is open, and while one is out, starts at the word under the cursor and by its own trigger |
| `Editor::completion_result_here` `:146` `==` → `!=`, `&&` → `\|\|`, `==` → `!=` (3) | T | Words kept from the old menu only for the same view and document |
| `Editor::completion_result_here` `:154` `<` → `>`, `==` → `!=` (2) | T | Hidden files are listed only after a typed `.` |
| `Editor::completion_result_here` `:209` `<` → `<=`, `<` → `==`, `<` → `>` (3) | T | An answer to an incomplete list keeps the selection when the new list reaches it |
| `Editor::list_path` `:342` `&&` → `\|\|` | T | A path menu of another folder is made again |
| `Editor::words_for` `:467` guard → true | T | Words for a query that does not continue the old one are searched again |
| `Editor::words_for` `:467` guard → false | T, else E | Words for a longer query come from the old ones; E if searching again gives the same |
| `Editor::resolve_result_here` `:693` `\|\|` → `&&` | T | Details for another list, another request and another document, each alone, are refused |
| `snippet_doc` `:818` `!=` → `==` | T | A snippet with four backticks stays in its code block |

### `popup/hover.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::open_hover` `:64` delete `!` | T | A hover without diagnostics and without an answer says so, with diagnostics it shows them |
| `Editor::hover_result_here` `:129` `\|\|` → `&&`, `\|\|` → `&&` (2) | T | An answer by number, document and version, each wrong alone, is refused |

### `popup/menu.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Menu::additional` `:128` `==` → `!=` | T | An additional edit that inserts, and one that replaces, after more was typed |
| `Menu::step` `:239` `<` → `==` | T | Stepping from the last row round to the first scrolls to the top |

### `popup/signature.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::signature_result_here` `:103` `-` → `+`, `-` → `/` (2) | T | An active signature past the last is the last |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `code_lens.rs`, `colors.rs`,
  `completion_style.rs`, `hierarchy.rs`, `inlay_hints.rs`, `inlays.rs`,
  `inline_diagnostics.rs`, `lsp.rs`, `path_completion.rs`, `popups.rs`,
  `replace_files.rs`, `semantic_tokens.rs`, `symbols.rs`,
  `word_completion.rs`; the modules of `lsp/` and `popup/`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Hints, inlays, lenses, colors, tokens, inline diagnostics

## Phase B — Symbols, hierarchy, formatting, workspace edits

## Phase C — Popups and completion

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

- All 84 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Change [336](336-diagnostic-rows-of-shown-lines-only.md) rewrites
  parts of `lsp/inline_diagnostics.rs`, and
  [338](338-symbols-moved-near-edits.md) builds on `lsp/inlays.rs`. When
  they land first, the 8 and 6 mutants there are looked up again by
  function and text; one that is gone gets a `Deviations` row.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Editor::sync_view_diagnostics` `:561` `\|\|` → `&&` T | R: the check of the key is gone, only the lines with rows are asked | Rows stand only where a line is listed, so with none listed the old code set no rows over no rows |
| Files of the tests | Also `tests/` `git_blame.rs`, `git_log.rs` and `navigation.rs`; `tests/` `colors.rs`, `inlays.rs`, `lsp.rs`, `semantic_tokens.rs` and `word_completion.rs` not | The difference shows there, or the helpers are there |
| Every **E** mutant alone leaves the crate's tests passing | The 11 on together, in three sets where one place has several | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.94 (untagged); `CI` has not run on it yet. All 84
mutants are handled: 72 T, 1 R, 11 E. Of the 10 **T, else E**, 5 are T
and 5 are E (`Shown::colors` and the 4 in `move_anchored`). With each T
mutant on, at least one new test fails; with none on they pass. With the
11 on, all tests of `glyph-editor` pass. `cargo mutants --list` leaves
out those 11 and no others. The tests of `glyph-editor` pass and
`make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
