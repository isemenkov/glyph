# Change 082 Implementation Plan — Project grep, prefixes and field filters

A project-wide text search in a picker (`space /`), searched again for
each query as it is typed, with the matches previewed in their file;
a way to freeze the results and narrow them with fuzzy matching; query
prefixes that switch the file picker to other pickers (`>` commands,
`/` grep, `:` line), as VS Code's quick open does; and field filters
(`%path:src`) that match one column of any picker. Glyph has no search
across files today. Built on the cells, actions, preview and marks of
change [081](081-picker-foundation.md). A core feature, not an
experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers)
(pickers, ranking, generations, the search query syntax),
[concurrency.md](../../architecture/concurrency.md) (workers, one job
at a time, cancellation), [files.md](../../architecture/files.md)
(the `ignore` walk of the file picker, decoding),
[workspace.md](../../architecture/workspace.md) (dependencies) and
changes [031](031-search-and-replace.md) (search, smart case),
[037](037-fuzzy-picker.md) and [081](081-picker-foundation.md).

## Scope recap

In scope:

- **Live sources** in the picker core: a kind is `Static` (items
  given once), `Streamed` (files: chunks appended) or `Live { debounce
  }` (items asked for again per query). For a live kind a query edit
  waits `debounce` without another edit, raises the generation and
  queues one search; chunks of an older generation are dropped; the
  first chunk of the new generation replaces the rows (the old rows stay
  until then, so the list does not blank while typing), through 081's
  `Picker::replace_on_next_chunk`, so the selection and marks go back
  by target as a resumed file list's do (081's `Pending`). The status row
  shows `…` while a search runs.
- **Grep** (`global_search`, `space /`, palette, `:grep [text]` opening
  it with the text as query):
  - `PickerKind::Grep { root, options }`, live with an 80 ms pause.
    Searches every file the file picker lists (same `ignore` walk and
    filters) under the project root, in parallel on the worker pool.
  - The query is literal text by default, smart case. `A-r` toggles
    regex (the `regex` crate syntax `/` uses), `A-c` toggles case
    sensitive, `A-w` toggles whole word. The title shows `Grep` and
    `.*` `Aa` `ab` in `picker-match` when on, in the status text color
    when off. An invalid regex shows its error in the status row and
    keeps the last rows.
  - Modified open documents are searched in their rope, not on disk,
    and scratch documents are not searched; every other path on disk.
    Binary files (a NUL byte) are skipped.
  - Rows: path (cut left, column `path`, matched in frozen mode),
    `<line>:<col>` (`Dim`), the line text (column `text`, matched in
    frozen mode), the matched range in `picker-match`. 081's cells mark
    only the query's fuzzy matches (`CellChar`), so this change adds
    `Cell::hits: Box<[Range<usize>]>` (char ranges drawn in
    `picker-match` whatever the query), empty for every other kind. A line over 300
    chars shows 300 chars around the match after `…`.
  - At most 10 000 matches; the status row shows `10000+ in 731 files`
    at the cap. The search stops at the cap.
  - Order: as found while the search runs; when it ends, sorted by
    path then line, the selection kept by target.
  - Actions: `ret` go to (pushes a jump), `C-v` / `C-s` in splits,
    marks open several files as change 081 does. The preview shows the
    file at the match with the matched range on `search-hit`: an open
    document through 081's `Preview::Document { range }`; a closed file
    through 081's `Preview::File`, which gains `range` (chars of the
    line) for this. `C-q` sends the marked or matched rows to change
    080's Locations once it lands (its action).
  - `A-f` freezes: the rows become a static list, the search text moves
    to the title (`Grep "fn rank"`), the query empties and fuzzy-ranks
    the rows on path and text. `A-f` again goes back to the live search
    with its text in the query.
  - Resume (`space .`) runs the search again; the query history of
    change 081 keeps grep queries apart from file queries.
