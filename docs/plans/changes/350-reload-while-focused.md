# Change 350 Implementation Plan — Reload files changed while Glyph has the focus

A file changed by another program shows in Glyph at once, not only when
the window gains the focus again; cursors keep their lines when several
places changed.

Step 3 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Roadmap row:
[roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- The folders of open files are watched; a change starts the disk check
  that runs on focus today.
- A reload uses the line diff, so text between two changes stays as it
  is and cursors in it do not move.
- Unsaved text is left alone, with today's message.

Out of scope: merging outside changes into unsaved text, ssh projects
(SFTP has no way to watch; they keep the check on focus).

## Sources of truth

- [files.md](../../architecture/files.md#changes-on-disk), its known
  limits included; `crates/glyph/src/files/disk.rs`, `file.rs` (`diff`),
  `files/watch.rs`.
- `glyph_core::diff::lines`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, always on, not part of the experiment `agents` | The maintainer left the choice to the recommendation (2026-12-27). It helps with every tool that writes files: formatters, `git` in a terminal, agents in a terminal |
| Trigger | The existing watcher on the folders of open files | Also sees a command still running, which a check after each step of an agent would not |
| What is watched | Folders, not files | Programs replace a file by renaming a new one over it |
| Quiet time | 200 ms after the last change, as for git folders | One tool writes many files |
| Diff | By lines; the common start and end alone over the whole-file limit | Exact places matter more; very large files stay fast |
| Undo | One step per reload, as today | The old text stays reachable |
| Version | Next patch, untagged | A fix: open files show changes made while the window has the focus |

## Files created / modified

- `crates/glyph/src/files/disk.rs`, `files/file.rs`, `files/watch.rs`,
  `app.rs`.
- `docs/architecture/files.md` (two known limits go), `concurrency.md`.
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Line diff

`diff` gives one replacement per changed run of lines.

## Phase B — Watching

Folders of open files followed as files open, close and move; own saves
not reported as outside changes.

## Tests

- Property: the changes turn the old text into the new one, as today's
  test, with several places changed.
- Two changed places: a cursor between them stays on its text.
- A file replaced by renaming, one written in place, one deleted and
  made again: each shows without a focus change.
- Unsaved text stays, the message shows once per change.
- A save by Glyph reloads nothing.
- Bench: diff of 100 000 lines with ten changed places stays off the UI
  thread and is measured against today's.
- `docker compose run --rm dev cargo nextest run -p glyph -p
  glyph-core`, then `make lint`. The full check is left to `CI`.

## Definition of done

- Changes by another program show within half a second on a local disk.
- `CHANGELOG.md` Fixed entry; `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A folder with very many writes, such as a build folder with an open
  file: only the open file's events may start a check.
- The limit of watches on the system: falls back to the check on focus
  with one log line.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The change set is built in `files/file.rs` | `diff::replace_lines` and `diff::replace_middle` in `glyph-core/src/diff.rs`; `file::diff` picks one by size | `glyph-bench` cannot reach the `glyph` binary, and the helpers were there already |
| `disk.rs`, `file.rs`, `watch.rs`, `app.rs` | Also new `files/follow.rs`; `app/file.rs`, `outcome/file.rs`, `git.rs`, `config_watch.rs`, `benches/git_diff.rs`; docs `git.md`, `core.md`, `testing.md` | Following open files is a part of its own; the watcher's filter changed for its other two users |
| 200 ms after the last change | 200 ms after the first, as git folders really do | A file written without a pause still shows |
| The folders of open files | Also the folder a symlink leads to, and the nearest one above a folder that is gone | Files linked from elsewhere and folders a branch switch removes would not show |
| Not planned | An unmodified document whose file was deleted takes it again once it is back | Seen live, a branch switch and back would leave the file modified and refuse its save |
| Not planned | One check at a time, those asked for meanwhile wait as one | With checks this often an older result could come after a newer one |

## Status

Implemented 2026-12-27, 0.13.105 (untagged). All 720 tests of `glyph`
and 229 of `glyph-core` pass (3 skipped), the tests of the watcher and of
following files also eight times in a row; `make lint` is clean. Pushed
2026-12-28; `CI` (52230790149) failed at its spelling check, before any
test ran, on words of other changes (`ba` in `core.md` and plan 356,
`entrys` in a test name). Both are now allowed in `_typos.toml`; `CI` has
to run again.

A change shows about a quarter of a second after it is written (200 ms of
quiet time included; whole tests, set-up counted, take 0.25 s).

Diff of 100 000 lines with ten changed places, on a worker: 29 ms by
lines, 1.4 ms as one replace as before.

| Deferred | Why | Where it would go |
|---|---|---|
| Files a program keeps open while writing, such as logs | Would need every write watched; they show on focus or once closed | A change of its own, if wanted |
| Renamed folders and changed symlinks above an open file | Would need a watch on every folder up to the root; they show on focus | A change of its own, if wanted |
