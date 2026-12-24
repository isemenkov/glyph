# Change 325 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, the rest

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 118 in the editor core and the
remaining files of `glyph-editor`. Each is killed by a test (**T**),
removed with redundant code (**R**), or excluded as equivalent with its
reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `code_block.rs` | 1 |
| `glyph-editor` `commands.rs` | 6 |
| `glyph-editor` `editor.rs` | 2 |
| `glyph-editor` `editor/caches.rs` | 2 |
| `glyph-editor` `editor/documents.rs` | 8 |
| `glyph-editor` `editor/highlight.rs` | 1 |
| `glyph-editor` `editor/history.rs` | 1 |
| `glyph-editor` `editor/input.rs` | 2 |
| `glyph-editor` `editor/prompt.rs` | 9 |
| `glyph-editor` `editor/rows.rs` | 3 |
| `glyph-editor` `editor/search.rs` | 1 |
| `glyph-editor` `editor/serials.rs` | 7 |
| `glyph-editor` `editor/spots.rs` | 4 |
| `glyph-editor` `editor/views.rs` | 6 |
| `glyph-editor` `hex.rs` | 1 |
| `glyph-editor` `input.rs` | 2 |
| `glyph-editor` `keymap.rs` | 2 |
| `glyph-editor` `line.rs` | 3 |
| `glyph-editor` `markup.rs` | 17 |
| `glyph-editor` `navigate.rs` | 7 |
| `glyph-editor` `path_text.rs` | 1 |
| `glyph-editor` `prompt.rs` | 2 |
| `glyph-editor` `remote.rs` | 1 |
| `glyph-editor` `repeat.rs` | 2 |
| `glyph-editor` `search.rs` | 6 |
| `glyph-editor` `session.rs` | 9 |
| `glyph-editor` `shell.rs` | 1 |
| `glyph-editor` `typed.rs` | 3 |
| `glyph-editor` `undo_file.rs` | 2 |
| `glyph-editor` `window.rs` | 6 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [322](322-missed-mutants-2026-12-22-pickers.md),
  [323](323-missed-mutants-2026-12-22-lsp-popups.md),
  [324](324-missed-mutants-2026-12-22-rows-panels.md).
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
  exists: `editor/search.rs:69` `Editor::preview_search`,
  `search.rs:435` `rebuild`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| The exclusion of `Edges::reader` | Remove it from `.cargo/mutants.toml` | The run caught that control: `a_scan_resumes_from_a_kept_state_in_a_file_indented_throughout` fails with it (0 instead of 4), as dropped line signatures take the kept scan states with them. It is no equivalent mutant |
| Key tables | The prompt's and the two questions' keys as tables, as in change [319](319-missed-mutants-2026-12-22-explorer-files.md) | The same reason |
| Wiping of freed memory | **E** | No safe test can read it, the decision of change [229](229-missed-mutants-2026-11-30-protocols.md) |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

94 **T**, 13 **T, else E**, 11 **E**. A number in brackets counts the
mutants of a row with more than one.

### `code_block.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Reader<'a>::held` `:1096` → `None` | T, else E | A scan goes on from a kept state instead of the top: count the lines read, as `a_scan_resumes_from_a_kept_state_in_a_file_indented_throughout` does; E if only speed shows it |

### `commands.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `row_motion` `:859` `&&` → `\|\|` | T, else E | Two cursors that a row motion puts in the other order, and two it puts together |
| `lower_sigma` `:1306` `+` → `*` (2) | E | The window only has to reach the next letter, 31, 32 or more chars away |
| `delete_back_to` `:1730` `<` → `<=`, `:1731` guard → true, `<` → `<=` (3) | E | Spans that touch, or are empty, delete the same text apart or as one |

### `editor.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::theme_names` `:321` → `Vec::leak(Vec::new())`; `Editor::undo_history` `:456` → `true` (2) | T | The theme names and the undo history setting |

### `editor/caches.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `ViewCaches::set_measure` `:53` `+` → `*`, `+` → `-` (2) | T | A new measure wraps again, the second time too |

