# Change 045 Implementation Plan — Sessions

Step S29 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
Glyph keeps its state across runs under `$XDG_STATE_HOME/glyph/`.
Started without a file in a project it was quit in before, it comes
back with the same files in the same splits, each view at its
selection and scroll, with its jump list, and the marks. Prompt
history (`:` and search), named registers and the commands run from
the palette survive every run, in any project. This picks up what
earlier plans deferred to S29: prompt history (022), persistent
registers (023), search history (031), recent palette commands (038),
the split layout (039), marks and jump lists (044).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(editor state, views, layout, history, registers, the palette,
`open_file`, `Place`), [files.md](../../architecture/files.md)
(state dir, recovery's atomic write and modes, quit),
[config.md](../../architecture/config.md#configtoml) and change
[044](044-marks-and-jump-list.md) (`Spot`, `Where::Closed`,
`reopen_spots`, `Spot::fit`).

## Scope recap

In scope:

- **Two state files**, both JSON, mode `0600`, in dirs `0700`:
  - **Workspace**, one per project: `<state dir>/sessions/<key>.json`,
    `<key>` the FNV-1a 64-bit hash of the project root's bytes (the
    root the file picker uses) in 16 hex digits; the file names the
    root again and a mismatch reads as no workspace. Holds:
    - the layout tree (axis per split, views as leaves) and which view
      has focus;
    - per view: the document's path, the selection (every range as
      anchor and head char offsets, the primary index), the top line,
      the jump list (entries as path + selection + line + column, and
      the position);
    - the marks, each as path + selection + line + column.
  - **History**, one for all projects: `<state dir>/history.json`.
    Holds the `:` history and the search history (100 lines each, as
    today), the named registers `a`–`z` and `"` (`_`, `+`, `*` and
    `/` never), and up to 50 command names run from the palette,
    newest first.
  - Both start with `"version": 1`; another version, invalid JSON or
    a wrong shape is not used, logged at `warn` and shown once as
    `cannot read the saved session: <error>` (or `… saved history …`);
    the file stays and the next quit replaces it.
- **Paths** are stored exactly, as the percent-encoded strings
  recovery headers use (bytes outside printable ASCII and `%` as
  `%XX`), so non-UTF-8 paths survive and the JSON stays ASCII. The
  codec moves from `glyph/src/recovery.rs` to a shared pure module,
  `glyph_editor::path_text`, which recovery then uses unchanged in
  behaviour (same bytes on disk).
- **What is left out of the workspace:** documents without a path
  (scratch, the sample) and views showing them (the layout closes them
  as `C-w q` would; with no view left there is no workspace and the
  file is removed). Jump entries and marks on such documents are left
  out too. Undo history and unsaved text are not kept: recovery covers
  unsaved text.
- **When it is written** (both files, one blocking job on a worker,
  never two at once): temp `.<name>.<pid>`, write, `sync_all`, rename,
  dir `sync_all`, the temp removed on failure.
  - **When idle:** after input, the snapshot is built at the recovery
    deadline rule (`recovery::due`: 4 s after the last input, at most
    60 s under steady input), serialized, and written only when its
    bytes differ from the last written ones. No input since the last
    write, no deadline: an idle Glyph never wakes for it. This keeps a
    logout or `SIGTERM` (no signal handlers yet) from losing the
    layout.
  - **At quit** (`Request::Quit` or the window close): the snapshot is
    taken in `exit()` and written synchronously once `Workers` are
    dropped, so no idle job can rename over it.
  - A failure is logged at `warn` and shown once per run as `cannot
    save the session: <error>`; the next try waits for input. A crash
    or fatal exit leaves the last idle write, at most one pause old.
- **Two Glyphs at once:** the workspace is last writer wins. The
  history is merged at each write: the file is read again, and each
  list becomes the file's entries not in this run's list followed by
  this run's list, cut to its cap from the oldest; a register this run
  set wins, the others keep the file's value. The merge is idempotent,
  so idle writes repeat it safely.
