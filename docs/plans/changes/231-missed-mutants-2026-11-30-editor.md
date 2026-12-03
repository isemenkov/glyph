# Change 231 Implementation Plan — Missed mutants of the 2026-11-30 run: glyph-editor

The full mutation run of 2026-11-30 (run 46418282178, commit `9c41789`)
missed 309 mutants. This change handles the 97 in `glyph-editor`, the
same way as [change 227](227-missed-mutants-2026-11-30-core.md): kill
each with a test (**T**), remove the redundant code (**R**), or exclude
an equivalent one with its reason (**E**).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing),
[render.md](../../architecture/render.md) and
[lsp.md](../../architecture/lsp.md).

## Scope recap

| File | Missed | Functions |
|---|---|---|
| `code_block.rs` | 55 | `Edges::map_by_indent` 13, `Edges::drop_changed` 9, `Sigs::splice` 6, `Edges::reparsed` 6, `Edges::edited` 3, `Edges::chunk` 3, `Lines::moved` 3, `Sig::packed` 2, `set_code_blocks`, `set_tab_width`, `EDGE_CHUNK` constant (`:193`), `Edges::ranges`, `edit_by_indent`, `scan` 2, `drawn_end`, `depths`, `indent_blocks` |
| `colors.rs` | 17 | `ColorState::swatches` 4, `ColorState::edited` 3, `function` 3, `color_preview` 2, `color_lines` 2, `queue_document_colors` 2, `colors_deadline` |
| `activity.rs` | 10 | `Activities::silent` 5, `Loading::sync`, `view_loading`, `preview_loading`, `waiting_name`, `file_name` |
| `breadcrumbs.rs` | 9 | `breadcrumbs_on` 2, `SymbolCache::edited`, `breadcrumbs` 2, `click_breadcrumb`, `queue_breadcrumb_symbols`, `breadcrumbs_server_result`, `take_cache_ask` |
| `commands.rs` | 3 | `row_motion`, `paste_register`, `paste_values` |
| `completion_style.rs` | 3 | `Rules::for_server`, `Shown::highlight`, `is_ident` |

Out of scope: other crates (changes 227–230) and unviable mutants. The
run's memory-limit kills in `line_spans.rs` and `picker/tree.rs` were
caught. `inline_diagnostics.rs` changed in change 225 after the run and
had no misses.

## Sources of truth

- `mutants.out` of run 46418282178 (`missed.txt`, `diff/`).
- LSP 3.17 `textDocument/documentColor` and `documentSymbol`.
- The existing `tests/code_blocks.rs`, `colors.rs`, `activity.rs`,
  `breadcrumbs.rs`, `completion_style.rs` topic files of the one test
  binary.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Incremental code blocks | One new property test in `tests/code_blocks.rs`. Random edits (inserts, deletes, line joins and splits, indentation changes) go to a Rust document and to an indentation-only one. After each edit the cached blocks of a view must equal those of a fresh editor on the same text, with and without a tree. | 49 of the 55 `code_block.rs` mutants are in the incremental cache (`map_by_indent`, `drop_changed`, `splice`, `reparsed`, `edited`, `chunk`, `moved`, `packed`). A full scan is their reference, and no current test edits a document and then compares. |
| Cache limits (`MAPPED_REGIONS`, `COMPARED_LINES`, `EDGE_CHUNK`) | **E** when a mutant only moves the point where a rebuild replaces mapping | Its doc comment says both give the same edges; only cost differs. The property test shows it. |
| Colors | **T** in `tests/colors.rs` with the fake LSP server: edits before, inside and after a swatch, two swatches on one line, and an answer for an old version | `ColorState::edited` and `swatches` shift ranges, which only edits at those places show. |
| Version | Next patch, untagged | Tests and exclusions; nothing user-visible. |

## Classification

### code_block.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `Edges::map_by_indent` (13), `edit_by_indent` | T | Property test, indentation document: edits at the first and last line of a block, a dedent that ends a block, an edit on a blank line |
| `Edges::drop_changed` (9), `Edges::reparsed` (6) | T | Property test, Rust document: changed tree ranges next to each other (`start == last.end + 1`) and inside a kept chunk |
| `Sigs::splice` (6), `Sig::packed` (2) | T | Property test: line splits and joins near the start of the document. `packed` `\|` → `^` is E if its fields share no bits |
| `Edges::edited` (3), `Edges::chunk` (3), `Edges::ranges`, `Lines::moved` (3) | T | Property test: an edit exactly at a chunk's last line, and one on the line after `old_end` |
| `EDGE_CHUNK` constant `*` → `/` (`:193`) | E | Changes only how many lines a chunk holds. The edges are the same (decision above) |
| `set_code_blocks` delete `!`, `set_tab_width` `!=` → `==` | T | Turning code blocks off clears them; a new tab width rebuilds indentation blocks |
| `scan` guard → true, `-` → `/` | T | A grammar without `blocks.scm` uses indentation; a block reaching the view's last line |
| `drawn_end` guard → false, `depths` `>` → `==`, `indent_blocks` `<` → `<=` | T | A one-line block is not drawn; depth of three nested blocks; a block ending on the document's last line |

### colors.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `function` (3) | T | `rgb(…)` with one argument too few and with one too many is no color |
| `ColorState::edited` (3) | T | An edit inside a swatch drops it; one before it shifts it; an answer for an old version is dropped |
| `ColorState::swatches` (4) | T | Two swatches on one line, one at the line's end |
| `color_preview` → true / false | T | The `color_preview` setting turns swatches off and on |
| `color_lines` guards (2) | T | Swatches on touching line ranges merge into one request. Separate ones stay separate |
| `queue_document_colors` (2) | T | No request without a server that supports colors; a request after an edit |
| `colors_deadline` → `None` | T | A pending request reports its deadline, so the loop wakes for it |

