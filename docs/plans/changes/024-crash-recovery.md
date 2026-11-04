# Change 024 Implementation Plan — Crash recovery

Step S16 of the [implementation plan](../../implementation-plan.md#files-and-safety),
the last step of phase 1: unsaved text survives a crash. Modified
documents are copied to recovery files under
`$XDG_STATE_HOME/glyph/recovery/` on a worker after a pause in editing,
synchronously by a panic hook on the UI thread, and synchronously when
Glyph stops on a fatal error (display or GPU lost). On the next start,
or with `:recover`, Glyph offers to restore or discard what a dead
session left. Nothing in the recovery path touches the GPU or `winit`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [files.md](../../architecture/files.md) (paths, atomic save,
temp names, deferral table naming S16),
[concurrency.md](../../architecture/concurrency.md) (workers, panics in
jobs, event loop deadlines),
[editing-model.md](../../architecture/editing-model.md) (prompts,
modified), [core.md](../../architecture/core.md#large-files) and
changes [002](002-logging-and-paths.md) (state dir, logger),
[017](017-event-loop-and-workers.md) (workers, wake),
[021](021-open-and-save.md) (`file::read`, `file::diff`, `Disk`,
stamps) and [022](022-minibuffer-and-commands.md) (prompt kinds,
typed commands, quit rule). Research input:
[Files, crash safety and logging](../../research/Files,%20crash%20safety%20and%20logging.md#crash-safety).

## Scope recap

In scope:

- `glyph` binary, new `recovery` module:
  - **Session dir** `recovery/<start-ms>-<pid>/`, made on the first
    write: built as `.<start-ms>-<pid>.new/` with a `lock` file locked
    by `File::try_lock`, then renamed into place, so a scanner never
    sees a session dir without a held lock. The lock lives as long as
    the process. One `<document id>.txt` per modified document.
  - **Snapshot** `Arc<Mutex<Snapshot>>`: per modified document its id,
    path, encoding, version and a rope clone, plus the version last
    written. The UI thread syncs it after each input and each worker
    result: builds the new list outside the lock (versions compared,
    rope clones are a few `Arc` bumps) and swaps it in with one
    assignment.
  - **Writer**: a blocking job writes documents whose version is
    unwritten and removes files of documents saved, undone to the saved
    revision or closed. Started 4 s after the last input once something
    is unwritten, at the latest 60 s after the first unwritten change,
    and at once for restored documents. One job at a time; its deadline
    joins `about_to_wait` with the blink and paste deadlines and is
    unset when everything is written, so an idle Glyph never wakes.
  - **Panic hook** installed in `main` right after logging: on the main
    thread it first writes the snapshot's unwritten documents; then, on
    any thread, logs thread, location, message and a backtrace at
    `error` through a non-blocking path of the file logger and flushes;
    then calls the previous (default) hook.
  - **Fatal exit**: when `app::run` ends with an error, the unwritten
    documents are written synchronously before `main` exits, the dir is
    kept, and stderr says `unsaved changes kept for recovery`.
  - **Scan** on a blocking job, at start and on `:recover`: session
    dirs (dot names skipped) whose lock `try_lock` gets are dead; their
    headers are read, not the text. Dead dirs without documents are
    removed silently.
  - **Restore** on a blocking job: per recovered document `file::read`
    its path, `file::diff` from that text to the recovered one, and the
    stamp. Back on the UI thread `Editor::restore` applies it; `Disk`
    takes the stamp so `:w` checks the file as for any open document.
    Restored documents are written to this session at once, and the
    dead sessions' files are removed only after that write is synced.
  - **Discard** removes the dead sessions' listed files and their dirs.
  - **Quit** (`:quit`, `:quit!`, window close) removes this session's
    dir after `Workers` are dropped, unless a save was still running,
    when the files stay for the next start.
  - **Stale save temps**: `file::read` lists `.<name>.glyph-<pid>-<n>`
    beside the file whose `/proc/<pid>` is gone; `Disk::opened` logs
    each at `warn` and shows `<name> has a copy left by an interrupted
    save: <temp name>`. Never deleted.
- `log_file`: a `PanicLog` handle sharing the logger's file, writing
  with `try_lock` (skipped when the lock is held or poisoned).
- `glyph-editor`:
  - `PromptKind::Recover`: `y` restore, `n` discard, `esc` keep for
    later. `Editor::offer_recovery(names)` opens it at once or as soon
    as an open prompt closes; an empty list sets the message
    `nothing to recover`.
  - Typed command `:recover` → `Request::ScanRecovery`.
  - `Request::Recover { restore: bool }`.
  - `Editor::restore(path, base: FileText, changes: &ChangeSet,
    encoding) -> Result<DocumentId, EditorError>`: opens `base` at
    `path`, or takes the document already open there, and applies
    `changes` as one sealed revision.
- Docs: files.md (recovery section, hook, fatal exit, temps, deferral
  rows), concurrency.md (writer job, hook, deadline, shutdown order),
  editing-model.md (recover prompt, `:recover`), testing.md rows,
  risks.md; CHANGELOG, roadmap.

Out of scope:

- Signal handlers (`SIGTERM`, `SIGHUP`): std has none and
  `unsafe_code = "deny"`; `signal-hook` is the candidate if the 4 s
  bound proves too loose. On logout the compositor usually goes first,
  which is the fatal-exit path above.
- Stack overflow and `abort`: no hook runs; the writer bounds the loss.
- Config keys for the delays or to turn recovery off.
- Sessions (open files, cursors across restarts): S29. Persistent undo
  history: restored documents start with disk text, then the recovered
  text.
- Removing stale save temps automatically.
- `panic = "abort"` (see Decisions).

## Sources of truth

- `std::panic::{set_hook, take_hook, PanicHookInfo}`,
  `std::backtrace::Backtrace::force_capture`, `std::thread::current`.
- `std::fs::File::try_lock` (stable since 1.89, `flock(2)` on Linux;
  workspace `rust-version` 1.99); `io::ErrorKind::StorageFull`.
- Vim swap files (`updatetime` 4000 ms, `:recover`) and Emacs auto-save
  (`auto-save-timeout`, `recover-session`) for delays and UX; Kakoune
  backups on `SIGHUP` for comparison only.
- Existing code: `glyph::{file::{read, diff, create_temp}, paths::{Paths,
  create_private_dir}, disk::Disk, workers, app, log_file}`,
  `glyph_editor::{Editor, Document, Prompt, PromptKind, Request,
  typed}`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the hook gets text | The snapshot, taken with `try_lock` (poisoned: `into_inner`; held: skipped with a log line) | The hook is `'static` and cannot reach `App`; `lock` deadlocks when the UI thread panicked while holding it. The snapshot is at most one input behind |
| Hook order | Recovery files first, then the log line through `PanicLog` (`try_lock`), then the default hook | A panic inside `FileLogger::log` holds its mutex; logging first through `log::error!` would hang the process. Text is worth more than the log line |
| Which panics write files | Main-thread panics only; every panic is logged | Worker panics are caught and the editor keeps running ([concurrency.md](../../architecture/concurrency.md)); the clipboard thread dying disables the clipboard, not the editor |
| `panic = "abort"` (research proposal) | Not set; panics keep unwinding | Workers rely on `catch_unwind`; abort would turn every job panic into a crash. The hook runs before unwinding either way |
| Fatal errors | Write unwritten documents synchronously and keep the dir | Display lost (logout, compositor crash) and GPU loss end `run` with an error, not a panic; without this they would be the least covered crash |
| Session identity | `<start-ms>-<pid>` dir with a `flock`ed `lock`, made under a dot name and renamed in | A pid alone is reused; the kernel drops the lock on any death; the rename closes the window where a dir exists without a held lock |
| File format | `glyph-recovery 1`, `path <percent-encoded bytes>` or `path -`, `encoding UTF-8` or `UTF-8 BOM`, `written-ms <n>`, an empty line, then the raw text (no BOM) | One file keeps header and text consistent under rename; percent-encoding (bytes outside printable ASCII, `%` itself) is exact for non-UTF-8 paths and readable; std only; `.txt` opens by hand |
| Writing | Temp in the session dir, write, `sync_all`, rename, dir `sync_all`; mode `0600`, dirs `0700` | The save pattern of [files.md](../../architecture/files.md); a crash mid-write keeps the previous copy; text may be secret |
| Timing | 4 s after the last input, at most 60 s after the first unwritten change, at once for restored documents | Vim's `updatetime`; the cap bounds loss in long typing runs; one write per burst keeps a 1 GB document from being rewritten per key |
| Concurrency | One writer job; changes during it wait for the next deadline; the hook may race it, each with its own temp, the later rename wins with equal or newer text | Same rule as saves; no lock around file I/O |
| Write failures | `warn` and message `cannot write recovery files: <error>` once per session; a document that failed with `StorageFull` is retried only after its next change; temps removed | Recovery must never stop editing, nor fill a disk the user's `:w` needs |
| When the offer shows | After the scan and after the start-up file's open result, behind any open prompt | Restoring the file named on the command line then always meets its open document; nothing interrupts a typed `:` line |
| Offer text | `<n> unsaved documents from a crash: <name> and <n-1> more. Restore? y/n, esc later` | Names what is at stake; `esc` keeps the files |
| Later | `esc` keeps the files; `:recover` scans again and offers in this session; the next start offers too | Vim habit; no restart needed to change one's mind |
| Restore result | Base = file at the path now (empty without path or file), one sealed edit to the recovered text; message `restored <n> documents` and, per document, `<name> changed on disk after the crash` when its mtime is newer than `written-ms` | Reads modified, `:w` saves the recovered text, `u` shows the disk text; reuses `file::diff` |
| Recovered text equal to the disk | Not opened; counted in `<n> were already saved` | The crash came between a save and the writer removing the file |
| Base unreadable or read-only now | Restored at its path over an empty base with the header's encoding; message names it | Recovered text is valid UTF-8; the user decides with `:w` |
| Same path in several dead sessions | Restored oldest first by `written-ms`, each one more sealed edit | Nothing lost: the newest is the text, older copies one undo back |
| Old sessions after restore | Removed once this session's write of the restored documents is synced | A second crash in between loses nothing |
| Unreadable recovery file | `warn` with its path, left on disk, not offered | Never delete what cannot be shown |
| Quit | Removes this session's dir, `:quit!` included; kept when a save still ran | A quit is the user's decision; a cut-short save leaves the text for the next start |
| Stale save temps | Reported on open, never deleted | An interrupted in-place save leaves its temp as the only full copy |
| Version | Patch, 0.1.20 → 0.1.21, untagged | New feature, backwards compatible |
| Mutation testing | No diff run: no module added to a pure crate, small `glyph-editor` change | process.md rule; the overdue full run is asked separately |
| Dependencies | None | std covers locks, panics, backtraces and files |

## Files created / modified

Created:

- `crates/glyph/src/recovery.rs` (session, snapshot, format, writer
  timing, scan, restore, hook), `crates/glyph/src/recovery/tests.rs`
- `crates/glyph-editor/tests/recovery.rs`
- `docs/plans/changes/024-crash-recovery.md` (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`
- `crates/glyph/src/main.rs` (hook, fatal-exit write), `app.rs`
  (snapshot sync, writer deadline, outcomes, requests, quit removal,
  offer after start-up open), `paths.rs` (`recovery_dir`),
  `file.rs` (temp name parsing, stale temps in `read`), `disk.rs`
  (stamps for restored documents, stale temp message), `log_file.rs`
  (`PanicLog`)
- `crates/glyph-editor/src/editor.rs`, `prompt.rs`, `request.rs`,
  `typed.rs`, `lib.rs`
- `docs/architecture/files.md`, `concurrency.md`, `editing-model.md`,
  `testing.md`, `risks.md`; `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Format and session

1. `Paths::recovery_dir`; session dir made under a dot name, locked,
   renamed.
2. Header encode / decode; atomic write; scan of dead sessions.

## Phase B — Snapshot and writer

1. `Snapshot` sync from `Editor` after input and results.
2. Writer timing (pure function of last input, first unwritten change,
   running job, restored flag) and the blocking job; failure message;
   `StorageFull` rule.
3. Removal on quit; synchronous write on fatal exit.

## Phase C — Panic hook

`PanicLog`; hook install after logging; main-thread write, log with
backtrace, previous hook.

## Phase D — Offer and restore

1. `PromptKind::Recover`, `offer_recovery`, `:recover`,
   `Request::Recover`, `Request::ScanRecovery`.
2. `Editor::restore`.
3. Scan job → offer after the start-up open; restore job (equal text,
   several sessions, changed base, read-only base) → open, stamps,
   immediate write, then removal; discard job.

## Phase E — Stale save temps

Parse `.<name>.glyph-<pid>-<n>`, check `/proc/<pid>`, report on open.

## Phase F — Docs

Architecture files, testing rows, risks, CHANGELOG, roadmap row.

## Tests

- `glyph-editor` (`tests/recovery.rs`): `offer_recovery` opens the
  prompt, waits behind an open `:` prompt, an empty list gives the
  message; `y` / `n` / `esc` queue `Recover { true }`,
  `Recover { false }` and nothing; other keys ignored; `:recover`
  queues `ScanRecovery`, refuses `!` and an argument. `restore`: text
  equals the recovered text, modified, one `u` gives the base and reads
  unmodified; two restores on one path stack as two undo steps; onto a
  document already open at the path; without a path; encoding taken;
  views settle in their mode.
- `glyph` binary (temp dirs through `test_dir`):
  - Header: round trip for UTF-8, non-UTF-8 and no path, both
    encodings; `proptest` over random path bytes and text; truncated
    header, wrong magic, bad escape rejected.
  - Write: modes `0600` / `0700`, no temp left after success or a
    forced failure, rewrite replaces, BOM documents written without the
    BOM.
  - Sessions: held lock skipped, released lock listed, own session and
    dot dirs skipped, empty dead dir removed, unreadable file left and
    not listed, discard removes listed files and the dir.
  - Snapshot: sync picks up modified documents and drops saved, closed
    and undone-to-saved ones; the writer gets only unwritten versions.
  - Timing on a fake clock: none when all is written, 4 s after the
    last input, 60 s cap under steady input, immediate for restored
    ones, none while a job runs, no retry after `StorageFull` until a
    new version.
  - Restore job: base present, missing, equal to the recovered text,
    changed after the crash (message), read-only; two sessions on one
    path in `written-ms` order; old session removed only after the new
    write.
  - Quit removes the dir; quit with a running save keeps it; a fatal
    exit writes and keeps it.
  - Panic hook: the test re-runs its own test binary (`env::current_exe`,
    one test by exact name, an env var) as a child that installs the
    hook over a temp state dir and panics on the main thread; the
    parent finds the recovery file and the log line. Children panicking
    on a spawned thread (log line, no file) and while holding the
    logger's lock (file written, process exits, no hang, with a
    timeout).
  - Stale temps: a dead pid reported, the own pid not, other names
    ignored.
- Manual on Locus: edit, wait 4 s, `kill -9`, restart, `y` restores and
  `u` shows the file; `n` discards; `esc` then `:recover`; two
  instances never offer each other's files; stop the compositor with a
  modified document and find it offered on the next start.
- Check: `make ci`.

## Definition of done

- A panic on the UI thread or a fatal error leaves every modified
  document in a recovery file; a panic leaves a log line with the
  backtrace and never hangs; a kill loses at most the edits since the
  last 4 s pause (60 s while typing).
- The next start or `:recover` offers restore / discard / later;
  restored documents read modified with the disk text one undo away;
  live sessions are never offered and nothing is deleted before its
  text is safe elsewhere.
- Quits leave no recovery files; recovery never blocks the UI thread,
  never wakes an idle Glyph and never stops editing.
- No `unsafe`, no new dependency; `make ci` passes.
- `Cargo.toml` at `0.1.21`; `CHANGELOG.md` has
  `## [0.1.21] - YYYY-MM-DD (untagged)` with Added lines (recovery
  files, panic logging, restore prompt and `:recover`, interrupted save
  copies reported); roadmap row, architecture docs and testing rows
  updated.

## Open risks to watch during implementation

- `flock` on NFS homes may not be shared between hosts; a session on
  another host could look dead. Recorded in risks.md.
- `winit` may catch a panic in a callback and re-raise it on another
  path; check the hook still sees the main thread with a current
  snapshot.
- Writing a 1 GB document per pause doubles disk use and I/O; measure
  with the K1 file, and if it hurts give large documents only the 60 s
  rule, recorded in core.md as a deviation.
- `/proc/<pid>` across PID namespaces (container and host sharing a
  directory) can call a live pid dead; it only produces a message.
- Recovery files hold whatever the user edits, secrets included; modes
  and removal on quit must hold in every path, checked by the tests.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Write failures other than `StorageFull` retried at the next deadline | Retried after the next input | A persistent failure (permissions, a removed dir) would otherwise wake an idle Glyph every 4 s |
| `Editor::restore(path, …)` | `path: Option<PathBuf>`; a read-only document open at the path is refused with `ReadOnly` and its files kept | Documents without a path restore too; writing recovered text into a lossy read-only document could later save it over the file |
| Panic line skipped when the log lock is held | Written to stderr instead | The line stays visible; stderr cannot deadlock the hook |
| Hook takes the snapshot with `try_lock` | Also waits up to 2 s for the session lock | A writer job holds it while creating a temp or renaming; the panicking thread itself never holds it outside those calls |
| Offer text `<n> unsaved documents …: <name> and <n-1> more` | `1 unsaved document from a crash: <name>.` for one | No `and 0 more` |
| `app::run` gains the recovery handle as an argument | `app::StateFiles { log, recovery }` | Clippy's argument limit |
| Stale temps listed by `file::read` | As planned; the focus check's reads list them too, unused | One `read_dir` per changed file; not worth a second read function |
| Discard | No status message | The plan names none; the log has `discarding <n> recovered documents` |
| Measure a writer pass on the K1 file | Not measured | Needs the Locus session; recorded in files.md open risks |

## Status

Implemented 2026-11-04, Locus check pending (manual steps under
Tests: kill and restart, `n`, `esc` then `:recover`, two instances,
compositor stop; the `winit` panic path and a 1 GB writer pass).
`make ci`: fmt, clippy (`-D warnings`), doc tests and `cargo deny`
pass; nextest (664 of 665) fails only on `commands_keep_the_cursor_model` in `glyph-editor`, a
proptest case found during this change that fails on the unchanged
code too (`move_line_down`, `yank`, `insert_register` on text with
`\r\r\n`); reported for its own change. No mutation run
(diff run not needed, the full run was skipped this session).

| Deferred | Why | Where it would go |
|---|---|---|
| Signal handlers for `SIGTERM` / `SIGHUP` | Needs `unsafe` or `signal-hook` | Later change |
| Config keys for delays, recovery off | No user asking yet | Later change |
| Persistent undo history | Not in S16 | Later change |
| Automatic removal of stale save temps | May hold the only copy | Later change |
| Sessions | Own step | S29 |