### `editor/documents.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::replace_preview` `:117` `&&` → `\|\|` | T | A preview shown in a second window, and one replaced by itself, stay open |
| `Editor::replace_file` `:254` `>` → `>=` | T | Replacing with a file without kept undo steps says nothing of them |
| `Editor::replace_file` `:279` `==` → `!=` | T | Replacing one document leaves the other views alone |
| `Editor::close_buffer_of` `:423` `==` → `!=` | T | Closing a document drops the jump waiting in its view, not that of another |
| `Editor::reload` `:500` `==` → `!=` | T | Reloading from text to hex and back clears what hung on the old form |
| `Editor::open_path` `:559` `==` → `!=` | T | A path being restored, opened in the focused view and in a split |
| `Editor::restore` `:691` delete `!` | T | Restoring the same text keeps the version |
| `Editor::restore` `:694` `-` → `/` | T, else E | Restoring a shorter text moves the top onto its last line |

### `editor/highlight.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `highlight_lines` `:316` `-` → `+` | T | A short line far into a big text is highlighted |

### `editor/history.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Histories::forget_offered` `:122` → `()` | T | After leaving a project the selection is offered to the primary clipboard again |

### `editor/input.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::dispatch_key` `:255` delete `!` | T | A key after a paste waited for ends the paste's pending state |
| `Editor::insert_text` `:511` `&&` → `\|\|` | T, else E | Text typed while no macro is recorded, and text refused while one is, is not recorded |

### `editor/prompt.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::clear_message` `:98` → `()` | T | `clear_message` clears it |
| `Editor::prompt_key` `:446` guard → true, `:447` guard → true, `:448` guard → true, `:450` guard → true, `:452` guard → true, `:468` guard → true; `Editor::quit_key` `:554` guard → true; `Editor::recover_key` `:600` guard → true (8) | T | The key tables of the prompt, the quit question and the recovery question: each key with and without its modifier |

### `editor/rows.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::wrap_of` `:57` `&&` → `\|\|` | T | No wrapping with it off, in the log, and at width 0, each alone |
| `Editor::set_blocks` `:130` `+` → `*` | T | The top two rows past a block that changes its height |
| `Editor::set_blocks_holding_cursor` `:177` `&&` → `\|\|` | T | Blocks that change at the start of the text and elsewhere, with a cursor above them |

### `editor/search.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::preview_search` `:69` `\|\|` → `&&` | T | A preview after an edit, and after a mode change, each alone, does nothing |

### `editor/serials.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Serials::next_hits` `:65` → `0`, `+=` → `*=`; `Serials::next_hints` `:75` → `0`, → `1`; `Serials::peek_view` `:129` → `0`, → `1`; `Serials::skip_views_to` `:133` → `()` (7) | T | Serials rise by one from the first; views get no number used before |

### `editor/spots.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::close_spots` `:95` `\|\|` → `&&`, `!=` → `==` (2) | T | Closing a document without locations keeps the current one, closing one with them does not |
| `Editor::show` `:283` `&&` → `\|\|` | T | Showing a preview document again keeps it a preview only while previewing |
| `same_place` `:479` delete arm `(Where::Closed{path:x, ..}, Where::Closed{path:y, ..})` | T | Two places in one closed file on one line are the same place |

### `editor/views.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::forget_view_caches` `:50` → `()` | T | `forget_view_caches` wraps again and offers the selection again |
| `Editor::map_views` `:98` `-` → `+`, `-` → `/` (2) | T, else E | An edit that shortens the text moves the tops of other views onto its last line |
| `Editor::split_view` `:145` delete field `top` | T | A split starts at the same top |
| `Editor::remove_view` `:222` `==` → `!=` | T | Closing one view keeps a jump waiting in another |
| `Editor::drag_edge` `:310` → `false` | T | Dragging an edge says whether it moved |

### `hex.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:9` `*` → `+` | T | The limit is 33554432 bytes |

### `input.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Pending::forget_ran` `:151` → `()` | T, else E | The keys of a finished command are forgotten |
| `char_argument` `:415` guard → true | T | `f` followed by `Alt-Tab` looks for no tab |

