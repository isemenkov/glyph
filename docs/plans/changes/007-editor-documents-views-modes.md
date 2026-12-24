# Change 007 Implementation Plan — Editor, documents, views, modes

Step S06 of the [implementation plan](../../implementation-plan.md#editor-state-and-commands):
fill the empty `glyph-editor` crate with the editor state the phase 1
commands (S07) run against. `Editor` holds documents and views; a
`Document` owns a rope and its undo `History`; a `View` shows one
document with its own selection. The editor has a mode (normal or
insert), a command registry keyed by name, and runs a command with a
`Context` built for that one invocation. Effects that need I/O are
queued as requests the binary carries out later. No window, no I/O, no
clock reads: everything is driven and tested from plain Rust.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md),
[core.md](../../architecture/core.md),
[workspace.md](../../architecture/workspace.md),
[concurrency.md](../../architecture/concurrency.md),
[ui.md](../../architecture/ui.md), changes
[001](001-editor-crate-layout.md), [005](005-undo-tree.md) and
[006](006-large-file-benchmark.md).

## Scope recap

In scope:

- `DocumentId`, `ViewId`; `Document` (rope, history, path, version,
  whole-file flag); `View` (document, selection).
- `Editor`: documents and views by id, focused view, mode, registry,
  request queue; open a document from a rope, open / close views,
  focus; one scratch document and view from the start.
- Editing through the editor: apply a transaction from a view, undo,
  redo; other views of the same document map their selections through
  every applied change.
- `Mode { Normal, Insert }`; mode change seals the focused document's
  history; every command run outside insert mode seals it after.
- `Command` (name, doc line, function), `Registry` (register, lookup
  by name, iterate by name), `Editor::run(name, …)`.
- `Context` for one invocation: borrow of the editor, count, register
  name, the time of the input event.