- **When it is restored** (read synchronously in `main` after the
  config, before the window; both files are small):
  - History always: the lists and registers seed the editor, so `up`
    in the prompt and `"a p` work from the first key.
  - Workspace only when Glyph starts without a file argument and
    `restore-session` is on. With a file argument the workspace is
    neither restored nor written at quit, so `glyph notes.txt` never
    replaces the project's saved layout.
  - Restoring: `Editor::restore_session` rebuilds the layout with
    every view on one empty scratch document, the focused view as
    saved; marks and jump entries go in as closed spots (they reopen
    through `reopen_spots` as documents arrive); then one
    `Request::Open { path, place: Place::Restored }` per distinct
    path. `open_file` with `Place::Restored` shows the document in
    every view waiting for that path, each with its saved selection
    fitted (`Spot::fit`, settled as change 044 lands spots) and its
    top line clamped; no jump is pushed, focus does not move. The
    empty scratch closes once no view shows it.
  - A path that fails to open (missing, unreadable, a directory) closes
    the views waiting for it (the last view stays, on the sample, as a
    fresh start); one message after the last answer: `<n> files from
    the last session could not be opened` (`1 file …`), each logged
    with its error. A missing file never opens as `new file` here.
  - **Recovery after a crash:** the start-up recovery offer already
    waits for the start-up file's open; it now waits for every
    restored open too, so restoring a crashed document meets the
    document the workspace reopened at its path instead of opening a
    second one.
  - With `restore-session` on and a file argument, the workspace file
    stays as it is; the history is still written.
- **Recent palette commands:** each command run from the palette goes
  to the front of an editor-wide list (moved if present, cap 50); the
  palette lists those first, newest first, then the rest as today,
  while the query is empty. With a query the ranking is unchanged.
- **Config:** `restore-session = true` in `config.toml` (default on);
  `false` starts without the workspace and does not write it. History
  is not switchable.
