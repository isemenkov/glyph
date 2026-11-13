# Change 074 Implementation Plan — File operations (experiment)

Create, rename, move, copy and delete files and directories from the
file explorer of change [073](073-file-explorer.md) and from `:`
commands on the focused document. Rename and create edit the row in
place, with no border and no text buffer; delete moves to the trash
after a yes / no question; copy and move mark rows, then paste into
another directory. Open documents follow their files, and language
servers are told (and may update imports) through the LSP file
operation messages. Same experiment as 073: `explorer`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on change [073](073-file-explorer.md),
[files.md](../../architecture/files.md) (paths, saving, stamps, changes
on disk, crash recovery, sessions),
[editing-model.md](../../architecture/editing-model.md) (prompt,
`:` commands, jumps and marks, navigation and workspace edits),
[lsp.md](../../architecture/lsp.md) (client, workspace edits),
[concurrency.md](../../architecture/concurrency.md),
[config.md](../../architecture/config.md#experimental-features).

## Scope recap

In scope:

- **Explorer keys** (added to 073's table; rows mode only):

  | Keys | Does |
  |---|---|
  | `a` | Create: an empty row under the selection, dimmed `+ `, caret in it |
  | `r` | Rename the selected entry: its name becomes editable in the row, caret before the extension (`.` not at the start) |
  | `R` | Rename with the caret at the end |
  | `space` | Mark / unmark the selected row, then next row: 081's marks on the explorer's items (`●` in `picker-match` in the two mark cells, `<n> marked ·` before the count), so marks stay through filter changes |
  | `A-a` | Mark every row shown, or unmark them all (081's key) |
  | `y` / `x` | Take the marked rows (else the selected one) to copy / to move; the path bar shows `<n> to copy` / `<n> to move` |
  | `p` | Paste the taken entries into the current directory |
  | `d` | Delete the marked rows (else the selected one) to the trash, after a question |
  | `esc` | Order: leave a row edit; clear a filter; clear taken entries and marks; close |

- **Row edit** (`Mode::Edit`): `LineInput` in the row, the picker's
  line-editing keys; `ret` applies, `esc` cancels, the row as before.
  While typing the name is checked against the listed entries and
  rules; a bad name shows the row in `explorer-error` and the reason
  in the status bar, and `ret` is refused:
  - empty, `.`, `..`, a NUL, a component over 255 bytes;
  - an existing entry (`<name> already exists`).
  A name ending in `/` creates a directory. A `/` inside the name
  creates or moves into subdirectories of the current directory,
  missing ones made. After success the selection is on the result.
- **Paste**: into the current directory, in order. A name that is
  taken: with one taken entry, a row edit opens with the suggestion
  `<stem> (1)<ext>` (the next free number); with several, each taken
  name gets the next free suffix and the message says so (`copied 3,
  lib.rs as lib (1).rs`). Nothing is overwritten, ever. Refused: a
  directory into itself or below itself; a move into the directory it
  is in (no-op, said as such).
- **Delete**: the question takes the hint row: `trash 2 items:
  editor.rs, keymap.rs?  y / n` (names cut with `…` past the width;
  `and <n> more`). It adds `editor.rs has unsaved changes` when an open
  document under the paths is modified. `y` trashes, any other key
  cancels.
- **`:` commands** on the focused document's file (palette and `:`;
  no default key, no aliases):
  - `exp_explorer_move <path>`: move / rename the file; a path to an
    existing directory moves into it keeping the name; missing parent
    directories are made.
  - `exp_explorer_copy <path>`: copy the file (its saved state on
    disk; an unsaved document says `saving first is needed to copy
    the changes` and copies the disk file).
  - `exp_explorer_delete`: the same question in the minibuffer, then
    trash; the document stays open as deleted on disk.
  - `exp_explorer_new <path>`: create an empty file, or a directory
    for a path ending in `/`, and open the file.
  Relative paths resolve as `:open` and `:write` do (against the
  working directory). Run from the palette, move and copy open the
  `:` line holding `<name> ` and the document's path relative to the
  working directory, caret at the end, so the path is edited, not
  retyped. A document without a path: `no file name`.
- **The operation engine** (binary, worker): `Request::FileOp { op,
  ops }` with `Op::Create { path, dir } | Rename { from, to } | Copy
  { from, to } | Move { from, to } | Trash { paths } | Remove { paths
  }`; one batch at a time, answered with `Editor::file_ops_done(op,
  outcome)` listing what was done and the first error. Rules:
  - Never overwrite: `create_new` for files, `mkdir` for directories,
    `renameat2(RENAME_NOREPLACE)` for rename and move.
  - Move across filesystems (`EXDEV`): copy, then remove the source
    only after the copy fully succeeded; a failed copy removes what it
    made and leaves the source.
  - Copy: recursive for directories; symlinks copied as links, never
    followed; permissions kept; special files (sockets, devices)
    skipped and named in the message.
  - A batch stops at the first error; the message says what was done
    and the error: `moved 2 of 3; cannot move target/: permission
    denied`.
  - Refused while a save of a document under a source path runs:
    `editor.rs is being saved`.
- **Trash**: the FreeDesktop Trash specification 1.0 through the
  `trash` crate (5.2.9, `default-features = false`, features
  `freedesktop` and `chrono`), called from `crates/glyph/src/trash.rs`
  on the operation worker, one entry at a time so a batch outcome is
  exact. The crate picks the home trash (`$XDG_DATA_HOME/Trash`) or the
  mount's `$topdir/.Trash/$uid` / `.Trash-$uid`, writes the
  `.trashinfo` (local-time `DeletionDate`, percent-encoded `Path`) and
  moves the entry in; Glyph checks before the call that the entry is
  not a mount point and that a symlink is trashed as the link. When the
  crate reports that no trash can take an entry (e.g. a read-only
  `$topdir`): `cannot trash <name>: <reason>; delete it for good?  y /
  n`, and `y` sends `Remove`. The crate never deletes for good on its
  own (checked in Phase A against its source; if it does, the wrapper
  refuses that path instead).
- **Open documents follow**, on the UI thread when an answer arrives:
  - Rename / move: every document at `from` or below it gets the new
    path (`Editor::set_path`: language, server close and reopen under
    the new URI, spots), and its jumps and marks follow; the `Disk`
    stamp entry moves to the new path (a cross-device move takes the
    new file's stamp); the recovery file is rewritten with the new
    path; unsaved text stays unsaved and saves to the new path. The
    session stores the new path on its next write.
  - Trash / remove: documents at or below the paths become deleted on
    disk as in [changes on disk](../../architecture/files.md#changes-on-disk):
    they read modified, the next save creates the file again.
  - Copy, create: no document changes; `exp_explorer_new` opens the
    new file.
- **Language servers** (`glyph-lsp`): the client announces
  `workspace.fileOperations` with `willRename`, `didRename`,
  `didCreate`, `didDelete`; per server the registered filters
  (`FileOperationRegistrationOptions`: scheme, glob, `matches`
  file / folder, `ignoreCase`) decide which paths it hears about.
  - Before a rename or move: `workspace/willRenameFiles` to each
    matching server, waited for at most 1 s each; the returned
    `WorkspaceEdit` goes through the existing workspace edit path
    (change [051](051-lsp-navigation.md)) before the move, the move
    goes ahead without it on a timeout or error (logged). Message:
    `renamed editor.rs to editor_state.rs, 3 files updated`.
  - After success: `workspace/didRenameFiles`, `didCreateFiles`,
    `didDeleteFiles` (trash counts as delete) to matching servers.
- **Explorer refresh**: the directories touched are listed again;
  marks and the taken entries cleared after a paste; selection on the
  result.
- **Docs**: `files.md` (new `File operations` and `Trash` sections),
  `editing-model.md` (explorer keys, `:` commands), `lsp.md` (file
  operations), `concurrency.md` (the request), `workspace.md`
  (`globset`, `trash`, the `rustix` feature), `CHANGELOG.md`.

Out of scope:

- Undo of file operations (restoring from the trash included).
- Permanent delete as a key of its own (only as the fallback above).
- Changing permissions, owners, symlink creation, archives.
- Progress display for long copies beyond the final message.
- `willCreateFiles` / `willDeleteFiles` (servers rarely use them;
  rename is where imports break).

## Sources of truth

- [FreeDesktop Trash specification 1.0](https://specifications.freedesktop.org/trash-spec/1.0/);
  the `trash` crate 5.2.9 source (`src/freedesktop.rs`), read in
  Phase A before it is relied on.
- LSP 3.17: `workspace.fileOperations` client capability, server
  `FileOperationRegistrationOptions`, `workspace/willRenameFiles`,
  `didRenameFiles`, `didCreateFiles`, `didDeleteFiles`.
- `renameat2(2)` (`RENAME_NOREPLACE`), `rustix::fs::renameat_with`.
- `crates/glyph/src/disk.rs`, `file.rs`, `recovery.rs`, `session.rs`;
  `crates/glyph-editor/src/editor.rs` (`set_path`, `pick_language`),
  `jump.rs`, `typed.rs`, `workspace_edit.rs`; `crates/glyph-lsp/src/protocol.rs`, `client.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Marks | 081's item marks and drawing, marked with `space` (not `tab`, the explorer's deep search) and `A-a` | One marks model and look across pickers and the explorer; `space` is free in the explorer's own key layer |
| Experiment | Same as 073, `explorer`; `:` commands `exp_explorer_move`, `exp_explorer_copy`, `exp_explorer_delete`, `exp_explorer_new`; kept with 073, if renames and moves from Glyph replace the terminal for the maintainer without a lost file or broken buffer | File operations belong to the explorer's trial; one switch |
| Editing style | In-row edit with `LineInput`, no buffer, no border | Maintainer's choice over an editable listing (oil.nvim style) |
| Filtering vs commands | Bare letters are commands, `/` filters (073) | No modifier keys for every operation |
| Never overwrite | `create_new`, `mkdir`, `RENAME_NOREPLACE`, suffix on paste | A file manager inside an editor must not lose files silently; checking first and then renaming leaves a race |
| `renameat2` | `rustix`'s `fs` feature (already a dependency; on since 056's watcher if that landed first) | Std has no no-replace rename; no new crate |
| Delete | Trash by default, permanent only as a confirmed fallback | Recoverable mistakes; matches desktop file managers |
| Trash implementation | `trash` 5.2.9 (MIT), `default-features = false`, `freedesktop` + `chrono`; new to the tree: `trash`, `chrono`, `iana-time-zone`, `urlencoding` (`libc`, `log`, `once_cell`, `scopeguard` already locked) | Std cannot write the spec's local-time `DeletionDate` (no time zone), and the spec's `$topdir` rules need mount-point lookup that a hand-written version would get wrong in edge cases; this is data-safety code where a widely used implementation (yazi among its users) beats a new one. 5.2.9 rather than 5.3.0: published 2026-09-13, 5.3.0 is two days old. Own std implementation rejected for the UTC date and the untested edge cases |
| `:` commands gated | `:` commands named `exp_…` are gated like registry ones (`ExperimentOff`, hidden from completion and palette) | Today only registry commands are gated; these are the first experimental `:` commands |
| `:` names | `exp_explorer_<action>`, underscores | The experiment naming rule; dashes would make a second spelling |
| Prefilled path | Palette opens `:` with the current path | Move and copy are edits of a path; retyping it is slow and error-prone |
| Open documents | Follow renames and moves; deleted ones stay open as deleted on disk | No buffer points at a missing path silently; no unsaved text is lost |
| LSP | `willRenameFiles` before, `did*` after, 1 s wait per server | Servers like rust-analyzer fix `mod` paths and imports on rename; without it a move breaks the build |
| Glob filters | `globset` 0.4 (already in the lock through `ignore`, 0.4.21), new direct dependency of `glyph-lsp` | LSP globs need `**`, `{a,b}`, `[!x]`; a hand-written matcher is a new risk for no gain |
| Two changes, 073 then 074 | Browser first, operations second | The code that can lose files gets a review of its own; 073 is useful alone |
| Batches | Sequential, stop at the first error | A partial outcome is said exactly; no half-known state |
| Version bump | Patch, untagged; the next patch at landing | New feature, off by default, inside an existing experiment |

## Files created / modified

Created:

- `docs/plans/changes/074-file-operations.md` (this file)
- `crates/glyph-editor/src/file_ops.rs` (pure: name rules, suffixes,
  path rewriting for documents, jumps and marks)
- `crates/glyph/src/file_op.rs` (engine), `crates/glyph/src/trash.rs`
- `crates/glyph-editor/tests/file_ops.rs`, `crates/glyph/tests/file_op.rs`

Modified:

- `Cargo.toml` (`globset`, `trash`, `rustix` `fs` feature, version),
  `Cargo.lock`, `crates/glyph-lsp/Cargo.toml`, `crates/glyph/Cargo.toml`
- `crates/glyph-editor/src/explorer.rs`, `editor.rs`, `typed.rs`,
  `commands.rs`, `request.rs`, `jump.rs`, `prompt.rs`
- `crates/glyph-ui/src/explorer.rs`, `theme.rs`
- `crates/glyph/src/app.rs`, `disk.rs`, `recovery.rs`, `lsp.rs`
- `crates/glyph-lsp/src/protocol.rs`, `client.rs`
- `docs/architecture/files.md`, `editing-model.md`, `lsp.md`,
  `concurrency.md`, `workspace.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Engine and trash

1. `Op`, `FileOp` request, worker, no-replace rules, cross-device move,
   recursive copy, batch outcome.
2. Read the `trash` 5.2.9 source (`freedesktop.rs`): no permanent
   delete inside, symlinks trashed as links, errors per entry; record
   findings under Deviations if any differ. Then `trash.rs`: the
   wrapper, the mount-point and symlink checks, the fallback question.
   `make deny` passes with the new crates.

## Phase B — Documents follow

1. `file_ops::rewrite(path, from, to)`; `Editor::files_moved`,
   `files_removed`; jumps and marks; `Disk` stamps; recovery rewrite.
2. Refusal while a save runs.

## Phase C — Explorer

1. `Mode::Edit`, `a` / `r` / `R`, live checks, `space` marks, `y` / `x`
   / `p`, `d` with the question, `esc` order.
2. Component: `+` row, edit caret, marks gutter, taken count, error
   colors; snapshots.

## Phase D — `:` commands

1. Gating for `exp_` `:` commands; the four commands; palette prefill.

## Phase E — Language servers

1. Capabilities, registration filters with `globset`, `willRenameFiles`
   with timeout and workspace edit, `did*` notifications.

## Phase F — Docs

1. Docs, dependency notes in `workspace.md`, changelog, version,
   roadmap row, plan status.

## Tests

- Engine (temporary directories): create file / directory / nested;
  rename; rename onto an existing name refused (`RENAME_NOREPLACE`
  race: target created between check and rename); copy file, directory
  tree, symlink kept as link, dangling link, special file skipped;
  move within and across filesystems (a tmpfs mount in the dev
  container, or a forced `EXDEV` path); copy into itself refused;
  batch stops at the first error with the right count.
- Trash (with `XDG_DATA_HOME` pointed into a temporary directory):
  entry and `.trashinfo` present with the local-time date and the
  percent-encoded path; two entries with the same name both kept;
  symlink trashed as the link, its target untouched; a mount point
  refused; an entry no trash takes gives the fallback question and
  `n` leaves it in place.
- Documents: renamed open file keeps text, undo, selections, gets the
  new language; directory move rewrites every document below; modified
  document moved stays modified and saves to the new path; trashed
  document reads deleted on disk and saving recreates it; jumps and
  marks follow; refused during a save.
- Explorer: each key; live validation messages; `ret` refused on a bad
  name; paste with one conflict opens the suggestion, with several
  suffixes them; `esc` order.
- `:` commands: each one, relative paths, directory target, missing
  parents, no path, experiment off refused and hidden, palette prefill.
- LSP: capability JSON; filter matching (`**`, `{}`, folder vs file,
  ignore case); `willRenameFiles` edit applied before the move; timeout
  moves without it; `did*` sent only to matching servers; the fake
  server of the LSP tests renames a module and the edit lands.
- `make ci`.

## Definition of done

- With `[experimental] explorer = true`, every operation above works
  from the explorer and the `:` commands, nothing is overwritten,
  delete goes to the trash, open documents and servers follow; off,
  nothing changes.
- `globset` and `trash` recorded in `docs/architecture/workspace.md`
  with why; `cargo deny` passes.
- Version bumped one patch, `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "**Experimental:** with `[experimental]
  explorer = true`, the file explorer creates, renames, copies, moves
  and trashes files and directories, `exp_explorer_move`,
  `exp_explorer_copy`, `exp_explorer_delete` and `exp_explorer_new` do
  the same for the focused file, open buffers follow their files and
  language servers are told about renames."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Data loss paths: every remove of a source happens only after its
  copy is confirmed complete; review this code alone.
- `RENAME_NOREPLACE` on filesystems that lack it (`EINVAL` on some
  FUSE / network mounts): fall back to `link` + `unlink` for files,
  refuse directories with a clear message, never to plain `rename`.
- A `willRenameFiles` edit touching the file being moved: apply edits
  first, then move, so the edit lands at the old path as the spec
  intends.
- Recovery files and sessions written mid-operation with the old path:
  rewrite under the same lock the recovery writer takes.
- Large copies block the one operation slot; the UI stays responsive
  but a second operation waits with `another file operation is
  running`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `trash` features `freedesktop` and `chrono` | `chrono` only | The crate has no `freedesktop` feature; its FreeDesktop backend is built on Linux always |
| "The crate never deletes for good on its own" | It does once: when a per-volume trash refuses (permission denied) it copies the entry into the home trash on another file system and removes the source; a link is copied as its target's data then. `trash.rs` treats a directory holding special files on another device than the home trash as taken by no trash (the copy would hang on a pipe or fail on a socket) | Read in Phase A; the data reaches the trash first, so no loss, but special files cannot follow |
| `Op::Trash { paths }`, `Remove { paths }` | `FileOp::Trash { path }`, `Remove { path }`, one entry each | A batch counts entries, so the outcome stays exact per entry |
| Outcome "listing what was done and the first error" | `FileOpsOutcome { done, skipped, failed }`, plus `Request::ResolveFileOps` before the servers are asked | A `:` target that is an existing directory takes the source's name inside it; that needs a stat, done on a worker, before `willRenameFiles` can name the new path |
| `Mode::Edit` | `ExplorerMode::Edit` | `Mode` is the editor's modal mode; the explorer's modes are `ExplorerMode` |
| Marks as 081's item marks | The explorer's own marks keyed by path, drawn with 081's mark cells and count | 081 marks item indices, which a listing again replaces; paths survive filters and listings as the plan asks |
| Taken count in the path bar | In the path bar's count, `<n> to copy · <n> marked · shown/total` | The count sits on the path bar row's right side |
| New theme key `explorer-error` only in `glyph-ui` | Also in `glyph-config` (`Colors`, `UserColors`, the bundled theme) and `config.md` | A theme key users can set lives in the config like `explorer-dir` |
| Files: `crates/glyph-ui/src/explorer.rs`, `crates/glyph/tests/file_op.rs`, `crates/glyph-editor/src/jump.rs`, `commands.rs`, `disk.rs` changes | Drawing in `crates/glyph-ui/src/picker.rs` (no explorer component file exists), engine tests in `file_op.rs` and `trash.rs` (the binary has no `tests/` dir), the LSP filters in a new `crates/glyph-lsp/src/file_ops.rs`, `jump.rs` and `commands.rs` unchanged (spots are rewritten from `file_ops.rs`); `disk.rs` gets `saving` and `set_stamp` | Where the code lives |
| `a`, `r`, `p` in a deep search | Refused with `leave the deep search first` | The plan names no target directory for them there |
| Palette prefill test | Covered by `typed_prefill` through `Run::Typed`; no palette test | The palette's ranking needs the worker answer; the other `:` command paths are tested |
| Messages for a single move | `moved <name> to <path>` / `renamed <a> to <b>` (rename within the directory) | The plan's example shows the rename form |

## Status

Planned 2026-11-07. Amended 2026-11-13 for change 081: marks are 081's
(drawing, count, `A-a`), marked with `space`. Implemented 2026-11-13 as
0.4.7 (untagged); `make ci` not run yet (under 10 GiB free on the
disk), so not landed. Landed 2026-11-13 with change 091, which fixed
its clippy warnings; `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Undo of file operations, restore from trash | Needs an operation log and conflict rules | Later change if the experiment stays |
| `willCreateFiles` / `willDeleteFiles` | Rarely used by servers | Later change if a server needs them |
| Progress for long copies | Final message only for now | Later change if copies are slow in use |
| Permissions, symlink creation, archives | Not asked for | Later change if asked |