- `Request` queue: `Open`, `Save`, `Quit` as data; `Editor::take_requests`.
- Whole-file feature limit (256 MiB, [core.md](../../architecture/core.md#limits))
  as a document flag set on open.
- `EditorError`; unit tests and one property test.
- `editing-model.md`, `testing.md`, `core.md` updated.

Out of scope:

- Any user command (`h j k l`, `i a o`, `Esc`, delete, undo / redo
  commands) and default bindings: S07. This change registers no
  built-in commands; tests register their own.
- Select mode: S17 adds `Mode::Select`.
- Pending input for commands that read a key (`f`, `t`, `r`): S18;
  `Context` gets the field then.
- Registers' contents (yank / paste): S15. Only the register name is
  carried.
- Keymap lookup and checking keymap names against the registry: S08 /
  S11.
- Carrying out requests, file reading, encodings, line endings, the
  saved revision and modified flag: S13. Request variants are data
  here.
- Scroll position and viewport: S10 adds them to `View` (see decision
  "Scroll"); only the docs change here.
- Syntax tree in `Document`: S20.
- Splits / layout tree: S25. Several views exist here, without layout.
- Config values (pause length, whole-file limit as a key): S08.

## Sources of truth

- [editing-model.md](../../architecture/editing-model.md): document vs
  view, named commands, modes, `Context` with count, register and
  pending input, I/O effects returned as requests.
- [core.md "History"](../../architecture/core.md#history): one history
  per document; seal after every normal- and select-mode command, on
  mode change and on save; other views map their selections through the
  returned transaction; the caller passes the time.
- [core.md "Limits"](../../architecture/core.md#limits): whole-file
  limit 256 MiB, "S06 / S13 apply" it.
- [concurrency.md](../../architecture/concurrency.md): results carry
  the document version they were computed for.
- [Editor state ownership across crates](../../research/Editor%20state%20ownership%20across%20crates.md)
  (unverified input), option B as adopted by 001.
- Helix `helix-view` (`Editor`, `Document`, `View`, `DocumentId`) and
  `helix-term` `commands.rs` (`Context`, `MappableCommand`), MPL-2.0:
  read for shape only, nothing copied.
- No new dependency: std plus `glyph-core`; `proptest` (already in
  `[workspace.dependencies]`) as a dev-dependency of `glyph-editor`.

## Decisions

### State

| Decision | Proposal | Why |
|---|---|---|
| Ids | `DocumentId(u32)`, `ViewId(u32)` newtypes, `Copy`, `Ord`, `Display`; taken from per-kind counters, never reused | Requests and worker results name a document by id; a reused id would let a stale result hit a new document |
| Storage | `BTreeMap<DocumentId, Document>`, `BTreeMap<ViewId, View>` | Std; ordered iteration keeps tests and later the buffer picker deterministic; counts are small |
| Always one view | `Editor::new()` creates a scratch document (empty rope, no path) and a view on it, focused. `close_view` of the last view is `EditorError::LastView` | No `Option<ViewId>` in every command; quitting is a `:quit` request (S14), not an empty editor |
| Document | Private fields: `rope`, `history: History`, `path: Option<PathBuf>`, `version: u64`, `whole_file: bool`. Getters `text() -> &Rope`, `history()`, `path()`, `version()`, `whole_file_features()`. Text changes only through `Editor`, so history, version and views cannot drift | Commands get read access; one write path |
| Version | Starts at 0, +1 on every change to the text (apply, undo, redo); unchanged by selection-only edits and identity change sets | What stale worker results are checked against (S12, S20, S22) |
| Opening | `Editor::open_document(rope, path) -> DocumentId` adds the document; `open_view(document) -> ViewId` adds a view with a cursor at 0 and focuses it. The binary calls them when a `Request::Open` result comes back (S13) | Loading stays I/O-free here; the result side of a request is a plain call |
| Closing | `close_view(view)`; `close_document(document)` removes it and every view on it, errors with `LastView` if that would leave none. A document with no view stays open (Emacs buffer) | Matches buffer vs view; buffer picker (S23) can show it again |
| Whole-file limit | `WHOLE_FILE_LIMIT: usize = 256 * 1024 * 1024` bytes; `whole_file = fits_whole_file(rope.len_bytes())`, a private `const fn` comparing `<=`, set at `open_document` only. The boundary is tested on the function, not on a 256 MiB rope | From 006. Set once so highlighting and LSP do not flip on and off while editing near the limit; S08 makes it a config key, S10 shows it in the status bar |
| Scroll | Owned by `View`, not by `EditorPane`. The field (first visible line) and the viewport height arrive in S10, which first needs them; `ui.md` is reworded in this change so the docs agree now. Maintainer asked for the best option, 2026-11-02 | `editing-model.md` gave a view its own scroll while `ui.md` listed scroll as component state. Two splits of one document scroll independently, and page down, centring and "keep the cursor visible" are commands that must run without a window, so the state belongs with the view |

### Modes and commands

| Decision | Proposal | Why |
|---|---|---|
| Mode | `enum Mode { Normal, Insert }`, one per editor, not per view; `Editor::mode()` | As Helix: the mode follows focus, the status bar shows one. S17 adds `Select` |
| Mode change | `Editor::set_mode(mode)` seals the focused document's history when the mode changes | core.md: seal on mode change |
| Seal after command | `Editor::run` seals the focused document's history after the command when the mode after it is not `Insert` | core.md: seal after every normal- and select-mode command, so only insert-mode typing merges. Checked after, so `Esc` (insert → normal) seals and `i` (normal → insert) does too through `set_mode` |
| Focus change | `focus(view)` seals the history of the document that loses focus | A step must not continue in another view |
| Command | `struct Command { name: &'static str, doc: &'static str, run: fn(&mut Context<'_>) -> Result<(), EditorError> }` | A fn pointer: commands keep no state (editing-model.md). `doc` is the one line the palette (S24) shows |
| Registry | `Registry` over `BTreeMap<&'static str, Command>`; `register` errors on a duplicate name; `get(name)`, `iter()` in name order; `Editor::registry()` read access, `Editor::register(command)` | Lookup by name for keymaps, palette and minibuffer; order for the palette |
| Running | `Editor::run(name, Invocation { count, register, now }) -> Result<(), EditorError>`; unknown name is `EditorError::UnknownCommand(String)` | One entry point for keymap, palette and `:` commands |
| How a command's effect lands | A command applies its effects through `Context`: `ctx.apply(tx)`, `ctx.set_selection(sel)`, `ctx.undo()`, `ctx.redo()`, `ctx.set_mode(m)`, `ctx.request(r)`. `editing-model.md` "returns its effect as a `Transaction` plus new selections" is reworded to this. Maintainer asked for the best option, 2026-11-02 | One command may undo, change mode and queue a request; a single returned transaction cannot say that. Recording history, mapping other views and bumping the version stay in one place (`Editor`), so no command can forget one. Tests stay window-free: text + selection + command → text + selection |
| Context | `struct Context<'a> { editor: &'a mut Editor, count: Option<NonZeroUsize>, register: Option<char>, now: Instant }`; `count()` returns 1 when none; read helpers for the focused view, its document and selection | editing-model.md; pending input added by S18. The clock is passed in (pure crate, grouping by pause needs it) |

### Editing and requests

| Decision | Proposal | Why |
|---|---|---|
| Apply | `Editor::apply(view, tx, now)`: `history.apply(tx, view.selection, rope, now)`; the view gets `tx.selection()` or its own selection mapped; every other view on that document maps its selection through `tx.changes()`; version +1 unless the change set is identity | core.md: stored selections belong to the editing view, others map |
| Undo / redo | `Editor::undo(view)` / `redo(view)` → `Ok(bool)` (false at the root / a leaf); the returned transaction's selection goes to the view, other views map through its changes; version +1 when it moved | Same path as apply, so views and version cannot drift |
| Selection only | `Editor::set_selection(view, sel)` checks `sel.is_within(len_chars)`, no history entry | A cursor move is not an undo step; the next edit then does not merge (005 grouping rule) |
| Requests | `enum Request { Open { path: PathBuf }, Save { document: DocumentId, version: u64, path: PathBuf, text: Rope }, Quit { force: bool } }`; `Context::request`, `Editor::take_requests() -> Vec<Request>` | Data only now; the binary carries them out in S13 / S14. `Save` carries a rope clone (O(1), 006) and the version, so a save of a document edited meanwhile is detected |
| Errors | `EditorError { UnknownDocument(DocumentId), UnknownView(ViewId), LastView, UnknownCommand(String), DuplicateCommand(&'static str), SelectionOutOfBounds { len }, History(HistoryError) }`, `Display` with the numbers, `source()` for `History` | Same style as 004 / 005, no `thiserror`; messages state facts, no doc references |
| Module layout | `document.rs`, `view.rs`, `mode.rs`, `command.rs` (Command, Registry, Context, Invocation), `request.rs`, `editor.rs`, `error.rs`; `lib.rs` re-exports | One topic per file, as in `glyph-core` |
| Version bump | Patch, `0.1.6` → `0.1.7`, untagged | New backwards-compatible code before 1.0, nothing user-visible yet; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-editor/src/{document,view,mode,command,request,editor,error}.rs`
- `crates/glyph-editor/tests/editor.rs` (property test)
- `docs/plans/changes/007-editor-documents-views-modes.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.7`; `Cargo.lock`.
- `crates/glyph-editor/Cargo.toml`: `proptest` dev-dependency.
- `crates/glyph-editor/src/lib.rs`: modules and re-exports.
- `docs/architecture/editing-model.md`: new "Editor state" section
  (ids, documents, views, focus, mode, registry, `Context`, requests,
  seal rules); "Commands do not keep state" reworded per the answer to
  the "effect" decision.
- `docs/architecture/ui.md`: scroll is view state read by
  `EditorPane`; components keep hover, input text and other UI-only
  state.
- `docs/architecture/core.md`: "Limits" names where the whole-file flag
  lives.
- `docs/architecture/testing.md`: `glyph-editor` row.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.7` section.

## Phase A — Documents and views

1. Ids, `Document`, `View`, `EditorError`; `Editor::new`,
   `open_document`, `open_view`, `close_view`, `close_document`,
   `focus`, getters; version `0.1.7`; `lib.rs`.
2. Unit tests for open / close / focus and the whole-file flag.
   `make test`.

## Phase B — Editing through the editor

1. `apply`, `undo`, `redo`, `set_selection`; other-view mapping;
   version counter.
2. Unit tests; property test in `tests/editor.rs`. `make test`.

## Phase C — Modes, registry, context, requests

1. `Mode`, `set_mode` with seal; `Command`, `Registry`, `Invocation`,
   `Context` with helpers; `Editor::run` with the seal-after rule;
   `Request` and `take_requests`.
2. Unit tests with test-only commands. `make test`.

## Phase D — Docs and checks

1. `editing-model.md`, `ui.md`, `core.md`, `testing.md`;
   `CHANGELOG.md`, plan status, roadmap row; relative links checked.
2. `df -h /`, `make ci`.
3. Diff mutation run (new modules in a pure crate), after approval;
   missed mutants get tests here.
4. Clear the incremental cache.

## Tests

Unit tests (`#[cfg(test)]` per module):

- `Editor::new`: one empty scratch document, one focused view on it,
  mode `Normal`, empty registry, no requests.
- Ids are never reused after close.
- `open_view` focuses the new view with a cursor at 0; `close_view` of
  the focused view focuses another; closing the last view and
  `close_document` of the last view's document give `LastView`, state
  unchanged; a document with no views stays.
- Unknown ids give `UnknownView` / `UnknownDocument` from every method
  that takes one.
- Whole-file flag: `fits_whole_file(WHOLE_FILE_LIMIT)` is true,
  `WHOLE_FILE_LIMIT + 1` false; a small opened document has the flag
  on.
- Apply from view A on a document shown in A and B: A gets the
  transaction's selection (or its own mapped when `None`), B's
  selection is mapped (text inserted before B's cursor moves it);
  version +1; identity change set leaves the version.
- Undo / redo restore A's selection and map B's; return `false` at the
  root and at a leaf, version unchanged then.
- `set_selection` out of bounds errors; within bounds it adds no
  revision and makes the next edit start a new one.
- `set_mode` to another mode seals: two edits around it are two undo
  steps; `set_mode` to the same mode does not seal.
- `run`: unknown name errors; a command run in normal mode is sealed
  after, so two runs within the pause are two undo steps; two runs in
  insert mode within the pause merge into one; a command that switches
  insert → normal seals.
- `focus` seals the document losing focus.
- `register` of a duplicate name errors; `iter()` is in name order.
- `Context::count()` is 1 without a count; register and `now` reach
  the command.
- `request` then `take_requests` returns them in order and empties the
  queue; `Save` carries the document's version.
- `Display` of every `EditorError` variant names its values;
  `source()` of `History` is the inner error.

Property test (`proptest`, `crates/glyph-editor/tests/editor.rs`):

- Two or three views on one document; a random sequence of edits from
  any view (single and multi-range, text with multi-byte chars),
  selection changes, undos, redos and focus changes: after every step
  the text equals a `String` model, every view's selection is within
  the text length, and the document's version equals the number of
  steps that changed the text.
- From any state, undo until `false` restores the original text and
  leaves every view's selection in bounds.

Checks:

- `make ci` passes (`df -h /` first).
- Diff mutation run after approval
  (`git diff master > mutants.diff`,
  `make mutants ARGS="--in-diff mutants.diff"`).

## Definition of done

- `glyph-editor` exposes `Editor`, `Document`, `DocumentId`, `View`,
  `ViewId`, `Mode`, `Command`, `Registry`, `Context`, `Invocation`,
  `Request`, `EditorError`, `WHOLE_FILE_LIMIT`; no panics on bad input.
- All listed tests pass; diff mutation run has no missed mutants (or
  each is excluded with a reason), or the row says it is pending.
- `editing-model.md`, `ui.md`, `core.md`, `testing.md` updated and
  agreeing on scroll ownership and how commands apply effects.
- Root `Cargo.toml` version `0.1.7`; `CHANGELOG.md` has
  `## [0.1.7] - <date> (untagged)` with an `Added` entry for editor
  state, modes and the command registry.
- `make ci` green; `cargo deny` passes; incremental cache cleared.
- Plan status filled, roadmap row `landed` (or `implemented, mutation
  run pending`).

## Open risks to watch during implementation

- `Context` holds `&mut Editor`, so a command cannot hold a borrow of
  a document while calling `ctx.apply`. Commands read what they need,
  build the transaction, then apply. If S07 commands get awkward, add
  helpers on `Context`, not interior mutability.
- Seal-after-command uses the mode after the command; a future command
  that edits and then enters insert mode (`c`, S17) leaves its edit
  sealed by `set_mode` before typing starts, which is the wanted undo
  step. Recheck when `c` lands.
- Mode is per editor: with splits (S25) insert mode follows focus.
  Focus change seals, so no step spans views.
- `glyph-editor` already depends on `glyph-syntax` and `glyph-config`,
  both unused here; edges stay as 001 set them.
- Mutation testing was skipped this session: if this change is
  implemented this session, its diff run is deferred and the row stays
  `implemented, mutation run pending`, like 003–005.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Getters `document()`, `history()` etc. named in the plan | Also `Editor::documents()`, `views()`, `document(id)` / `view(id)` returning `Result`, `focused()`, `focused_view()`, `focused_document()`; `Context::editor()`, `view_id()`, `view()`, `text()`, `mode()`, `count_given()`; `Registry::len()`, `is_empty()`; `Invocation::new(now)`; `Mode: Default` | Read access commands, tests and S07 need; `count_given` lets a command tell "no count" from 1 |
| Errors as listed | Same variants, plus `From<ChangeError>` (into `History(Change)`) | Commands build transactions with `?` |
| Seal after a command | Also when the command returns an error | A failed command must not leave a step open into the next edit |
| `focus` seals the document losing focus | Closing the focused view seals its document too | Same rule: focus leaves that document |
| Property test: random steps | Steps 2 s apart, so nothing merges; the model is a revision tree of texts. Merging is covered by unit tests | Predicting merges again would repeat `glyph-core`'s history model |

## Status

Planned 2026-11-02. Scroll ownership and the command-effect shape
decided 2026-11-02 (maintainer: "make the best"). Implemented
2026-11-02: `Editor`, `Document`, `View`, ids, `Mode`, `Command`,
`Registry`, `Context`, `Invocation`, `Request`, `EditorError` in
`glyph-editor`; 37 unit tests, 2 property tests; `make ci` green. Diff
mutation run not yet approved; row stays `implemented, mutation run
pending`.

| Deferred | Why | Where it would go |
|---|---|---|
| Scroll in `View` | Needs the viewport height, which only the UI knows | S10 |
| Pending input in `Context` | No command reads a key yet | S18 |
| Saved revision, modified flag | Needs saving | S13 |
| Carrying out requests | I/O, binary | S13, S14 |
| Built-in commands and bindings | Next step | S07 |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
