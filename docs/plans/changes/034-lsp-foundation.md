# Change 034 Implementation Plan — LSP foundation

Step S22 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support).
Glyph starts the language server a language names in `languages.toml`,
keeps every open document of that language in sync with it, and shows
the diagnostics it publishes: underlined in the pane, as a sign in a
new one-column gutter, as a message in the status bar when the cursor
is on one, and reachable with `] d` / `[ d`. `glyph-lsp` is the sans-io
client (framing, hand-written protocol types, request matching,
capabilities); the binary spawns the servers, runs one client per
server on the workers and restarts a crashed one with backoff.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md),
[concurrency.md](../../architecture/concurrency.md) (workers, messages
only, stale results by version),
[core.md](../../architecture/core.md) (positions, `Encoding`, change
sets), [config.md](../../architecture/config.md#languagestoml),
[ui.md](../../architecture/ui.md#components) (`Gutter`, `EditorPane`
inline diagnostics), [workspace.md](../../architecture/workspace.md)
(pure crates, `glyph-lsp` has no edges) and the research note
[Search, picker, grammars and LSP crates](../../research/Search%2C%20picker%2C%20grammars%20and%20LSP%20crates.md)
(position encoding, process groups; its `lsp-types` proposal is not
taken, see Decisions), and changes
[031](031-search-and-replace.md) and
[032](032-tree-sitter-highlighting.md) (one-job pattern, `input_edits`
as the model for converting change sets).

## Scope recap

In scope:

- **Dependencies** (Decisions): `serde_json` 1.0.154 with
  `raw_value` in `glyph-lsp` and `glyph-config`, `serde` (already in
  the workspace) in `glyph-lsp`; `rustix` 1.1.6 with `process` in
  `glyph` (killing a process group); processes through
  `smol::process` (the `async-process` re-export already in the
  tree). No `lsp-types`.
- **`glyph-lsp`** (pure, no threads, no I/O, no Glyph crate edges):
  - `Framer`: `Content-Length` framing both ways. `feed(&[u8])`
    accepts any split, yields whole message bodies; a bad header is an
    error naming it, and the stream resynchronises at the next
    `Content-Length`. Bodies capped at 64 MiB.
  - `protocol` module, hand-written serde types for exactly the
    messages this change sends or reads, in LSP 3.17 field names:
    - JSON-RPC envelope: one `Message` struct (`id`, `method`,
      `params`, `result`, `error`) whose payloads are
      `Box<RawValue>`, so a body is decoded once into the envelope and
      the payload only once its method or pending request is known.
      `Id` is a number or a string.
    - Out: `InitializeParams` with the capabilities below,
      `DidOpenTextDocumentParams`, `DidChangeTextDocumentParams`
      (`TextDocumentContentChangeEvent` with or without `range`),
      `DidSaveTextDocumentParams`, `DidCloseTextDocumentParams`,
      answers to server requests.
    - In: `InitializeResult` (only `capabilities.positionEncoding`,
      `capabilities.textDocumentSync` as number or options,
      `serverInfo`), `PublishDiagnosticsParams` (`uri`, `version`,
      `diagnostics` with `range`, `severity`, `code` number or string,
      `source`, `message`), `LogMessageParams` /
      `ShowMessageParams`, `ResponseError`.
    - Reading is lenient: unknown fields ignored, unknown enum
      numbers kept as `Other(n)` (severity shown as information), a
      payload that fails to decode is logged with its method and
      skipped; the stream goes on.
  - `Client`: one per server, a state machine with `outgoing() ->
    Vec<u8>` and `receive(body) -> Vec<Event>`. Builds `initialize`
    (client info, root URI and one workspace folder, capabilities:
    `general.positionEncodings: ["utf-8", "utf-16"]`,
    `textDocument.synchronization.didSave`,
    `textDocument.publishDiagnostics.versionSupport`), sends
    `initialized` after the answer and holds document notifications
    until then. Tracks the negotiated encoding (UTF-16 when the
    server names none) and the sync kind (incremental, full, or none:
    then no `didChange`). Request ids from a counter, pending requests
    matched by id; an answer to an unknown id is logged and dropped.
  - Server-to-client requests answered so no server waits:
    `window/workDoneProgress/create` and `client/registerCapability`
    with `null`, `workspace/configuration` with one `null` per item,
    anything else with `MethodNotFound`.
  - Events: `Ready { encoding }`, `Diagnostics { uri, version, items
    }`, `Log { level, text }`, `Failed(reason)` (initialize error),
    `Exited` (`exit` sent).
  - `uri_from_path` / `path_from_uri` for `file://` URIs with
    percent-encoding (RFC 8089 / 3986, own ~40 lines); URIs stay
    `String`s.
- **`glyph-config`**: `languages.toml` entries gain
  - `roots`: file names that mark a project root (`["Cargo.toml"]`
    for Rust); the root is the nearest ancestor of the file holding
    one, else the file's directory.
  - `[language.language-server]` with `command`, `args` (default
    empty) and `initialization-options` (any TOML table, read straight
    into a `serde_json::Value`; a TOML datetime in it is an error with
    its line). Built-in: `rust` → `rust-analyzer`; `json` and `toml`
    none. A user entry replaces the built-in whole (existing merge
    rule), so an entry without `language-server` turns the server off.
  - Theme `[ui]` keys `error`, `warning`, `info`, `hint` (Mocha red,
    yellow, sky, teal); missing keys take the built-in value as now.
- **`glyph-editor`**:
  - `Editor::sync(document, encoding)`: from then on every applied
    transaction (edit, undo, redo, reload) is converted at apply time
    into `TextChange`s in sequence (each in the text with the earlier
    ones applied, as LSP expects), columns in `encoding`;
    `take_requests` yields one `Request::DidChange { document,
    version, changes }` per document with pending changes.
    `Editor::unsync(document)` drops the pending list.
  - `Request::LanguageServer { document, path, language }` when a
    document of a language with a server opens or gets a new path;
    `DidClose` when it closes or before a new path; `DidSave` after a
    successful save result. Only documents with whole-file features.
  - `Editor::set_diagnostics(document, Vec<Diagnostic>)` with char
    ranges; diagnostics move with every later transaction
    (`map_positions`) until the server sends new ones.
    `diagnostics(view, lines)` for the pane and gutter,
    `diagnostic_at(cursor)` for the status bar.
  - Commands `goto_next_diagnostic` / `goto_prev_diagnostic` (`] d`,
    `[ d` in the default keymap, wrapping) and typed `:lsp-restart`.
- **`glyph-ui`**:
  - `Gutter`: one sign column left of the pane, shown for a document
    with a server or with diagnostics; the most severe diagnostic
    starting on a line draws `●` in its severity color. Line numbers
    and other signs stay S30.
  - `EditorPane` underlines each diagnostic range (2 px quad, severity
    color; zero-width ranges underline one cell).
  - `StatusBar` shows counts (`E2 W1`); the minibuffer shows the
    message of the diagnostic under the primary cursor when no other
    message is up.
- **`glyph` binary** (`lsp.rs`):
  - One server per (language, root), started on the first
    `LanguageServer` request for it: `std::process::Command` with
    `process_group(0)`, stdin/stdout piped, stderr read line by line
    into the log at `debug`, turned into a `smol::process::Command`.
  - Each server is one async task on the workers owning its `Client`
    and `Framer`: it reads stdout, writes stdin, and takes commands
    from a channel (`Open { uri, language, version, text: Rope }`,
    `Change`, `Save`, `Close`, `Shutdown`). All JSON encoding and
    decoding happens there; a `didOpen` of a large file is serialised
    from the rope chunk by chunk on the worker, never on the UI thread.
    Events reach the UI thread on the results channel.
  - The UI thread keeps, per server, its documents and their LSP
    version (an `i32` counter per document, not the editor version).
    On `Ready { encoding }` it calls `Editor::sync` and sends `Open`
    with the current rope for every waiting document, so edits before
    the handshake need no changes.
  - Diagnostics: URI → document; LSP positions (negotiated encoding)
    → char offsets on the current rope, clamped to the text; a set
    with a `version` older than the last `Change` sent is dropped.
  - Crash or exit: diagnostics of its documents cleared, documents
    unsynced, restart after 1, 2, 4, 8, 16 s; more than 5 crashes
    within 3 minutes stops it with `rust-analyzer stopped after 5
    crashes` until `:lsp-restart`. A missing command logs once and
    shows `rust-analyzer not found`.
  - Shutdown: `Shutdown` to every server task (`shutdown`, then
    `exit`), at most 1 s for all, then `SIGKILL` to each process
    group. The panic hook kills the live groups too (pgid list behind
    a `Mutex`, read with `try_lock`).
- Tests (below) and docs.

Out of scope (deferral table at the end once landed):

- Hover, completion, signature help, popups: S32. Go-to-definition,
  references, formatting, code actions, rename: S33. Their protocol
  types are added by those changes.
- Semantic tokens, pull diagnostics (`textDocument/diagnostic`),
  `workspace/didChangeWatchedFiles`, progress display (`$/progress`),
  `relatedInformation` and diagnostic tags.
- More than one server per language, workspace folders added later,
  real `workspace/configuration` answers.
- Formatter key in `languages.toml` (S33 with formatting).
- Diagnostic list picker (S23 picker first).
- `pre_exec` / `PR_SET_PDEATHSIG`: needs `unsafe`.

## Sources of truth

- LSP 3.17 specification: base protocol header, JSON-RPC 2.0 message
  shapes, lifecycle (`initialize`, `initialized`, `shutdown`, `exit`),
  `positionEncodings`, `TextDocumentSyncKind`, `didChange` change
  order, `publishDiagnostics` (`version`), `DiagnosticSeverity`,
  `MessageType`, error code `MethodNotFound` (-32601). The field names
  of every hand-written type are checked against it.
- `serde_json` 1.0.154: `RawValue`, `from_str`, `to_writer`.
- `async-process` 2.5.0: `From<std::process::Command>`, `Child::kill`,
  `ChildStdin`/`ChildStdout` as `AsyncWrite`/`AsyncRead`.
- `rustix` 1.1.6 `process::kill_process_group`, `Pid`, `Signal`.
- std `os::unix::process::CommandExt::process_group`.
- RFC 8089 (`file` URI) and RFC 3986 (percent-encoding).
- `crates/glyph-syntax/src/edit.rs` (`input_edits`, sequential
  positions), `crates/glyph-core/src/position.rs`
  (`line_col_to_encoded`, `encoded_to_line_col`),
  `crates/glyph/src/find.rs` and `parse.rs` (job patterns).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Types | Hand-written serde types in `glyph-lsp`, only for the messages in use; later changes add theirs | Maintainer's choice over the research's `lsp-types` 0.97 (last release 2024-06-04). About 300 lines for this change instead of a crate covering the whole spec: faster builds, no `fluent-uri` 0.1 / `serde_repr`, lenient enums where `lsp-types` fails a whole message on an unknown value, and no dependency on an inactive crate |
| JSON | `serde_json` 1.0.154 with `raw_value` | Already in the tree (build-time for `tree-sitter`), so no new package. `RawValue` decodes the envelope once and each payload once, without a `Value` tree in between |
| Where JSON runs | In each server's worker task, never on the UI thread | A `didOpen` of a large file or a burst of diagnostics would stall a frame; the UI thread only sends ropes and change lists and gets typed events |
| Processes | `smol::process` from a std `Command` with `process_group(0)` | No new crate, one runtime; a group lets Glyph kill the server's children (rust-analyzer's `cargo check`, proc-macro server) |
| Killing groups | `rustix` 1.1.6, features `std` + `process`, `kill_process_group` | std has no group kill and `libc::kill` is `unsafe`; `rustix` 1 is in the tree already through `winit`/`wgpu`, so only a feature is added. Alternative `kill -- -pgid` as a command: one process per kill and fails silently |
| Sans-io split | `glyph-lsp` keeps no Glyph edge; change sets become `TextChange`s in `glyph-editor` at apply time | The editor has the before and after ropes at that moment, so each change's position is exact without composing; `glyph-lsp` stays a byte/JSON state machine as lsp.md says |
| Encoding | Offer `utf-8`, then `utf-16`; server's choice, UTF-16 if none | Research and lsp.md; rust-analyzer picks UTF-8, so no conversion for the default server |
| Sync start | Documents open on `Ready`, with the text at that moment | The encoding is known only after `initialize`; no change list is kept for a server that is still starting |
| Root | Nearest ancestor holding one of the language's `roots`, else the file's directory; one server per (language, root) | rust-analyzer needs the workspace root; one server per language breaks two projects open at once |
| `initialization-options` | Read from TOML straight into `serde_json::Value` in `glyph-config` | No TOML → JSON converter to write; errors keep their file and line |
| Stale diagnostics | Dropped when their `version` is older than the last `didChange`; mapped through later edits otherwise | Version is in the payload since 3.15; mapping keeps underlines in place while typing, as highlights do |
| Restart | 1, 2, 4, 8, 16 s, stop after 5 crashes in 3 minutes, `:lsp-restart` resets | lsp.md asks for backoff; a server crashing on start must not spin forever |
| Gutter | One sign column now, line numbers with S30 | ui.md lists diagnostic signs in `Gutter`; S22's done-when asks for them |
| Fake server | In-process scripted JSON for `glyph-lsp`; `sh` + `printf` scripts for the binary's process tests | lsp.md: no real server in unit tests. A script exercises spawn, crash, restart and group kill without a dev-only binary in the workspace |
| Version | Patch, next free at landing (0.1.29 if nothing lands first), untagged | New feature, backwards compatible: existing `languages.toml` files stay valid, new keys only |