### `keymap.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Keymap::resolve_with_warnings` `:104` `==` → `!=` | T | Keys of the default normal mode reach select mode, those of another mode do not |
| `Keymap::is_empty` `:234` → `false` | T | `is_empty` of an empty and of the default keymap |

### `line.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `LineInput::insert` `:43` `+` → `*`, `:44` `>` → `>=`; `wipe` `:128` → `()` (3) | E | They wipe memory being freed; no safe test reads it (the decision of change 229) |

### `markup.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:19` `*` → `+` | T | The limit is 65536 bytes |
| `Block::layout` `:278` `==` → `!=` | T | The marker stands on the first cut line only |
| `MarkupRow::push` `:304` guard → false, `==` → `!=`; `tokens` `:391` guard → false, `==` → `!=` (4) | T | Neighbouring pieces of one role are one span, of two roles two |
| `push_cut` `:344` `-=` → `/=`; `wrap` `:447` `-` → `+` (2) | T | A cut line and a long word over several pieces: exact widths |
| `Builder<'a>::run` `:519` `\|` → `^` | E | The two options share no bits |
| `Builder<'a>::push` `:560` guard → false, `>` → `<`, `+` → `-` (3) | T | A second paragraph in a list item is indented under its text |
| `Builder<'a>::event` `:583` delete arm `Tag::Paragraph`, `:628` delete arm `Tag::TableHead \| Tag::TableRow`, `:629` delete arm `Tag::TableCell` (3) | T, else E | A paragraph after loose text, and two tables one after the other, do not run together |
| `Builder<'a>::event` `:597` `\|\|` → `&&` | T | A code block named `rust,ignore` is colored as Rust |
| `Builder<'a>::code_lines` `:728` guard → true | T | Code past the limit is not colored |

### `navigate.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `GotoKind::title` `:113` → `""`, → `"xyzzy"` (2) | T | The titles of all kinds |
| `Location::from_units` `:201` `>` → `>=` | E | At the limit both ways give the same position |
| `Asks::leave` `:311` delete field `seq` | T | An answer asked before leaving the project is ignored after it |
| `Asks::next_seq` `:319` `>` → `<`; `Asks::window_of` `:326` → `None` (2) | T | An answer goes to the window that asked, also with the most asks remembered out |
| `Editor::location_spot` `:537` `==` → `!=` | T | A location whose document was closed or renamed is found by its path |

### `path_text.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `<impl fmt::Display for PathTextError>::fmt` `:19` → `Ok(Default::default())` | T | The texts of both errors |

### `prompt.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `PromptKind::is_secret` `:158` → `true` | T | Only the secret prompt is secret |
| `<impl Drop for Prompt>::drop` `:439` → `()` | E | It wipes memory being freed, as in `line.rs` |

### `remote.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::refused_remotely` `:134` → `None` | T | What is refused over ssh, and nothing locally |

### `repeat.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Inserting::follow` `:75` `<` → `<=`, `<` → `==` (2) | T, else E | `.` after typing before and at the start of the inserted text |

### `search.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Hits::version` `:121` → `0`, → `1` (2) | T | The hits carry the version they were found at |
| `Hits::overlapping` `:160` `<` → `<=` | T | A match that starts at the range's end does not overlap it |
| `back` `:219` `<` → `<=` | T, else E | A position at a kept stretch's end maps back to the same place |
| `back` `:241` delete `!` | T | The start and the end of a match around deleted text map back to its two sides |
| `rebuild` `:435` `-` → `+` | T | When the last of three matches goes, the primary is the new last one |

### `session.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:36` `*` → `+` | T | The limit is 65536 bytes |
| `merge_lists` `:319` → `BTreeMap::from_iter([("xyzzy".into(), vec![])])`, → `BTreeMap::from_iter([(String::new(), vec!["xyzzy".into()])])`, → `BTreeMap::from_iter([(String::new(), vec![String::new()])])`, → `BTreeMap::new()` (4) | T | Lists of the file and of this run merge, the new entries first |
| `Editor::history_state` `:488` delete field `version` | T | The history carries the current version |
| `Editor::restore_docks` `:623` `==` → `!=` | T | A restored dock opens on the panel that was in front |
| `Editor::saved_view` `:658` `<` → `<=` | T | The place in the jump list when a jump before it cannot be saved |
| `Editor::fill_restored` `:833` `&&` → `\|\|` | T | A jump waiting for another file, and in another view, stays |

