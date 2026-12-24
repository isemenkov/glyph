# Change 023 Implementation Plan — Clipboard and primary selection

Step S15 of the [implementation plan](../../implementation-plan.md#files-and-safety):
yank and paste, registers, and the system clipboard and primary
selection on Locus. `y` copies the selection into a register, `p` / `P`
paste it, `"` picks a register, `+` is the Wayland clipboard and `*`
the primary selection, and a selection made in Glyph becomes the
primary selection other apps paste with a middle click. `x` (line) and
`%` (whole text) give normal mode its first selections longer than one
grapheme, so there is something worth copying. The Wayland side is a
small client of Glyph's own over `ext-data-control-v1` on a second
connection, with no `unsafe` code, tested against an in-process fake
compositor.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#platform-integration),
[editing-model.md](../../architecture/editing-model.md),
[concurrency.md](../../architecture/concurrency.md),
[core.md](../../architecture/core.md#large-files),
[config.md](../../architecture/config.md),
[workspace.md](../../architecture/workspace.md) and changes
[007](007-editor-documents-views-modes.md) (`Context`, `Invocation`
with `register`, `Request`),
[008](008-phase-1-commands.md) (phase 1 commands, cursor model),
[016](016-keyboard-input.md) (key dispatch, pending input),
[017](017-event-loop-and-workers.md) (workers, wake) and
[022](022-minibuffer-and-commands.md) (messages, prompt routing).
Research input: [Clipboard on Locus without unsafe code](../../research/Clipboard%20on%20Locus%20without%20unsafe%20code.md).

## Scope recap

In scope:

- `glyph-editor`:
  - New `register` module: `Registers` on `Editor`. A value is a list
    of `Rope`s, one per selection range. Names: `"` default, `a`–`z`
    named, `_` black hole (reads empty, writes dropped), `+` clipboard
    and `*` primary (system registers, below).
  - Selection commands: `extend_line_below` (`x`: select the whole
    line with its break; again or with a count, extend by lines) and
    `select_all` (`%`). With them `i` / `a` on a longer range insert
    before its start / after its end (Helix), and a motion collapses
    it to the block at its cursor position, as the cursor model
    already says for any range.
  - Register prefix in normal mode: `"` then one character sets
    `Invocation::register` for the next command, with a count before
    or after it. Shown in the pending keys (`"a`).
  - Commands: `yank` (`y`), `paste_after` (`p`), `paste_before` (`P`),
    `yank_to_clipboard` (`space y`), `paste_clipboard_after`
    (`space p`), `paste_clipboard_before` (`space P`),
    `delete_selection_noyank` (`A-d`); `delete_selection` (`d`) now
    yanks what it deletes into the register (default `"`).
  - Insert mode: `C-r` then a register name inserts that register at
    the cursor (`insert_register`).
  - System registers through requests: a yank to `+` / `*` keeps the
    value and queues `Request::SetSelection { target, text }`. A paste
    from them, when Glyph does not own that selection, queues
    `Request::Paste { target, seq }` and puts the editor in a
    *waiting* state: keys and committed text are held, in order, until
    `Editor::paste_result(seq, …)` applies the paste at the current
    selection and replays them, or `Editor::paste_timeout(seq)` /
    `esc` cancels it and replays them.
  - Auto primary: after each input, when the focused view's primary
    range is longer than one grapheme and differs from the last one
    offered, queue `Request::SetSelection { Primary, … }` with that
    text. Off with `primary-selection = false`.
- `glyph` binary:
  - New `clipboard` module: own Wayland connection, binds `wl_seat`
    and `ext_data_control_manager_v1`, tracks the current clipboard and
    primary offers and their MIME types on a `glyph-clipboard` thread;
    owns sources and serves `send` on blocking jobs; reads pastes on
    blocking jobs; reports results through the worker channel.
  - `Workers::spawner()`: a cloneable handle that starts blocking jobs
    and delivers their results, for the clipboard thread.
  - Carries out `SetSelection` and `Paste`; a paste deadline joins the
    event loop's `WaitUntil` (with the caret blink).
  - No data-control global (another compositor, or Locus gating it
    later) or connection lost: `+` and `*` work as registers inside
    Glyph; `warn` in the log, message `system clipboard not available`
    on the first use.
- `glyph-config`: default keymap rows; `primary-selection` key in
  `config.toml` (bool, default `true`). `"` and `C-r` are prefix keys
  read by input, not bindings.
- Docs: render.md (clipboard rows), editing-model.md (registers,
  prefix, new commands, waiting state, cursor model for longer ranges,
  keymap table), concurrency.md (clipboard thread, jobs, spawner),
  config.md (`primary-selection`), workspace.md (new direct
  dependencies and the dev-dependency, why), risks.md (clipboard row,
  `weston` has no data-control, data-control gating), testing.md rows;
  CHANGELOG, roadmap.

Out of scope:

- Middle-click paste in Glyph and mouse selections: S31. Other apps
  can middle-click paste Glyph's selection from this change.
- Select mode, multiple selections, word / paragraph motions: S17,
  S18. `x` and `%` are the only new selection commands; registers keep
  one value per range so S17 needs no format change.
- `R` (replace with register), `A-p` (paste every value), multi-range
  paste rules: S17.
- MIME types other than plain text (images, `text/uri-list`).
- `clipboard = "unnamedplus"` (`+` as default register): no user asks
  for it yet.
- `:registers`, macros (`q`, `@`), persistent registers (S29).
- `C-r` inside the minibuffer (prompt keys fixed in 022).

## Sources of truth

- `ext-data-control-v1` XML in `wayland-protocols` 0.32.13
  (`protocols/staging/ext-data-control/`, module
  `wayland_protocols::ext::data_control::v1::{client, server}`,
  features `client`, `server`, `staging`); present in the cargo
  registry volume.
- `wayland-client` 0.31.15 (`Connection::connect_to_env`,
  `EventQueue::blocking_dispatch`, proxies `Send + Sync`) and
  `wayland-server` 0.31 (`Display`, `ListeningSocket`, for the fake
  compositor). `wayland-client`, `wayland-protocols` are in
  `Cargo.lock` through `winit`.
- Locus `handlers/selection.rs` (0.5.22, per research): ext and wlr
  data-control globals open to every client.
- Helix `helix-term/src/commands.rs` (`yank`, `paste_after`,
  `paste_before`, linewise paste when the value ends with a line
  break, `select_register`, `insert_register`, `extend_line_below`,
  `select_all`) and `helix-view/src/register.rs` (`_`, `+`, `*`,
  values joined with a line break for the system clipboard), for
  comparison only.
- `wl-clipboard` (`wl-copy`, `wl-paste`) for text MIME types offered
  and accepted.
- Existing code: `glyph_editor::{Editor, Context, Invocation, Request,
  input::Pending, cursor, Document::line_ending}`,
  `glyph::{app, workers, blink}`, `glyph_core::ChangeSet`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Clipboard client | Research option D: own client on `wayland-client` + `wayland-protocols` (`ext-data-control-v1`) on a second connection. Not `smithay-clipboard` (A: one `unsafe` call with the display pointer and its own thread anyway), not `wl-clipboard-rs` (B: last release March 2024, more crates for ~300 lines) | Keeps `unsafe_code = "deny"` without exceptions; no new package in the runtime tree. **Departs from render.md**, which names `smithay-clipboard` and `wl_data_device`; both rows are rewritten here once approved |
| Why not the window's connection | — | `winit` does not hand out its `Connection` safely, and a second connection has no focus or serial for `wl_data_device` (research option C). Data-control needs neither |
| `wlr-data-control` | Not bound; ext only | Locus has both; ext is the standard one and has primary selection in v1. Fallback to wlr only as a recorded deviation if ext misbehaves on Locus |
| Something to copy in phase 1 | Add `x` (`extend_line_below`) and `%` (`select_all`) here, ahead of S17 / S18; `i` / `a` on a longer range insert at its start / end | Phase 1 normal mode only has one-grapheme blocks, so without them `y` copies one character and the step's goal ("yank and paste across apps") is not met. Both are selections, not motions, and need no select mode. **Departs from the step order**; implementation-plan.md S15 row gains them once approved |
| Clipboard thread | `glyph-clipboard` owns the `EventQueue` and runs `blocking_dispatch`; offers and owned sources live in a `Mutex`-guarded state shared with the `Clipboard` handle on the UI thread. The UI thread creates sources, calls `set_selection` / `receive` and flushes; it never dispatches. The UI thread is not woken by offers from other apps | `blocking_dispatch` sleeps until an event: no idle wakeups (worker rule). Proxy requests from another thread are allowed by `wayland-client` |
| Jobs from the clipboard thread | `Workers::spawner() -> Spawner<T>`: `Clone`, holds the `Arc<Outbox>`, offers the same `blocking(job, on_panic)` | `Workers` itself is not `Clone`; `blocking` only needs the outbox. One thread rule (`glyph-job`) for all blocking work |
| Serving a copy | On `send(mime, fd)` a blocking job writes the value's rope chunks (joined with the document's line ending between ranges) to the fd and drops it. A reader closing early (`EPIPE`) is logged at `debug`, other errors at `warn`; nothing is delivered on success | A multi-MB selection or slow reader never stalls dispatch; writing chunks avoids building one `String` |
| Register values as `Rope` | `Vec<Rope>`; yank builds a `Rope` from the slice, `SetSelection` carries clones (cheap) | `%y` on a 100 MB file copies once on the UI thread, the clipboard side costs nothing more; paste converts to a `String` once, as `ChangeSet::insert` needs |
| Reading a paste | `receive(mime, write end of std::io::pipe())`, flush, drop the write end, then a blocking job reads to EOF and delivers `PasteRead { seq, result }` with a wake | Reading can block on a slow source; std pipes give `OwnedFd` without `unsafe` or a new crate |
| Paste ordering | Waiting state in the editor: keys and committed text arriving while a system paste reads are held in order (at most 1024 events; beyond, further ones are dropped with a `warn`) and replayed after the paste is applied or cancelled. `esc` while waiting cancels the paste. Deadline 2 s, then `clipboard did not answer` and replay. A late result after cancel is dropped by `seq` | Behaves like a synchronous paste: `space p j` pastes then moves, never the other way round; no version check needed because nothing runs between request and apply. The deadline keeps a hung source from freezing input |
| Own source | When Glyph owns the selection (no `cancelled` since its `set_selection`), the editor pastes its kept value at once, no request, no waiting | No round trip; the common case (copy and paste inside Glyph via `+`) stays instant. The binary tells the editor ownership changes (`Editor::set_selection_owned(target, bool)`) |
| MIME offered | `text/plain;charset=utf-8`, `UTF8_STRING`, `text/plain` | What `wl-copy` offers for text |
| MIME accepted | First match in that order, `charset` compared case-insensitively; `text/plain` read as UTF-8; none → `clipboard has no text` | Same list; some apps send `charset=UTF-8` |
| Paste checks | Not UTF-8 → `clipboard text is not UTF-8`; over 256 MiB → stop reading, `clipboard text too large`; empty → nothing pasted, no message | Same limit as whole-file features ([core.md](../../architecture/core.md#large-files)); a hostile source cannot fill memory |
| Auto primary | On by default: after an input, a focused primary range longer than one grapheme that differs from the last one offered becomes the primary selection (text taken lazily from a rope clone and range when an app asks). `primary-selection = false` turns it off. Explicit `"*y` works either way | GUI convention on Linux (GTK, Qt, Vim with `autoselect`); costs one source per changed selection, no copy until requested. The switch is for users of clipboard managers that log the primary selection |
| Registers prefix | `"` + one character in normal mode, read in `input::Pending` like a count (`3"ay` and `"a3y` both work); the character is the logical key text, so layouts where `"` is shifted work as `:` does; unknown name → `no register named <c>` | Helix / Vim habit; `Invocation::register` has existed since 007 without a source |
| Default register | `"` for `y`, `p`, `P`, `d`, `C-r`; `space y` / `space p` / `space P` use `+` | Helix layout: internal by default, clipboard one key away |
| `d` yanks | `delete_selection` writes the deleted text to the register; `A-d` deletes without; `"_d` too | Helix behaviour; `d` still deletes the same text, so not breaking |
| Paste placement | Value ending in a line break: linewise, `p` at the start of the line after the selection end, `P` at the start of the selection's first line; on a last line without a break one is inserted first. Otherwise `p` after the selection end, `P` before its start. `count` repeats the value. The pasted text becomes the selection (normal mode). One transaction, one undo step; in insert mode `C-r` joins the typing step | Helix rules; select-then-act |
| Line endings | Pasted text converted to the document's line ending; a lone `\r` kept. Yanked text kept as in the document | Keeps a CRLF file free of LF lines from other apps; files.md keeps the rope's endings as they are |
| Unavailable clipboard | `+` / `*` keep working inside Glyph (yank stores, paste reads the kept value); `warn` once at start, message once on first use | Glyph still runs under a compositor without data-control, e.g. `weston` for the risk check |
| Testing the Wayland client | Integration test with an in-process fake compositor on `wayland-server` (dev-dependency of `glyph`, with `wayland-protocols` `server`): seat plus ext data-control manager, device, source, offer; the test drives copy, paste, primary, cancel, a slow source and a missing global | Otherwise the protocol code is only checked by hand; `make ci` then covers it in the container. Dev-only, so the shipped tree is unchanged |
| Version | Patch, 0.1.19 → 0.1.20, untagged | New commands, bindings and config key, backwards compatible; `d` deletes the same text as before |
| Mutation testing | Diff run over `glyph-editor` (new `register` module, input prefix, waiting state, new commands) | process.md: a plan adding a module to a pure crate names a diff run |
| Dependencies | `[workspace.dependencies]`: `wayland-client = "0.31.15"`, `wayland-protocols = { version = "0.32.13", features = ["client", "staging"] }` (runtime, `glyph` only), `wayland-server = "0.31"` with the matching exact patch version at implementation (dev only; `glyph` dev-dependency enables `wayland-protocols/server`). `default-features = false` where it keeps the runtime tree unchanged. Reasons in workspace.md | std cannot speak Wayland; the runtime pair adds no package to the lock; `wayland-server` is the only new package and only in tests |

## Files created / modified

Created:

- `crates/glyph-editor/src/register.rs`
- `crates/glyph-editor/tests/registers.rs`
- `crates/glyph/src/clipboard.rs`
- `crates/glyph/tests/clipboard.rs` (fake compositor) or a
  `clipboard/fake.rs` test module if the client stays `pub(crate)`
- `docs/plans/changes/023-clipboard-and-primary-selection.md` (this
  file)

Modified:

- `Cargo.toml` (version, workspace dependencies), `Cargo.lock`
- `crates/glyph/Cargo.toml`
- `crates/glyph-editor/src/editor.rs`, `commands.rs`, `command.rs`,
  `cursor.rs`, `input.rs`, `request.rs`, `error.rs`, `lib.rs`; tests in
  `crates/glyph-editor/tests/`
- `crates/glyph-config/src/default_keymap.toml`, `config.rs`
- `crates/glyph/src/app.rs`, `main.rs`, `workers.rs`
- `docs/architecture/render.md`, `editing-model.md`, `concurrency.md`,
  `config.md`, `workspace.md`, `risks.md`, `testing.md`;
  `docs/implementation-plan.md` (S15 row: `x`, `%`);
  `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Selections and internal registers

1. `extend_line_below`, `select_all`; `i` / `a` on longer ranges;
   cursor model text for longer ranges in normal mode.
2. `Registers`, names, black hole; `Editor::registers()`.
3. `yank`, `paste_after`, `paste_before`, yanking `delete_selection`,
   `delete_selection_noyank`; placement, count, line endings,
   selection after paste.
4. Default keymap rows.

## Phase B — Register prefix and `C-r`

1. `"` prefix in `input::Pending`, with a count either side, shown in
   pending keys.
2. `C-r` in insert mode and `insert_register`.

## Phase C — System registers in the editor

1. `Request::SetSelection`, `Request::Paste`, `PasteError`.
2. Waiting state: hold keys and text, `paste_result`, `paste_timeout`,
   `esc` cancel, replay; ownership and availability setters.
3. `space y` / `space p` / `space P`; auto primary after input;
   `primary-selection` config key.

## Phase D — Wayland client in the binary

1. `Workers::spawner()`.
2. Dependencies; `clipboard.rs`: connection, registry, seat, manager,
   data device; offer tracking (`data_offer`, `offer`, `selection`,
   `primary_selection`, `finished`); `glyph-clipboard` thread.
3. Owned sources: MIME offers, `set_selection` /
   `set_primary_selection`, `send` jobs writing rope chunks,
   `cancelled` → ownership off.
4. Paste: MIME choice, pipe, read job with size and UTF-8 checks,
   result delivery; deadline in the event loop.
5. Unavailable and connection-lost states; app wiring.

## Phase E — Fake compositor tests

`wayland-server` fake with seat and ext data-control; the tests listed
below.

## Phase F — Docs

Architecture files, implementation-plan row, testing rows, CHANGELOG,
roadmap row.

## Tests

- `glyph-editor` (`tests/registers.rs`, `tests/commands.rs`, unit tests
  in `register.rs`):
  - `x` selects the line with its break; `x x` and `3x` extend; `x` on
    the last line without a break; `%` on empty and non-empty text;
    `i` / `a` on a line selection; `h` collapses it.
  - `x y p` pastes the line below; `x y P` above; on a last line
    without a break; charwise `y p` / `y P`; `count`; pasted text
    selected; one undo step removes the paste.
  - `d` fills `"`; `A-d` and `"_d` leave it; `"ay` then `"ap`; `"a`
    and `"b` independent; empty register → message, no change.
  - Prefix: `"a`, `3"ay`, `"a3y`, unknown name, `esc` after `"`;
    pending keys show `"a`.
  - `C-r a` inserts and stays in the typing undo step; `C-r esc`
    inserts nothing.
  - Line endings: LF into CRLF, CRLF into LF, lone `\r` kept.
  - Grapheme safety: paste after a ZWJ emoji and a combining cluster.
  - System registers: `"+y` queues `SetSelection { Clipboard }`;
    `space p` not owned queues `Paste` and waits; keys typed while
    waiting replay after the paste in order (`space p j` pastes, then
    moves); `paste_timeout` replays without pasting and gives the
    message; `esc` cancels; a late result after cancel is dropped;
    errors become messages; owned selection pastes at once with no
    request; unavailable clipboard pastes the kept value; held-event
    cap.
  - Auto primary: `x` queues one `SetSelection { Primary }`; a block
    cursor queues none; the same range twice queues one; off with the
    config key.
  - Keymap test: every built-in command has a binding or a `:` name.
- `glyph-config`: `primary-selection` parses, default `true`, wrong
  type reported with file and line.
- `glyph` binary:
  - Unit: MIME choice (order, case-insensitive charset, none); read job
    over a std pipe (text, invalid UTF-8, cap, early close); send job
    writes all chunks and the join; spawner delivers results and
    survives a panic.
  - Fake compositor: copy from Glyph read by a fake client in each MIME
    type; paste of another client's offer; primary both ways;
    `cancelled` turns ownership off; a source that never writes hits
    the deadline; a 16 MB copy both ways; no data-control global →
    unavailable; compositor socket closed → unavailable.
- Manual on Locus: `x y` then `wl-paste`; `wl-copy` then `space p`;
  select with `x`, middle-click in a terminal; `wl-copy --primary` then
  `"*p`; a multi-MB copy both ways while typing (no stall); a CRLF file
  pasting LF text; closing the source app before paste.
- Mutation testing: diff run over `glyph-editor`.
- Check: `make ci`; runtime `cargo tree` gains no package
  (`wayland-server` appears under dev-dependencies only); `cargo deny`
  passes.

## Definition of done

- `x`, `%`, `y`, `p`, `P`, `d` / `A-d`, the `"` prefix and `C-r` work
  with internal registers; `space y` / `space p` / `space P`, `"+`,
  `"*` and the automatic primary selection move text between Glyph and
  other apps on Locus through `ext-data-control-v1`.
- Copy and paste never block the UI thread; keys typed during a paste
  apply after it in order; a silent source times out after 2 s;
  oversize and non-UTF-8 text is refused with a message.
- Without data-control Glyph starts and `+` / `*` work inside it.
- No `unsafe`; the runtime dependency tree gains no package.
- `make ci` passes, fake compositor tests included; the diff mutation
  run reports no missed mutants in the changed code (or they are
  covered / excluded with a reason).
- `Cargo.toml` at `0.1.20`; `CHANGELOG.md` has
  `## [0.1.20] - YYYY-MM-DD (untagged)` with Added (registers,
  clipboard, primary selection, `x`, `%`, `primary-selection`) and
  Changed (`d` also yanks) lines; roadmap row, implementation-plan row,
  architecture docs and testing rows updated.

## Open risks to watch during implementation

- Backend unification: `winit` uses `wayland-backend` with `dlopen` of
  `libwayland-client`; the direct dependency must not switch it to the
  pure Rust backend or add features. Compare `cargo tree -e features
  -p glyph` before and after.
- Fake compositor in the container: the client side dlopens
  `libwayland-client.so`; the dev image must have it (the `gui` image
  does). If the dev image lacks it, add the package there as a
  docker-only part of this change and record it.
- `flush` returning `WouldBlock` on a full socket when the UI thread
  sends requests; needs a retry or hand-off to the clipboard thread.
- `ext_data_control_v1` on Locus: confirm the global's version and
  that `primary_selection` events arrive.
- Auto primary with clipboard managers: some re-take the primary
  selection after every set, so Glyph's ownership flips constantly;
  harmless (paste then reads through the pipe), but watch for a
  feedback loop in the log.
- Held input during a paste: IME commits and window events (resize,
  focus) must not be held, only keys and text; the focus check after a
  paste must still run.
- A source that never closes its pipe keeps one read job thread alive
  after the deadline; acceptable, watch for leaked threads in the
  manual test.
- `i` / `a` on longer ranges changes existing tests if any build such
  ranges by hand; expected, check 008 tests still hold for blocks.
- Locus may later restrict data-control to privileged clients; then
  Glyph needs a Locus config entry. Noted in risks.md.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `"` and `C-r` read by input, nothing said about bindings | `Keymap::resolve` refuses a normal-mode binding starting with `"` and an insert-mode one starting with `C-r`, as it does digits | Such a binding could never run; a silent dead binding is worse than an error |
| `x`, `%` in any mode | No-ops in insert mode; `p` / `P` / `space p` in insert mode paste at the cursor as `C-r` does | Insert mode has gaps only; found by the cursor-model property test |
| `paste_result(seq, …)` | `paste_result(seq, target, result, now)` | The pasted text is kept as the value of `+` / `*`, so a later paste with the clipboard gone still has it |
| `Spawner` offers `blocking(job, on_panic)` | Also `deliver`; the clipboard takes a `Sink` trait object implemented by `Spawner<T: From<ClipboardEvent>>`; serving runs on `workers::detached` (a `glyph-job` thread delivering nothing) | Keeps the clipboard module free of the app's `Outcome` type; "nothing delivered on success" needs a job that delivers nothing |
| Linewise `p` on a last line without a break inserts one first | Only when that line has content; on the empty last line the text goes in as it is | Otherwise `p` on the end cursor would add an empty line |
| — | A paste whose text times `count` is over 256 MiB is refused (`the paste is too large`) | `MAX_COUNT` × a large value could otherwise fill memory |
| Held events beyond 1024 dropped with a `warn` | `key` / `insert_text` return `InputDropped`, which the binary logs at `warn` and shows | The editor crate does not log |
| Fake compositor in `tests/clipboard.rs` or `clipboard/fake.rs` | `clipboard/fake.rs` and `clipboard/tests.rs` | The client is `pub(crate)` in the binary |
| Risk: `flush` returning `WouldBlock` | Retried every 10 ms on a job, up to 2 s, then a `warn` | The UI thread never waits on the socket |
| — | Without data-control the editor starts with the clipboard unavailable until the binary connects | The editor alone has no clipboard; tests set it |

Found while testing: a paste asked for right after another app takes
the selection can still read Glyph's old offer, which is already
cancelled, and paste nothing. The tests wait for the new offer; in use
the window is a round trip. Recorded in risks.md.

## Status

Implemented 2026-11-04 as 0.1.20 (untagged). `make ci` passes, fake
compositor tests included; the runtime `cargo tree` of `glyph` gains no
package and no feature (`wayland-server` is a dev-dependency only).
Pending: the manual Locus check listed under Tests, and the diff
mutation run over `glyph-editor`.

| Deferred | Why | Where it would go |
|---|---|---|
| Middle-click paste inside Glyph, mouse selections | Needs the mouse | S31 |
| Select mode, multiple selections, word motions | Own steps | S17, S18 |
| `R`, `A-p`, multi-range paste rules | One range in phase 1 | S17 |
| `clipboard = "unnamedplus"` | No user asking yet | Later change |
| Non-text MIME types | Text editor; no need yet | Later change |
| `:registers`, macros | Not in S15 | Later change |
| `C-r` in the minibuffer | Prompt keys fixed in 022 | Later change |
| Persistent registers | Sessions | S29 |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