## Files created / modified

Created:

- `crates/glyph-lsp/src/{framer.rs,protocol.rs,client.rs,uri.rs}`
- `crates/glyph-editor/src/{sync.rs,diagnostic.rs}`
- `crates/glyph-ui/src/gutter.rs`
- `crates/glyph/src/lsp.rs` and its `sh` fixtures (place decided in
  phase E)
- `docs/plans/changes/034-lsp-foundation.md` (this file)

Modified:

- `Cargo.toml` (`[workspace.dependencies]`, version), `Cargo.lock`,
  `crates/glyph-lsp/Cargo.toml`, `crates/glyph-config/Cargo.toml`,
  `crates/glyph/Cargo.toml`.
- `glyph-lsp` `lib.rs`; `glyph-config` `languages.rs`,
  `default_languages.toml`, `theme.rs`, `themes/catppuccin-mocha.toml`,
  `default_keymap.toml`; `glyph-editor` `document.rs`, `editor.rs`,
  `request.rs`, `commands.rs`, `typed.rs`, `lib.rs`; `glyph-ui`
  `pane.rs`, `status_bar.rs`, `theme.rs`, `lib.rs`, scene snapshots;
  `glyph` `app.rs`, `workers.rs`, `main.rs` (panic hook),
  `disk.rs` (`DidSave` after a save).