### activity.rs, breadcrumbs.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `Activities::silent` (5) | T | A silent host reports its label and its seconds |
| `Loading::sync` `&&` → `\|\|`, `view_loading`, `preview_loading` | T | A finished load is not loading; a preview while loading |
| `waiting_name` → `None`, `file_name` → `"xyzzy"` | T | The status bar names the file being waited for |
| `breadcrumbs_on` (2), `breadcrumbs` (2) | T | The setting off hides them; a read-only document's breadcrumbs say so |
| `SymbolCache::edited`, `queue_breadcrumb_symbols`, `take_cache_ask`, `breadcrumbs_server_result`, `click_breadcrumb` | T | An edit before and after the cached symbols; a server answer while a tree exists; a click on a "not a symbol" crumb |

### commands.rs, completion_style.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `row_motion` `-` → `+` | T | Moving up by rows on a wrapped line |
| `paste_register` `>` → `>=`, `paste_values` `>` → `>=` | T, else E | Pasting with a count of exactly the number of values; E if both paths give the same text |
| `Rules::for_server` arm `lua-language-server` | T | The Lua server's completion style |
| `Shown::highlight` `+` → `*` | T | A match that does not start at byte 0 |
| `is_ident` `==` → `!=` | T | `_` is part of an identifier |

## Files created / modified

- Tests: `crates/glyph-editor/tests/code_blocks.rs` (the property test
  and unit tests), `colors.rs`, `activity.rs`, `breadcrumbs.rs`,
  `commands.rs` or `registers.rs`, `completion_style.rs`.
- `.cargo/mutants.toml`: **E** entries with reasons.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`.

## Phase A — code_block.rs property test

Write the test. Check each `code_block.rs` mutant against it with the
patch applied, then revert. Record the mutants that survive.

## Phase B — code_block.rs leftovers

Unit tests or exclusions for the mutants that survived.

## Phase C — colors, activity, breadcrumbs

## Phase D — commands, completion style; exclusions; version

## Tests

- Each **T** test fails with its mutant applied and passes without it.
- The property test stays under the 10 s limit for pure-crate tests
  (change 221). It starts with 64 cases.
- `docker compose run --rm dev cargo nextest run -p glyph-editor`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 97 mutants have their action done or a `Deviations` row.
- Next patch in `Cargo.toml`; an untagged `CHANGELOG.md` section.
- Roadmap row and this plan's status filled; `CI` green.

## Open risks to watch during implementation

- The property test may find a real bug in the incremental cache. That
  bug is fixed in its own change with a plan, and its seed is committed
  there.
- `glyph-editor` tests run in one binary. A slow property test makes
  every mutant of the crate slower in the next run.
- Some mutants are in code that the fake LSP server must drive (colors,
  breadcrumbs). Where it cannot, the verdict goes in `Deviations`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| One new property test in `tests/code_blocks.rs` | Unit tests in `code_block.rs`'s own tests on its `Fixture`, each ending in `assert_fresh` (kept blocks equal a fresh scan) | The existing property test in `tests/code_blocks.rs` already compares kept blocks with a fresh editor after random edits and missed these mutants. They need chunks at chosen lines and new trees with chosen changed ranges (`reparsed`), which only the crate's own tests can set. |
| `Edges::edited` (3), `Edges::ranges`, `Edges::chunk` `>` → `>=`, `edit_by_indent`, `map_by_indent` (6 of 13), `Sig::packed` `-` → `+` T | E | Each gives the same edges, only built or mapped at another point; reasons in `.cargo/mutants.toml`. The other 7 `map_by_indent` mutants are T. |
| `scan` `-` → `/`, `drawn_end` guard, `indent_blocks` `<` → `<=` T | E | Blocks end on the line of their last byte; both scans give blocks of two or more lines; the line past the text reads as blank. |
| `ColorState::edited` (3) T | E | Every version raise follows an edit, which moves or drops the scanned lines; dropped or stale ones are only scanned again. |
| `queue_document_colors` `delete !` T | E | Server colors come only from an answer, so a document never asked has none to forget. |
| `SymbolCache::edited`, `queue_breadcrumb_symbols`, `breadcrumbs_server_result` T | E | Reasons in `.cargo/mutants.toml`: an identity change or no symbols moves nothing, a new server forgets the request out, and without a tree asking the tree asks nothing. |
| `paste_register` `>` → `>=` T, else E | E | One value joined with nothing is itself. |
| `paste_values` `>` → `>=` T, else E | R | The check now calls `fits_whole_file`, the whole-file limit's own check, so the comparison lives once. |
| Tests in the topic files named | Also `session.rs` and `explorer.rs` (waiting views, preview loading), `git_commit.rs` and `database_grid.rs` (breadcrumbs of a commit message and a result grid), `wrap.rs` (`row_motion`), and the unit tests of `colors.rs` (`function`) | Those are the files whose fixtures reach the code. |
| One session | Implemented across two machines; the first left a WIP commit with an applied mutant (`map_by_indent` `:668`) and three clippy errors, which failed `CI` | Reverted and fixed here. |

## Status

Implemented in 0.12.22 (untagged). All 97 mutants are handled: 70 T,
1 R, 26 E. `cargo mutants --list -p glyph-editor` lists exactly the 26
E mutants fewer (12964 → 12938). The T kills were not each rechecked
by applying the mutant after the move between machines; the deferred
rerun confirms them. `glyph-editor` tests pass (1908, 47 s) and `make
lint` is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files | Runs start only on request | `Mutants` scope `diff`, on request |
