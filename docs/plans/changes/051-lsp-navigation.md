# Change 051 Implementation Plan — LSP navigation and edits

Step S33 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
the language server moves the cursor and edits the code. `g d`,
`g D`, `g y`, `g i` go to the definition, declaration, type
definition and implementation of the symbol under the cursor; `g r`
lists its references. `space r` renames it in every file, `space a`
lists the code actions at the selection, `:format` and `=` format the
document or the selections, through the server or an external
formatter from `languages.toml`, and a language can format on save.
Edits the server sends for other files open those files in the
background and leave them modified; `:write-all` saves them.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (sans-io `Client`,
server tasks, position conversion, `Features`, request ids and
cancel), [editing-model.md](../../architecture/editing-model.md)
(jumps and the pending jump, pickers, prompts, typed commands,
saving, language servers), [files.md](../../architecture/files.md)
(save path), [config.md](../../architecture/config.md#languagestoml)
("Formatters join the table with S33"),
[concurrency.md](../../architecture/concurrency.md) (blocking jobs,
processes) and changes [034](034-lsp-foundation.md),
[037](037-fuzzy-picker.md), [044](044-marks-and-jump-list.md) and
[050](050-lsp-popups.md).

## Scope recap

In scope:

- **Go to** (normal and select mode), at the primary cursor:
  `goto_definition` (`g d`, `textDocument/definition`),
  `goto_declaration` (`g D`, `textDocument/declaration`),
  `goto_type_definition` (`g y`, `textDocument/typeDefinition`),
  `goto_implementation` (`g i`, `textDocument/implementation`).
  Answers `Location`, `Location[]` or `LocationLink[]` (offered with
  `linkSupport: true`; a link's `targetSelectionRange` is taken) or
  null. Equal locations are merged, server order kept. One location:
  a jump is pushed and the focused view goes there by the
  `go_to_spot` rule (another open document shown, a closed file
  opened through the pending jump, the selection fitted to the mode).
  Several: a `Locations` picker. None: `no definition found` (and
  `no declaration found`, `no type definition found`, `no
  implementation found`). A server without the capability:
  `the language server has no <feature>`; no server: `no language
  server for this file`.
- **References** (`goto_references`, `g r`,
  `textDocument/references`, `includeDeclaration: true`): always the
  picker (one row too, so the list is seen), `no references found`
  when empty.
- **`Locations` picker**: a new `PickerKind::Locations { title }`
  (`definitions`, `references`, …), rows `<name>:<line>:<column>
  <line text>` as the jump picker labels them (name relative to the
  working directory, one-based, the line's first 120 chars trimmed),
  `Target::Spot`; choosing a row pushes a jump and goes there.
  Locations in open documents are converted against their text on the
  UI thread when the answer lands; locations in closed files are read
  and converted by a blocking job (each file read once, files over the
  open size limit or unreadable shown as `<path>:<line>` from the LSP
  line alone, without text), so the rows and the spots are in chars
  before the picker opens.
- **Stale navigation answers**: one sequence for the navigation
  kinds; a newer request cancels an unanswered older one. An answer
  is dropped when the requesting document changed, or the focused
  view or its primary cursor moved since the request (the user went
  on).
- **Rename** (`rename_symbol`, `space r`, normal and select mode):
  when the server has `prepareProvider`, `textDocument/prepareRename`
  first: `Range`, `{ range, placeholder }`, `{ defaultBehavior }` or
  null (`cannot rename here`). Then a prompt `rename to: ` opened
  with the placeholder, else the text of the prepared range, else the
  word under the cursor, all selected-as-typed (the cursor at its
  end). `ret` sends `textDocument/rename` with the new name; an
  empty name or one equal to the old closes the prompt and does
  nothing. The answer is a `WorkspaceEdit` applied by the rules
  below; null is `nothing to rename`; a server error (rust-analyzer
  answers invalid names this way) is shown as its message.
- **Code actions** (`code_action`, `space a`, normal and select
  mode): `textDocument/codeAction` for the primary range with
  `context.diagnostics` the server's own diagnostics overlapping it
  (as it published them, kept raw in the server task) and
  `triggerKind: Invoked`. A `CodeActions` picker: rows are the
  titles, `isPreferred` actions first, then server order; a
  disabled action shows `(<reason>)` after its title and choosing it
  shows the reason. Choosing an action: `codeAction/resolve` first
  when it has no `edit` and the server resolves (`resolveProvider`),
  then its edit applied, then its command run. A bare `Command` is
  run. Running a command is `workspace/executeCommand` when the
  server lists it in `executeCommandProvider.commands`, else the
  message `<command> is not supported` (rust-analyzer's
  `rust-analyzer.runSingle` and similar client commands). Empty
  answer: `no code actions here`.
- **Workspace edits**, from rename, code actions and the server's
  `workspace/applyEdit` request:
  - `changes` and `documentChanges` (`TextDocumentEdit` only;
    `resourceOperations: []` offered, so create, rename and delete
    file operations are not sent; one that comes anyway refuses the
    edit with `file operations are not supported`).
  - All or nothing: every target is checked before anything is
    applied. A versioned `TextDocumentEdit` must name the document's
    current LSP version (`<name> changed since the server made this
    edit`); edits in one document must not overlap (`the server sent
    overlapping edits for <name>`). An edit from a rename or code
    action request whose document changed since is refused as
    stale.
  - Files not open are opened in the background (a document with no
    view, as `:open` leaves a hidden one), all of them before
    anything is applied; any that cannot be opened refuses the whole
    edit with `cannot open <path>: <reason>`, and the ones opened for
    it are closed again. One edit waits at a time; another arriving
    meanwhile is refused with `another edit is being applied`.
  - Each document gets one transaction, its own undo step, positions
    converted in the negotiated encoding against its text; other
    views' selections, jumps, marks and diagnostics map through it as
    for any edit. The focused view's document keeps its selection
    mapped. Nothing is saved.
  - Message: `changed <n> files` when more than the focused document
    changed, with `, <m> unsaved` for the documents left modified that
    were not modified before; nothing for an edit of the focused
    document alone.
  - `workspace/applyEdit` is answered `{ applied: true }` once the
    edit is in, else `{ applied: false, failureReason }` with the
    message above, so the server never waits on an unanswered
    request.
- **`:write-all` / `:wa`**: saves every modified document with a path
  (hidden ones too), as `write` does each; `!` sets `force`.
  Documents without a path or read-only are skipped and counted in
  `<n> documents not saved: <name> …`.
- **Formatting**:
  - `format` (`:format` / `:fmt`, no default key) formats the focused
    document; `format_selections` (`=`, normal and select mode)
    formats each range (`textDocument/rangeFormatting`, one request
    per range, applied together) and needs a server with
    `documentRangeFormattingProvider` (`the language server cannot
    format a range`).
  - Source: the language's `formatter` in `languages.toml` when set,
    else the server (`textDocument/formatting`), else `no formatter
    for this file`. Options: `tabSize` and `insertSpaces` from the
    document's indent setting, `trimTrailingWhitespace`,
    `insertFinalNewline` and `trimFinalNewlines` left out.
  - External formatter: `formatter = { command, args }`, the
    document's text on stdin, the formatted text on stdout, run in
    the document's directory with `process_group(0)` on the workers;
    `%{path}` in an argument is replaced by the document's absolute
    path (a document without one: `the formatter needs a file
    path`), any other `%{…}` is a config error. A non-zero exit
    shows `<command> failed: <first stderr line>`; output that is
    not UTF-8 or over 64 MiB, `<command> gave unreadable output`; no
    answer within 5 s kills the group and shows `<command> timed
    out`.
  - Applying: the result lands when the document is still at the
    version the request was made on, else it is dropped with
    `not formatted: the document changed`. Server edits are applied
    as given, but a single edit replacing the whole text, and an
    external formatter's output, are diffed against the request's
    text on the worker (`similar`, lines first, then chars inside each
    changed run of at most 200 lines) so cursors and marks stay on
    their text and the undo step is small. One transaction, one undo
    step. An unchanged text gives no transaction.
  - **Format on save**: a config option on two levels.
    `auto-format` in `config.toml` (`true` / `false`, default
    `false`) is the default for every language; `auto-format` in a
    `[[language]]` of `languages.toml` overrides it for that language
    (left out: the global value applies). When on, a document is
    formatted before `write`, `:write <path>`,
    `write-quit`, `:write-all` and the quit question's "save all".
    The save is prepared at the command (text, version, revision) and
    held; when the format lands with the document unchanged, the
    formatted text is saved, else, on a failure or after 5 s, the held
    save goes out unformatted with the reason as message. `write!`
    formats too; a document whose language has no formatter saves at
    once.
- **Capabilities** offered: `definition`, `declaration`,
  `typeDefinition`, `implementation` with `linkSupport`;
  `references`; `rename` with `prepareSupport`; `codeAction` with
  `codeActionLiteralSupport` (every kind of the specification),
  `isPreferredSupport`, `disabledSupport`, `dataSupport`,
  `resolveSupport.properties: ["edit"]`; `formatting`,
  `rangeFormatting`; `workspace.applyEdit`,
  `workspace.workspaceEdit` (`documentChanges: true`,
  `resourceOperations: []`, `failureHandling: "transactional"`),
  `workspace.executeCommand`. `Features` gains `definition`,
  `declaration`, `type_definition`, `implementation`, `references`,
  `rename { prepare }`, `code_action { resolve }`, `commands`,
  `formatting`, `range_formatting`, read from the server's answer.
- **Config**: `auto-format` in `config.toml`; `formatter` and
  `auto-format` per language in `languages.toml`
  (`Language::auto_format` is `Option<bool>`, the editor resolves it
  against the global value). A config reload is not in this change
  (S34), so both are read at start. No new colors.
- **Bench**: the diff of a 10 000-line file with 100 changed lines,
  and 5 000 reference locations converted and labelled (expected
  under 5 ms and 2 ms; recorded in Status).

Out of scope:

- File operations in workspace edits (create, rename, delete), so
  rust-analyzer's module-file rename is not offered.
- Change annotations (`changeAnnotationSupport`), confirmation before
  a large workspace edit, a preview of edits.
- Workspace and document symbols, call and type hierarchy, semantic
  tokens, inlay hints, code lens.
- A picker preview pane, a code action lightbulb, actions in the
  completion menu.
- `:write-quit-all`, formatting on paste, format-on-save timeouts per
  language.

## Sources of truth

- [LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/):
  `textDocument/{definition, declaration, typeDefinition,
  implementation, references}` (`Location`, `LocationLink`),
  `textDocument/prepareRename` (`PrepareRenameResult`),
  `textDocument/rename`, `textDocument/codeAction` (`CodeAction`,
  `Command`, `CodeActionContext`, `CodeActionKind`), `codeAction/resolve`,
  `workspace/executeCommand`, `workspace/applyEdit`
  (`ApplyWorkspaceEditResult`), `WorkspaceEdit`,
  `TextDocumentEdit`, `OptionalVersionedTextDocumentIdentifier`,
  `textDocument/formatting`, `textDocument/rangeFormatting`
  (`FormattingOptions`), the workspace edit client capabilities.
- Helix `helix-term/src/commands/lsp.rs` (goto family, references
  picker, rename with `prepareRename`, code action resolve and
  command), `helix-view/src/handlers/lsp.rs` (`apply_workspace_edit`,
  version check), `helix-term/src/commands/typed.rs` (`:format`,
  `:write-all`), `helix-core/src/diff.rs` (compare ropes, lines then
  chars) and `helix-view/src/document.rs` (external formatter, format
  on save): keys `g d` `g D` `g y` `g i` `g r` `space r` `space a`
  `=`, behaviour copied where named.
- VS Code workspace edit rules (all or nothing, unopened files opened
  in memory, left dirty) and `editor.formatOnSave` (a time limit, save
  goes on without formatting).
- `rust-analyzer` answers captured from the dev image for the
  protocol tests (definition as `LocationLink[]`, references,
  `prepareRename`, rename `documentChanges`, code actions with
  `data` to resolve, formatting).
- `similar` 2.7.0 (`TextDiff`, `Algorithm::Myers`, deadline).
- `crates/glyph-lsp/src/{client,protocol}.rs`,
  `crates/glyph/src/{lsp,app,file}.rs`,
  `crates/glyph-editor/src/{popup,picker,jump,prompt,typed,sync,editor}.rs`,
  `crates/glyph-config/src/languages.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| One change for navigation, edits and formatting | As step S33 names them, phases that review alone | They share the workspace-edit path (rename, code actions, `applyEdit`), the location conversion and the new capabilities; split, the first change would build the edit path without its main user |
| Go-to set | Definition, declaration, type definition, implementation, references; chosen by the maintainer | Same request shape and plumbing; each extra kind is a capability flag, a key and a test |
| Keys | `g d`, `g D`, `g y`, `g i`, `g r`, `space r`, `space a`, `=`; `format` unbound | Helix's bindings, all free in the default keymap; `:format` is the typed form |
| One location | Jump straight there; several open the picker; references always the picker | Helix and VS Code; a one-row references picker still shows where the one use is |
| Where locations are converted | Open documents on the UI thread against their text at landing; closed files in a blocking job that reads each once | The task has no rope of incrementally synced documents; open documents are unchanged since the request (else the answer is dropped); reading files never touches the UI thread or the server task's reading loop |
| Stale navigation | Dropped when the document, view or primary cursor changed | A late jump after the user moved on yanks the cursor away; VS Code drops it the same way |
| Code action UI | `CodeActions` picker; chosen by the maintainer | Fuzzy filter over rust-analyzer's many actions, no new UI; a cursor menu would need the completion menu generalised |
| Diagnostics in the code action context | Raw diagnostics kept per URI in the server task, the overlapping ones sent back | The specification asks for the diagnostics as published; the editor keeps converted ones without `data` and protocol types |
| Code action resolve | `resolveSupport.properties: ["edit"]`, resolve on choose | rust-analyzer computes edits lazily; resolving every action up front is slow |
| Commands | `workspace/executeCommand` only for commands the server lists | Client-side commands (run, debug) have no meaning here; sending them yields errors |
| Edits to closed files | Opened in the background, edited, left modified; `:write-all` added; maintainer asked for the best option | Undoable and visible in the buffer picker, nothing written unasked (Helix, VS Code); writing to disk directly would leave no undo and could clobber a file changed meanwhile |
| Atomic workspace edit | Validate and open everything first, then apply all | A half-applied rename breaks the build in a way hard to see; offering `failureHandling: "transactional"` is honest because nothing applies before all checks pass |
| File operations | `resourceOperations: []` | They need a file-move path with its own safety rules; servers then leave them out |
| `:write-all` | New typed command | Without it a rename across 20 files needs 20 saves; it is part of the edit flow, not a new feature area |
| External formatters | `formatter = { command, args }`, preferred over the server, `%{path}` placeholder; chosen by the maintainer | config.md promised them for S33; prettier and similar need the path to pick a parser; Helix prefers the configured formatter the same way |
| Format on save | A config option: global `auto-format` in `config.toml`, default `false`, overridden per language by `auto-format` in `languages.toml`; maintainer asked for an option and the best form of it | One global line turns it on everywhere, and a language whose formatter is unwanted (or the only one wanted) is one line more (VS Code's `editor.formatOnSave` with language overrides). Per language only (Helix) needs an entry for every language; global only cannot exempt one. Off by default: saving would otherwise rewrite files in projects that do not use rustfmt, and changing what `:w` does to existing users' files is breaking |
| Save while formatting | Save prepared at the command, held until the format lands, 5 s limit, unformatted save on failure | The text saved is exactly the one `:w` was given; a hung server never stops a save (VS Code) |
| Diff | `similar` 2.7.0, already in `Cargo.lock` through `insta`, Apache-2.0, no dependencies; new `[workspace.dependencies]` entry needing the maintainer's approval | No new crate in the tree (`imara-diff` 0.2.0 would add a third `hashbrown`); a hand-written Myers diff would be another algorithm to test; replacing the whole text instead moves every cursor and mark to the start and makes one huge undo step |
| Where the diff lives | `glyph_core::diff`, pure, on the worker | Mutation-tested with the text core; ropes and changes are core types; a big file's diff stays off the UI thread |
| Formatting options | `tabSize` and `insertSpaces` from the document's indent | The only ones the editor knows; the trim options would override the formatter's own config |
| Prompt text | `Prompt` gains an initial text | Rename needs the old name to edit |
| No `[experimental]` | Planned Phase 3 step, nothing on by default that changes behaviour | — |
| Version | 0.3.6, patch, untagged (0.3.4 and 0.3.5 went to changes 052 and 053; set by the maintainer) | New backwards-compatible features before 1.0: new commands, keys, `:write-all` and config keys; format on save is off by default, so nothing existing changes |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.3.6; `similar` in `[workspace.dependencies]` |
| `crates/glyph-lsp/src/protocol.rs` | Location, link, rename, code action, command, workspace edit, apply-edit, formatting types; client and server capabilities |
| `crates/glyph-lsp/src/client.rs` | `goto(kind, …)`, `references`, `prepare_rename`, `rename`, `code_action`, `resolve_code_action`, `execute_command`, `formatting`, `range_formatting`; `Pending` kinds; answer events; `ApplyEdit { id, edit }` event and `answer_apply_edit`; `Features` additions |
| `crates/glyph-lsp/src/client/tests.rs` | Scripted answers, captured rust-analyzer bodies |
| `crates/glyph-core/Cargo.toml`, `src/diff.rs`, `src/lib.rs` | New: rope against text to changes, lines then chars |
| `crates/glyph-config/src/config.rs` | Global `auto-format` |
| `crates/glyph-config/src/languages.rs`, `default_keymap.toml` | `formatter`, per-language `auto-format`; the new keys |
| `crates/glyph-editor/src/navigate.rs` | New: go-to requests and answers, stale rule, `Locations` picker items |
| `crates/glyph-editor/src/workspace_edit.rs` | New: validation, background opens, apply per document, message |
| `crates/glyph-editor/src/format.rs` | New: format requests, results, held saves for format on save |
| `crates/glyph-editor/src/request.rs` | `Request::{Goto, PrepareRename, Rename, CodeActions, ChooseAction, Format, OpenHidden}` |
| `crates/glyph-editor/src/picker.rs` | `PickerKind::{Locations, CodeActions}`, `Target::Action` |
| `crates/glyph-editor/src/prompt.rs` | `PromptKind::Rename`, initial text |
| `crates/glyph-editor/src/typed.rs`, `commands.rs`, `editor.rs`, `lib.rs` | `:format`, `:write-all`; commands; saves through the formatter; module exports |
| `crates/glyph/src/lsp.rs` | Commands for the new requests, raw diagnostics per URI, code action list per sequence, apply-edit answers, location jobs |
| `crates/glyph/src/format.rs` | New: external formatter process with timeout, diff on the worker |
| `crates/glyph/src/app.rs` | Routing, background opens, held saves |
| `crates/glyph/src/lsp/tests.rs` | Script servers for the new requests; formatter scripts |
| `crates/glyph-bench` | Diff and location cases |
| `docs/architecture/lsp.md` | Requests, capabilities, events, features list |
| `docs/architecture/editing-model.md` | "Navigation and workspace edits" and "Formatting" sections; command, typed command and keymap tables; pickers |
| `docs/architecture/config.md` | Global and per-language `auto-format`, `formatter` |
| `docs/architecture/files.md` | Format on save in the save path |
| `docs/architecture/core.md` | `diff` |
| `docs/architecture/workspace.md` | `similar`: why |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Protocol and client

Types, capabilities, `Features`, the requests and their answer events,
`workspace/applyEdit` as an event answered later. Tests against
specification shapes and captured rust-analyzer bodies.

## Phase B — Diff

`similar` added (workspace, `make deny`), `glyph_core::diff` with
property tests: applying the changes to the old text gives the new
one. Bench.

## Phase C — Editor: go to and references

Commands, requests, stale rule, one-location jump, `Locations`
picker. Tests.

## Phase D — Editor: workspace edits, rename, code actions

Validation, background opens, per-document transactions, messages;
rename prompt with initial text; code action picker, resolve and
command flow; `:write-all`. Tests.

## Phase E — Editor and config: formatting

`formatter`, global and per-language `auto-format`, `format`, `format_selections`, held
saves on save, result rules. Tests.

## Phase F — Binary wiring

Server commands, location jobs, raw diagnostics, code action lists,
apply-edit answers, external formatter process, background opens.
Script-server process tests; the rust-analyzer test gains go to
definition, rename and formatting.

## Phase G — Bench, docs and release

Bench numbers; lsp.md, editing-model.md, config.md, files.md,
core.md, workspace.md; changelog, version, roadmap, status.

## Tests

- `glyph-lsp`:
  - capabilities serialise to the specification's field names;
    `Features` from each provider as `true`, as options, absent;
    `prepareProvider`, `resolveProvider`, `executeCommandProvider`;
  - goto answers as `Location`, `Location[]`, `LocationLink[]` and
    null; references; `prepareRename` in its three forms and null;
    rename `changes` and `documentChanges`; code actions mixing
    `Command` and `CodeAction`, `disabled`, `isPreferred`, `data`
    kept byte for byte through resolve; formatting edits;
  - a `workspace/applyEdit` request gives `ApplyEdit` and is answered
    only by `answer_apply_edit`, with `applied` and `failureReason`;
    shutdown answers a waiting one with `applied: false`;
  - every request is `None` before `Ready` and for a missing feature.
- `glyph-core` `diff`: insert, delete, replace at start, middle, end;
  CRLF; a change inside a long line diffed by chars; a run over 200
  lines replaced whole; empty texts; property test old + changes =
  new on random edits.
- `glyph-editor`:
  - go to: one location in the same document (jump pushed, selection
    fitted in normal and select mode), in another open document, in a
    closed file (pending jump lands on open); several open the picker
    with the right labels; empty and missing-feature messages; stale
    answers after an edit, a cursor move and a view change dropped;
    a newer request supersedes;
  - references: picker for one and many; rows from closed files
    without text;
  - workspace edits: two open documents, one hidden open and one
    closed file opened in the background; version mismatch,
    overlapping edits, a file operation and an unopenable file each
    refuse the whole edit and close what was opened for it; one undo
    step per document; selections in other views, marks and
    diagnostics mapped; messages for one and several files; a second
    edit while one waits refused;
  - rename: prepare forms, prompt initial text, unchanged or empty
    name does nothing, stale after an edit, error message shown;
  - code actions: preferred first, disabled reason, resolve then edit
    then command, bare command, unsupported command message;
  - `:write-all` saves modified documents with paths, counts the rest,
    `!` forces;
  - formatting: server edits, whole-text edit diffed, range formatting
    per range, no formatter message; result after an edit dropped;
    format on save holds the save, saves the formatted text, saves the
    held text on failure, on timeout and when the document changed;
    `auto-format` off saves at once; the global value applies to a
    language without its own, a language's `false` wins over a global
    `true` and its `true` over a global `false`.
- `glyph-config`: `formatter` with and without args, empty command,
  unknown `%{…}`, `auto-format` not a boolean (in `config.toml` and
  in `languages.toml`), left out reads as `None`, both on a user entry
  replacing a built-in.
- Binary: script servers answer definition (one and several, UTF-16
  ranges), references in a closed file with a non-ASCII line, rename
  with `documentChanges` across an open document and a closed file, a
  version mismatch refused, a code action resolved and its command
  executed, then `workspace/applyEdit` answered `applied: true`,
  formatting and range formatting; an external formatter (`sh`
  script) formats, fails with stderr, times out and is killed with its
  child, gets `%{path}`; format on save with a server that never
  answers saves after 5 s. The rust-analyzer test goes to a
  definition in another file of the crate, renames a function used in
  two files and formats a file (rustfmt in the dev image).
- Manual on the host and on Locus with rust-analyzer: `g d` into the
  standard library, `g r` on a widely used function, rename across a
  workspace then `:wa`, an import code action, format on save on.

## Definition of done

- Scope implemented; tests above pass; `make ci` green; `make deny`
  passes with `similar`.
- Version 0.3.6 in `Cargo.toml` and `Cargo.lock`; `## [0.3.6] -
  YYYY-MM-DD (untagged)` in `CHANGELOG.md`: Added (go to definition,
  declaration, type definition and implementation on `g d` `g D`
  `g y` `g i`; references on `g r`; rename on `space r`; code actions
  on `space a`; `:format` and `=`; `formatter` in `languages.toml`; format on save
  with `auto-format` in `config.toml` and per language in
  `languages.toml`, off by default; `:write-all`).
- lsp.md, editing-model.md, config.md, files.md, core.md,
  workspace.md updated.
- Bench numbers in Status.
- Diff mutation run of the new `glyph-core`, `glyph-editor` and
  `glyph-lsp` modules when the maintainer asks; until then marked
  pending in the roadmap row.
- Roadmap row and this plan's status filled; checked on Locus or
  marked pending.
- Incremental cache cleared.

## Open risks to watch during implementation

- **Background opens and the language server**: files opened for an
  edit start `didOpen` like any document; the edit must reach the
  server as `didChange` after it, and a rename across a hundred files
  must not start a hundred reads on the UI thread.
- **Version check against the server's view**: the LSP version of a
  document is counted per `didChange`; an edit computed before
  changes still queued for the server must be refused, not applied on
  shifted text. Check the queued-change case explicitly.
- **Hidden documents left open**: background documents stay until
  closed; the buffer picker and the quit question must show them
  modified, sessions must not restore views for them.
- **Format on save and quit**: the quit question's "save all" waits
  for held saves; a hung formatter must not hold quitting past 5 s.
- **Diff cost**: a formatter that rewrites a 100 000-line file;
  `similar`'s deadline caps the work, after which the changed run is
  replaced whole.
- **Raw diagnostics memory**: kept per URI in the task as the server
  sent them, replaced on each publish, dropped on close.
- **rust-analyzer specifics**: code actions with `data` needing
  resolve, `rust-analyzer.applySourceChange`-style commands, rename
  answers as `documentChanges` with file renames for modules (refused
  by `resourceOperations: []`, which must not refuse the plain
  rename).
- **Key conflicts**: `=` and `g D` were free; check the palette's key
  column.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version 0.3.4 | 0.3.6 | Changes 052 and 053 took 0.3.4 and 0.3.5 first; the maintainer chose 0.3.6 |
| `Request::OpenHidden` | `Request::Open { place: Place::Hidden }`, `Editor::hidden_open_failed` | Reuses the whole open path (reading, stamps, an already open document) |
| `Prompt` gains an initial text | `Prompt::with_input` already existed; only `PromptKind::Rename` added | Nothing to add |
| Positions converted in the binary only | `glyph_core::position::clamped_char` (the binary's `char_at` moved there, with a line walk for short columns) and `Location::from_units` | The editor converts workspace edits after background opens; a references answer of 5 000 places took 41 ms with per-position rope conversions |
| Request variants in the plan | Also `Request::EditDone { token, result }`; `Request::LanguageServer` boxes its `Language` | The binary answers `applyEdit` and runs a code action's command once the editor applied the edit; `Language` grew past clippy's enum size limit |
| `similar` used as is | Inserts placed by the end of the op before | `similar` 2.7.0 reports a wrong old index for an insert after an equal run (found by the property test) |
| Message `changed <n> files` | `changed 1 file` for one | Grammar |
| Timeout message unnamed | `not formatted: the formatter did not answer in time` | The editor does not know the server's name |
| Unversioned edits applied as given | Also refused when the open document has changes not yet sent to the server | Same shifted-text risk as a versioned edit |
| Bench under 2 ms for 5 000 references | 12 ms (from 41 ms after `from_units`) | The rope walks per location dominate; all-ASCII text, so grapheme counting is not the cost |

## Status

Implemented, 0.3.6 (untagged). Mutation run pending (until the
maintainer asks); Locus and manual host check pending.

Bench (`cargo bench -p glyph-bench --bench navigation`, dev image):
diff of a 10 000-line file with 100 changed lines 5.1 ms median;
5 000 reference locations converted and listed 12.3 ms median.

| Deferred | Why | Where it would go |
|---|---|---|
| File operations in workspace edits | Need a file-move path with safety rules | Follow-up change |
| Change annotations, edit preview | Need a confirmation UI | Follow-up change |
| Workspace and document symbols, call and type hierarchy | Not in S33 | Later step |
| Semantic tokens, inlay hints, code lens | Not navigation | Later steps |
| Picker preview pane | A picker feature for every kind | Its own change |
| `:write-quit-all`, format on paste | Not asked | When asked |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
