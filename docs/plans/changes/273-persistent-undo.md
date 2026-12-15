# Change 273 Implementation Plan — Undo history kept across runs

A file's undo tree is saved when its document closes or Glyph quits
and restored when the file is opened again unchanged, so `u` reaches
edits from earlier runs.

Deferred in changes [005](005-undo-tree.md),
[024](024-crash-recovery.md) and [045](045-sessions.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md) (`History`),
[files.md](../../architecture/files.md) and the state directory of
change [002](002-logging-and-paths.md).

## Scope recap

- On close, quit and save, a document with a file and history writes
  `$XDG_STATE_HOME/glyph/undo/<hash of the canonical path>`: a format
  version, the file's length and content hash, and the revisions
  (transactions, selections, wall-clock times, parent links).
- On open, a history file whose length and hash match the file on disk
  is loaded; otherwise it is ignored and replaced on the next write.
- `undo-history = true` in `config.toml` turns it on; histories older
  than 90 days or larger than 16 MiB are not written (oldest revisions
  dropped first until it fits). Written through a temp file and rename.
- Remote projects keep their histories locally under a host part of
  the key.

Out of scope: histories of unsaved scratch documents, merging a
history with a file changed outside Glyph.

## Sources of truth

- `crates/glyph-core/src/history.rs`.
- Vim `undofile` (content check), Kakoune's lack of it.
- Memory rule: before 1.0 an incompatible format keeps its version and
  gets no reader for old files.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Default | On | Losing history on close is the surprise; the cap bounds disk use |
| Match | Length and content hash of the file | A file changed elsewhere must not get a wrong history |
| Times | Wall clock (`SystemTime`) saved beside `Instant` | `Instant` means nothing across runs; `:earlier 1d` (change 272) needs it |
| Format | `postcard` or the session format's encoder, versioned | Compact binary; the choice is recorded in `workspace.md` if a dependency is added |
| Old formats | Ignored, no compatibility reader before 1.0 | Maintainer's rule |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-core/src/history.rs` (serialize, wall-clock times),
  `crates/glyph-editor/src/undo_file.rs` (new), `src/document.rs`,
  `crates/glyph/src/` file jobs (write on a worker),
  `crates/glyph-config/src/config.rs` (`undo-history`).
- `docs/architecture/core.md`, `files.md`, `config.md`, `code-map.md`,
  `workspace.md` if a dependency is added; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — History encoding

Round-trip of `History` with property tests.

## Phase B — Save and load

Write on close / quit / save on a worker, load on open with the match
check, caps, config key.

## Tests

- Round trip of random histories equals the original.
- Edit, close, reopen: `u` restores the edits; file changed on disk in
  between: no history.
- Cap: a history over 16 MiB drops its oldest revisions.
- A corrupt or old-version file is ignored without an error dialog.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Histories survive a restart as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Quit time: writing large histories must not delay closing; write on
  save and close, quit writes only dirty ones.
- Huge files: hashing on open costs a read; reuse the read the open
  already does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
