# Change 234 Implementation Plan — Next / previous file in pickers

The maintainer asked for keys that move to the next file in the git
status picker, then whether they help elsewhere. Today `down` / `up`
stop on every row: in the git status and commit files trees that means
group headers and folders, whose preview is empty, so walking the
changes diff by diff takes two or three keys between files. In project
search a file with many matches takes a key per match to get past. This
change adds `A-J` / `A-K`: the next / previous file in the git status,
commit files, project search and Locations pickers.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) (picker keys,
hint row), [git.md](../../architecture/git.md) (status picker, commit
files) and [ui.md](../../architecture/ui.md) (tree rows), and on changes
[161](161-git-status-tree.md) (the change tree) and
[201](201-git-status-groups.md) (`A-j` / `A-k` groups).

## Scope recap

- In scope: `A-J` / `A-K` in four pickers:
  - git status and commit files (the change tree): the next / previous
    file row, skipping group headers, folders and context rows;
  - project search (grep) and Locations (references, `C-q` lists,
    Laravel routes): the first row of the next / previous file, a file
    being a run of rows with the same file.
- The hint row, `docs/keymap.md` and the architecture docs list the
  keys.
- Out of scope: "next folder" (discussed and declined: folders are
  reached to fold or stage, `A-h` from a file already selects its
  folder, and "next folder" is ambiguous between tree order and next
  sibling); the symbol outline, files, tabs, commands, jumps, marks,
  workspace symbols and the other pickers (one file per row, one
  document, or one file's rows scattered by recency or score); sorting
  Locations rows by file; a keymap command (picker keys are fixed, not
  bound).

## Sources of truth

- `Picker::key`, `step`, `skip_context`, `jump_group`
  (`crates/glyph-editor/src/picker/mod.rs`): the movement this copies,
  `jump_group` for wrapping and placing a row at the top.
- `ChangeTree::is_dir` (`git_tree.rs`): header and folder rows.
- `Target::Change`, `Target::Spot` and `Where` (`picker/item.rs`,
  `jump.rs`): a row's file.
- `glyph/src/grep.rs`: grep searches one file at a time and sends its
  matches together, so a file's rows are one run.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, not an experiment | The maintainer's answer. |
| Keys | `A-J` / `A-K`, fixed picker keys | Free in every picker; beside `A-j` / `A-k` (groups) as `A-H` / `A-L` sit beside `A-h` / `A-l`; same meaning in every picker that has them. `C-n` / `C-p` stay row by row: changing them would break what users rely on, and folders must stay reachable for fold and stage. |
| Pickers | Git status, commit files, project search, Locations | Rows of one file sit together there and several rows share a file (or are not files). Elsewhere each row is its own file, or one file's rows are scattered. |
| Commit files | Included | Same tree and diff previews as git status, so the same walk; found while planning, beyond the three pickers discussed. |
| Tree: what is a file | A row that is neither a header, a folder nor a context row | Exactly the rows with a diff preview; a file in both `Staged` and `Changes` has two rows and is visited twice, once per group, as `down` does. |
| Flat: what is the next file | The first row after the selected row's run whose file differs; backward, the first row of the run before the selected row's run | "Skip this file" forward, "back to the previous file's start" backward, so `A-J` then `A-K` returns to the start of where you were. |
| A row's file | `Spot`'s document's path, or its path when closed, resolved by the editor | One list can hold the same file as an open document in some rows and a closed path in others (a document closed while results stream); comparing `Where` alone would split one file in two. So the key returns `KeyResult::File(forward)` and `Editor` moves with the documents at hand. |
| Unsorted Locations | No reordering; a file whose rows are not together counts as several runs | A server's reference order and a `C-q` list's order are the user's; reordering is a behaviour change outside this step. Servers in use (rust-analyzer, others) already group references by file. |
| Wrapping | Wraps, as `down` and `A-j` | Same as every other picker move. |
| Scroll | Tree: keep the row in view as `down`. Flat: the run's first row at the top of the list as far as the list allows, as `A-j` | Walking a tree file by file should not jump the list each key; in grep, showing the file's matches below its first one is the point of the move. |
| With a query | Same rules over the rows shown | Grep's query is the pattern, so its rows stay in file order; in Locations a query ranks rows, and the key still skips the selected file's run. |
| No other file | Nothing moves, no message | As `A-j` with one group. |
| Hint row | `A-J/A-K file` in the four kinds, after the fold and group keys, before `A-p preview`; also on a group header's hint row | Every picker key is on the hint row; the header row lists the moves it allows. |
| Version | Next patch, untagged | A new, backwards compatible feature before 1.0; tagged only on request. |

## Files created / modified

- `crates/glyph-editor/src/picker/mod.rs`: `A-J` / `A-K` in `key`
  (`KeyResult::File(bool)` for flat kinds, the tree move in place),
  `step_file` for the tree, `jump_run(forward, same_file)` for flat
  rows; `PickerKind::files_step()` (which kinds have the keys).
- `crates/glyph-editor/src/picker/action.rs`: the hint row, a
  `FILE_KEYS` constant beside `GROUP_KEYS`, `group_hints`.
- `crates/glyph-editor/src/pickers.rs`: `KeyResult::File` handled by
  `Editor` with a row-file function over its documents.
- `crates/glyph-editor/src/picker/tests.rs`,
  `crates/glyph-editor/tests/main.rs` (or the picker test file the git
  status tests live in): tests below.
- `docs/architecture/editing-model.md` (keys table, kind table),
  `docs/architecture/git.md` (status picker and commit files keys and
  hint row), `docs/keymap.md` (pickers table), `CHANGELOG.md`,
  `Cargo.toml` / `Cargo.lock` (version), `docs/roadmap.md` (row).

## Phase A — Tree pickers

- `step_file(forward)`: from the selected row, the next / previous row,
  wrapping, that is not a header, folder or context row; none, nothing
  moves. Scroll as `step`.
- `A-J` / `A-K` in `key` for `GitStatus` and `CommitFiles`, after the
  fold keys.
- Unit tests in `picker/tests.rs`.

## Phase B — Flat pickers

- `jump_run(forward, same)`: runs of rows by `same(a, b)`; forward to
  the first row of the next run, backward to the first row of the run
  before the selected one, wrapping; the row at the top as
  `jump_group`.
- `key` returns `KeyResult::File(forward)` for `Grep` and `Locations`;
  `Editor` calls `jump_run` with rows' files resolved through its
  documents (`Where::Open` → the document's path, `Where::Closed` →
  `path`; a document without a path compares by id).
- Tests through `Editor` with grep and Locations rows, an open and a
  closed spot of one file included.

## Phase C — Hints, docs, version

- Hint row and group header hints; `action.rs` tests updated.
- Docs listed above, changelog **Added** entry, next patch.

## Tests

- Tree: from a header, `A-J` selects the first file below it; from the
  last file of `Staged`, the first file of `Changes`, skipping the
  header and folders; from the last file, wraps to the first; `A-K` the
  mirror; a folded folder's files are skipped (not shown); with a query,
  context rows skipped; a tree with no file row (only headers) does not
  move.
- Commit files: one case that `A-J` moves file to file.
- Flat: rows `a a a b c c`: from the second `a`, `A-J` selects `b`,
  again the first `c`, again wraps to the first `a`; from the second
  `c`, `A-K` selects `b`; from `b`, `A-K` selects the first `a`; one
  file only: no move; an open-document spot and a closed-path spot of
  one file count as one run; the selected row lands at the top as far
  as the list allows.
- Hints: each of the four kinds lists `A-J/A-K file`; the others do
  not; a group header's hint row lists it.
- `every_key_is_unique_in_its_kind_and_no_picker_key` stays green
  (`A-J` / `A-K` are no action's key).

## Definition of done

- `A-J` / `A-K` work as above in the four pickers and nowhere else.
- Tests above pass; `cargo nextest run -p glyph-editor` and `make lint`
  in the container; the full check left to `CI`.
- Docs updated: `editing-model.md`, `git.md`, `keymap.md`.
- Version: next patch in `Cargo.toml` (and `Cargo.lock`), a
  `## [x.y.z] - YYYY-MM-DD (untagged)` section in `CHANGELOG.md` with an
  **Added** entry.
- Roadmap row filled with the version; status below filled.

## Open risks to watch during implementation

- `A-J` arrives as `Char('J')` with `ALT`, or `Char('j')` with
  `ALT | SHIFT` on some terminals; check how `A-H` / `A-L` arrive and
  match the same way (the key's `fallback` included).
- Grep rows arrive while the search runs: a file's matches come in one
  batch, but if a batch ever splits a file the runs still join, since
  rows are appended in order. Check the batching in `glyph/src/grep.rs`
  keeps one file's rows together.
- The pinned group header in git status: the tree move must keep the
  selection out of the pinned slot as other moves do
  (`show_selected`).
- Locations from a server that does not group by file: runs split; if
  it shows up with a server in use, a follow-up change for grouping.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Tree unit tests in `picker/tests.rs` | In `tests/git_status.rs` and `tests/git_commit_files.rs`, beside the `A-j` / `A-k` tests | The status and commit files helpers (rows, selected target, pinned header) live there |
| An open and a closed spot of one file count as one run, covering a document closed while results stream | Covered for a file opened while grep results stream (closed rows first, open rows after); a spot of a document closed since keeps `Where::Open` with no path left and compares by id | Picker spots are not converted on close (only jumps and marks are), and the picker takes every key, so no document closes while it is open; converting them is outside this step |
| Tests in `glyph-editor` | Also `glyph-ui`'s group header hint test and frozen grep snapshot updated | They draw the hint row |
| `A-J/A-K file` after the fold and group keys | In grep after the option and freeze keys, before `A-p preview` | One place for every kind: last before the preview |

## Status

Implemented in 0.12.20 (untagged). `cargo nextest run -p glyph-editor
-p glyph-ui` and `make lint` pass in the container; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Next / previous folder | Little gain over `A-h` and the compact tree; meaning ambiguous | A change, if a need shows up in use |
| Grouping Locations rows by file | Changes the order users see; servers in use already group | A change, if a server's order splits files |
| Next / previous leaf symbol in the outline | Unclear meaning (skips parents with content) | Not planned |
