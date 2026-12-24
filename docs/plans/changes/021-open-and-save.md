# Change 021 Implementation Plan — Open and save

Step S13 of the [implementation plan](../../implementation-plan.md#files-and-safety):
Glyph opens the file named on the command line on a worker and saves it
back safely. Text is read as UTF-8; a BOM and the file's line endings
are kept byte for byte; invalid UTF-8 and binary files open read-only.
Saving writes a temporary file and renames it over the original, with
fsyncs, owner and permissions kept, and handles symlinks, hard links
and directories Glyph cannot write. Saves of one document never race.
Before a save and when the window gains focus, Glyph checks whether the
file changed on disk: an unmodified document reloads with a minimal
edit, a modified one is never overwritten.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [files.md](../../architecture/files.md),
[concurrency.md](../../architecture/concurrency.md),
[editing-model.md](../../architecture/editing-model.md),
[core.md](../../architecture/core.md#limits),
[ui.md](../../architecture/ui.md), [testing.md](../../architecture/testing.md)
and changes [007](007-editor-documents-views-modes.md) (`Request`,
document version), [015](015-compositor-pane-status-bar.md) (status
bar) and [017](017-event-loop-and-workers.md) (workers, `is_current`).

## Scope recap

In scope:

- `glyph` binary:
  - Command line: `glyph [--] [FILE]`. One optional path, made
    absolute with `std::path::absolute` (not canonicalized, so the
    status bar shows the name the user typed and a symlink stays a
    symlink). `--` ends options so a file may start with `-`; any
    other `-…` argument or a second path prints a usage line and exits
    with code 2. Without a path the compiled-in sample stays the
    scratch document, as now.
  - New `file` module: `read` (decode, detect), `save` (atomic save
    and its fallbacks), `Stamp`, and `diff` (minimal reload change).
    Decoding and diffing are pure functions, so most tests need no
    file.
  - New `saves` bookkeeping in `app.rs`: at most one save per document
    in flight; a later save waits and only the newest waiting one runs.
  - `app.rs`: carries out `Request::Open` and `Request::Save` on
    workers (`Workers::blocking`), handles their outcomes, checks open
    files on `WindowEvent::Focused(true)`, keeps a `Stamp` per
    document, and shows command and file errors as the status message.
- `glyph-editor`:
  - `Document`: `encoding()` (`Utf8` / `Utf8Bom`), `read_only()`
    (`None`, `Some(InvalidUtf8)`, `Some(Binary)`), `is_modified()`.
  - `FileText { text, encoding, read_only }`;
    `Editor::open_file(path, FileText)`, `mark_saved(document,
    revision)`, `mark_unsaved(document)` (file deleted on disk),
    `reload(document, version, ChangeSet, FileText)`.
  - Read-only documents refuse edits in `Editor` (`apply`, `undo`,
    `redo`, `insert_text`) with `EditorError::ReadOnly`; motions and
    mode changes still work; `reload` is the one path that may change
    them.
  - `insert_newline` and `open_below` insert the document's line
    ending.
  - Built-in command `write`: queues `Request::Save` for the focused
    document; fails without a path or when read-only. `Request::Save`
    gains the history `revision` it was taken at.
  - Status message: `Editor::set_message`, `message()`; the next key
    clears it.
- `glyph-config`: default keymap binds `C-s` to `write` in normal and
  insert mode.
- `glyph-ui`: `StatusBar` shows `[+]` (modified), `[RO]` (read-only),
  the message, and the encoding (`UTF-8` / `UTF-8 BOM`) before the
  line ending.
- Docs: files.md (reading, saving, changes on disk, known limits),
  editing-model.md (line ending, read-only, modified, `write`,
  message, keymap table), ui.md (status bar), concurrency.md (save
  serialisation, reload results), testing.md rows; CHANGELOG, roadmap.

Out of scope:

- `:open`, `:write <path>`, `:write!`, `:quit` and the unsaved-changes
  prompt on quit (S14). Until then closing the window drops unsaved
  changes, as now.
- Overwriting a file that changed on disk: S13 refuses and says so;
  `:write!` (S14) overrides.
- Opening a second file while running, buffer switching (S14, S23).
- Encodings other than UTF-8; a decode offer for invalid UTF-8.
- Read progress for huge files.
- `notify` / inotify watching; focus checks only.
- Recovery files, the panic hook, cleanup of temp files left by a
  crash (S16).
- Extended attributes, ACLs and SELinux labels on save.

## Sources of truth

- [research: Files, crash safety and logging](../../research/Files%2C%20crash%20safety%20and%20logging.md)
  — reading table, atomic save steps, symlink / hard link / directory
  cases, focus check proposal. Unverified input.
- [core.md](../../architecture/core.md#limits): `WHOLE_FILE_LIMIT`, open
  throughput (`Rope::from_reader` about 450 MB/s at 1 GB) and peak.
- POSIX `rename(2)` (atomic replace within one file system), `fsync(2)`
  on a directory to persist the rename, `chown(2)` clearing set-id
  bits (so mode is set after owner).
- Rust std docs: `File::{sync_all, metadata, set_permissions}`,
  `fs::rename`, `OpenOptions::create_new`, `path::absolute`,
  `fs::canonicalize`, `os::unix::fs::{OpenOptionsExt, PermissionsExt,
  MetadataExt, fchown}`.
- `ropey` 1.6: `Rope::from_reader` (`InvalidData` on invalid UTF-8),
  `Rope::chunks`, `Rope::chars_at`, `cr_lines`.
- `winit` 0.30.13: `WindowEvent::Focused`.
- Helix `helix-view/src/document.rs` (BOM, line ending on newline,
  reload via diff) for comparison only.
- Existing code: `glyph_core::ChangeSet`, `glyph_editor::{Request,
  Document, Editor}`, `crates/glyph/src/{app.rs, workers.rs,
  test_dir.rs}`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Line endings in the rope | The file's bytes stay as they are (`\r\n` in the rope); newline commands insert `Document::line_ending()`; save writes the rope unchanged | Mixed files round-trip byte for byte; the cursor model and `cr_lines` already treat `\r\n` as one break; no conversion pass on open or save |
| BOM | Stripped on read, `Encoding::Utf8Bom` on the document, written first on save | Research table; a BOM in the rope would be a cursor stop and a glyph |
| Invalid UTF-8, binary | Lossy decode (`U+FFFD`) for display; read-only `InvalidUtf8`, or `Binary` for a NUL in the first 8 KiB; save refused | Research: never write a silently changed file; one code path for both |
| How the file is read | Open, `fstat` the handle (regular file only, else `not a regular file`), read an 8 KiB head (BOM, NUL), then `Rope::from_reader(head.chain(file))`; on `InvalidData` re-read whole with `String::from_utf8_lossy` | Keeps the measured open peak for valid files; the chain covers a sequence split at the head boundary; the stamp comes from the handle actually read, not a second path lookup |
| Missing file | Empty document with the path, message `new file`; the first save creates it (a missing parent directory fails that save with a message) | Usual editor behaviour (`glyph new.rs`) |
| Other open errors | Message `cannot open <path>: <reason>`; the scratch stays | The editor keeps running |
| Save trigger | Built-in command `write`, bound to `C-s` in normal and insert mode | S13 needs a way to save before `:` commands; S14's `:write` runs this command. `C-s` is free in both modes; rebindable |
| Atomic save | Resolve the target with `fs::canonicalize` (new file: canonical parent + name). Temp `.<name>.glyph-<pid>-<n>` in its directory, `create_new`, mode `0o600`; write BOM + rope chunks through a 64 KiB `BufWriter`; `fchown` to the original owner (EPERM ignored), then `set_permissions` to the original mode (new file: `0o666` minus umask, read from a probe of the default create mode); `sync_all`; stamp from the handle; `rename` over the target; `sync_all` on the directory. Any error removes the temp file | Research steps. Owner before mode because `chown` clears set-id bits; `0o600` until then so no one reads a half-written file with looser rights; `create_new` plus a counter retry on `AlreadyExists` avoids clobbering without a random crate |
| Symlinks | Replace the canonical target; the link stays | Replacing the link would turn it into a plain file |
| Hard links, unwritable directory | `nlink > 1`, or temp creation failing with `PermissionDenied` on a writable file: write in place — but first, when the directory allows it, write and sync the new text to a temp file, then truncate, write and `sync_all` the target, then remove the temp | Rename would orphan the other names; the temp copy keeps the new text on disk if Glyph dies mid-write. Without a writable directory the in-place write is the only option, recorded as not crash-safe |
| Stamp | `Stamp { dev, ino, len, mtime, ctime }` (nanoseconds), from the handle on open, save and reload | `ctime` cannot be set by tools like `touch -d` or `git checkout`'s mtime restore, so it catches changes mtime misses; `ino` catches editors that rename over the file |
| Changed before save | The save job compares the target's current stamp with the expected one before writing; different → `<name> changed on disk; not saved`, file untouched | Research; the window between check and rename is inherent to POSIX and recorded in files.md |
| Concurrent saves | Per document at most one save job in flight. A `write` while one runs is held; when it finishes, the newest held request runs with the stamp the finished save returned. A held request older than the one just saved is dropped | Two parallel saves could rename in either order and leave the older text on disk, and the second would see the first's stamp as a conflict |
| Focus check | `Focused(true)`: one blocking job gets `(document, version, path, stamp, rope clone)` for every document with a path and no save in flight; it stats each, reads the changed ones and computes the reload `ChangeSet` against the clone. On the UI thread: document unmodified and still at that version → `Editor::reload`, message `<name> reloaded`; modified → message `<name> changed on disk`, stamp kept so the next save refuses; deleted → message `<name> was deleted on disk`, `mark_unsaved` | Research proposal, no `notify`. Skipping in-flight saves stops Glyph reloading its own write. Diffing on the worker keeps a 1 GB comparison off the UI thread |
| Reload change | Common char prefix and suffix of old and new text; one replace of the middle as a `ChangeSet`; applied as one sealed revision; views map their selections through it and settle into the mode; saved revision set to the new one; encoding, read-only and line ending taken from the new `FileText` | Cursors outside the changed region stay exactly where they were (a formatter touching one function does not move the cursor elsewhere); undo brings the old text back; no diff algorithm or dependency |
| Modified flag | Saved `Option<Revision>` per document; `is_modified` = saved ≠ current. `Saved` sets it to the request's revision even if the document moved on; `mark_unsaved` sets `None` | Undo back to the saved text reads as unmodified; concurrency.md: "a save result still records what was saved"; a deleted file counts as unsaved so S14's quit prompt warns |
| Read-only enforcement | In `Editor`, `EditorError::ReadOnly` (`the file is read-only: invalid UTF-8` / `binary`) | One place, so no command can skip it; commands stay pure |
| Messages | One `Option<String>` on `Editor`; the binary sets it for file outcomes and for errors returned by `Editor::key` / `insert_text` (today only logged); the next key clears it. Also logged: `info` for saved / reloaded, `warn` for failures | Feedback for saves and refused edits before S14's minibuffer; the smallest form of ui.md's messages |
| Opened document | Opens in the focused view; the scratch document closes if unmodified | One view until splits; the user's first keys before the read lands stay in the scratch only if they edited it |
| Where file code lives | `glyph` binary, `file.rs` | files.md: the binary does I/O, pure crates do not |
| Dependencies | None | std covers files, fsync, owner, permissions |
| Mutation testing | Diff run over `glyph-editor` | Read-only, modified, reload, `write` and the newline change touch a large part of `editor.rs` and `commands.rs`; missed mutants get a test here. The due full run (`Last run: never`) is asked separately |
| Version | Patch, 0.1.17 → 0.1.18, untagged | New backwards-compatible feature; the binding and command are additions |

## Files created / modified

Created:

- `crates/glyph/src/file.rs`
- `docs/plans/changes/021-open-and-save.md` (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`
- `crates/glyph/src/main.rs`, `app.rs`
- `crates/glyph-editor/src/document.rs`, `editor.rs`, `request.rs`,
  `commands.rs`, `error.rs`, `input.rs`, `lib.rs`; tests in
  `crates/glyph-editor/tests/`
- `crates/glyph-config/src/default_keymap.toml`
- `crates/glyph-ui/src/status_bar.rs`, its snapshots
- `docs/architecture/files.md`, `editing-model.md`, `ui.md`,
  `concurrency.md`, `testing.md`; `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Document state in `glyph-editor`

1. `Encoding`, `ReadOnly`, `FileText`; `Document` fields and
   accessors; saved revision, `is_modified`.
2. `Editor::open_file`, `mark_saved`, `mark_unsaved`; `ReadOnly` checks
   in `apply`, `undo`, `redo`, `insert_text`.
3. `Request::Save` gains `revision`.

## Phase B — Commands, message, reload

1. `insert_newline`, `open_below` insert the line ending.
2. `write`; `C-s` in the default keymap for both modes.
3. `set_message` / `message`, cleared in `Editor::key`.
4. `Editor::reload` (stale version → refused, returns false).

## Phase C — `file` module

1. `decode` / `read` with the head, chain and lossy re-read; `Stamp`.
2. `diff(old, new) -> ChangeSet` (prefix / suffix over rope chunks).
3. `save(path, &Rope, Encoding, expected: Option<Stamp>) ->
   Result<Stamp, SaveError>`: canonical target, temp + rename, owner
   and mode, in-place fallbacks, cleanup.

## Phase D — App wiring

1. Command line in `main.rs`; `Request::Open` queued before the event
   loop.
2. `app.rs`: requests taken after every input; open and save jobs;
   per-document save queue; outcomes `Opened`, `OpenFailed`, `Saved`,
   `SaveFailed { conflict | io }`, `Checked`; stamps per document;
   editor errors to the message.
3. Focus check job and its handling.

## Phase E — Status bar and docs

1. `[+]`, `[RO]`, message, encoding in `StatusBar::texts`; snapshots.
2. Architecture docs, testing rows, CHANGELOG.

## Tests

- `file.rs` (temp dirs through `test_dir`):
  - Decode: empty, ASCII, multi-byte, BOM only, BOM + text, NUL inside
    the head (binary) and after byte 8192 (not binary), invalid UTF-8
    at the start, the end and across the head boundary (read-only,
    lossy), a 4-byte sequence split across the boundary (valid), CRLF
    and mixed endings kept; a directory and a FIFO refused.
  - `proptest` round trip: valid UTF-8 with or without BOM and random
    `\n` / `\r\n` / `\r` breaks — read then save gives the same bytes.
  - `proptest` diff: for random old / new texts (multi-byte, clusters)
    applying `diff(old, new)` to old gives new, and the change touches
    nothing before the common prefix or after the common suffix.
  - Save: new file created with the umask mode; existing file keeps
    mode `0640` (and a setgid bit) with new content; no temp file
    after success or a forced failure (target replaced by a
    directory); a symlink stays a link and its target changes; a
    hard-linked file is written in place and both names show the new
    text, no temp left; a read-only directory with a writable file
    writes in place (skipped when the process can write the directory
    anyway, e.g. root); a stamp mismatch from a rewrite, a rename-over
    and a same-size same-mtime rewrite (ctime) refuses the save and
    leaves the file untouched; the returned stamp equals a fresh stat.
- `glyph-editor`:
  - Read-only: `apply`, `undo`, `redo`, `insert_text`,
    `delete_selection` and `write` fail with `ReadOnly`, text and
    version unchanged; motions and mode changes run; `reload` works.
  - Modified: a fresh file is unmodified; edit → modified; undo back →
    unmodified; `mark_saved` with an older revision stays modified
    after later edits and reads unmodified when undone to it; another
    undo branch reads modified; `mark_unsaved` reads modified.
  - Line ending: `case` tests for `ret` and `o` in a CRLF document
    insert `\r\n` with the gap after it; LF unchanged.
  - `write`: the request carries document, version, revision, path and
    text; no path → error and no request.
  - Reload: a cursor before and after the change keeps its place, one
    inside it settles onto a grapheme boundary in both modes; one undo
    step returns the old text; the document reads unmodified; a stale
    version is refused; other views map too; a reload turning the file
    invalid makes it read-only.
  - Message: set, shown, cleared by the next key.
  - Keymap test still requires a binding for every built-in command.
- `glyph-ui`: status bar texts and snapshots for modified, read-only,
  BOM and a message.
- `glyph` binary: command line (none, one, two paths, `-x`, `-- -x`);
  save queue (a second `write` during a save runs after it with the new
  stamp; three quick writes run two saves, the last with the newest
  text; a held request older than the finished one is dropped); a focus
  result for a document edited since the check is not reloaded; a
  document with a save in flight is not checked.
- Manual on Locus: open a CRLF file with a BOM, type, `C-s`, `cmp` with
  the expected bytes; reformat it with another tool, focus Glyph, see
  only the changed region move; change it while modified, `C-s` refused
  with the message; open a binary file, typing shows the read-only
  message.
- Mutation testing: diff run over `glyph-editor`.
- Check: `make ci`.

## Definition of done

- `glyph path` opens the file on a worker; the first frame does not
  wait for the read.
- UTF-8, BOM, LF, CRLF and mixed files save back byte for byte apart
  from the edits; invalid UTF-8 and binary files are read-only and
  cannot be saved.
- `C-s` saves atomically, keeps owner and mode, and handles symlinks,
  hard links and unwritable directories as decided; saves of one
  document never overlap; a file changed on disk is not overwritten.
- Focus gain reloads unmodified changed files with a minimal edit and
  reports the others.
- Status bar shows `[+]`, `[RO]`, encoding and messages; refused edits
  say why.
- `make ci` passes; the diff mutation run reports no missed mutants in
  the changed code (or they are covered / excluded with a reason).
- `Cargo.toml` at `0.1.18`; `CHANGELOG.md` has
  `## [0.1.18] - YYYY-MM-DD (untagged)` with Added and Changed lines;
  roadmap row, architecture docs and testing rows updated.

## Open risks to watch during implementation

- New-file mode: std cannot read the umask without `unsafe`; the plan
  probes it by creating the temp with the default mode (`0o666` via
  `OpenOptionsExt::mode`) and reading its permissions back before
  tightening. If that proves racy or wrong, record the result.
- `fs::canonicalize` fails on a dangling symlink; such a save fails
  with a message.
- `rename` drops extended attributes, ACLs and SELinux labels; owner
  and mode are kept. Record in files.md; copying them needs `rustix`
  or `libc` and is its own change.
- The stat-then-rename window: another writer between the check and
  the rename loses its change. Inherent without file locking; record
  it.
- `ctime` changes on `chmod` too, so a permission change reads as
  "changed on disk": the reload is a no-op diff then, and a modified
  document gets a false conflict. Acceptable; note it if it shows up.
- `Focused(true)` on Locus: confirm it arrives on workspace switch and
  click; if not, record and check on the first key after the window
  was unfocused instead.
- A save running when the window closes is not waited for
  (concurrency.md); the original survives the rename, a temp file may
  stay. S14 waits for saves on quit; S16 cleans stale temps.
- Prefix / suffix diff over 1 GB costs about a full pass (tens of ms,
  core.md row 2) on the worker; fine, but measure once.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Save queue, stamps and focus-check handling in `app.rs` | New module `crates/glyph/src/disk.rs` (`Disk`, `SaveJob`, `check`); `app.rs` only starts jobs and passes outcomes | Testable without a window or event loop; `app.rs` stays wiring |
| Files modified list | Also `crates/glyph/Cargo.toml` (`proptest` dev-dependency, already in `[workspace.dependencies]`), `crates/glyph/src/sample.rs` (test names `start_editor`), `crates/glyph-ui/tests/common/mod.rs` (`Case::file`); `crates/glyph-editor/src/input.rs` unchanged | The `file.rs` proptests need it; the message is cleared in `Editor::key` |
| `write` queues `Request::Save` | `write` also seals the history first | Without it typing in insert mode after `C-s` merges into the saved revision and reads unmodified |
| `Editor::reload(document, version, ChangeSet, FileText)` | Takes `&ChangeSet` and `&FileText`; the text is only compared by length in debug builds | The change already carries the text; clippy `needless_pass_by_value` |
| New-file mode probed, then tightened | The temp file of a new file is created with `0o666` less the umask directly; an existing file's with `0o600`, then owner and mode | The new file's final mode is the umask mode, so there is nothing to tighten; no race |
| `fchown` with `EPERM` ignored | `EPERM` retries with the group alone, then is ignored | Keeps the group of shared group-writable files edited by a non-owner |
| Open: `fstat` the handle | `stat` the path first, then open and `fstat` | Opening a FIFO blocks until a writer appears; the path check refuses it before the open |
| — | `EditorError::NoPath` for `write` without a path | The plan's "fails without a path" needed an error |
| — | With a file on the command line the scratch is empty, not the sample; `sample_editor` became `start_editor` | The sample would flash before the file arrives |
| — | `Outcome::Fonts` boxes the `TextSystem` | clippy `large_enum_variant` once `Outcome` gained file variants |
| Mutation testing: diff run over `glyph-editor` | Not run | The maintainer asked to skip mutation testing in this session |
| Manual check on Locus | Not done | Needs the maintainer at the Locus session; `Focused(true)` arrival and the 1 GB diff timing are unconfirmed |

## Status

Implemented 2026-11-04 as 0.1.18 (untagged); `make ci` passes (493
tests). Pending: the diff mutation run over `glyph-editor` and the
manual check on Locus (CRLF + BOM round trip with `cmp`, reload after
an outside reformat, refused save of a file changed while modified,
read-only message for a binary file, `Focused(true)` on workspace
switch and click).

| Deferred | Why | Where it would go |
|---|---|---|
| Overwrite a file changed on disk (`:write!`) | Needs `:` commands | S14 |
| Unsaved-changes prompt on quit, waiting for running saves | Needs the minibuffer | S14 |
| Opening more files while running, buffer switching | Needs `:open` / picker | S14, S23 |
| Cleaning temp files left by a crash | Belongs with recovery files | S16 |
| Encodings other than UTF-8 | No need yet; `encoding_rs` when one appears | Later change |
| Read progress for huge files | The message is enough for now | Later change |
| `notify` file watching | Focus checks first, per research | If focus checks prove too coarse |
| Extended attributes and ACLs on save | Needs a dependency | Later change |
| Real diff (Myers) for reload | Prefix / suffix covers one changed region; several regions map coarser | If reloads after formatters move cursors noticeably |
| Diff mutation run over `glyph-editor` | Skipped this session at the maintainer's request | Next mutation run |
| Manual check on Locus | Needs the maintainer at the session | Before the row reads landed |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
