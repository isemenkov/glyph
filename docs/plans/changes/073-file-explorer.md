# Change 073 Implementation Plan — File explorer (experiment)

A directory browser drawn over the panes, next to the fuzzy file picker:
one column of the current directory under a path bar, `h` / `l` to go
up and in, `/` to filter the directory with fuzzy matching, `tab` to
search everything below it, `v` to show a preview beside the list, and
marks per row for git status, open and unsaved documents and
diagnostics. Read-only: file operations come in change
[074](074-file-operations.md). Experiment `explorer`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers)
(pickers, ranking, generations, keys), [ui.md](../../architecture/ui.md)
(compositor, `Picker` component, hit testing, theme),
[concurrency.md](../../architecture/concurrency.md) (workers, stale
answers), [files.md](../../architecture/files.md) (paths, reading),
[syntax.md](../../architecture/syntax.md) (highlighting),
[config.md](../../architecture/config.md#experimental-features) and
changes [037](037-fuzzy-picker.md) (picker, `LineInput`, `ignore` walk),
[081](081-picker-foundation.md) (cells and columns, preview job and
pane, hint row, picker mouse),
[043](043-experimental-features.md) (experiments) and
[056](056-git-backend.md) (git status, optional).

## Scope recap

In scope:

- **Commands** (no default key, as every experiment):
  `exp_explorer` opens the explorer in the directory of the focused
  document (the working directory for a document without a path), its
  row on that file; `exp_explorer_root` opens it in the project root
  (the root `file_picker` uses). Normal and select mode; in insert
  mode they do nothing, as the pickers. Palette and `:exp-explorer`,
  `:exp-explorer-root`.
- **Overlay**: the picker's box, place and background; at most one of
  prompt, picker and explorer is open (opening one closes the others,
  as prompt and picker do today). The recovery offer waits for it to
  close. Over the start dashboard it opens and takes keys first.
- **Layout**, top to bottom:
  - Path bar: the directory as segments split by ` › `, the home
    directory as `~`, the last segment bold; shortened from the left
    with `…` when too wide. Right side: `deep` in deep search, then
    `shown / total`.
  - Filter row, only while a filter is typed or kept: `/ ` and the
    query.
  - Rows as 081's `Item` cells, drawn by the picker's `row_text` and
    `picker::layout`, columns `[fill(Cut::Left) name, up_to(1) git,
    up_to(2) open, up_to(6) errors, up_to(6) warnings]`: directories
    first, then files, each group by name (natural order, `a2` before
    `a10`, case folded); directories with `▸ ` and a new `CellStyle::
    Dir` (`explorer-dir`); symlinks with ` → target` as a `Dim` cell;
    the selected row on `selection`; matched chars in `picker-match`.
  - Marks as those cells: git (`M`, `A`, `D`, `R`, `?`, `!` conflict,
    with 067's `Added` / `Changed` / `Deleted` styles when 067 has
    landed, else `Normal`), open (`●` open, `●+` modified,
    `Modified`), diagnostics (`E<n>` `W<n>`, 081's `Error` / `Warning`
    as the buffer picker's counts). On a directory each mark is rolled
    up from the files below it (any modified → `●+`, sums for counts).
  - Hint row: `ret open  h up  / filter  tab deep  v preview  ? keys`,
    drawn as 081's hint row (status text color, cut with `…`) and
    hidden with 081's `picker-hints = false`; `?` shows the full key
    list in the rows until the next key.
  - Empty directory: one dimmed row `empty`; unreadable: `cannot read
    <dir>: <error>` and `h` still goes up.
- **Preview**: 081's preview pane and job. `v` (and 081's `A-p`)
  toggles the same `preview_on` as the pickers, so one setting
  (`picker-preview`) serves both; the box splits as the picker's (list
  45 %, separator, preview 55 %, none under 80 cells). A file: 081's
  `Preview::File` / `Preview::Document` (open documents from their
  rope), its caps and messages (`binary file`, `file too large to
  preview`) and the parse cap change [087](087-preview-parse-cap-research.md)
  settles; the 16-path cache, generations and one job at a time stand
  in for the debounce. A directory: a new `Preview::Dir { path }`, its
  entries listed by `Request::ListDir` (no marks), shown as
  `PreviewBody::Plain` lines. `S-up` / `S-down`, `S-pageup` /
  `S-pagedown` scroll it as in pickers.
