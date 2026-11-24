# Change 072 Implementation Plan — Hex view for binary files (experiment)

Binary files open as a read-only hex dump instead of lossy text, and
`exp_hex_toggle` switches any file between its text and its hex dump.
Viewer only: no byte editing. Experiment `hex`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [files.md](../../architecture/files.md#reading-files)
(the read, `ReadOnly`), [config.md](../../architecture/config.md#experimental-features),
[core.md](../../architecture/core.md#limits).

## Scope recap

In scope:

- **Dump format**, the layout of `hexdump -C`, 16 bytes a row:
  `00000000  7f 45 4c 46 02 01 01 00  00 00 00 00 00 00 00 00  |.ELF............|`.
  Offset as 8 lower-case hex digits, two groups of 8 bytes, the ASCII
  column showing `0x20`–`0x7e` as themselves and every other byte as
  `.`. The last row is padded with spaces so its ASCII column lines up.
  An empty file gives an empty document. Rows end in `\n`.
- **Opening**: with the experiment on, a file the read marks binary (a
  NUL in the 8 KiB head) opens as its dump. Invalid UTF-8 without a NUL
  stays lossy text as today (mostly text; the toggle reaches the dump).
- **Size cap**: files up to 32 MiB get the dump. A larger binary file
  opens as lossy text as today, with the message `<name> is too large
  for the hex view (over 32 MiB)`.
- **Document**: the dump is a normal read-only document with a new
  `ReadOnly::Hex` (reason `hex view`), so edits, saves, recovery and
  formatting already refuse it. It gets no language: no highlighting,
  no language server, also when the file is `foo.rs` toggled to hex.
  Message on open: `<name> is read-only: hex view, <N> bytes`.
- **Command** `exp_hex_toggle` (palette, `:exp-hex-toggle`, no default
  key): on the focused document with a path, re-reads the file and
  shows it as dump if it is text, as text (lossy, read-only as today)
  if it is the dump. Refused with a message for a modified document
  (`save or undo the changes first`) and for one without a path (`no
  file name`). Over the cap: the size message, document unchanged. The
  view keeps its line when it can (clamped), selections reset to its
  start.
- **Reload**: a dump document whose file changed on disk is read again
  as a dump (focus check), so it never flips to text.
- Motions, search, selections, yank and the pickers work on the dump
  text as on any read-only document.
- **Docs**: `files.md`, `config.md` (experiment table),
  `editing-model.md` (commands), `CHANGELOG.md`.

Out of scope:

- Editing bytes, insert or overwrite, saving.
- A byte-backed view (cursor stepping by byte, hex and ASCII columns
  moving together, a highlight for the byte under the cursor).
- Files over 32 MiB (windowed reads).
- Searching for byte sequences across rows, a `goto offset` command.
- Keeping a toggled text file in hex across a session restore: it
  reopens as the read decides (a binary file as dump again).

## Sources of truth

- `hexdump -C` / `xxd` output for the layout; `crates/glyph/src/file.rs`
  (`read`, `HEAD`); `ReadOnly` in `crates/glyph-editor/src/document.rs`;
  `Experiments` in `crates/glyph-config/src/experimental.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | `hex`, command `exp_hex_toggle`; kept if the maintainer uses it on real binaries over a few weeks without missing a byte cursor | A new view kind; how far the text dump goes needs daily use to judge |
| Representation | Dump built as text into a read-only document | Motions, search, selections, yank, scrolling and rendering work unchanged; a byte-backed document model is a large change and editing is out of scope. If kept, a byte view is a later change |
| Layout | `hexdump -C`, 16 bytes a row | Familiar; offsets and ASCII readable at a glance; fits 80 columns (78 chars) |
| Which files open as dump | NUL in the head only | Same rule that marks `Binary` today; invalid UTF-8 files are mostly text |
| Cap | 32 MiB of file, about 158 MiB of dump | The dump is ~4.9 times the bytes; 32 MiB keeps the rope well under the 256 MiB whole-file limit and open under 1 s (measured in Phase B) |
| Where the format lives | `glyph-editor/src/hex.rs`, pure, building the rope with `RopeBuilder` row batch by row batch | No I/O, testable alone; no full intermediate `String` |
| Read-only reason | New `ReadOnly::Hex` | Existing refusals (edit, save, recovery, format) apply with no new checks |
| Toggle needs a re-read | Yes, from disk, on the read worker | The text document holds no bytes for binary files (lossy); disk is the truth |
| Version bump | Next patch, untagged | New feature, off by default |

## Files created / modified

Created:

- `docs/plans/changes/072-hex-view.md` (this file)
- `crates/glyph-editor/src/hex.rs`

Modified:

- `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS` gets `hex`)
- `crates/glyph-editor/src/lib.rs`, `document.rs`, `editor.rs`,
  `commands.rs`, `request.rs`
- `crates/glyph/src/file.rs`, `disk.rs`, `app.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/files.md`, `config.md`, `editing-model.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Dump

1. `hex::dump(bytes) -> Rope` and `HEX_LIMIT` (32 MiB), unit and
   property tests.

## Phase B — Opening

1. `ReadOnly::Hex`; no language for hex documents.
2. `file::read` takes the mode (text, or hex when binary and the
   experiment is on, or hex forced); over the cap falls back to lossy
   text and says so in `Loaded`.
3. `Disk::opened` messages; the focus reload keeps the mode.
4. Measure open time and peak memory of a 32 MiB random file (bench
   profile, dev container); lower the cap if over 1 s.

## Phase C — Toggle and docs

1. `exp_hex_toggle`, `Request::Reread { document, hex }`, the binary
   reads on a worker and replaces the document's text and read-only
   state, view line clamped.
2. Docs, changelog, version, roadmap row, plan status.

## Tests

- Dump: empty, 1 byte, 15, 16, 17, 32 bytes; every byte value's ASCII
  column; offset of row 2 and of the last row; padding of the last row;
  `proptest`: row count is `ceil(n / 16)`, every row 78 chars, parsing
  the hex columns back gives the bytes.
- Read: binary file with the experiment as dump with `ReadOnly::Hex`,
  without it as today; invalid UTF-8 stays text; a file at the cap as
  dump, one byte over as text with the size flag; forced hex of a text
  file; a BOM file forced to hex shows the BOM bytes.
- Editor: hex document has no language and no server request; edit and
  save refused with the reason; recovery skips it.
- Toggle: text to dump and back, modified refused, scratch refused,
  over the cap refused, the view line clamped; the command absent with
  the experiment off.
- Disk: focus reload of a changed dump file stays a dump.
- `make ci`.

## Definition of done

- Binary files open as dump with the experiment on; toggle works as
  above; off, nothing changes.
- Version bumped one patch, `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "**Experimental:** with `[experimental]
  hex = true`, binary files up to 32 MiB open as a read-only hex dump,
  and `exp_hex_toggle` switches a file between text and hex."
- Experiment row in `config.md`, docs updated, roadmap row and plan
  status filled, `make ci` passes.

## Open risks to watch during implementation

- Peak memory of the read: file bytes, rope and the lossy text path
  must not all live at once; read bytes once and build only what the
  mode needs.
- Long-line and grapheme rules: the dump is ASCII only, so no risk
  from content; check the gutter and scrollbar with 2 M rows.
- `ReadOnly` matches elsewhere (`editor.rs`, `workspace_edit.rs`)
  must get the new variant without changing their behaviour.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `:exp-hex-toggle` | `:exp_hex_toggle` | Registered commands run on the `:` line by their own name; no command anywhere takes a dashed alias |
| No language and no server for a dump | Also no git changes (`ask_git` skips `Hex` documents) | The base from `HEAD` is the file's text, so the gutter would mark every row of the dump as changed |
| `Request::Reread { document, hex }` | `Request::Reread { document, version, path, hex }` | The worker needs the path, and a result for a document edited since must be dropped |
| Files: `glyph-editor` and `glyph` only | Also `glyph-core` (`RopeBuilder` re-exported beside `Rope`), `git.rs`, `recovery.rs`, `lsp.rs`, `module_path.rs` (`ReadAs::Text`) | `glyph-editor` reaches ropey only through `glyph-core`; every `file::read` caller names its mode |
| Toggle message for text | `<name> as text`, or why it is read-only | The plan named no message for going back to text |
| Reload never flips to text | A dump whose file grew over 32 MiB reloads as text with the size message; `Editor::reload` asks for language and git again when the hex state changes | The dump cannot hold it; same rule as opening |
| Test: a file at the cap as dump | At-the-cap test through `read_limited` with a 100-byte limit; the real cap is tested one byte over | A real 32 MiB dump took 4.5 s in the debug test profile |
| Every row 78 chars, last row padded so its ASCII column lines up | The short last row pads the hex columns, and then with spaces after its closing bar | Both rules of the scope hold, and a space inside the bars would read as byte `0x20` |
| Measure in Phase B | 32 MiB random file: 0.42–0.67 s, peak RSS about 219 MiB (bench profile, dev container, temporary test not kept) | Under 1 s, so the cap stays |
| `finished` in `app.rs` | `#[allow(clippy::too_many_lines)]` (101 lines), as `requests` has | One more outcome arm |

## Status

Planned 2026-11-07. Implemented 2026-11-24 in 0.11.33 (untagged).
The gutter and scrollbar with 2 M rows were not checked by eye in this
change; the scene tests do not cover a dump that long.

| Deferred | Why | Where it would go |
|---|---|---|
| Byte editing | Viewer only asked for | Later change if the experiment stays |
| Byte-backed view, byte cursor | Large model change | Later change if the experiment stays |
| Files over 32 MiB | Needs windowed reads | Later change if asked |
| Byte search, `goto offset` | Not asked for | Later change if asked |
