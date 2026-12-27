# Change 346 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, the rest

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 84 in the editor core and
the remaining files of `glyph-editor`. Each is killed by a test (**T**),
removed with redundant code (**R**), or excluded as equivalent with its
reason (**E**), as in change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `document.rs` | 2 |
| `glyph-editor` `editor/caches.rs` | 1 |
| `glyph-editor` `editor/documents.rs` | 3 |
| `glyph-editor` `editor/input.rs` | 2 |
| `glyph-editor` `editor/prompt.rs` | 10 |
| `glyph-editor` `editor/search.rs` | 4 |
| `glyph-editor` `editor/spots.rs` | 5 |
| `glyph-editor` `editor/views.rs` | 7 |
| `glyph-editor` `hex.rs` | 5 |
| `glyph-editor` `input.rs` | 3 |
| `glyph-editor` `markup.rs` | 16 |
| `glyph-editor` `navigate.rs` | 7 |
| `glyph-editor` `remote.rs` | 2 |
| `glyph-editor` `repeat.rs` | 1 |
| `glyph-editor` `route.rs` | 1 |
| `glyph-editor` `search.rs` | 5 |
| `glyph-editor` `session.rs` | 3 |
| `glyph-editor` `shell.rs` | 3 |
| `glyph-editor` `undo_file.rs` | 2 |
| `glyph-editor` `window.rs` | 2 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [342](342-missed-mutants-2026-12-24-explorer-pickers.md),
  [343](343-missed-mutants-2026-12-24-git.md),
  [344](344-missed-mutants-2026-12-24-lsp-popups.md),
  [345](345-missed-mutants-2026-12-24-rows-panels.md).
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

70 **T**, 7 **T, else E**, 6 **E**, 1 **T, else R**.
A number in brackets counts the mutants of a row with more than one.

### `document.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Document::append_generated` `:347` `+=` → `*=` | T | Text added to a generated document raises its version |
| `Document::before_edit` `:426` `\|\|` → `&&` | T | A document with only a syntax tree, only a server, only git changes: each keeps the text before an edit |

### `editor/caches.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ViewCaches::forget` `:68` → `()` | T | Nothing kept is drawn after `forget` |

### `editor/documents.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::apply_sealed` `:526` `==` → `!=`, `Editor::restore` `:681` `==` → `!=` (2) | T | Undoing an edit made from outside restores the selection its view had, with another document open |
| `Editor::restore` `:690` `+=` → `*=` | T | Restoring raises the version by one |

### `editor/input.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::dispatch_key` `:265` `&&` → `\|\|`, `&&` → `\|\|` (2) | T | The completion menu follows a key in insert mode only, and only one that changed this document |

### `editor/prompt.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::prompt_key` `:438` guard → true, `:443` guard → true, `:457` `&&` → `\|\|`, `:464` guard → false, `:465` guard → true, `:466` guard → true, `:467` `\|\|` → `&&` (7) | T | The prompt's key table: each key with and without its modifier, in every kind of prompt |
| `Editor::prompt_key` `:481` `==` → `!=` | T | Closing the replacement prompt forgets it, closing another does not |
| `Editor::recover_key` `:596` guard → true, `:601` guard → true (2) | T | The recovery question's key table |

### `editor/search.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:19` `*` → `+`, `*` → `+` (2) | T | The limit is 4194304 bytes |
| `Editor::answered` `:238` `\|\|` → `&&`, `\|\|` → `&&` (2) | T | A far answer for another view, kind or pattern, each alone, is not taken |

### `editor/spots.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::go_to_spot` `:235` guard → true | T | Going to a place in a closed document does nothing |
| `Editor::show` `:294` `!=` → `==` | T | Showing a document pushes the place left once, and none when it is the same |
| `Editor::put` `:349` delete field `width`, `:350` delete field `focused_at` (2) | T | A view given another document keeps its width and its turn in the focus order |
| `Editor::land` `:452` `&&` → `\|\|` | T | Hits of another document, and of an older version, are not moved |