- `CHANGELOG.md`, `docs/architecture/{lsp,config,ui,concurrency,editing-model,workspace,risks,testing}.md`,
  `docs/roadmap.md`.

## Phase A — `glyph-lsp` framing, protocol, client

- Dependencies; `Framer`; `protocol` types with lenient decoding;
  `Client` lifecycle, holding notifications until `initialized`,
  request matching, answers to server requests, events; URIs.

## Phase B — Config

- `roots`, `[language.language-server]`, built-in `rust-analyzer`;
  errors with file and line for a bad `command`, `args` or
  `initialization-options`; theme keys.

## Phase C — Editor

- `sync` / `unsync`, `TextChange`s from each applied transaction,
  `LanguageServer` / `DidChange` / `DidClose` / `DidSave` requests,
  diagnostics storage and mapping, the two goto commands and
  `:lsp-restart`.

## Phase D — UI

- `Gutter` sign column, underlines in `EditorPane`, counts in
  `StatusBar`, message of the diagnostic under the cursor.

## Phase E — Binary

- `lsp.rs`: server table per (language, root), spawn with a process
  group, one task per server owning its `Client`, command and event
  channels, `Open` on `Ready`, diagnostics conversion and staleness,
  restart with backoff, missing command, shutdown and panic-hook
  group kill.