- **Prefixes** in the file picker: a query starting with one switches
  the picker in place, the rest of the query going to the new kind;
  deleting the prefix switches back to files with the rest kept.

  | Prefix | Picker |
  |---|---|
  | `>` | Commands (count and register none) |
  | `/` | Grep |
  | `:` | Go to line in the focused document: one row `go to line N` (or `N:C`), the preview showing that line; `ret` goes there and pushes a jump |
  | `?` | The prefixes as rows; `ret` types the chosen prefix |

  The title shows the kind's name. A file name starting with a prefix
  char is found by typing `\` first (`\>name`). Change 079 adds `@`
  (outline) and `#` (workspace symbols) to the table when it lands.
- **Field filters** in every picker: a query word `%<column>:<text>`
  matches `<text>` (fzf atoms as usual: `'`, `^`, `$`) against that
  column alone, matched cells or not, so `%doc:register` finds palette
  commands by their doc. `!%path:test` negates. 081's `Column` has no
  name, so this change adds `Column::name` (`path`, `text`, `name`,
  `keys`, `doc`, `letter`, `title`) to every kind's columns; `rank`
  scores a filter word against that one cell (081 joins the matched
  cells into one haystack), the other words against the haystack as
  before. An unknown column shows `unknown column %foo,
  columns: path, text` in the status row and matches nothing.

Out of scope:

- Replace across files: later change.
- Grouping matches under file headers: later change, if the flat list
  is not enough.
- `@` / `#` prefixes: change 079.
- Searching files outside the project root, or with other include and
  exclude globs than the file picker's: later change.

## Sources of truth

- ripgrep's `grep-searcher` and `grep-regex` crates (`Searcher`,
  `Sink`, `BinaryDetection::quit`, `RegexMatcherBuilder` with
  `case_smart`, `word`, `fixed_strings`), as ripgrep's own
  `crates/core/search.rs` uses them.
- Telescope `live_grep` / `grep_string`, fzf-lua `live_grep` with
  `resume` and the "fuzzy over results" toggle, snacks.nvim grep
  (`toggle_live`).
- Helix `global_search` (literal option, file results opened through
  the picker).
- VS Code quick open prefixes (`>`, `:`, `@`, `#`, `?`) and its
  search options (`.*`, `Aa`, `ab`).
