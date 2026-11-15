# Change 113 Implementation Plan — Git status in the explorer

The explorer shows nothing about git until a file is opened: its marks
(`●`, `●+`, error and warning counts, `explorer_marks` in
`crates/glyph-editor/src/explorer.rs`) come only from open documents,
and git state is read only for opened files (change
[112](112-git-explorer-symbols-core.md)). The maintainer asked for every
listed entry to show its git state, opened or not, as an icon (with
`icons = true`) or a letter (with `icons = false`), and for a directory
to show the strongest state of anything under it.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#status-picker) (the status
read), [ui.md](../../architecture/ui.md#picker) (explorer rows) and
[ui.md](../../architecture/ui.md#icons) (icons),
[editing-model.md](../../architecture/editing-model.md#explorer).

## Scope recap

In scope:

- While the explorer is open, Glyph reads `git status` of the
  repository holding the listed directory, in the background, and marks
  each row: a file by its own state, a directory by the strongest state
  of the files under it (deleted files included, so a directory whose
  file was removed still shows it).
- A new one-cell column after the name and the symlink target: the
  state's codicon with `icons = true`, its letter with `icons = false`,
  in the state's color; the name takes the same color.
- The deep search's rows (paths relative to the directory) get the same
  column.
- The marks follow the repository: re-read when the explorer opens, when
  it moves to a directory of another repository, after an explorer file
  operation, after a save, on focus gained and on a change in the git
  dir (the watcher also watches the explorer's repository while it is
  open).

Out of scope:

- Rows for deleted files (they are not on disk, so the listing has no
  row for them; the status picker lists them).
- Nested repositories and submodules below the listed directory, and a
  directory above any repository (e.g. `~/code`): no marks there.
- Ignored entries shown with `.`: no ignored mark.
- Staged versus unstaged in the explorer (the status picker shows both
  letters); stage/unstage keys in the explorer.
- Git state in the file picker or other pickers.
- A config key to turn the marks off.

## Sources of truth

- `crates/glyph-git/src/status.rs`: `status_args`, `StatusReader`,
  `StatusEntry { kind, index, worktree, path, old }`, `EntryKind`.
- `crates/glyph/src/git_status.rs`: the blocking job behind
  `Request::GitStatus` (repository discovery, `GIT_OPTIONAL_LOCKS=0`),
  reused as is.
- `crates/glyph-editor/src/git_status.rs`: the letter-to-color mapping
  of the status picker (`A`, `?` added; `M`, `R`, `T`, `C` changed; `D`,
  `U` deleted; `??` dim).
- `crates/glyph-editor/src/explorer.rs`: `EXPLORER_COLUMNS`,
  `entry_items`, `explorer_files` (deep search), `explorer_marks`,
  `Explorer { generation, listed, .. }`.
- `crates/glyph-ui/src/icons.rs` and `cell_text` in
  `crates/glyph-ui/src/picker.rs`: how a cell turns into an icon.
- `crates/glyph/src/git.rs` and [git.md](../../architecture/git.md#watcher):
  the refresh triggers and the watcher, which already watches the open
  git log's repository the same way.
- Nerd Fonts 3.5.1 `glyphnames.json`: the codepoints below; the bundled
  face holds the whole codicon block U+EA60–U+EC84
  ([render.md](../../architecture/render.md#fonts)).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Show it as | A one-cell column, icon or letter by `icons`, plus the name in the same color | Maintainer's choice; follows the `icons` rule every other mark uses; the color alone lets a change be spotted, the letter keeps it readable without icons |
| States and marks | `GitMark` with six states (table below); one mark per entry | One cell holds one mark; staged/unstaged stays in the status picker |
| A file's state | Conflicted → conflict; untracked → untracked; a `D` on either side → deleted; index `A` → added; `R` or `C` → renamed; otherwise changed | The question a row answers is "what happened to this file"; a staged new file that was edited again is still new (`AM` → added) |
| A directory's state | The strongest of the files under it: conflict > deleted > changed = renamed > added > untracked; renamed counts as changed | Maintainer's choice; the order puts what needs action first |
| Which repository | The one holding the listed directory (`git rev-parse` from it, as the status read does with a directory) | The explorer can be outside the focused document's repository |
| How it is read | A new `Request::ExplorerGitStatus { explorer, generation, dir }` on the same blocking job as `Request::GitStatus`; the answer goes to `Editor::explorer_git_status` | Own sequence, so an explorer read never replaces a pending status picker or `:git-add` read (one slot, newest wins) |
| Stale answers | Dropped unless the explorer `explorer` is still open and `generation` is its newest git read | Same rule as `ListDir` |
| When it is read | Explorer open; a move into a directory of another repository root (same root keeps the marks); after an explorer file operation; after a save; focus gained; a change in the repository's git dir | The triggers git state of opened files already uses; a work tree edit by another program is seen on focus gained, as for opened files |
| Watching | The watcher adds the explorer's repository while the explorer is open, dropped when it closes | Same mechanism as the open git log's repository; no new watches beyond the git dir |
| Rows before the answer | Listed at once without marks; the marks fill in when the answer comes, the selection and scroll kept | The listing never waits on git |
| Errors | No repository, a missing `git` or a failed read: no marks, logged at `debug`, no status-bar message | The explorer is not a git command; the status picker already reports these |
| Name color of a directory | The state's color replaces `explorer-dir` on the name; `▸` keeps `explorer-dir` | The arrow still says "directory" |
| Version | 0.5.31 → 0.5.32, patch, untagged | New backwards-compatible feature before 1.0 |

States (codepoints from `glyphnames.json` 3.5.1, checked in Phase A):

| State | `icons = true` | `icons = false` | Color |
|---|---|---|---|
| Changed (`M`, `T`) | `cod-diff_modified` U+EADE | `M` | `diff-changed` |
| Renamed (`R`, `C`) | `cod-diff_renamed` U+EAE0 | `R` | `diff-changed` |
| Added (index `A`) | `cod-diff_added` U+EADC | `A` | `diff-added` |
| Untracked (`?`) | `cod-diff_added` U+EADC | `?` | status text color (dim) |
| Deleted (`D`) | `cod-diff_removed` U+EADF | `D` | `diff-deleted` |
| Conflict (`U`, both changed) | `cod-warning` U+EA6C | `U` | `diff-deleted` |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/explorer_git.rs` (new) | `GitMark`, a file's mark from a `StatusEntry`, the strongest mark, `GitMarks` (root and the marks per path relative to it) with lookups for an entry name and for a deep search path |
| `crates/glyph-editor/src/picker/item.rs` | `CellStyle::Git(GitMark)` |
| `crates/glyph-editor/src/explorer.rs` | Seventh column; the git cell and name color in `entry_items` and `explorer_files`; `Explorer` keeps `GitMarks` and its git generation; asks on open, root change and after file operations; `explorer_git_status` fills the cells in place |
| `crates/glyph-editor/src/request.rs` | `Request::ExplorerGitStatus` |
| `crates/glyph-editor/src/lib.rs` | Module; the explorer's repository for the watcher; re-read after save and focus gained |
| `crates/glyph/src/git_status.rs` | Runs `Request::ExplorerGitStatus` on the status job, answers `explorer_git_status` |
| `crates/glyph/src/app.rs` | Routes the request; focus gained and save reach the explorer |
| `crates/glyph/src/git.rs` | Watches the explorer's repository while it is open; a git dir change re-reads it |
| `crates/glyph-ui/src/icons.rs` | `Icon::Git(GitMark)`: glyph and text per state |
| `crates/glyph-ui/src/picker.rs` | Color and `cell_text` swap for `CellStyle::Git` |
| `docs/architecture/ui.md` | Explorer rows (new column, name color), icons table row |
| `docs/architecture/editing-model.md` | Explorer marks, `CellStyle::Git` in the cells list |
| `docs/architecture/git.md` | Explorer status read, watcher and refresh entries |
| `Cargo.toml`, `Cargo.lock` | 0.5.32 |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Entry, row, status |

## Phases

## Phase A — Marks

`explorer_git.rs`: `GitMark`, the file rule, the strongest mark, the
lookups (an entry name takes the strongest mark of every path at or
under it; a file outside the root or a root outside the directory gives
none). Check the codepoints against `glyphnames.json` 3.5.1. Unit tests
only.

## Phase B — Read and answer

`Request::ExplorerGitStatus`, the job in `glyph`, `explorer_git_status`
with the generation rule, the cells filled in place (selection, scroll,
filter and marks kept), the triggers in the editor (open, root change,
file operation).

## Phase C — Draw

`CellStyle::Git`, `Icon::Git`, the column in `EXPLORER_COLUMNS`, the
name color, the deep search rows.

## Phase D — Refresh

Save, focus gained and the watcher for the explorer's repository; the
watch dropped when the explorer closes and the repository has no open
document or git log.

## Phase E — Docs and version

Architecture docs, changelog, version, roadmap, this plan's status.

## Tests

- `explorer_git`: each letter pair maps to its state (`.M`, `M.`, `MM`,
  `A.`, `AM`, `AD`, `.D`, `D.`, `R.`, `C.`, `??`, `UU`, `AA`, `DU`); the
  strongest of mixed states; a directory takes a deleted file under it;
  deep paths; a listed directory below the root (`crates/` of a repo)
  and paths outside it.
- Explorer: rows listed without marks gain them on the answer, selection
  and scroll kept; an answer for an older generation or a closed
  explorer is dropped; moving within the root asks nothing, moving to
  another root asks again and clears the old marks; an explorer file
  operation asks again; no repository gives no marks and no message.
- `glyph`: the job on a temporary repository with a modified, a staged
  new, an untracked and a deleted file returns the expected entries for
  a directory inside it.
- UI: an explorer row with each state draws its codicon with
  `icons = true` and its letter with `icons = false`, in the state's
  color, the name in the same color; columns keep their widths.
- Existing explorer, status picker and icon tests pass unchanged except
  for the added column.

## Definition of done

- Every listed file and directory in a repository shows its git state
  without being opened, as specified above, and the marks follow saves,
  focus, file operations and git dir changes.
- `make ci` passes; incremental cache cleared.
- Version 0.5.32; `## [0.5.32] - <date> (untagged)` on top of
  `CHANGELOG.md` with an **Added** entry.
- Architecture docs, roadmap row and this plan's status updated.

## Open risks to watch during implementation

- `git status --untracked-files=all` in a large repository takes a
  noticeable time; it runs off the UI thread and never blocks the
  listing, but frequent triggers could queue reads. At most one read is
  wanted per explorer: a newer one replaces a waiting one.
- An untracked directory with many files lists every file
  (`--untracked-files=all`); fine for the marks, watch the time in a
  build output directory that is not ignored.
- The status job is shared with the status picker; check the jobs do not
  wait on each other longer than today.
- Snapshot tests of the explorer change with the new column; a test in a
  temporary directory inside the workspace's own repository could pick
  up its git state.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `CellStyle::Git` for the git cell and the name | The git cell is `CellStyle::Git(GitMark)`; the name takes the existing `Changed`, `Added`, `Dim` or `Deleted` style (`GitMark::name_style`) | Same colors; a `Git` style on the name would swap its text for the icon in `cell_text` |
| `explorer_git_status` gets the read's `Result` | It gets `Option<(Repo, Status)>`; `glyph` logs no repository and errors at `debug` before handing it on | `glyph-editor` has no logger; the editor treats both the same (no marks) |
| "at most one read is wanted per explorer" (open risk) | The status jobs run one explorer read at a time, a newer one waiting in place of an older one | Keeps frequent triggers (saves, git dir changes) from queueing reads |
| The watcher returns whether a change was the git log's | `Git::watched` returns `Touched { log, explorer }`; `watch_log` and `watch_explorer` share one slot logic, a git dir unwatched only when no document, log or explorer keeps it | Two extra watchers of the same kind; the explorer's watch is synced after each round of requests |

## Status

Done in 0.5.32 (untagged).

| Deferred | Why | Where |
|---|---|---|
| Rows for deleted files | Not on disk, so not listed; the status picker lists them | A later explorer change |
| Nested repositories, submodules, a directory above any repository | One status read per explorer; several roots need one read each | A later explorer change |
| Ignored mark for entries shown with `.` | Needs `--ignored`, a slower read | A later explorer change |
| Staged/unstaged in the explorer, stage keys | One cell, one mark; the status picker does both | A later explorer change |