### `editor/views.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::split_view` `:147` delete field `lens_key` | T | A split shows the lenses at once |
| `Editor::remove_view` `:214` `==` → `!=` | T | Closing a view ends its own preview, not another's |
| `Editor::fit_focused` `:479` `!=` → `==`, → `()` (2) | T | After a paste that left select mode, the ranges fit normal mode; in another mode they stay |
| `Editor::follow_x` `:548` `!=` → `==` | T | `follow_x` of a wrapped view says whether it moved |
| `Editor::cursor_line_shown` `:573` `>` → `>=` | T | A view of height 0 shows no cursor |
| `scrolled_top` `:617` `<` → `<=` | E | With both tops equal the value set is the one there |

### `hex.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `dump` `:24` `*` → `+`, `*` → `/`, `+` → `*`, `+` → `-`, `:29` `>=` → `<` (5) | E | The batch only says how many rows are handed over at once: the text is the same |

### `input.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Pending::keys` `:91` → `Vec::leak(Vec::new())` | T | The keys waiting are the ones typed |
| `Pending::feed` `:240` guard → true | T | `0` without a count runs what is bound to it |
| `char_argument` `:414` guard → true | T | `f` followed by `Alt-Enter` looks for no line break |

### `markup.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `<impl Clone for Markup>::clone` `:95` → `Default::default()` | T | A copy has the same text |
| `<impl PartialEq for Markup>::eq` `:104` `==` → `!=`, → `false`, → `true` (3) | T | Equal and different texts, laid out before or not |
| `Block::layout` `:255` `<` → `<=` | T | A room exactly as wide as the indent drops it |
| `wrap` `:416` guard → false, `Builder<'a>::text` `:536` guard → false (2) | T, else E | Neighbouring pieces of one role are one span; E if a later step joins them anyway |
| `wrap` `:427` `>` → `>=`, `:442` `+=` → `*=` (2) | T | Spaces at a row's start are dropped, and spaces between words count to its width |
| `Builder<'a>::push` `:566` `>` → `>=` | T | A paragraph after a list has a gap, items have none |
| `Builder<'a>::event` `:637` delete arm `TagEnd::Paragraph \| TagEnd::Item` | T | The second of two paragraphs is one of its own |
| `Builder<'a>::event` `:658` `==` → `!=` | T | The gap after an inner list and after the outer one |
| `Builder<'a>::code_lines` `:749` `>` → `>=`, `:752` `>` → `>=`, `:762` `<` → `<=` (3) | T, else E | Code whose first and last char are colored gives no empty piece; E if a later step drops them |
| `Builder<'a>::code_lines` `:756` `<=` → `>` | T | A line with two colored words, and a color over two lines |

### `navigate.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Location::from_units` `:201` `>` → `<`, `>` → `==` (2) | T, else E | A place in a short line, and one exactly at the limit, with the text kept for the list; E where both ways give the same |
| `Location::from_units` `:225` `\|\|` → `&&` | T | The end of a range on a later line, and one past the text kept |
| `Asks::leave` `:310` → `()` | T | An answer asked for before leaving the project is ignored after it |
| `Editor::goto_result_here` `:466` guard → false | T | No references say "no references found" |
| `Editor::location_spot` `:547` `-` → `+`, `-` → `/` (2) | T | A place on a line past the text goes to the last line |

### `remote.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::remote` `:72` → `None` | T | `remote` of a project over ssh |
| `Editor::accept_ssh_target` `:227` `\|\|` → `&&` | T | An empty target, and `ssh://` alone, starts nothing and says nothing |

### `repeat.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `repeat_last_change` `:198` delete field `now` | T, else R | A repeated change runs with the time of the repeat. When no command reads it, the field goes |

### `route.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::paste_result` `:253` `==` → `!=` | T | A paste goes to the window that waits for it |

### `search.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Hits::serial` `:111` → `0`, → `1` (2) | T | Two sets of hits have different serials |
| `check_size` `:425` `-` → `+` | T | Selections of exactly the limit, far into the text, are searched |
| `replace_in_ranges` `:733` `<` → `<=`, `<` → `==` (2) | T | Replacing in a backward range keeps it backward, in a forward and an empty one not |