- Helix picker column filters (`%column`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Feature status | Core, not an experiment | Maintainer's call |
| Search engine | `grep-searcher` + `grep-regex` (+ `grep-matcher`), MIT / Unlicense; versions the newest on crates.io at implementation, recorded in `workspace.md` | ripgrep's own engine: literal prefilters, binary detection, line handling and speed on large trees; the `regex` syntax matches `/`. A duplicate `regex-automata` or `regex-syntax` is a cost to name if it appears |
| Alternative weighed | `glyph_core::search` over a rope per file | Same regex syntax and no new crates, but reads every file into a rope and has no literal prefilter or binary skip; slower where live search matters most |
| Default matching | Literal, smart case; regex, case and word toggles | Plain text with `(` or `.` should just work (VS Code, Helix's option); regex one key away |
| Unsaved documents | Searched from their rope | What the user sees is what is searched |
| Order | Arrival order while running, sorted at the end | Results show at once on large trees; a stable order when done |
| Cap | 10 000 matches, search stopped | Keeps memory and drawing bounded; a narrower query is the answer |
| Freeze | `A-f` toggles fuzzy over the results | fzf-lua and snacks offer it; narrowing many matches by path is common |
| Prefix scope | The file picker only | `space f` is the one entry point; other pickers keep their whole query |
| Field filter syntax | `%name:text`, one word | One word keeps fzf atoms and negation working; no ambiguity with spaces |
| Keys | `space /`, `A-r` `A-c` `A-w` `A-f` | Helix's `space /`; `A-` keys are free in pickers; `A-w` is save only in the buffer picker |
| Version bump | Patch, untagged: the next patch at landing | New feature; a leading `>` `/` `:` `?` in a file query had no use users rely on |

## Files created / modified

Created:

- `crates/glyph/src/grep.rs` (the job: walk, searcher, sink, cancel,
  cap, unsaved documents).
- `crates/glyph-editor/src/picker/source.rs` (`SourceMode`, debounce,
  generation replace), `picker/prefix.rs`, `picker/filter.rs`.
- `crates/glyph-editor/tests/grep.rs`.

Modified:

- Root `Cargo.toml` (`[workspace.dependencies]`, version), `deny.toml`
  if needed, `crates/glyph/Cargo.toml`.
- `crates/glyph-editor/src/picker/` (`Grep` kind, columns with names,
  prefix switch, filters in `rank`), `request.rs` (`Request::Grep`,
  `Request::CancelGrep`), `editor.rs` (answers, freeze), `commands.rs`
  (`global_search`), `typed.rs` (`:grep`), `lib.rs`.
- `crates/glyph-config/src/default_keymap.toml` (`space /`).
- `crates/glyph-ui/src/picker.rs` (option tags in the title, frozen
  title), snapshots.
- `crates/glyph/src/app.rs` (dispatch, cancel), `walk.rs` (the walk
  shared with grep).
- `crates/glyph-bench` (grep over this repository and a generated tree).
- Docs: `docs/architecture/editing-model.md` (pickers: live sources,
  grep, prefixes, filters), `ui.md`, `concurrency.md` (grep job),
  `workspace.md` (dependencies and why), `testing.md`,
  `docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — Dependencies and the grep job

1. Add the crates; `make deny`; record in `workspace.md`.
2. `grep.rs`: parallel walk, matcher from options, sink to chunks,
   cancel on a newer generation, cap, unsaved ropes, binary skip;
   unit tests on a temp tree.

## Phase B — Live sources and the grep picker

1. `SourceMode`, debounce, replace by generation, `…`.
2. `PickerKind::Grep`, rows, options and their keys, errors, sort at
   the end, actions and preview, `A-f`, `global_search`, `:grep`.

## Phase C — Prefixes and field filters

1. Prefix switch in the file picker, `\` escape, `?` list, `:` line
   row with preview.
2. Column names, `%name:text` and `!%name:text` in `rank`, unknown
   column message.

## Phase D — Benches and docs

1. Benches; docs; changelog; version.

## Tests

- `glyph` binary `grep.rs`: literal with regex chars, regex, smart
  case, case sensitive, whole word; ignored and hidden files skipped as
  the file picker does; binary skipped; a modified open document
  searched from its rope (disk text not matched); the cap stopping the
  walk; a cancelled generation sending nothing more; long lines cut
  around the match; CRLF and a BOM file.
- `glyph-editor` unit: debounce and generation replace (old chunks
  dropped, rows kept until the first new chunk); prefix parsing and
  escape; filters with atoms, negation and unknown columns; sort at
  the end keeping the selection.
- `tests/grep.rs` through the built-in keymap: `space /` typing,
  one search per pause, `…`, rows and their order, `ret` landing and
  pushing a jump, `C-v`, marks opening several files, the preview
  range; `A-r` with an invalid pattern; `A-f` both ways; `space .`
  running the search again; `:grep foo`; history apart from files.
- `tests/picker.rs`: `>` / `/` / `:` / `?` switching and back, the rest
  of the query kept, `\>`; `%doc:` in the palette, `%path:` in files,
  `!%path:`.
- `glyph-ui` snapshots: grep rows with the match range, options in the
  title, frozen title, the capped status row.
- Cursor-model property test: random keys in the grep picker (answers
  given by the test) and prefixes, then cancel; the selection is the
  one before.

## Definition of done

- Every scope item works; `make ci` passes; `make deny` passes with the
  new crates.
- Docs updated: editing-model, ui, concurrency, workspace, testing;
  roadmap row with status.
- `CHANGELOG.md`: a `## [x.y.z] - YYYY-MM-DD (untagged)` section with
  Added entries for project grep, prefixes and field filters; the root
  `Cargo.toml` version raised one patch.
- Bench numbers (first rows and full search over this repository and a
  100 000-file generated tree) in Status.
- Incremental cache cleared after the last build.

## Open risks to watch during implementation

- Change 081 landed (0.4.0); this plan follows its Deviations
  (`Request::Preview` with generation and grammar, the preview cache of
  16 paths emptied on close, `Target::Mark`, `Place::Tab`). The preview
  parse cap is change 087's.
- `grep-regex` may pull a `regex-automata` / `regex-syntax` version
  other than the workspace's: name the duplicate in Deviations; if it
  is a ban in `deny.toml`, lift it in this change as the process says.
- Sorting at the end moves rows the user is reading; if it jumps in
  daily use, keep arrival order with a sort key (a later change).
- A search per pause on a huge tree may keep the workers busy; if the
  UI thread's frame time moves, lower the worker count for grep.
- `?` as a prefix hides files whose query starts with `?`; `\?` is the
  way, named in the docs.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `@` / `#` prefixes left to change 079 | In the prefix table, each switching only while its experiment (`exp_symbols`, `exp_symbols_workspace`) is on; the `?` list shows only the prefixes on | Change 079 landed (0.5.28) before this one; leaving them out would need a second change for two table rows |
| `C-q` to Locations deferred to change 080 | `C-q` sends the marked or shown grep rows to Locations | Change 080 landed (0.4.8) |
| `SourceMode` type | `Source` (`Static`, `Streamed`, `Live { debounce }`) with the search state in `picker::source::Live` | Shorter name, same three modes |
| Grep searches on the worker pool | `ignore`'s parallel walker on `min(available_parallelism, 8)` threads of its own, started from one blocking job | One walk per search with per-thread searchers, as ripgrep does; per-file worker jobs would queue behind each other and the pool's other work |
| `walk.rs` shares its walk with grep | `walk.rs` unchanged; `grep.rs` builds its parallel walker with the same filters (`standard_filters`, `git_global`, no links) | The file picker's walk is serial and sorted, grep's parallel; the shared part is four builder calls |
| Editor side in `picker/` and `editor.rs` | Created `crates/glyph-editor/src/grep.rs` (grep, go to line and prefix pickers) | Keeps `editor.rs` and `picker/` from growing by ~600 lines |
| Files over 64 MiB not named | Searched as a stream: the line is shown, the match not selected in the closed file (its char in the file is unknown) | Reading huge files whole into memory per search is costly; the row still goes to the line |
| `?` row `ret` types the prefix | `ret` switches to the prefix's picker, which keeps the prefix as if typed | Same result without editing the query of a picker about to be replaced |
| Benches over this repository and a generated tree in `glyph-bench` | `glyph-bench` `grep` benches the UI thread's share (a batch taken, the capped end sorted); the search itself is timed by `grep::timings::grep_timings` in the `glyph` binary (ignored, run by hand) | The grep job lives in the binary crate, which `glyph-bench` cannot link |
| Cursor-model property test with grep answers given by the test | `global_search` among its pickers and `A-r` `A-c` `A-w` `A-f` `>` `/` `?` among its keys, no answers | The selection invariants are checked on the rows each key leaves; answers are covered by `tests/grep.rs` |

## Status

Planned 2026-11-07. Amended 2026-11-13 after change 081 landed: live
replacement through `replace_on_next_chunk`, `Cell::hits`, `range` on
`Preview::File`, `Column::name` and per-cell filter scoring, `C-q` as
080's action. Implemented 2026-11-15, 0.5.30 (untagged).

`make ci` on 2026-11-15: 2400 of 2401 tests passed; the cursor-model
property test `commands::commands_keep_the_cursor_model` failed once on
its kept regression case (`select_regex` with `\n` panicking in
`regex-cursor`'s `Input::get_chunk_end`, subtract overflow), code this
change does not touch, and passed in 23 runs after. Open as a separate
fix.

Grep timings (`grep_timings`, test profile, unoptimized, best of 3, ms):

| Tree | Pattern | First batch | Whole search | Matches |
|---|---|---|---|---|
| This repository | `fn rank` | 7.9 | 7.9 | 30 |
| This repository | `value` | 8.1 | 11.9 | 864 |
| 100 000 generated files | `fn rank` | 54.0 | 410.3 | 1 000 |
| 100 000 generated files | `value` | 2.8 | 7.8 | 10 000 (capped) |

UI thread (`glyph-bench` `grep`, bench profile, median): a batch of 512
matches taken 0.77 ms; the capped search's last answer, sorting 10 000
rows, 8.9 ms.

| Deferred | Why | Where it would go |
|---|---|---|
| Replace across files | Needs a review list and multi-file edits | Later change |
| Matches grouped by file | Flat list first | Later change, if needed |
| Include / exclude globs | The file picker's filters cover the common case | Later change |
| Release-profile search timings | Disk space for a second release build | Next grep change |