### `shell.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::apply_output` `:270` `>` → `>=` | T | A command at an empty range right after a line break adds no break |

### `typed.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `new_window` `:510` → `Ok(())`; `picker_resume` `:556` → `Ok(())`; `locations` `:604` → `Ok(())` (3) | T | `:new-window`, `:picker-resume` and `:locations` do what they say |

### `undo_file.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:9` `*` → `/`, `:15` `*` → `+` (2) | T | 90 days in seconds and a header of the literal size |

### `window.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Editor::new_window` `:184` delete field `lens_key`, `:186` delete field `width`, `:187` delete field `jumps` (3) | T | A new window takes the lenses, the width and the jumps along |
| `Editor::activate` `:231` `==` → `!=` | T | Going to another window ends the undo step in the one left |
| `Editor::listing_ids` `:263` → `vec![]` | T | The ids of the listings in every window |
| `Editor::close_window` `:338` delete `!` | T | Closing a window closes its preview document, not one shown elsewhere |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `editor.rs`, `files.rs`,
  `commands.rs`, `prompt.rs`, `jumps.rs`, `navigation.rs`, `windows.rs`,
  `session.rs`, `search.rs`, `repeat.rs`, `shell.rs`, `keymap.rs`,
  `remote.rs`, `leave_project.rs`; the modules of `markup.rs`,
  `path_text.rs`, `undo_file.rs`, `hex.rs` and `search.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `editor/`

## Phase B — `session.rs`, `window.rs`, `navigate.rs`, `search.rs`, `repeat.rs`, `shell.rs`, `typed.rs`, `input.rs`, `keymap.rs`, `prompt.rs`, `remote.rs`

## Phase C — `markup.rs`, `commands.rs`, `code_block.rs` and the limits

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

- Changes 312 and 313 rewrote parts of `search.rs` and
  `editor/search.rs` after the tested commit.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Builder::event` `:628`, `:629` T, else E | E | A row and a cell are taken when they end, and no text comes between them, so nothing is left to clear |
| `Editor::replace_file` `:254` T | R: the check is gone, the undo state is always noted as kept | Without undo steps nothing is ever kept, so the note changes nothing and no test can see the check |
| `back` `:241` T | R: the branch is gone | An insertion always stands before a deletion at one place, so what follows a deletion maps to its end either way |
| `Editor::preview_search` `:69` | Its condition as it stands now, in `Editor::previewed` (`&&` → `\|\|`) | Change 313 rewrote it after the tested commit |
| Files of the tests | Also `tests/` `code_lens.rs`, `git_log.rs`, `hex.rs`, `keys.rs`, `macros.rs`, `panels.rs`, `recovery.rs`, `registers.rs`, `rows.rs`, `splits.rs` and `wrap.rs`, and the modules of `code_block`, `editor`, `editor/spots.rs`, `navigate.rs`, `prompt.rs`, `repeat.rs` and `session.rs`; `tests/` `commands.rs` and `repeat.rs` not | The difference shows there, or the helpers are there |
| Each mutant applied by its text, then reverted | All behind a runtime switch in a scratch copy, the new tests once per mutant; the six in constants in two builds of the copy | The working tree never held a mutant |
| Every **E** mutant alone leaves the crate's tests passing | The 13 on together, in three sets where one function has several | They sit in independent code, and one run of the crate's tests takes minutes |

## Status

Implemented in 0.13.87 (untagged), `CI` pending. All 118 mutants are
handled: 103 T, 2 R, 13 E. Where the table's line and operator fit more
than one mutant, each of them was checked, 125 in all. With each of the
110 left that are not **E** on, at least one new test fails; with none
on they pass. With the 13 on, all tests of `glyph-editor` pass. `cargo
mutants --list` leaves out those 13 and no others, and shows
`Edges::reader` again. The tests of `glyph-editor` pass and `make lint`
is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