## Phase F — Check on Locus and docs

- Open a file of this repo with `rust-analyzer` in the dev container
  (installed in the image if missing: a docker setting, reported
  here), see diagnostics appear, move with edits and clear after a
  fix; kill the server and watch it restart.
- Architecture files, changelog, roadmap row, status.

## Tests

- `Framer`: property test that any split of a stream of messages
  (split at every byte for short streams) yields the same bodies;
  bad `Content-Length`, missing header, oversize body, resync after an
  error.
- `protocol`: each outgoing type serialises to the JSON of the spec's
  examples (field names, `null`s left out where the spec makes them
  optional); each incoming type decodes the spec's examples and
  captured `rust-analyzer` messages; unknown fields ignored; unknown
  severity kept; `textDocumentSync` as number and as options; `Id` and
  `code` as number and string; a bad payload yields a log event, not
  an error for the stream.
- `Client` against scripted JSON: initialize request shape and
  capabilities; notifications held until the answer; encoding chosen
  (UTF-8, UTF-16, absent); sync kind none / full / incremental; every
  server request kind answered; unknown response id dropped;
  initialize error → `Failed`.
- URIs: round trip for spaces, `%`, `#`, non-ASCII paths; non-`file`
  and relative URIs rejected.
- `TextChange`s: property test against a `String` model — applying
  the changes in order to the old text gives the new text, in UTF-8
  and UTF-16, including CRLF, astral chars and multi-range edits;
  undo and redo produce changes too.
