# Files, paths and logging

Where Glyph keeps its files and how it logs. Lives in the binary
(`crates/glyph`): it reads the environment and writes files, which pure
crates do not. Opening and saving files came with
[change 021](../plans/changes/021-open-and-save.md) (S13), recovery
files and the panic hook with
[change 024](../plans/changes/024-crash-recovery.md) (S16). Introduced by
[change 002](../plans/changes/002-logging-and-paths.md).

## Paths

`Paths::resolve` (`crates/glyph/src/paths.rs`) follows the
[XDG Base Directory Specification](https://specifications.freedesktop.org/basedir-spec/latest/)
with std alone (no `dirs` crate):

| Dir | Variable | Fallback |
|---|---|---|
| Config | `$XDG_CONFIG_HOME/glyph` | `$HOME/.config/glyph` |
| State | `$XDG_STATE_HOME/glyph` | `$HOME/.local/state/glyph` |
| Cache | `$XDG_CACHE_HOME/glyph` | `$HOME/.cache/glyph` |

- A variable counts only if set, non-empty and absolute; relative values
  are ignored, as the spec says. The same holds for `HOME`.
- Repeated or trailing separators are normalised (`/s//` → `/s/glyph`).
- If a dir has neither a valid variable nor a valid `HOME`, `resolve`
  fails naming the variable; the logger then writes to stderr.
- `resolve` takes the environment lookup as a function, so tests never
  read the process environment.
- The state dir is created on start (`ensure_state_dir`) with mode
  `0700`, parents included; existing dirs keep their mode.

The config dir is where [config.md](config.md) files live. The cache
dir has no users yet.

## Config files

`crates/glyph/src/config_files.rs` reads `<config dir>/config.toml`,
its theme, `keymap.toml`, `languages.toml` and the files of
`snippets/` ([config.md](config.md#snippets)) with `fs::read_to_string`
on start, after logging is up, and on each
[reload](config.md#reload) on a worker:

- A missing file (or config dir) means the built-in defaults, with no
  warning. Another read error rejects that file.
- `load_config(dir, previous)` and `load_keymap(dir, registry,
  previous)` return the parsed value over the defaults, or `previous`
  for a bad file, and collect one line per problem; `main` logs each at
  `warn`. At start `previous` is the built-in value; a reload passes
  the value in use. `read_all` does the reading and parsing (on a
  worker for a reload), `resolve` the keymap against the registry.
- `crates/glyph/src/config_watch.rs` watches the config dir and its
  `themes` and `snippets` dirs through a `watch::Watcher` of its own; changes to other
  names are ignored.
- The keymap is resolved against the built-in registry
  (`Editor::with_builtin_commands()`); nothing uses it before the event
  loop (S11), so `main` only logs its size at `debug`.
- If `Paths::resolve` fails, no file is read and the defaults hold.
- `config.toml` is the one config file Glyph writes: after a good load
  (or none) it creates it and adds every missing experiment as
  `name = false` (change
  [088](../plans/changes/088-experiments-listed-in-config.md), rules in
  [config.md](config.md#experimental-features)), with `file::save_over`
  so a crash leaves the old or the new file. This happens before any
  document opens. `keymap.toml` and `languages.toml` are only read.

## Command line

`glyph [--resume ID] [--] [FILE | ssh://[USER@]HOST[:PORT][/PATH]]` (`parse_args` in
`crates/glyph/src/main.rs`). An argument starting with `ssh://` is a
remote target ([remote.md](remote.md), change
[076](../plans/changes/076-ssh-remote.md)), and anything else is a
local path, so `./ssh://x` is a file. A local file is one
optional path, made absolute with `std::path::absolute` (not
canonicalized, so the status bar shows the name typed and a symlink
stays a symlink). `--resume ID` (change
[388](../plans/changes/388-agents-not-open.md)) goes on with a conversation of
the project by the id Claude Code knows it by, alone: with letters, digits and
`-` only, and not with a file or target. It waits until the files of the
session are restored. `--` ends options so a file may start with `-`; any
other `-…` argument or a second path prints the error and
the usage line to stderr and exits with code 2. Without a
path the project's saved workspace is restored ([sessions](#sessions)),
or, without one, the scratch stays empty and the
[dashboard](editing-model.md#dashboard) shows over it (changes
[053](../plans/changes/053-start-dashboard.md),
[054](../plans/changes/054-dashboard-core.md)).
With
a path the scratch stays empty and `FileRequest::Open` is queued before the
event loop; the read runs on a worker, so the first frame does not wait
for it.

**Joining a running Glyph** (change
[115](../plans/changes/115-linked-windows.md), `crates/glyph/src/instance.rs`).
Right after logging starts and before the config or the window, Glyph
finds the project root (`walk::project_root` of the working dir) and
claims it in `$XDG_RUNTIME_DIR/glyph/` (dir `0700`, the askpass
sockets' dir): holding `<key>.lock` (`flock`, waited for at most 1 s,
so two starts at once end as one owner and one window) it connects to
`<key>.sock`, `<key>` the [session](#sessions) key of the root. A live
owner gets one JSON line `{"ask": "open", "version": 1, "files":
[<absolute paths>], "token": <activation token or null>, "conversation":
<id or null>}`, with `"session": <id>` for a start with `--resume`, and answers `{"ok": true}` (or
`{"ok": false, "error": …}`); this start then exits 0 and the owner
opens a [linked window](editing-model.md#windows) showing the first
file (the others as tabs) with the token, so it gets the focus. The
`version` stays 1 until 1.0. Each way has a 500 ms timeout; a line
over 1 MiB, of another shape or version, or from another user (peer
credentials) is refused and logged at `warn`. A refused connection or
a missing socket means no owner: a stale file is removed, this start
binds the socket (`0600`) and answers later starts on a
`glyph-instance` thread; dropping it at exit removes the file. No
`$XDG_RUNTIME_DIR` or any socket error: a `warn` and this Glyph runs
alone, as before.

Running Glyphs use the same sockets for the
[page of all conversations](agents.md#of-all-running-editors) (change
[387](../plans/changes/387-agents-of-all-editors.md)). An `open` with a
conversation is answered by the editor, which opens a window only if it
has that conversation; the asker waits 2 s. One with a `session` opens a
window and goes on with that closed conversation there. `{"ask": "stop",
"version": 1, "conversation": <id>, "turn": <count>}` (change
[389](../plans/changes/389-acting-from-the-agents-page.md)) is answered by
the editor too: with a yes once it told the agent to stop that turn, else
with why not. No message answers a question of an agent. `{"ask": "watch", "version": 1}`
is answered with `{"ok": true}` and then with one report a line for as long
as the connection is open. The sockets in the dir are the list of running
editors; one that nobody answers on is passed over.

## Reading files

`file::read` (`crates/glyph/src/files/file.rs`), on a worker:

- `stat` the path first and refuse anything but a regular file
  (`not a regular file`), so a FIFO cannot block the open; then open,
  `fstat` the handle (checked again, and the [stamp](#stamps) taken
  from it).
- Read an 8 KiB head: a UTF-8 byte order mark is stripped
  (`Encoding::Utf8Bom` on the document), a NUL byte in it marks the
  file binary.
- `Rope::from_reader(head.chain(file))` decodes the rest, so a sequence
  split at the head boundary is fine and valid files keep the measured
  open peak ([core.md](core.md#limits)). On `InvalidData` the file is
  read again whole and decoded with `String::from_utf8_lossy` (U+FFFD
  for bad bytes).
- Line endings stay as they are in the rope (`\r\n` included), so mixed
  files round-trip byte for byte; `Document::line_ending()` comes from
  the first break and is what newline commands insert
  ([editing-model.md](editing-model.md#editor-state)).
- Invalid UTF-8 opens read-only `InvalidUtf8`, a NUL in the head
  read-only `Binary` (binary wins). Read-only documents refuse edits
  and saves; a lossy decode is never written back.
- Results (`disk::Disk::opened`): the document opens at the request's
  `place` (change [039](../plans/changes/039-splits.md)): in the
  focused view, where the unmodified scratch closes, or in a new view
  split off the one the request names, made only now, so an error
  leaves no empty split ([editing-model.md](editing-model.md#splits)).
  A missing file opens empty with the path and the message `new file`,
  and the first save creates it; any other error is the message
  `cannot open <path>: <reason>` and the scratch stays. A read-only file says `<name> is read-only:
  <reason>`.
- Hex view (change [072](../plans/changes/072-hex-view.md), core since
  change [197](../plans/changes/197-hex-ssh-core.md)): `read` takes a
  `ReadAs`. `Text` is the above, also for recovery and the places
  language servers name; `BinaryAsHex`, used to open files, turns a file
  a NUL in the head marks binary into its hex dump; `Hex` (`hex_toggle`,
  and reloads of a dump) dumps any file. The dump
  (`glyph_editor::hex::dump`) has the layout of `hexdump -C`: 16 bytes a
  row, offset as 8 lower-case hex digits, two groups of 8 bytes, the
  ASCII column `|…|` with `0x20`–`0x7e` as themselves and `.` for every
  other byte; every row is 78 chars and ends in `\n` (a short last row
  is padded with spaces after its `|`), and an empty file gives an empty
  text. The rope is built with `RopeBuilder` 1024 rows at a time from
  the bytes, read once (head included, a BOM stays a byte); no lossy
  text is built. The document is read-only `Hex` (`hex view`), so edits,
  saves, recovery and formatting refuse it; it gets no language (no
  highlighting, no language server) and no git changes, also for
  `foo.rs` shown as hex. Message: `<name> is read-only: hex view, <N>
  bytes`. Invalid UTF-8 without a NUL stays lossy text. `HEX_LIMIT` is
  32 MiB of file (the dump is ~4.9 times that, well under the whole-file
  limit); a binary file over it opens as lossy text as before with
  `Loaded::too_large` and the message `<name> is too large for the hex
  view (over 32 MiB)`. A 32 MiB random file opens as its dump in
  0.42–0.67 s with a peak RSS of about 219 MiB (bench profile, dev
  container).
- `hex_toggle` (`space t h`) on the focused document with a path and no
  changes queues `FileRequest::Reread { document, version, path, hex }`; the
  binary reads the file on a worker (as `Hex` with `hex`, else `Text`;
  over `HEX_LIMIT` it only stats it) and `Disk::reread` hands it to
  `Editor::replace_file`, which swaps the document as a close and open
  in place: a fresh history and caches, unmodified, language, server
  and git asked for again, spots closed against the old text and
  reopened clamped; each view keeps its top line, clamped, with a
  cursor at its start. Refusals: `no file name` without a path, `save
  or undo the changes first` when modified, the size message over the
  limit (the document unchanged), `cannot read <name>: <reason>`. Back
  to text says `<name> as text` (or why it is read-only). A result
  for a document edited since is dropped.
- Stale save temps (change 024): `read` also lists the
  `.<name>.glyph-<pid>-<n>` files beside the file (the target of a
  symlink) whose `/proc/<pid>` is gone, not counting Glyph's own pid.
  `Disk::opened` logs each at `warn` and shows `<name> has a copy left
  by an interrupted save: <temp name>`. They are never deleted: an
  interrupted in-place save leaves its temp as the only full copy.

## Saving

`write` (`C-s` in normal and insert mode) queues `FileRequest::Save` with
a rope clone, the version and the history revision; it seals the
history so typing after it starts a new revision. `file::save(path,
text, encoding, expected stamp)` on a worker:

1. Resolve the target with `fs::canonicalize`, or the canonical parent
   plus the name for a new file. A symlink is followed and its target
   replaced, so the link stays a link; a dangling symlink fails.
2. Compare the target's stamp with the expected one (none: no file).
   Different → `<name> changed on disk; not saved`, nothing written.
3. Temp file `.<name>.glyph-<pid>-<n>` in the target's directory,
   `create_new` (a counter retries on `AlreadyExists`), mode `0o600`
   for an existing file, `0o666` less the umask for a new one.
4. Write the BOM if any, then the rope's chunks through a 64 KiB
   `BufWriter`.
5. Existing file: `fchown` to its owner and group (`EPERM` → group
   alone, then nothing), then its mode with set-id bits: owner first
   because `chown` clears them.
6. `sync_all`, `rename` over the target, `sync_all` on the directory;
   the stamp is taken from the still open handle after the rename
   (Linux updates `ctime` on rename). Any error before the rename
   removes the temp file.

Fallbacks: a file with other hard links (`nlink > 1`), or one whose
directory refuses the temp file with `PermissionDenied`, is written in
place (truncate, write, `sync_all`), keeping inode, links, owner and
mode. When the directory allows it the new text is first written and
synced to a temp file, removed after the overwrite and kept if the
overwrite fails; without a writable directory the in-place write is
not crash-safe.

Outcomes (`Disk::saved`): `<name> saved` (`info` in the log) and the
document reads unmodified at the saved revision, even when it moved on
since; the failure messages above or `cannot save <name>: <reason>`
(`warn`).

**Forced saves and save as** (change
[022](../plans/changes/022-minibuffer-and-commands.md)). `:write!`
sends `Save { force: true }`: `file::save_over` skips the stamp
comparison, the way past `changed on disk; not saved`. `:write <path>`
sends `Save { rename: true }`; `Disk::save` resolves the path as for
`:open` (below), and a path equal to the document's own is a plain
save. Otherwise the job expects no file there: an existing one is
kept with `<name> exists; :write! to overwrite`, unless forced. On
success the document takes the path (`Editor::set_path`) and the new
stamp, so later saves and checks use the new file.

**Typed paths.** `:open` and `:write` paths are resolved in the binary
by `paths::typed`: `~` and `~/…` under `HOME` when it is absolute
(otherwise kept literally), then `std::path::absolute` against the
working directory, not canonicalised, as for the command line. A path
already open shows that document (`Editor::document_at`,
`show_document`) instead of reading the file again, so two documents
never race saves to one file. `:log` opens the log file through the
same path; with logging on stderr the message is `no log file, logging
to stderr`.

**Format on save** (change
[051](../plans/changes/051-lsp-navigation.md)). With `auto-format` on
for the document's language, the save is prepared at the command and
held while the document is formatted; it goes out with the formatted
text, or as prepared after a failure, a changed text or 5 s
([editing-model.md](editing-model.md#formatting)). Documents an edit
opened in the background (`Place::Hidden`) save like any other; they
are in no view, so sessions do not restore them.

**One save per document at a time.** `Disk` runs at most one save job
per document; a `write` while one runs is held, a newer held one
replaces it, and when the running one finishes the held one starts
with the stamp just returned. A held request not newer than the one
that finished is dropped. Two parallel saves could rename in either
order and leave the older text, and the second would see the first's
stamp as a change on disk.

## Stamps

`Stamp { dev, ino, len, mtime, ctime }` (nanoseconds), kept per
document by `Disk`, from the handle on open, save and reload. `ctime`
cannot be set from user space, so it catches rewrites that restore
size and mtime (`touch -d`, `git checkout`); `ino` catches tools that
rename a new file over the old one.

## Changes on disk

On `WindowEvent::Focused(true)`, and since change
[350](../plans/changes/350-reload-while-focused.md) when the watcher
([below](#watching-open-files)) sees an open file change, one blocking
job gets the document, version, path, stamp and a rope clone of every
document with a path and no save running (Glyph would otherwise see its
own write); for the watcher only of the files that changed. At most one
check runs, so an older result never comes after a newer one; those
asked for meanwhile wait as one (`disk::Checking`). It stats each file,
reads the changed ones and computes the reload change against the clone
(`file::diff`: one replace per run of changed lines, without the chars
both sides share at its ends, [core.md](core.md#diff); over
`WHOLE_FILE_LIMIT` one replace between the common start and end). Back
on the UI thread, skipping documents a save started on since:

- Unmodified and still at that version: `Editor::reload`, message
  `<name> reloaded` (none when the text is the same, e.g. after
  `chmod`). Cursors outside the changed lines stay on their text, also
  between two changed places; one undo step brings the old text back.
- Modified: message `<name> changed on disk`, once per state of the
  file (`Disk::told`); the stamp is kept, so the next save refuses.
- Deleted: message `<name> was deleted on disk`; the document reads
  modified and its next save creates the file. One without unsaved
  changes until then (`Disk::gone`) takes the file once it is back, as
  after switching to a branch without it and back: reloaded, or
  `<name> is back on disk` with the same text.
- Edited since the check and unmodified: checked again.

A dump is read again as a dump (`ReadAs::again` of its read-only
state), so it never flips to text on reload; only a file grown over
`HEX_LIMIT` reloads as text, with the size message.

The same focus gain also reads the
`HEAD` and index text of every document in a repository again, after
the disk check is started ([git.md](git.md#refresh)).

### Watching open files

Change [350](../plans/changes/350-reload-while-focused.md),
`files/follow.rs`. One more `watch::Watcher`
([git.md](git.md#watcher)), started with the first open file; not over
ssh, where nothing can be watched. After every batch of input and
answers `Followed::sync` compares the documents' paths with those
followed. Each open file is a key that watches folders, not the file,
since programs replace a file by renaming a new one over it:

- The folder of the file, its symlinks resolved. When the file is a
  symlink, also the folder of each file it leads to.
- When a folder is gone, the nearest one above it that is there, for the
  name that brings it back.
- `watch::Filter::Only` names the paths that count, and the watcher drops
  the rest on its task, so a build writing next to an open file never
  wakes the UI thread.

Changes of one file within 200 ms come out together. Each renews the
file's watch (`Watcher::watch_made`, the folders looked up on the
watcher's task), and the file is checked once the new watch is there
(`Watcher::announce`), so nothing written in between is missed; a newly
opened file goes the same way, for a change since it was read. A save by
Glyph is seen too, and its stamp is the one known: nothing happens.
`IN_Q_OVERFLOW` does this for every open file. When a watch fails, those
files keep the check on focus; the log says so, for the system's limit
of watches once.

## File operations

Change [074](../plans/changes/074-file-operations.md). The explorer's
keys and the `:explorer-move`, `:explorer-copy`, `:explorer-delete` and
`:explorer-new`
commands ([editing-model.md](editing-model.md#explorer)) build a batch
of `glyph_editor::FileOp`s: `Create { path, dir }`, `Rename`, `Copy`,
`Move { from, to }`, `Trash { path }`, `Remove { path }`. One batch
runs at a time (`another file operation is running`).

- Its way: `FileRequest::ResolveFileOps` (only for `:` commands: a target
  that is an existing directory, other than the source, takes the
  source's name inside it; looked up on a worker), then
  `LspRequest::WillRenameFiles` when it renames or moves (the servers'
  edits are applied one after another before anything moves,
  [lsp.md](lsp.md#file-operations)), then `FileRequest::FileOp`, carried
  out by `file_op::FileOpJob` on a blocking job and answered with
  `Editor::file_ops_done(op, FileOpsOutcome)`: the operations done in
  order, special files a copy left out, and the error that stopped the
  rest (`moved 2 of 3; cannot move target: permission denied`).
- Never written over: files with `create_new`, directories with
  `mkdir`, renames and moves with `renameat2(RENAME_NOREPLACE)`. A file
  system without it (`EINVAL`, `ENOSYS`, `ENOTSUP`) moves a file with
  `link` + `unlink` and refuses a directory; plain `rename` is never
  used. Missing parents of a target are made. A directory into itself
  or below itself is refused, a move into the directory it is in is
  said as such.
- Across file systems (`EXDEV`) a move copies, then removes the source
  only once the whole copy is made. A copy that fails removes what it
  made (only entries it created, never one that existed), and a source
  holding sockets, devices or pipes stays where it is, since the copy
  cannot carry them.
- Copies: directories recursively, links as links (never followed,
  dangling ones too), file permissions kept, data synced; sockets,
  devices and pipes are left out and named (`skipped 1 special file:
  sock`).
- Refused while a save of a document under a source runs (`a.rs is
  being saved`).
- Open documents follow on the UI thread: a document at or below a
  moved path takes its new path through `Editor::set_path` (language,
  server closed and opened again under the new URI), unsaved text
  stays unsaved, jumps and marks follow (closed spots too); `Disk`
  takes the new file's stamp, stat on the worker after the move
  (renames change `ctime`); the recovery file is written again with the
  new path; the session writes it next time. A trashed or deleted
  document reads as [deleted on disk](#changes-on-disk): modified, its
  stamp gone, the next save makes the file again.
- The explorer lists its directory again and selects the result.

## Trash

`crates/glyph/src/files/trash.rs` over the `trash` crate
([workspace.md](workspace.md#dependencies)), one entry per call so a
batch knows what was done. The crate picks the home trash
(`$XDG_DATA_HOME/Trash`, else `~/.local/share/Trash`) or the mount's
`$topdir/.Trash/$uid` / `.Trash-$uid`, writes the `.trashinfo`
(percent-encoded `Path`, local-time `DeletionDate`) with `create_new`
and moves the entry in under a free name (`a.rs`, `a.rs.2`, …). Before
the call Glyph refuses the root, a mount point (a directory on another
device than its parent) and the trash itself, and treats a directory
holding special files whose device differs from the home trash's as
taken by no trash, since the crate's fallback would copy it across
file systems. An error about a trash folder rather than the entry
means no trash takes it: the question `cannot trash <name>: <reason>;
delete it for good?  y / n` follows, and `y` sends `Remove` for that
entry and goes on with the rest. Restoring from the trash is not done.

## Known limits

- The stat-then-rename window: another writer between the check and
  the rename loses its change. Inherent without file locking.
- `rename` drops extended attributes, ACLs and SELinux labels; owner
  and mode are kept. Copying them needs `rustix` or `libc`.
- `ctime` also moves on `chmod`, so a permission change reads as a
  change on disk: a no-op reload for an unmodified document, a false
  conflict for a modified one.
- A save running when the window is closed twice is not waited for;
  the original survives the rename and a temp file may stay, reported
  on the next open of the file (above). A single close or `:quit`
  waits for it ([concurrency.md](concurrency.md)).
- A program that keeps a file open while it writes, such as a log,
  shows on focus or once it closes the file: `IN_CLOSE_WRITE` is
  watched, not every write.
- A folder above an open file that is renamed, or a symlink among those
  folders that is changed, is not seen before the next focus.
- Over ssh only focus gain checks the files.

## Crash recovery

Change [024](../plans/changes/024-crash-recovery.md),
`crates/glyph/src/recovery.rs`. Unsaved text survives a panic, a fatal
error and, up to the last pause, a kill.

**Session.** `<state dir>/recovery/<start-ms>-<pid>/` (`Paths::
recovery_dir`), made on the first write: built as
`.<start-ms>-<pid>.new/` (mode `0700`) with a `lock` file (`0600`)
locked by `File::try_lock` (`flock`), then renamed into place, so a
scan never sees a session dir whose lock is not held. The lock lives
as long as the process; the kernel drops it on any death. One
`<document id>.txt` per modified document, mode `0600`.

**File format.** One file keeps header and text consistent under the
rename:

```text
glyph-recovery 1
path /home/u/notes%20%25.txt     (or: path -)
encoding UTF-8                    (or: UTF-8 BOM)
written-ms 1762250103123

<the text, raw, without a BOM>
```

The path is percent-encoded: bytes outside printable ASCII, `%`
itself, and a lone `-` (which means no path), so non-UTF-8 paths are
exact. A header that does not parse is refused. Since change
[076](../plans/changes/076-ssh-remote.md) a remote Glyph writes
`glyph-recovery 2`, with a `target ssh://[user@]host[:port]` line after
`path`; a scan offers each Glyph only the entries of its own target
(none of version 2 to a local one), and another `glyph-recovery N` is
refused and left ([remote.md](remote.md#status-sessions-recovery)).

**Snapshot.** `Shared` (one `Arc`, made in `main`) holds the session
and an `Arc<Mutex<Vec<Entry>>>`: per modified, writable document its
id, path, encoding, version, a rope clone and whether the session's
file holds that version. `Recovery` on the UI thread rebuilds the list
after each input and each batch of worker results, outside the lock
(rope clones are a few `Arc` bumps), and swaps it in with one
assignment when something changed.

**Writer.** A blocking job writes the documents whose version is
unwritten (temp `.<id>.txt.<pid>-<n>`, write, `sync_all`, rename,
directory `sync_all`; the temp removed on failure) and removes the
files of documents saved, undone to the saved revision or closed.
Only the temp's creation and the rename hold the session lock. Timing
(`recovery::due`): 4 s after the last input once something is
unwritten, at most 60 s after the first unwritten change, at once for
restored documents; none while a job runs, so changes during one wait
for the next deadline; none with everything written, so an idle Glyph
never wakes. A failure logs at `warn` and shows `cannot write recovery
files: <error>` once per session; the next try waits for input, and a
document that failed with `StorageFull` waits for its next change, so
recovery never fills the disk `:w` needs.

**Panic hook** (`recovery::install_hook`, installed in `main` right
after logging): on the UI thread it first writes the snapshot's
unwritten documents (the snapshot with `try_lock`, a poisoned one
recovered; the session lock waited for at most 2 s); then on any
thread it logs `thread '<name>' panicked at <file:line:col>: <message>`
with `; N unsaved documents kept for recovery` and a forced backtrace,
at `error`, through `PanicLog`, which shares the logger's file and
uses `try_lock`; with the lock held (a panic inside the logger) or no
log file the line goes to stderr. Then the default hook runs. Worker
panics are logged but write nothing: they are caught and the editor
goes on. Text comes first, the log line second: a panic inside
`FileLogger::log` holds its mutex, and `log::error!` there would hang.

**Fatal exit.** When `app::run` ends with an error (display or GPU
lost, event loop failure), `main` writes the unwritten documents
synchronously, keeps the dir and prints `unsaved changes kept for
recovery` when there were any.

**Quit.** `:quit`, `:quit!` and closing the window remove the
session's dir after `Workers` are dropped; nothing is written after
that. A quit with a save still running (second window close) writes
what is unwritten and keeps the dir for the next start.

**Scan and offer.** At start and on `:recover` a blocking job lists
the session dirs (dot names and this session skipped) whose `lock`
`try_lock` gets: they are dead. Only headers are read. Dead dirs
without documents are removed silently; an unreadable file is logged
at `warn`, left on disk and not offered. At start the offer waits for
the start-up file's open result, so restoring that file meets its open
document; it opens behind any open prompt
([editing-model.md](editing-model.md#prompt)). `esc` keeps the files;
`:recover` or the next start offers them again.

**Restore** (`y`). A blocking job reads the texts, groups them by path
(oldest `written-ms` first) and diffs each against the one before
(`file::diff`), the first against the file at the path now, or the
document open there. Back on the UI thread `Editor::restore` applies
each as one sealed edit, so the document reads modified, `:w` saves
the recovered text and `u` shows the disk text; `Disk::restored` takes
the file's stamp, so `:w` checks the file as for any open document.
Message: `restored <n> documents`, then as they apply `<n> were
already saved` (text equal to the file: not opened), `<name> changed
on disk after the crash` (mtime newer than `written-ms`), `<name> is
<why> on disk, restored over empty text` or `cannot read <name>:
<error>, restored over empty text` (base unreadable or read-only), and
`cannot restore <name>: <error>` (unreadable text, or a read-only
document open at the path). Restored documents are written to this
session at once; the dead sessions' files go only after that write is
synced, so a second crash in between loses nothing.

**Discard** (`n`) removes the offered files, and each dead dir left
with nothing but its lock.

## Sessions

Change [045](../plans/changes/045-sessions.md), `crates/glyph/src/session.rs`
(files, writes) and `glyph_editor::session` (the saved types, snapshot,
restore and history merge, pure); the recent projects since change
[052](../plans/changes/052-recent-projects.md) (`glyph_editor::projects`,
`crates/glyph/src/project.rs`).

**Files.** All JSON (`serde_json`, pretty), mode `0600` in dirs
`0700`, starting with `"version": 1`:

- **Workspace**, one per project: `<state dir>/sessions/<key>.json`,
  `<key>` the FNV-1a 64-bit hash (basis `0xcbf29ce484222325`, prime
  `0x100000001b3`; `std`'s `DefaultHasher` is not stable across
  releases) of the project root's bytes, the root `walk::project_root`
  gives the file picker, in 16 hex digits. A remote root hashes its
  `ssh://` authority and a NUL first (`key_in`, change
  [076](../plans/changes/076-ssh-remote.md)), so it never shares a key
  with a local root of the same path. The file names the root
  again; another root reads as no workspace. Since change
  [115](../plans/changes/115-linked-windows.md) it holds `windows`, a
  list in opening order of `{"layout", "focused", "docks",
  "focus-panel"}`, `active` (the index of the window commands acted
  in) and the marks once; a file of the shape before (`layout` at the
  top) is not used, told once and replaced by the next write (still
  `"version": 1`, which stays until 1.0). Per window it holds the layout tree
  (`{"split": {"axis", "children", "weights"}}` / `{"view": …}`;
  without `weights`, as before change
  [274](../plans/changes/274-resize-and-move-splits.md), the children
  are equal), the focused
  view's index in leaf order, per view its path, selection (ranges as
  `[anchor, head]` char offsets and the primary's index), top line and
  jump list (entries and position), and the marks; every spot as path,
  selection, line and grapheme column. `inlay-hints` is there only when
  `space t i` chose other than the setting (change [286](../plans/changes/286-lsp-inlay-hints.md)).
- **History**, one for every project: `<state dir>/history.json`. The
  `:`, search and, since change
  [275](../plans/changes/275-pipe-to-shell.md), `shell` command histories
  (100 lines each; `shell` may be missing), the registers `a`–`z`
  and `"` (one string per range; none over 64 KiB in all; `_`, `+`,
  `*` and `/` never), and up to 50 palette labels of commands run from
  the palette, newest first. Since change
  [081](../plans/changes/081-picker-foundation.md) also `picker`, the
  accepted queries of each picker kind (`{"files": […], "buffers": […]}`,
  100 each, oldest first), and `frecency`, the files looked at
  (`[{"path": …, "count": …, "last": …}]`, absolute paths as below,
  the count a number, `last` Unix seconds, at most 2 000); both may be
  missing, as in files written before. Registers land in the file as
  typed, so a yanked password does too, as with Vim's `viminfo`.
- **Trusted folders**, those the user lets a coding agent start in
  ([agents.md](agents.md#trust)): `<state dir>/trusted-folders.json`, a
  list of paths with links resolved, written only on a yes.
- **Accounts of a coding agent** last chosen in each project
  ([agents.md](agents.md#accounts)): `<state dir>/agent-accounts.json`, an
  object of project root to config folder, both encoded as below. Written
  on a choice only. It holds no login.
- **An empty folder** `<state dir>/agent-usage/`, mode `0700`, in which an
  agent runs that is only asked about usage
  ([agents.md](agents.md#usage-and-limits)). Glyph writes nothing there.
- **Conversations with an agent** and the states of the project saved for
  their reviews ([agents.md](agents.md#resuming)):
  `<state dir>/agent-snapshots/<time>-<pid>/`, mode `0700`, one folder
  for a conversation, with git objects and copies of the index. They hold
  the project's untracked files that are not ignored.
  `conversation.json` there, `{"version": 1, "root": …, "conversation":
  {"session": …, "first": …, "used": …, "account": …, "review": …}}`, holds
  what is needed to take the conversation up again, not its text.
  `account` is the config folder of its account, left out when no accounts
  were named; a Glyph from before change
  [365](../plans/changes/365-agent-accounts.md) leaves a file with it alone. It is written on a
  worker when something of it changed, and by the quit when that did not
  run yet. One of another version, or that cannot be read, is left alone
  with a log line. Glyph holds the folder's `lock` while the conversation
  is open, so that no second Glyph opens it. A folder without
  `conversation.json` goes when the conversation is closed or, left by a
  crash, when the next one makes its folder; so does one whose
  `conversation.json` was not written for 30 days.
- **Comments for an agent** not sent yet
  ([agents.md](agents.md#comments)): `<state dir>/agent-comments/<key>.json`,
  one file per project, `key` as for its workspace, `{"version": 1,
  "root": …, "comments": […]}`, gone with the last comment. Written when a
  comment changes and when a file with one is saved or closed, on a
  worker, and by the quit when that did not run yet. Read once, when the
  project is entered. A file that cannot be read is
  told and never written over. Two Glyphs in one project do not see each
  other's comments; the last one to write wins.
- **Recent projects**, one for every project: `<state dir>/projects.json`,
  `{"version": 1, "projects": [{"root": …, "last-used": …}]}`, newest
  first, each project once, at most 50, `last-used` in Unix seconds.
  Since change [177](../plans/changes/177-recent-remote-projects.md) an
  entry is keyed by `ProjectAt { target, root }`: a project on an ssh
  host also has `"target": "ssh://[user@]host[:port]"` (its authority),
  local ones are written as before. Still version 1, with no reader
  for an older shape: a build before 177 refuses a file holding a
  remote entry and replaces it on its next write. A
  project is recorded when a document with a path opens (start-up
  file, `:open`, pickers, restored session; not a document that was
  already open, not recovery): the binary finds, on the read worker,
  the file's nearest ancestor holding `.git` (a dir or a worktree's
  file), else takes the session's project root when the file lies
  under it and the root is neither `/` nor `$HOME`
  (`project::recorded_root`); a file outside both records nothing. A
  remote Glyph records its place's root under the same rule, with the
  remote home for `$HOME` (`project::under_root`,
  [remote.md](remote.md#recent-remote-projects)).
  `Editor::touch_project(at, now)` puts the project first; when another
  one's time is not older than `now`, one second past that, so the order
  survives a merge however the clock moved.
- Paths are stored exactly as recovery headers write them (bytes
  outside printable ASCII and `%` as `%XX`, `glyph_editor::path_text`,
  shared with recovery), so non-UTF-8 paths survive and the JSON stays
  ASCII.
- A file of another version, invalid JSON or a wrong shape is not
  used: logged at `warn`, shown once at start as `cannot read the saved
  session: <error>` (or `… history …`, `cannot read the recent
  projects: <error>`), left on disk, replaced by the next write.

**What is kept.** Views on documents without a path (scratches) are
left out as if closed (`Layout::remove`, so their splits
collapse); with no view left the workspace file is removed. Jump
entries and marks on such documents go too. A view still waiting for a
restored file is kept as saved. Undo history and unsaved text are not
kept; recovery keeps unsaved text.

**Writing.** One blocking job writes the files: per file a temp
`.<name>.<pid>`, write, `sync_all`, rename, dir `sync_all`; the temp
goes on failure. `Saver` starts one when idle, at recovery's deadline
(4 s after the last input, at most 60 s under steady input), only when
the snapshot differs from the last one written (closing a window drops
it from the next write); no input, no deadline,
so an idle Glyph never wakes for it. At quit (`UiRequest::Quit`, the
window close) `exit()` takes the snapshot and `run` writes it after the
event loop is gone, ordered after any idle job by a shared sequence
number ([concurrency.md](concurrency.md)). A fatal error or a crash
leaves the last idle write. A failure is logged at `warn` and shown
once per run as `cannot save the session: <error>`; the next try waits
for input. The projects file is written also when Glyph started with a
file, and only when the merge changes what is on disk (no file is made
for an empty list).

**Switching project** (change
[157](../plans/changes/157-switch-project-in-place.md)). A switch
writes the left project's session at once on the main thread
(`Saver::switch`: a job of the next sequence number, so an idle job of
the left project still running writes nothing after it), then the
`Saver` holds the new root's files (`Files::with_root`, the same
history and projects files). The new root's workspace is read alone
(`session::load_workspace`), only with `restore-session` on; the
history and projects already in memory are merged at the next write.

**Two Glyphs.** The workspace is last writer wins. The history file is
read again at every write and merged: per list the file's lines not in
this run's, then this run's, one of each line (the newest), the oldest
cut past the cap; registers this run set take its value (or go when
it emptied them or they grew past 64 KiB), the others keep the file's;
picker queries per kind as the lists. Merging the result again gives
the same, so idle writes repeat it safely. File visits are the
exception (change 081): this run's counts are added to the file's, the
newer `last` kept, then aged as the editor does (past a sum of 10 000
each count times 0.9, those under 1 dropped) and cut to the 2 000 best
scored at the newest time. So a count is added once, the writes share
with the sequence number the visits already written, and each write
adds only the counts since (`frecency::unwritten`). The projects file is merged too: union by target and root, the newer
`last-used` kept, newest first (ties by target, then root), cut to 50;
the same whichever side is which. A project this run dropped (chosen
and found gone, or forgotten with `A-d`) stays off unless the file's
entry for it is newer than the time it had when dropped
(`RunProjects::forget`).

**Restoring.** `main` reads the files after the config, before the
window. The history always seeds the editor (`seed_history`), so `up`
in a prompt and `"ap` work from the first key. The recent projects
seed it too (`seed_projects`), each local root checked with `is_dir`
then (`gone_projects`; remote ones never are); the gone ones stay in
the list and the file but out of the picker until a document of theirs
opens again. The workspace is read
only when Glyph starts without a file and `restore-session` is on
([config.md](config.md)); with a file it is neither restored nor
written, so `glyph notes.txt` never replaces the project's layout.
`Editor::restore_session` opens every saved window and rebuilds each layout with every view on one
empty scratch, the saved view focused, jump entries and marks as
closed spots, then queues one `FileRequest::Open { place: Place::Restored }`
per path. Until its file is there a view's status line names it and,
after 300 ms, its pane says `opening <name>…`; the loader counts them
as `opening 3/12 files` (change
[192](../plans/changes/192-activity-loader.md), [ui.md](ui.md#loader)). A path that fails to open (missing, unreadable, a directory)
closes its views instead of opening `new file`; the last view shows an
empty scratch under the dashboard (shown after the last answer). After the last answer: `<n> files from the last session
could not be opened` (`1 file …`), each logged with its error. The
start-up recovery offer waits for every restored open, so a crashed
document meets the document the workspace reopened at its path.

## Undo histories

Change [273](../plans/changes/273-persistent-undo.md),
`crates/glyph/src/undo.rs`, with the bytes in
`crates/glyph-editor/src/undo_file.rs`. With `undo-history` on
([config.md](config.md)), undo reaches edits of earlier runs.

- `<state dir>/undo/<key>` (dir `0700`, file `0600`), the key being the
  [session](#sessions) key of the file's canonical path, so links share
  one. A remote Glyph's files stay local under the host's authority and
  the path as opened: the host may be gone when they are written.
- Format: the line `glyph-undo 1`, then three little-endian `u64`s (the
  text's length in bytes, its FNV-1a hash, the hash of the rest), then
  the history ([core.md](core.md#history)). The text is without a byte
  order mark. The history holds deleted text, hence the modes.
- Kept at the revision on disk: edits not saved when the document
  closed are a redo away. Cut to 16 MiB (`UNDO_BYTES`) and to edits of
  the last 90 days (`UNDO_AGE`), oldest first; with nothing left the
  file goes. At start a worker removes files not written for 90 days,
  also with the key off.
- Written after each save, when a document closes and at quit, only
  when its text, saved revision or path changed since. Not for
  read-only and generated documents, scratches, and a document whose
  file was deleted.
- Read with the file on open, by `hex_toggle` going back to text and
  by crash recovery, whose restored text becomes one more step. A
  history whose length or hash is not the text's, a damaged one or one
  of another format version is ignored with a `debug` line and stays
  until the next write.
- A failed write logs at `warn` and says `cannot keep the undo history:
  <error>` once per run.
- Two Glyphs with one file open: the last writer wins.

## Logging

Facade: `log`. Only the binary depends on it now; other crates add the
edge when they first log. Pure crates may log through the facade, since
it does no I/O itself.

`FileLogger` (`crates/glyph/src/log_file.rs`):

- File: `<state dir>/glyph.log`, opened for append.
- Rotation: when the file is at least 1 MiB, at open or after a write,
  it is renamed to `glyph.log.1` (replacing it) and a new file opened.
  At most about 2 MiB on disk.
- Line: `2026-11-02T10:15:03.123Z INFO 12345 glyph: message` — UTC time
  with milliseconds (truncated), level, pid, target, message, one
  newline. The date comes from `SystemTime` with Howard Hinnant's
  `civil_from_days`; no time crate.
- Each line is one `write_all` under a `Mutex`, no buffering, so lines
  reach the file before a crash. A poisoned lock is recovered.
- Level: `GLYPH_LOG` = `error`, `warn`, `info`, `debug`, `trace` or
  `off`, any case, wins for that run; unset or empty means the
  `log-level` of `config.toml` ([config.md](config.md#configtoml)),
  default `info`; another value is ignored with a warning line naming
  it. Logging starts at the `GLYPH_LOG` level or `info` and is set to
  the final level once `config.toml` is read.
- If the state dir or file cannot be used, the same format goes to
  stderr, after one warning line saying why. Logging never stops the
  editor starting.
- Other crates' records (target not `glyph`, `glyph::…` or
  `glyph_…`: `wgpu_core`, `naga`, `winit`, `calloop`, …) pass only at
  `warn` or worse, unless the level is `trace`, which shows everything
  for a driver bug. No extra `GLYPH_LOG` syntax.

On start `main` logs the version and the log path at `info`, config
problems at `warn`, then the three dirs and the keymap size at `debug`
(after the final level is set). The window adds: at `info` the GPU
adapter, driver and backend, the present mode chosen, and `window
closed`; at `debug` each surface configuration (size, format, mode),
scale factor changes, `Occluded`, startup to first frame and key to
present in µs; at `warn` an invalid `GLYPH_PRESENT_MODE`, a forced
present mode the surface does not offer, and surface timeouts. No line
per idle or blink frame. Fatal errors (no Wayland display, no window,
no GPU adapter, device or surface failure) go to the log at `error`
and to stderr, and the exit code is 1.

`GLYPH_PRESENT_MODE` (`mailbox` or `fifo`, any case) forces the present
mode ([render.md](render.md#frame-pacing)); unset or empty means `Fifo`.

## Open risks

- Recovery locks rely on `flock`; on an NFS home shared between hosts a
  live session on another host can look dead and be offered.
- `/proc/<pid>` across PID namespaces (a container and the host sharing
  a directory) can call a live save's temp stale; it only produces a
  message.
- A writer pass rewrites a whole document: a 1 GB document costs 1 GB
  of I/O per pause. Not measured yet; if it hurts, large documents get
  only the 60 s rule.
- Writes hit the file on the calling thread (the UI thread later). Fine
  at current volume; if a change logs per keystroke or frame, move
  writes to a logger thread.
- Two instances rotating at once may lose a few lines; the pid shows
  which instance wrote a line.
- A session snapshot is built and serialized on the UI thread at each
  idle write; cheap for a few views, not measured for many splits with
  full jump lists. If it shows in a profile, a change counter in
  `Editor` can skip unchanged builds.
- Session files are not locked between two Glyphs: the workspace is
  last writer wins, the history is merged.

## Planned

| Item | Where |
|---|---|
| Signal handlers (`SIGTERM`, `SIGHUP`): need `unsafe` or `signal-hook`; the 4 s writer bounds the loss meanwhile | Later change |
| Config keys for the recovery delays or to turn recovery off | Later change |
| Removing stale save temps automatically | Later change |
| Encodings other than UTF-8 | Later change |
| `tracing` spans across threads with a viewer: not adopted for profiling (change [029](../plans/changes/029-profiling.md)) | When worker pipelines need nested spans |