- **Navigation keys** (fixed, as the picker's; the keymap is not used
  while the explorer is open):

  | Keys | Does |
  |---|---|
  | `j` `down` `C-n`, `k` `up` `C-p` | Next / previous row, no wrap |
  | `g g` / `G`, `home` / `end` | First / last row |
  | `C-d` / `C-u`, `pagedown` / `pageup` | Half page / page down, up |
  | `l` `right` `ret` | Enter a directory; open a file (as the picker's `ret`) |
  | `C-v` / `C-s` | Open a file into a new view right of / below (as the picker) |
  | `h` `left` `backspace` | Up to the parent, row on the directory left; at `/` nothing |
  | `/` | Filter: keys edit the query as the picker's (`LineInput`); `ret` keeps the filter and goes back to row keys; `esc` clears it |
  | `tab` | Toggle deep search: the query ranks every file below the current directory (the `file_picker` walk rooted here), labels relative to it |
  | `v` | Toggle preview |
  | `.` | Toggle hidden and ignored entries (off at start: `.gitignore`, `.ignore`, git excludes and dot-files hidden, as `file_picker`) |
  | `~` / `-` / `_` | Go to home / the focused document's directory / the project root |
  | `?` | Show every key in the rows |
  | `q` `esc` `C-c` | Close (`esc` first clears a filter, then closes) |

  `l` on a filter row enters and clears the filter. In deep search
  `ret` on a file opens it; `h` leaves deep search.
- **Listing**: `Request::ListDir { explorer, generation, dir, hidden }`
  on a worker: one `read_dir`, `ignore` rules applied as the file
  picker's when `hidden` is off, `symlink_metadata` per entry (kind,
  size, link target). Streams in chunks of 512 into append-only
  `Items` as the picker's, so 100 000 entries never block the UI.
  Newer generations drop older answers. Deep search reuses
  `Request::ListFiles` with the explorer's id.
- **Ranking**: `picker::rank` with path bonuses on the entry names;
  fzf atoms, smart case, `RANK_CAP` as the picker.
- **Refresh**: the directory is listed again on open, on entering it,
  on `WindowEvent::Focused(true)` while open, after a save into it, and
  when the watcher of change [056](056-git-backend.md) (`watch.rs`)
  reports a change in it: one non-recursive watch on the shown
  directory while the explorer is open, moved on entering another,
  removed on close, debounced 100 ms. The selection stays on its name
  when still listed. Without 056 landed, or when the watch fails, the
  other triggers remain. The preview is read again when its file
  changes (`IN_CLOSE_WRITE` or `IN_MOVED_TO` on its name).
- **Marks sources**, each optional and read when the rows change:
  documents (`Editor::document_at`, modified flag), diagnostics per
  path (the LSP state), git status when change 056 has landed and the
  experiment `git` is on (otherwise no git column). A missing source
  gives no column, not an error.
- **Mouse**: as 081's picker mouse, `Hit::Explorer { row }` and 081's
  `Hit::PickerPreview` over the preview: click selects, double click
  as `ret`, wheel scrolls the list or the preview, click outside
  closes.
- **Remembered per session**: preview on / off, hidden on / off, the
  last directory per project root (`exp_explorer_root` opens there next
  time, row on the last file).
- **Docs**: `editing-model.md` (new `Explorer` section, keymap
  table note), `ui.md` (component, hit, theme keys), `config.md`
  (experiment table), `concurrency.md` (the two requests),
  `CHANGELOG.md`.

Out of scope:

- Every change on disk (create, rename, move, copy, delete, marks for
  batches): change [074](074-file-operations.md).
- Image, PDF or archive previews; file sizes and dates as columns;
  sorting options.