- Diagnostics: mapping through inserts and deletes before, inside and
  after a range; goto next / previous with wrap; stale set dropped.
- Config: `language-server` parse, defaults, user entry without it
  turns the server off, `initialization-options` to JSON, errors with
  lines.
- Scene snapshots: gutter sign by severity, underline over a range,
  status counts.
- Binary with `sh` scripts: spawn and initialize handshake, documents
  opened on `Ready`; crash → restart after backoff; give-up after the
  crash limit and `:lsp-restart`; missing command message; on drop
  the group (script plus a `sleep` child) is gone.

## Definition of done

- Every item of the scope recap in, or listed under Deviations or the
  deferral table.
- `make ci` passes in the dev container.
- On Locus: diagnostics from `rust-analyzer` show, follow edits, clear
  when fixed; no server process remains after quit or after a killed
  Glyph.
- `[workspace.package] version` raised one patch step;
  `## [0.1.x] - YYYY-MM-DD (untagged)` on top of `CHANGELOG.md` with
  the Added entries.
- lsp.md (types are Glyph's own, JSON off the UI thread), config.md,
  ui.md, concurrency.md, editing-model.md, workspace.md (`serde_json`
  and `rustix` rows, `lsp-types` removed from the candidates with the
  reason), risks.md, testing.md updated; roadmap row and this plan's
  status filled.
- Incremental cache cleared.

## Open risks to watch during implementation

- Hand-written types can drift from the spec: every field is checked
  against LSP 3.17, and the decode tests run on captured
  `rust-analyzer` output, not only on hand-made JSON.
- `smol::process` from a std `Command` keeping `process_group`: check
  in phase E that the child's pgid equals its pid.
- A server that ignores `shutdown` or `exit` with children holding
  the pipe: the 1 s cap and `SIGKILL` to the group cover it; measure
  that quit stays under 1.1 s.
- Glyph killed by `SIGKILL` runs no hook: servers see EOF on stdin;
  rust-analyzer exits then, others may not. Recorded in risks.md if
  seen.
- UTF-16 conversion on every keystroke in a long line is O(line);
  measure typing in a 1 MB one-line file with a UTF-16 server.
- Uncommitted work in the tree (Makefile, `docker/mutants.sh`,
  `crates/glyph/src/profile.rs`) belongs to changes 029 and 030 and is
  left alone.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Root: the nearest ancestor holding one of `roots` | The highest ancestor holding one, searched no higher than the nearest directory holding `.git`; else the file's directory | In a Cargo workspace every member has a `Cargo.toml`, so the nearest one started one `rust-analyzer` per crate, each loading the whole workspace. Maintainer's choice ("make the best"); Helix does the same |
| Root found on the UI thread when the request comes | A blocking job (`LspDone::Root`) | The search stats files up the tree; the UI thread does no I/O |
| `Gutter` as a component (`gutter.rs`) left of the pane | `gutter.rs` holds the sign logic; `EditorPane` reserves the column and draws the signs as extra shaped lines | The compositor lays out docked rows and one fill only; a side-by-side component needs the layout tree. Line numbers (S30) can move it out |
| `Editor::diagnostics(view, lines)`, `diagnostic_at(cursor)` | `Document::diagnostics()` (sorted slice), `Editor::diagnostic_at_cursor()` | The pane and gutter cut the sorted slice to their lines themselves; the minibuffer only needs the focused view's primary cursor |
| `DidSave` from `disk.rs` after a save result | `Editor::mark_saved` queues it, after the document's pending `DidChange` | The editor knows whether the document has a server and orders it after the changes; `disk.rs` is unchanged |
| Theme `[ui]` keys `error`, `warning`, `info`, `hint` | Also in `config.toml` `[colors]` | `[ui]` and `[colors]` are one struct (`UserColors`) |
| Errors with their line for bad `initialization-options` | A TOML date or time is reported at the options table's line, a missing `command` at the server table's line, both without the key path | serde reports the table's span; the existing key lookup finds no key for a header span |
| Severity: unknown shown as information | Also an absent severity reads as error | The specification leaves it to the client; VS Code shows error |
| — | `didOpen` / `didClose` sent whatever `openClose` says; `didSave` only when the server asks (or gives sync as a number) | Servers that omit `openClose` still expect them, as other clients send them |
| Scene snapshots: gutter cases | The harness uses the built-in languages without servers by default; `Case::served` keeps them | Otherwise 17 existing snapshots moved by the column width only; the new cases show the column |
| `sh` fixtures, place decided in phase E | Written into a temp dir by the tests from strings in `crates/glyph/src/lsp/tests.rs` | One file holds script and assertions; a shared `recv` reads `Content-Length` bodies (they end without a newline) |
| `rust-analyzer` in the dev image if missing | `rust-analyzer` and `rust-src` added to `rustup component add` (docker setting) | Without `rust-src` the server cannot load the standard library |
| Real server check on Locus only | Also an ignored test, `rust_analyzer_reports_and_clears_a_type_error`, run by hand in the dev container | Exercises the real handshake, diagnostics, a fix clearing them and the quit time headless |

## Status

Landed; version 0.1.29 (untagged). Implemented and checked on Locus;
the change-033 bug below that kept `make ci` failing is fixed by change
[035](035-text-object-on-a-line-break.md).

- All phases in. `make ci`: fmt, clippy, doc tests and `cargo deny`
  pass; nextest 995 of 996 pass. The failing one,
  `glyph-editor::commands commands_keep_the_cursor_model`, is a bug of
  change 033, not of this change: proptest found
  `select_textobject_inner` with `(` on `(\n)` leaving a normal-mode
  block on a line break; the same case fails on a clean checkout of
  `94e74b0`, and its seed is now in
  `crates/glyph-editor/tests/commands.proptest-regressions`. It needs
  its own change.
- Headless check with the real server in the dev container
  (`rust_analyzer_reports_and_clears_a_type_error`, ignored): the
  `E0308` error arrives on the right chars, clears after the fix is
  saved (rust-analyzer re-runs `cargo check` on save only), and the
  server exits within 1.1 s.
- Not measured yet: typing in a 1 MB one-line file with a UTF-16
  server (open risk above); `rust-analyzer` uses UTF-8.
- Locus check (2026-11-05, maintainer): diagnostics from
  `rust-analyzer` show, follow edits and clear when fixed; no server
  process left after quit or after a killed Glyph.

| Deferred | To |
|---|---|
| Hover, completion, signature help, popups | S32 |
| Go-to-definition, references, formatting, code actions, rename; formatter key in `languages.toml` | S33 |
| Semantic tokens, pull diagnostics, `didChangeWatchedFiles`, `$/progress`, `relatedInformation`, diagnostic tags | later LSP changes |
| More than one server per language, workspace folders added later, real `workspace/configuration` answers | later LSP changes |
| Diagnostic list picker | after S23 (picker) |
| Line numbers in the gutter, `Gutter` as its own component | S30 |
| `PR_SET_PDEATHSIG` through `pre_exec` | not planned (`unsafe`) |
| Fix of the change-033 text-object cursor bug | own change |