### `session.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Workspace::active_first` `:100` `<` → `<=` | T | A session whose active window is one past the last keeps its order |
| `Editor::seed_history` `:513` `&&` → `\|\|` | T | A register that is not kept, and one too large, each alone, is not restored |
| `Editor::restore_failed` `:860` `==` → `!=` | T | A file that fails to open drops the jump waiting for it, not that for another |

### `shell.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ShellAction::label` `:67` → `""`, → `"xyzzy"` (2) | T | The labels of all four prompts |
| `Editor::run_shell` `:150` `+=` → `*=` | T | Two commands at once: each output goes to its own |

### `undo_file.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:11` `*` → `+`, `*` → `+` (2) | T | The limit is 16777216 bytes |

### `window.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::overlay_ids` `:286` → `vec![]` | T | The ids of a picker and an explorer in two windows |
| `Editor::close_window` `:330` `==` → `!=` | T | Closing the window typed in hands the typing on, closing another does not |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `editor.rs`, `files.rs`,
  `history.rs`, `jumps.rs`, `keys.rs`, `leave_project.rs`,
  `navigation.rs`, `prompt.rs`, `recovery.rs`, `registers.rs`,
  `remote.rs`, `repeat.rs`, `scroll.rs`, `search.rs`, `session.rs`,
  `shell.rs`, `splits.rs`, `undo_file.rs`, `windows.rs`; the modules of
  `markup.rs`, `navigate.rs`, `search.rs` and `undo_file.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `editor/` and `document.rs`

## Phase B — Markdown layout

## Phase C — Navigation, search, sessions, windows, shell and the limits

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

- `route.rs`, `session.rs` and `window.rs` need two windows. The mutants
  pass wherever a test has only one.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Editor::goto_result_here` `:466` T | R: the arm is gone | The arm below it builds the same message from the kind's name |
| `Location::from_units` `:225` T | E | Only a range that ends on another line gets there without its end known, and what is read past the text kept is cut off again |
| `Builder<'a>::push` `:566` T | E | `tight` is read inside a list only, and the start of an outermost list sets it |
| `replace_in_ranges` `:733` `<` → `<=` T | E | No match lies in an empty range, so it stays empty and has no direction |
| `Pending::feed` `:240`: `0` runs what is bound to it | `0` after a register's name drops the register | A binding that starts with a digit is refused |
| `char_argument` `:414`: `Alt-Enter` | `Shift-Enter` | A key with `Alt` or `Ctrl` is refused before |
| `Editor::dispatch_key` `:265`: the completion menu | The listing of a path's directory after a change in normal mode | It is asked for at the same place and shows as a request |
| `Asks::leave` `:310`: an answer asked for before leaving | A quit that waited, in the module | The answer is refused anyway, as its document is gone |
| Files of the tests | Also `tests/` `code_lens.rs`, `git_stash.rs`, `path_completion.rs`, `replace_files.rs` and `wrap.rs`, `editor/tests.rs`, and the modules of `document.rs`, `editor/search.rs` and `editor/spots.rs`; `tests/` `editor.rs`, `history.rs`, `scroll.rs` and `undo_file.rs` and the module of `search.rs` not | The difference shows there, or the helpers are there |
| Every **E** mutant alone leaves the crate's tests passing | The 15 in five sets, those of one expression in different sets | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.102 (untagged); `CI` has not run on it yet. All 84
mutants are handled: 68 T, 1 R, 15 E. Of the 7 **T, else E**, 1 is T
(`Builder<'a>::text`) and 6 are E (`wrap` `:416`, `code_lines` three
times, `from_units` `:201` twice); the one **T, else R** is T. Where the
table's line and operator fit a second mutant (`before_edit`,
`Editor::prompt_key` `:467`, `Editor::show`), it was checked too. With
each T mutant on, at least one new or extended test fails; with none on
they pass. With the E mutants on, the crate's tests pass, and those of
the Markdown layout and `from_units` give the same results on thousands
of random texts. `cargo mutants --list` leaves out those 15 and no
others. The tests of `glyph-editor` pass and `make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