- Watching more than the shown directory (deep search results, the
  previewed directory's subdirectories).
- Configurable explorer keys; a side panel tree.
- A default key; `space e` / `space E` are free and proposed for
  promotion.

## Sources of truth

- yazi (keys, `h` / `l` model, hidden toggle) and Emacs `find-file`
  (path bar) for behaviour, no code copied.
- `crates/glyph-editor/src/picker/` (`Items`, cells, `rank`, preview, generations), `pickers.rs`,
  `line.rs` (`LineInput`), `editor.rs` (`picker_key`, overlay rules),
  `crates/glyph/src/walk.rs` (the `ignore` walk),
  `crates/glyph-ui/src/picker.rs`, `hit.rs`, `theme.rs`.
- `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | `explorer`, commands `exp_explorer`, `exp_explorer_root`; kept if the maintainer reaches for it over `file_picker` for browsing in daily use for a few weeks and the single column is not missed as three | New way to move around files; layout and keys need daily use to judge |
| Columns | One column, preview on demand | Maintainer's choice over yazi's three panels; the list keeps its width |
| Overlay, not a pane | Same box and rules as the picker | No pane layout change; the explorer is transient like the picker |
| Own key layer | Fixed keys while open, keymap unused, as the picker | No global binding changes; letters are free for commands here |
| Filtering | Only after `/` | Bare letters become commands (navigation here, file operations in 074); typing to filter at once would need modifier keys for every command |
| `p` is not preview | `v` toggles preview | `p` is paste in 074 |
| Separate state, shared parts | New `explorer` module; reuses `Items`, `rank`, `LineInput`, the walk, the picker's box | One ranking and line-edit implementation; the explorer differs in state (directory, preview, modes) enough not to be a picker kind |
| Deep search | Rides `Request::ListFiles` rooted at the current directory | Same walk and rules as `file_picker`, no second walker |
| Git marks | Only with 056 landed and `git` on | The explorer must not depend on another experiment |
| Refresh | Events plus one inotify watch on the shown directory, through 056's watcher | Files made by a build, a terminal or another tool appear while the user looks at the list, as in file managers; one watch, no thread and no new crate (`rustix` inotify on the `smol` reactor), so the transient overlay costs nothing when closed |
| Preview | 081's pane, job, caps and cache; `v` and `A-p` share `preview_on` | One preview implementation; the parse cap is change 087's; a second cap would make the same file preview differently in the two places |
| `tab` | Deep search, not 081's mark | The explorer has its own key layer and no marks until 074; 074 decides its mark key against 081's `tab` |
| Rows | 081's cells and `row_text` | The picker's column drawing, cut and match colors without a second renderer |
| Version bump | Patch, untagged; the next patch at landing | New feature, off by default |

## Files created / modified

Created:

- `docs/plans/changes/073-file-explorer.md` (this file)
- `crates/glyph-editor/src/explorer.rs` (state, keys, rows, marks)
- `crates/glyph-ui/src/explorer.rs` (component, reusing the picker's
  `geometry`, `row_text` and preview drawing, made `pub(crate)`)
- `crates/glyph/src/list_dir.rs` (directory listing)
- `crates/glyph-editor/tests/explorer.rs`

Modified:

- `crates/glyph-config/src/experimental.rs` (`explorer`), `theme.rs`
  (new keys with fallbacks)
- `crates/glyph-editor/src/lib.rs`, `editor.rs`, `commands.rs`,
  `request.rs`, `picker/item.rs` (`CellStyle::Dir`), `picker/preview.rs`
  (`Preview::Dir`), `pickers.rs` (preview shared with the explorer),
  `session.rs`
- `crates/glyph-ui/src/lib.rs`, `compositor.rs`, `hit.rs`
- `crates/glyph/src/app.rs`, `walk.rs`, `mouse.rs`, `watch.rs` (the
  explorer's directory and preview watch)
- `crates/glyph-ui/tests/scene.rs` (snapshots)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `config.md`,
  `concurrency.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — State

1. `Explorer { id, dir, items, listing, filter: Option<LineInput>,
   deep, ranked, selected, scroll, preview, hidden, mode, generation }`;
   `Mode::Rows | Filter`; natural sort; the key table above as a pure
   `key(press) -> Action`.
2. Overlay rules in `Editor`: one of prompt, picker, explorer.
3. Commands, experiment entry, `Request::ListDir`.

## Phase B — Listing and ranking

1. `list_dir` worker, chunks, `ignore` rules, symlinks, errors as rows.
2. Ranking through `picker::rank`; deep search through `ListFiles`.
3. Refresh events and the directory watch; selection kept by name.

## Phase C — Component

1. Path bar, filter row, rows, marks columns, hint row, `?` list.
2. Hit testing and mouse.
3. Theme keys with fallbacks; snapshots.

## Phase D — Preview and marks

1. The explorer's selection feeding 081's preview (`Preview::File`,
   `Preview::Document`, the new `Preview::Dir`); `v` / `A-p`.
2. Marks from documents, diagnostics, git (when present), roll-up.
3. Session memory (preview, hidden, last directory per root).

## Phase E — Docs

1. Docs, changelog, version, roadmap row, plan status.

## Tests

- State: every key of the table; `h` at `/`; `l` on a file opens it and
  closes; filter `esc` then `esc`; deep toggle; `~` `-` `_`; natural
  sort (`a2 < a10`, case folded, directories first).
- Listing: temporary tree with hidden, ignored, symlinked (dangling
  too) and unreadable entries; `.` toggle; 100 000 entries stream in
  chunks; a stale generation dropped; selection kept across a refresh;
  a file created, renamed and removed by another process appears and
  goes within the debounce; entering a directory moves the watch,
  closing removes it; a failed watch still refreshes on focus.
- Ranking: filter matches names only; deep labels relative to the
  directory.
- Preview: an open document's unsaved text, a closed file asked once
  and kept, a directory's entries, `v` and `A-p` toggling the shared
  setting, an older answer dropped.
- Marks: open and modified documents, diagnostics roll-up, no git
  column without the `git` experiment.
- Overlay: opening closes prompt / picker; recovery offer waits; over
  the dashboard.
- Experiment off: commands refused with `ExperimentOff`, absent from the
  palette.
- UI snapshots: browse, filter, deep, preview, empty, error, narrow
  box (path bar shortened).
- `make ci`.

## Definition of done

- With `[experimental] explorer = true`, `exp_explorer` and
  `exp_explorer_root` browse and open files as above; off, nothing
  changes.
- Version bumped one patch, `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "**Experimental:** with `[experimental]
  explorer = true`, `exp_explorer` and `exp_explorer_root` open a file
  explorer over the panes: one directory at a time, `/` to filter,
  `tab` to search below it, `v` to preview, marks for open files,
  diagnostics and git status."
- Experiment row in `config.md`, docs updated, roadmap row and plan
  status filled, `make ci` passes.

## Open risks to watch during implementation

- Picker coupling: 081 made `Items`, `rank`, cells and the preview
  public pieces; the explorer must use them without becoming a picker
  kind and without changing picker behaviour.
- Network or slow mounts: `read_dir` and `symlink_metadata` stay on the
  worker; the UI never stats.
- Diagnostics roll-up over a deep tree on every row change: compute per
  listing from a path-prefix map, not per row per frame.
- Preview parse time on large files: change 087's measurements and
  choice apply here too.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `:exp-explorer`, `:exp-explorer-root` | `:exp_explorer`, `:exp_explorer_root` | Registered commands run from `:` under their own name; no dashed aliases exist for any command |
| Directory watch through 056's `watch.rs`; git column and marks | Not built: refresh on open, entering, `.`, window focus and saves into the directory; no git column | Change 056 has not landed and there is no `watch.rs`; the plan's fallback applies. Both go to 056's follow-up |
| Directory preview listed by `Request::ListDir` | `Request::PreviewDir`, run as `PreviewWork::List` in the preview's `Latest<PreviewJob>` and kept in the preview cache as `PreviewFile::Listing` (at most 1000 names) | One preview job at a time with the file previews, the same stop and generations, no second answer path |
| Path bar's last segment bold | Last segment in the text color, earlier ones dimmed | The renderer's text runs have colors only, no weight |
| Count `shown / total` | `<matched>/<total>`, `deep · ` before it | Same form as the picker's count |
| Columns `[name, git, open, errors, warnings]`, `▸ ` and ` → target` inside the name | `[▸, name, → target, open, errors, warnings]` | The icon and link as their own cells keep the name cell the only matched one, so ranking scores the name alone |
| Session memory through `session.rs` | In memory for the run (`ExplorerState`) | "Remembered per session" read as per run, like `A-p`; nothing is written to the session file |
| Separate `glyph-ui/src/explorer.rs` component | Drawn by the `Picker` component (a `Shown` of picker or explorer) | The box, geometry, rows, preview and hint row are the picker's; a second component would copy them or make every helper `pub(crate)` across files |
| Experiment `about` not written in the plan | "A file explorer over the panes: one directory at a time, filter, deep search, preview." | Process asks for the one-line description; taken from the scope recap |
| 100 000 entries streamed while read | Read and sorted, then handed over in chunks of 512 | Directories-first natural order needs every entry before the first row |

## Status

Planned 2026-11-07. Amended 2026-11-13 for change 081: rows as cells
drawn by the picker's code, 081's preview (pane, job, cache, `A-p`,
`picker-preview`; own 256 KiB cap and debounce dropped), hint row and
mouse; `tab` stays deep search. Landed 2026-11-13 as 0.4.5
(untagged); `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| File operations | Separate risk, own review | Change [074](074-file-operations.md) |
| Image / archive preview | Not asked for | Later change if asked |
| Configurable explorer keys, `[explorer]` config table | Experiment first | Promotion change |
| Default keys `space e` / `space E` | Experiments bind no key | Promotion change |
| Directory watch, git column and marks | Change 056 not landed | A change after 056 |
| Side panel tree | Docks were not there | A panel on change [080](080-panels.md)'s left dock |
