# Change 243 Implementation Plan — split `editor.rs`

Phase D of the refactor program in change
[239](239-refactor-program.md#phase-d--split-editorrs): the main
`impl Editor` in `editor.rs` is ~3 900 lines (5 746 with tests before
change 240). Move its methods into `editor/` files by the state they
use. No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on changes [240](240-editor-module-folders.md) (tests already in
`editor/tests.rs`) and [242](242-editor-state-substructs.md) (state
grouped).

## Scope recap

In scope: moving whole methods (body unchanged) into new files, each an
`impl Editor` block; private helpers moving with their only caller.

Out of scope: rewriting methods, changing signatures, moving methods
already outside `editor.rs`, splitting tests further.

## Sources of truth

- Method list of `editor.rs` at 14b9f8e (groups below); re-read at
  implementation time.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| `editor/documents.rs` | `documents`, `document*`, `open_document`, `open_file`, `replace_file`, `replace_preview`, `remove_document`, `close_document`, `close_buffer*`, `mark_saved`, `mark_unsaved`, `reload`, `set_path`, `modified_documents`, `writable`, `hex_toggle`, `detach`, `sync`, `unsync`, `flush_changes`, `apply_sealed` | Document lifecycle |
| `editor/views.rs` | `views`, `view`, `focused_*`, `open_view`, `split_view`, `insert_view`, `remove_view`, `close_view`, `close_other_views`, `room`, `focus*`, `stamp_focus`, `set_view_size`, `set_view_width`, `settle_view`, `fit_focused`, `seal_focused`, `scroll_to_cursor*`, `follow_x`, `cursor_line_shown`, `map_views`, `forget_view_caches`, tabs (`tabs`, `step_tab`) | Views and windows |
| `editor/rows.rs` | `set_soft_wrap`, `set_measure`, `rewrap`, `wrap_of`, `layout_of`, `view_rows`, `wraps`, `set_blocks`, `blocks`, `set_inlays`, `inlays*` | Row layout fed to rendering |
| `editor/input.rs` | `key`, `dispatch_key`, `set_mode`, `set_keymap`, `clear_pending`, `wait_for_*`, `set_sticky*`, `set_expansions`, `run`, `after_command`, `apply*`, `undo`, `redo`, `replay`, `insert_text`, `type_text`, `command_on`, paste (`start_paste`, `paste_result_here`, `paste_timeout_here`, `cancel_paste`, `waiting_paste`, `write_register`, `offer_primary`) | Keys to commands |
| `editor/prompt.rs` | `open_prompt*`, `close_prompt`, `line_key`, `line_edit`, `after_line_edit`, `prompt_*`, `paste_into_prompt`, `insert_into_prompt`, `accept_line`, `accept_tag`, `quit_key`, `file_question_key`, `recover_key`, `run_typed`, `ask_quit`, `history`, messages (`message`, `set_message`, `clear_message`) | Command line and its questions |
| `editor/search.rs` | `open_search`, `preview_search`, `end_preview`, `accept_search*`, `search_*`, `query`, `set_search_pattern`, `clear_hits`, `queue_find_all`, `save_place` | Search |
| `editor/spots.rs` | `show*`, `go_to_spot`, `land*`, `push_jump`, `push_spot`, `jump_back`, `jump_ahead`, `close_spots`, `reopen_spots`, `map_spots`, `focused_spot`, `put`, `marks_on` | Jump list and landing |
| `editor/highlight.rs` | `parse_result`, `highlights`, `queue_parses`, diagnostics setters (`set_diagnostics`, `set_server_diagnostics`, `diagnostic_at_cursor`), `set_languages`, `pick_language` | Syntax and diagnostics feeding the view |
| Stays in `editor.rs` | Struct, `new`/`default`, builders, `request`, `take_requests`, project and naming accessors, theme and experiment setters, recovery offer | Construction and the request queue |
| Ambiguous methods | Go to the file whose state they write; recorded in Deviations if they land elsewhere | One rule, checkable |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: `editor.rs` split by concern." | Program definition of done |

## Files created / modified

- Created: `crates/glyph-editor/src/editor/{documents,views,rows,input,prompt,search,spots,highlight}.rs`.
- Modified: `editor.rs`; `docs/architecture/editing-model.md` (where it
  names `editor.rs` for these methods), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — documents, views, rows

## Phase B — input, prompt, search

## Phase C — spots, highlight, docs, version

Each phase one commit; methods moved verbatim (`git diff --color-moved`
shows only moves).

## Tests

No test changes. Locally: `cargo nextest run -p glyph-editor -p
glyph-ui`, `make lint`, `make bench` `typing` against the pre-change
baseline. Full check left to `CI`.

## Definition of done

- `editor.rs` under 800 lines; no file in `glyph-editor/src` over 2 000.
- `git diff --color-moved=dimmed-zebra` shows moves only, besides
  `impl` headers and `use` lines.
- Tests pass, bench within noise, docs updated, version and changelog.

## Open risks to watch during implementation

- `git_diff.rs` (→ `git/diff.rs`, 2 012 lines) is over the 2 000-line
  target already: its inline tests move to `git/diff/tests.rs` in this
  change.
- Private helpers used by two groups become `pub(super)` in
  `editor/`; keep them in `editor.rs` if used by three or more.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| No file in `glyph-editor/src` over 2 000 lines | `popup.rs` (2 243), `explorer.rs` (2 203) and `code_block.rs` (2 062) still are | The plan named only `git/diff.rs`; these three are outside its scope (methods already outside `editor.rs`). Raised with the maintainer |
| No test changes | `editor/tests.rs` gained `use` lines | It took its names from `editor.rs`'s imports through `use super::*`, which the split shortened; no test body changed |
| Moves only, besides `impl` headers and `use` lines | Also `pub(super)` on 24 methods and functions and on `Scroll` with its fields, and `rustfmt` rewrapping | A private item is not visible to a sibling module |
| Private helpers used by three or more groups stay in `editor.rs` | `after_command` (input, prompt, search), `document_mut` (documents, rows, highlight) and others are in the file of their group | The Decisions table names their groups; kept to one rule |
| Methods the groups do not name | `restore`, `open_path`, `save_request` in `documents.rs`; `layout`, `set_selection` in `views.rs`; `soft_wrap` in `rows.rs`; `mode`, `keymap`, `pending`, `pairs_of`, `tell_unavailable`, `registers`, `set_selection_owned`, `set_clipboard_available` in `input.rs`; `show_hits`, `scan_limit`, `set_scan_limit` in `search.rs`; `landing` in `spots.rs`; `languages`, `language_names` in `highlight.rs` | By the state they use |
| `document_*` methods in `documents.rs` | `document_name` and `document_label` stay in `editor.rs` | Naming accessors, which the plan keeps there |
| `make bench` `typing` against a baseline | Not run | Maintainer decision (2026-12-09): benches run once the 239 program is done, as `glyph-bench` reads `editor.rs`, which this change shortens to 500 lines |
| Each phase one commit | No commits | Commits wait for an explicit request |

## Status

done (0.13.6, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| `popup.rs`, `explorer.rs`, `code_block.rs` under 2 000 lines | Outside this plan's scope | A follow-up change, if the maintainer wants the target kept |