- **Docs:** `files.md` (a Sessions section: files, format, writing,
  merge, restore), `editing-model.md` (history kept across runs, the
  palette's recent commands, `Place::Restored`, `restore_session`),
  `config.md` (`restore-session`), `concurrency.md` (the synchronous
  write at quit), `workspace.md` (new crate edges), `testing.md`,
  `CHANGELOG.md`.

Out of scope:

- Undo history across runs (deferred in change 005 "if asked for").
- `SIGTERM` / `SIGHUP` handlers (risks.md): the idle write covers the
  layout, recovery the text.
- Named sessions, `:session-save` / `:session-load`, a session picker,
  a command to forget the workspace: later if asked; deleting the file
  or `restore-session = false` covers it.
- Hidden documents: `show` already closes hidden unmodified documents,
  so at a clean quit only shown documents exist; nothing else to keep.
- Locking session files between two Glyphs.

## Sources of truth

- Vim `:help viminfo` / `shada` (history and registers global, merged
  on write, last writer wins per item), `:help :mksession` (layout and
  cursor per window). Emacs `desktop-save-mode` (state per directory,
  restored at start). Behaviour only, no code copied.
- FNV-1a 64-bit (offset basis `0xcbf29ce484222325`, prime
  `0x100000001b3`), public domain; the `std` `DefaultHasher` is not
  stable across Rust releases, so it cannot name files.
- [files.md](../../architecture/files.md#crash-recovery): the atomic
  write and modes recovery uses.
- `crates/glyph-editor/src/editor.rs` (`Editor`, `open_file`,
  `show_at`, `reopen_spots`, `land_spot`, `history`,
  `search_history`, `command_palette`), `layout.rs` (`Layout`, `Node`,
  `Axis`), `view.rs`, `jump.rs` (`Spot`, `Where`, `JumpList`,
  `Marks`), `register.rs`, `request.rs` (`Place`);
  `crates/glyph/src/main.rs`, `app.rs` (`start_editor`, `open_file`,
  `exit`, `close_requested`), `paths.rs`, `recovery.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What a session is | Workspace per project root + one global history | Vim keeps history and registers global, layout per session; Emacs keys desktops by directory. Layout belongs to a project, typed lines and yanks do not |
| Which project | The root `walk::project_root` gives (highest marker below `.git`, else the working dir) | Same root the file picker uses; starting in a subdirectory of the repo finds the same workspace |
| File name | FNV-1a 64 of the root's bytes, root stored inside and checked | Paths can exceed 255 bytes and hold `/`; FNV is 6 lines, no crate; the stored root turns a collision into "no workspace" |
| Format | JSON through `serde` + `serde_json` | Both are workspace dependencies already (`glyph-config`, `glyph-lsp`); the workspace is a tree, a line format like recovery's would need its own parser. `toml` here lacks its `display` feature, which would be a dependency change |
| Where the code lives | `glyph-editor::session`: plain types with `serde` derives, `Editor::session()` / `restore_session()` / `history_state()` / `seed_history()`, the history merge; `glyph-editor::path_text`: the path codec; `glyph::session`: dirs, FNV key, read, idle and quit writes | The snapshot, restore, merge and codec rules are pure and mutation-testable without a window; I/O stays in the binary. New edges: `serde` for `glyph-editor`, `serde` and `serde_json` for `glyph` |
| Non-UTF-8 paths | Kept exactly, percent-encoded with recovery's codec, moved to one shared module | Dropping them loses views for no good reason when an exact codec already exists; one codec instead of two copies |
| File argument | Restores history only; the workspace is not restored and not written | `glyph` alone resumes the project, `glyph file` opens a file: a one-off edit from the shell neither pops up a ten-split layout nor overwrites it. Restoring and adding the file would also race two opens of one path |
| When written | When idle after input (recovery's deadline rule, only when the bytes changed) and at quit | Quit-only loses the layout on every logout or kill, the common way a desktop editor ends; recovery's rule already guarantees no wakeups when idle; the byte compare keeps writes rare |
| Two instances | Workspace last writer wins; history merged per list and per register at every write | A lost history line is the common annoyance with several windows; a workspace is one layout, merging two makes none |
| Recovery after a crash | The start-up offer waits for restored opens | Otherwise a restore could open a second document at a path the workspace is still opening |
| Restore without flashing the sample | Read in `main` before the window; views start on an empty scratch and fill as opens land | The first frame shows the layout, not the sample |
| One open per path | `Place::Restored` and a map of waiting views per path in `Editor` | `app::open_file` checks `document_at` when the request is handled, before any open lands; two views on one file would read it twice and make two documents |
| Missing files | Their views close; one counted message | An empty `new file` buffer for a file deleted since would be a trap; the layout shrinks instead |
| Selections after the file changed | Char offsets, fitted on arrival (`Spot::fit`, change 044's landing) | No text to diff against; the clamp never leaves a bad selection; jump spots already work this way |
| Registers | `a`–`z` and `"`, values over 64 KiB (all ranges together) not kept | Vim's `viminfo` keeps registers; `+` / `*` belong to other apps, `/` is the search history, `_` is empty. The cap keeps a yanked file out of a state file read at every start |
| Recent palette commands | Front of the list on an empty query, cap 50 | Deferred from change 038; with a query the matcher's order is what the user typed for |
| Switch | `restore-session = true` in `config.toml`; history always kept | One key for users who want a fresh start; history has no cost to keep |
| Experiment | No: a planned Phase 3 step, on by default | Not a trial feature |
| Version | 0.2.5, patch, untagged | New backward-compatible feature before 1.0: a first start and a start with a file behave as before; a start without a file after a quit now resumes (new behaviour, off with one key). If 029 or 030 land first, the next free patch |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.5 |
| `crates/glyph-editor/Cargo.toml` | `serde` |
| `crates/glyph/Cargo.toml` | `serde`, `serde_json` |
| `crates/glyph-editor/src/session.rs` | New: `Workspace`, `SavedLayout`, `SavedView`, `SavedSpot`, `SavedSelection`, `History`, version check; `Editor::session`, `restore_session`, `history_state`, `seed_history`; `merge_history`; unit and property tests |
| `crates/glyph-editor/src/path_text.rs` | New: `encode` / `decode` moved from recovery, tests moved with them plus `serde` helpers for `PathBuf` |
| `crates/glyph-editor/src/lib.rs` | `mod session`, `pub mod path_text`, session types public |
| `crates/glyph/src/recovery.rs` | Uses `glyph_editor::path_text`; own codec removed |
| `crates/glyph-editor/src/editor.rs` | `restoring` map, `recent_commands`; `open_file` for `Place::Restored`; `restore_failed(path)` closing waiting views and counting; palette order; recording palette runs |
| `crates/glyph-editor/src/layout.rs` | Build a layout from a saved tree; walk it into one |
| `crates/glyph-editor/src/jump.rs` | `Spot` / `JumpList` / `Marks` to and from saved form |
| `crates/glyph-editor/src/register.rs` | Kept registers out and in, the cap |
| `crates/glyph-editor/src/request.rs` | `Place::Restored` |
| `crates/glyph-config/src/config.rs` | `restore-session` |
| `crates/glyph/src/session.rs` | New: FNV key, `load` (both files), `save` (atomic, merge read), `Saver` (deadline, last written bytes, one job at a time, failure told once), tests with `test_dir` |
| `crates/glyph/src/paths.rs` | `sessions_dir`, `history_file` |
| `crates/glyph/src/main.rs` | Load before `app::run`; pass whether a file was given; the quit write after `app::run` |
| `crates/glyph/src/app.rs` | `start_editor` restores or shows the sample; `open_file` failures for `Place::Restored`; idle writes from `after_input` / `about_to_wait`; snapshot at `exit`; start-up recovery offer waiting for restored opens |
| `crates/glyph-editor/tests/session.rs` | New: snapshot → restore round trips through the editor |
| `crates/glyph-editor/tests/picker.rs` | Recent palette commands |
| `docs/architecture/files.md`, `editing-model.md`, `config.md`, `concurrency.md`, `workspace.md`, `testing.md` | As in the scope |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Saved types and history

`path_text` moved out of recovery (recovery tests unchanged and
passing). `session` module: the saved types with `serde` derives and
the version field; `history_state` / `seed_history` for both prompt histories and
the kept registers (cap); `merge_history`. Unit and property tests.

## Phase B — Workspace snapshot

`Editor::session()`: layout tree, focus, views with path, selection,
top, jump list, marks, every open spot written as its path; documents
without a usable path and their views left out (layout walked as if
those views were closed). Unit tests.

## Phase C — Restore in the editor

`restore_session`: layout from the saved tree on one empty scratch,
focus, marks and jump lists as closed spots, `Request::Open` per
distinct path with `Place::Restored`; `open_file` filling every
waiting view; `restore_failed` closing them and the counted message;
the scratch closing. `tests/session.rs`.

## Phase D — Files and wiring in the binary

`glyph::session`: dirs, FNV key, `load`, `save` with the merge read and
atomic write, `Saver` for idle writes; `main` loading and the quit
write; `start_editor` choosing restore or sample; `app::open_file`
routing `Place::Restored` failures (and `NotFound`) to
`restore_failed`; the recovery offer waiting for restored opens;
`restore-session`. Tests with `test_dir`.

## Phase E — Recent palette commands

`recent_commands` recorded on palette runs, listed first on an empty
query, kept in the history file. `tests/picker.rs`.

## Phase F — Docs and release

Architecture files, changelog, version, roadmap row, plan status.

## Tests

- `session` unit tests: saved types round trip through `serde_json`;
  version 2 and a wrong shape refused; `merge_history` with disjoint
  lists, overlapping ones (this run's order wins), over the cap
  (oldest cut), registers set here winning and others kept from the
  file; a register over 64 KiB not kept, `+` `*` `/` `_` never kept.
- `session` proptest: random histories merged keep no duplicates, at
  most the cap, every line of this run present when the run alone fits,
  and merging the result again changes nothing.
- `path_text`: the recovery codec tests moved as they are; proptest
  over random path bytes round tripping through JSON.
- Snapshot (unit): one view; vertical then horizontal splits; focus on
  a nested view; a scratch view left out and its split collapsing; all
  views scratch giving no workspace; a non-UTF-8 path kept exactly; jump
  entries and marks on open and closed documents written as paths,
  ones on scratch documents dropped; the jump position kept.
- `tests/session.rs` (editor only, opens answered by the test):
  snapshot then `restore_session` into a fresh editor gives the same
  layout, focus, selections (several ranges, primary kept), top lines,
  jump lists and marks once the opens are answered; one `Open` for two
  views on the same path, both filled; opens answered in any order;
  a file shorter than the saved selection clamped and settled; a
  selection inside a combining cluster or between `\r\n` fitted; a
  failed path closing its views and the message counting it; every
  path failing leaving one view; no jump pushed and focus unchanged by
  restored opens; `C-o` after restore going to a saved entry and
  reopening its file; `' a` to a restored mark.
- `glyph::session` (temp dirs through `test_dir`): FNV key of known
  inputs (the reference test vectors); `load` with no files, both
  files, a root mismatch, invalid JSON and version 2 (message, file
  left); `save` creating dirs `0700` and files `0600`, replacing a
  file, no temp left after success or a forced failure, the merge
  re-reading a file another instance wrote between load and save;
  an empty workspace removing the file. `Saver` on a fake clock: no
  deadline without input, 4 s after the last input, the 60 s cap, no
  job when the bytes equal the last written, none while a job runs,
  a failure told once and retried after the next input.
- Binary: a start without a file and a workspace restoring it (no
  sample); with a file only the file and the workspace file untouched
  at quit; `restore-session = false` neither restoring nor writing; a
  missing file's open closing its view instead of opening `new file`;
  the recovery offer opening only after the restored opens answered.
- `tests/picker.rs`: palette with an empty query lists recent commands
  first, newest first; a command run twice moves to the front once;
  with a query the order is the matcher's; seeded recents from history.
- Config: `restore-session` parsed, default `true`, a non-bool
  reported with file and line.

## Definition of done

- Workspace and history kept and restored as in the scope; tests above
  pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `files.md`, `editing-model.md`, `config.md`, `concurrency.md`,
  `workspace.md` and `testing.md` describe it.
- Version `0.2.5` in `Cargo.toml`; `## [0.2.5] - <date> (untagged)` on
  top of `CHANGELOG.md` with an **Added** entry for sessions (layout,
  selections, jump lists and marks per project when started without a
  file; `:` and search history, named registers and recent palette
  commands across runs; `restore-session`).
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- The pending jump of change 044 and `Place::Restored` both hook
  `open_file`; a `C-o` to a path that is also being restored must not
  open it twice. Check the `restoring` map before queuing an open for
  a spot, and land the spot when the restored open arrives.
- A view closed or showing another document before its restored open
  lands must not be taken over: drop it from the waiting map whenever
  its document changes or it closes.
- Restore time with many views: one blocking read per path on the
  worker pool; the first frame shows empty views. Watch a 10-split
  workspace in the Locus check.
- Registers in a file: a yanked password lands in
  `$XDG_STATE_HOME/glyph/history.json` (`0600`). Vim does the same;
  mention it in the changelog entry and `files.md`.
- Idle writes build a snapshot of every view and serialize it: cheap
  for a few views, but the jump lists of many splits add up. Measure
  the snapshot in the profile step's terms (well under a frame); if
  not, keep a change counter in `Editor` and skip unchanged builds.
- Moving the path codec must not change a recovery file's bytes: the
  moved tests and the header round trip proptest guard it.
- `serde` derives on `glyph-editor` types: keep them on the saved
  types only, not on `Editor` internals, so a refactor does not change
  the file format silently. The version field changes with any shape
  change.
- `restore_session` runs before the window size is known: view heights
  are 0 until the first layout, so the top line is clamped again when
  the first layout sets heights.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The quit write runs once `Workers` are dropped, so no idle job can rename over it | Every write takes one shared `Mutex` holding the newest written sequence number; the quit write waits for a running idle job, and an idle job running after it writes nothing | Blocking jobs are detached threads; dropping `Workers` does not join them, so the drop alone orders nothing |
| New edges: `serde` for `glyph-editor`, `serde` and `serde_json` for `glyph` | Also `serde_json` as a dev-dependency of `glyph-editor` | The saved types' JSON round trips and the `path_text` proptest run there |
| Merged lists: the file's entries not in this run's, then this run's, cut to the cap | The same, with one of each line kept (the newest) | The proptest's "no duplicates" needs it, and this run's own list may repeat a line (`remember` only skips a repeat of the newest) |
| `C-o` to a path being restored lands when the restored open arrives | `:open`, the file picker and other focused opens of such a path too: they push a jump and wait as the pending jump instead of opening the file again | Same race as the risk named for `C-o`, same fix |
| Binary test: the recovery offer opening only after the restored opens answered | Not tested directly; `waiting_opens` / `release_offer` in `App` hold and release it | `App` needs a window and event loop; no test builds one |
| Binary test: `restore-session = false` neither restoring nor writing | Tested through `session::Files::new` (no workspace file) and the saver writing the history only | Same reason |
| Snapshot cost measured in the profile step's terms | Not measured; kept in files.md's open risks | No profile harness in the tree yet |
| Wrong-root workspace | Logged at `debug`, not `warn` | Another project's file under a colliding key is no error for this run |
| No changes outside the files listed | Three clippy errors fixed in `tests/jumps.rs` (a type alias, `map_or_else`) and `tests/commands.rs` (two steps of `apply` moved into helpers); test behaviour unchanged | They stopped `make ci`, which this plan's definition of done needs; the maintainer asked to fix them here |

## Status

Planned 2026-11-06, approved and implemented 2026-11-06 as 0.2.5
(untagged). Check on Locus pending (a 10-split workspace restoring,
logout keeping the layout, two Glyphs merging the history).

| Deferred | Why | Where it would go |
|---|---|---|
| Undo history across runs | Not in scope tiers; large files | Its own change if asked |
| `SIGTERM` / `SIGHUP` handlers | Idle writes and recovery cover the loss | The risk in `risks.md`, its own change |
| Named sessions, session commands and picker | Not needed for the first cut | Follow-up when asked |
| Locking between two Glyphs | Last quit wins is enough for a layout | Follow-up if it bites |
