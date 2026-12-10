# Change 250 Implementation Plan — split `popup.rs` and `explorer.rs`

Finishes the size target of phase D of the refactor program in change
[239](239-refactor-program.md#phase-d--split-editorrs): no file in
`glyph-editor/src` over 2 000 lines. Change
[243](243-split-editor-rs.md#deviations) left three above it, because
its plan named only `git/diff.rs`. No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on changes [240](240-editor-module-folders.md) (a parent file
with its folder beside it, tests in `<module>/tests.rs`) and
[243](243-split-editor-rs.md) (same rules for moves).

## Scope recap

| File | Lines | Inline tests | Fix |
|---|---|---|---|
| `popup.rs` | 2 243 | 29 | Split by popup |
| `explorer.rs` | 2 203 | 55 | Split by concern |
| `code_block.rs` | 2 062 | 795 | Tests to `code_block/tests.rs` |

In scope: moving whole items (bodies unchanged) into child modules, and
the inline tests of these three files.

Out of scope: rewriting functions, changing signatures, renaming
anything, public paths, splitting `code_block.rs` itself (1 268 lines
without tests), files under 2 000 lines (`pickers.rs` at 1 881 is the
next largest).

## Sources of truth

- The three files at 80daf97; re-read at implementation time.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| Own change or part of 244 | Own change, landed before [245](245-requests-by-domain.md) | 245 rewrites every `Request::` use in both files; moving first keeps its diff to real changes |
| Structs with private fields | Stay in the parent (`popup.rs`, `explorer.rs`); their `impl` blocks move | A child module sees its parent's private fields, so no field gets wider visibility. Moving `Menu` into `popup/menu.rs` would need `pub(super)` on its 20 fields |
| `popup/menu.rs` (about 220 lines) | `impl Menu` | The menu's own state: ranking, words, paths, stepping |
| `popup/complete.rs` (about 750) | `command_completion`, `completion_failed_here`, `ask_completion`, `completion_result_here`, `open_word_menu`, `open_choice_menu`, `path_token_here`, `listed_items`, `list_path`, `path_dir_result_here`, `show_path_items`, `words_for`, `word_items`, `refilter_menu`, `menu_style`, `highlight_menu`, `refresh_doc`, `selected_changed`, `ask_resolve`, `resolve_result_here`, `accept_completion`, `taken_texts` | Completion from asking to accepting. Named `complete`, as `completion` is already `lsp/completion.rs`, imported by name |
| `popup/hover.rs` (about 170) | `impl HoverPopup`, `open_hover`, `hover_result_here`, `hover_failed_here` | Hover |
| `popup/signature.rs` (about 170) | `impl SignaturePopup`, `ask_signature`, `signature_result_here`, `command_signature`, `signature_failed_here`, `refresh_signature` | Signature help |
| Stays in `popup.rs` (about 930) | `BUILTIN` and its three command functions, constants, types, `impl Popups`, settings and size setters, `scroll_popup`, `close_popups`, `deadline`, `tick`, `popup_key`, `popups_typed`, `popups_edited`, `popups_land`, `settle_popups`, `edits_within`, `is_key` | What works across all three popups |
| `explorer/entry.rs` (about 80) | `EntryKind`, `DirEntry`, `natural_cmp`, `digits`, `sort_entries` | Directory entries and their order; no explorer state. Re-exported from `explorer.rs`, so `request.rs`, `route.rs`, `path_complete.rs` and `lib.rs` keep their paths |
| `explorer/rows.rs` (about 140) | `widen`, `Marks`, `name_style`, `git_cell`, `counted`, `mark_cells`, `first_name`, `explorer_marks`, `explorer_git_mark`, `entry_items` | Entries to picker cells |
| `explorer/keys.rs` (about 260) | `Explorer::{accept, key, row_key, filter_key, edit_key}`, `Editor::{explorer_key, explorer_step}` | Keys to steps and steps to actions |
| `explorer/edit.rs` (about 300) | `Explorer::{start_edit, end_edit, edit_line, check_edit}`, `Editor::{say_edit_error, explorer_ready, explorer_create, explorer_rename, explorer_apply, explorer_take, explorer_paste, explorer_delete}` | File operations on rows |
| `explorer/listing.rs` (about 240) | `refresh_explorer*` (git ones too), `explorer_git_status_here`, `explorer_listed_here`, `explorer_list_failed_here`, `explorer_files`, `explorer_files_failed`, `explorer_ranked`, `queue_explorer_ranking` | Asking for listings, git state and rankings, and taking the answers |
| Stays in `explorer.rs` (about 1 150) | Constants, types, the rest of `impl Explorer` (rows, selection, marks, filter), opening, closing, entering, `explorer_open`, `click_explorer`, `explorer_text`, `explorer_label` | The explorer itself |
| Inline tests | To `popup/tests.rs`, `explorer/tests.rs`, `code_block/tests.rs` | Convention of 240 |
| Helpers used across the new files | `pub(super)`, nothing wider | Rule of 243 |
| Items the groups do not name | Go to the file of their only caller, else stay in the parent; recorded in Deviations | One rule, checkable |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: `popup.rs` and `explorer.rs` split by concern." | 239's definition of done |

## Files created / modified

- Created in `crates/glyph-editor/src/`:
  `popup/{menu,complete,hover,signature,tests}.rs`,
  `explorer/{entry,rows,keys,edit,listing,tests}.rs`,
  `code_block/tests.rs`.
- Modified: `popup.rs`, `explorer.rs`, `code_block.rs`;
  `docs/architecture/editing-model.md` (a line naming the new files in
  the popup and explorer sections), `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — inline tests of the three files

## Phase B — `popup.rs`

## Phase C — `explorer.rs`

## Phase D — docs, version

## Tests

No test body changes; moved tests may need `use` lines. Locally:
`cargo nextest run -p glyph-editor -p glyph-ui`, `make lint`, and
`cargo doc -p glyph-editor --no-deps --document-private-items` with
warnings denied, for links between moved items. A line comparison of
old and new files shows moves only. Benches wait for the end of the
239 program (maintainer decision, 2026-12-09). Full check left to `CI`.

## Definition of done

- No file in `glyph-editor/src` over 2 000 lines; `popup.rs` and
  `explorer.rs` under 1 200.
- Only moves, besides `impl` headers, `mod` and `use` lines,
  `pub(super)` and `rustfmt` wrapping.
- No public path of `glyph-editor` changed; `glyph-ui` and `glyph`
  untouched.
- Tests pass, docs updated, next patch version and changelog line.

## Open risks to watch during implementation

- `.cargo/mutants.toml` excludes mutants by file name, column and
  function. `code_block.rs` patterns stay valid, as only its tests
  move. No pattern names `popup.rs` or `explorer.rs`, but the unanchored
  `edit\.rs` ones must not match `explorer/edit.rs` (they name
  `tree_point`, which is not there).
- [246](246-app-domain-controllers.md) and
  [248](248-code-map.md) list files per feature: 248 is written from
  the tree after this change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Items the groups do not name | `toggle_deep` in `explorer/keys.rs`; `open_info_popup`, `features`, `primary_cursor` in `popup.rs`, `explorer_repo`, `document_dir`, `take_explorer` in `explorer.rs` | The only caller of `toggle_deep` is `explorer_step`; the others are called from several places or from outside |
| `pub(super)` for helpers used across the new files | Also on `first_name`, used outside `explorer/rows.rs` only by its test | Tests stay in one `explorer/tests.rs` |

## Status

done (0.13.7, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
