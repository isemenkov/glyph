# Files, crash safety and logging

Written 2026-11-01. Neither earlier research doc covers how files are
read and written, or what happens when Glyph crashes. A "stable" editor
is judged mostly on these.

## Reading

| Case | Proposal |
|---|---|
| UTF-8 | Normal path |
| UTF-8 with BOM | Strip it, remember it, write it back |
| Invalid UTF-8 | Do not open silently changed. Open read-only with a status message, or offer a decode. Lossy replacement (`U+FFFD`) would corrupt the file on save |
| Other encodings (Latin-1, UTF-16) | Out of scope at first; `encoding_rs` (used by Helix) if needed later |
| Line endings | Detect from the first lines (LF / CRLF), keep it per document, write it back. Show in the status bar |
| Binary files (NUL in the first 8 KiB) | Refuse or read-only |
| Huge files | Read on a worker, show progress; size limit per `core.md` |

The status bar shows "encoding" in `ui.md`; with only UTF-8 this is
"UTF-8" / "UTF-8 BOM".

## Writing

Atomic save, as most editors do it:

1. Write to a temporary file in the same directory
   (`.<name>.glyph-<random>`).
2. `fsync` the file.
3. Copy permissions (and owner, if allowed) from the original.
4. `rename` over the original; `fsync` the directory.

Edge cases:

- **Symlinks:** resolve the link and replace the target, not the link.
- **Hard links:** rename breaks them (the other name keeps the old
  content). Detect `nlink > 1` and write in place instead.
- **No write permission on the directory but on the file:** fall back
  to writing in place.
- **File changed on disk since opening:** compare mtime and size (or a
  hash) before saving; ask before overwriting.

## Changes outside the editor

Detect files changed by `git checkout` or a formatter:

- `inotify` through the `notify` crate on a worker, or check on focus
  gain only (simple, no extra dependency).
- Proposal: check mtime on window focus and before save. A buffer
  without unsaved changes reloads silently; one with changes asks.
  `notify` only if this proves too coarse.

## Crash safety

The goal "stable and low-maintenance" has no mechanism yet.

- **Panic hook:** on panic, write every modified buffer to a recovery
  file under `$XDG_STATE_HOME/glyph/recovery/`, then let the panic
  continue. The hook must not touch the GPU or `winit`.
- **Periodic recovery files:** every N seconds of idle after an edit,
  write unsaved buffers on a worker (rope clone). Covers kills and
  power loss, which a panic hook does not.
- **On start:** if recovery files exist, list them and offer to
  restore or discard.
- `panic = "abort"` in release: no unwind, smaller binary, but the
  hook still runs. The workspace sets `unwrap_used = "deny"`, so most
  panics would be bugs in dependencies or index arithmetic.

## Logging

| Option | Notes |
|---|---|
| `log` + a small file logger | Smallest; enough for an editor |
| `tracing` + `tracing-subscriber` | Spans help profile (phase 3) but larger dependency tree |

Proposal: `log` facade in all crates (pure crates may log without
doing I/O themselves), a file logger in the binary writing to
`$XDG_STATE_HOME/glyph/glyph.log`, rotated by size. Revisit `tracing`
with profiling in phase 3. A `:log` command opens the log in a buffer.

## XDG paths

| What | Where |
|---|---|
| Config | `$XDG_CONFIG_HOME/glyph/` (already decided) |
| Log, recovery, sessions, history | `$XDG_STATE_HOME/glyph/` |
| Grammar build cache (if runtime grammars) | `$XDG_CACHE_HOME/glyph/` |

Std reads the variables; no crate needed (`dirs` is not worth it for
three paths on one platform).
