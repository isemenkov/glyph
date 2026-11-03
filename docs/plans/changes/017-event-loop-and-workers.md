# Change 017 Implementation Plan — Event loop and workers

Step S12 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
the binary gets a worker pool. The UI thread keeps owning all editor
state; workers run jobs handed to them with the data they need and send
results back on a channel, and a `winit` `EventLoopProxy` wakes the
event loop to take them. Results computed for a document carry its
version, and `glyph-editor` answers whether that version is still
current so stale ones are dropped. The first job is loading the font
system at startup, which today blocks the UI thread before the first
frame; it now runs while the window and GPU come up.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md),
[workspace.md](../../architecture/workspace.md),
[render.md](../../architecture/render.md#measurements),
[testing.md](../../architecture/testing.md), and changes
[007](007-editor-documents-views-modes.md) (document version,
`Request`), [014](014-renderer.md) (`TextSystem`) and
[016](016-keyboard-input.md) (current `app.rs`).

## Scope recap

In scope:

- New workspace dependency `smol` (executor, `smol::channel`,
  `smol::unblock`, `futures_lite`), used by the `glyph` binary only.
- `glyph` binary, new `workers` module:
  - `Workers::new(threads, wake)`: a `smol::Executor` run by `threads`
    named threads (`glyph-worker-N`), a result channel, and a wake
    callback (`Arc<dyn Fn() + Send + Sync>`; the app passes one that
    sends on the `EventLoopProxy`, tests pass a counter).
  - `Workers::blocking(job)`: runs a blocking closure through
    `smol::unblock`, catches a panic in it, sends `Done` (the job's
    value or the panic message) and calls `wake` unless a wake is
    already pending.
  - `Workers::spawn(future)` for async jobs (no caller yet besides
    tests; LSP and file watching use it later).
  - `Workers::take()`: clears the wake-pending flag, then drains every
    result that is ready (`try_recv`).
  - `Drop`: stops the executor threads and joins them; jobs still in
    `unblock` are left to finish or die with the process.
- `glyph` binary, `app.rs`:
  - `EventLoop::<Wake>::with_user_event()`, `ApplicationHandler<Wake>`;
    `user_event` takes the results and handles each.
  - `run` starts the workers and the font job before the event loop.
    `App` holds `text: Option<TextSystem>` instead of `Running.text`;
    `redraw` presents nothing until the fonts arrive, then requests a
    redraw. Keys pressed before that go to the editor as now.
  - A font job that panics fails the app with `cannot load fonts:
    <message>`.
- `glyph-editor`: `Editor::is_current(document, version) -> bool`
  (false when the document is closed or its version moved on).
- Docs: concurrency.md (decisions below, open question closed),
  workspace.md (`smol` row), render.md (fonts off the UI thread,
  startup measurement), testing.md (rows).

Out of scope:

- Open and save on workers, `Request` handling, unsaved-changes quit
  (S13, S14). No built-in command emits a `Request` yet.
- LSP, parsing, search jobs (S19, S20, S22).
- Cancelling a running job; a result that is not wanted is dropped
  when it arrives.
- An event bus between subsystems (concurrency.md: in-thread dispatch).
- The panic hook writing recovery files (S16).

## Sources of truth

- [concurrency.md](../../architecture/concurrency.md): UI thread owns
  state, `smol` workers, messages only, `EventLoopProxy` wake, stale
  results by document version, `tokio` banned.
- [research: custom-drawn editor, "Event Handling and Concurrency
  Model"](../../research/Architecting%20a%20Stable,%20Low-Maintenance%20Custom-Drawn%20Editor_%20A%20Synthesis%20of%20Emacs%20Concepts%20and%20Helix's%20Modal%20Model%20in%20Rust.markdown#event-handling-and-concurrency-model)
  — unverified input.
- `smol` 2.x source and docs: `Executor::run`, `unblock`
  (`blocking` pool), `channel` (the `async-channel` re-export),
  `future::catch_unwind`.
- `winit` 0.30.13 source: `EventLoop::with_user_event`,
  `EventLoopProxy::send_event` (`EventLoopClosed`),
  `ApplicationHandler::user_event`; `winit` 0.31's `proxy_wake_up`
  (payload-free wake) for the shape that survives a bump.
- Existing code: `crates/glyph/src/app.rs` (`open`, `redraw`),
  `glyph_render::TextSystem::new`, `glyph_editor::Document::version`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Channel crate | `smol::channel` (the `async-channel` re-export), no separate dependency | Answers concurrency.md's open question: async tasks can `send().await`, the UI side uses `try_recv`; `smol` already carries it, so `crossbeam-channel` would be a second crate for the same job |
| How results reach the UI thread | Results on the channel; the proxy carries only a unit `Wake` | `winit` 0.31 drops the proxy payload (`proxy_wake_up`), so a payload-carrying proxy would be rewritten on the bump; the channel also lets tests run without an event loop |
| Wake coalescing | An `AtomicBool`: a sender wakes only when it flips it to true; `take` clears it before draining | A burst of results costs one event-loop wakeup; clearing before draining means a result sent during the drain wakes again, so none waits for the next unrelated event |
| Blocking work | Through `smol::unblock`; executor threads run async tasks only | A blocking job on an executor thread would stall the async tasks sharing it (LSP I/O later); `unblock`'s pool grows on demand and idle threads exit |
| Executor threads | 2 | They only poll async tasks; heavy work is in `unblock`. More when LSP measurements ask for it |
| Panics in jobs | `catch_unwind` around the job; the result carries the panic message, logged at `error`; the worker survives | One bad job must not take a worker or the editor down; the default panic message still goes to stderr until S16's hook |
| Stale results | `Editor::is_current(document, version)`; each result kind that depends on a document checks it in its handler | Staleness differs per kind: a parse or search result for an old version is dropped, but a save result for an old version still records what was saved (S13). A blanket drop in the pool would be wrong for saves |
| First job | Font system load (`TextSystem::new`) at startup, overlapping window and GPU setup; nothing drawn until it arrives | Gives the pool a real caller now instead of dead code until S13, and takes the longest blocking step off the UI thread before the first frame. Measured as startup to first frame against render.md's numbers |
| Shutdown | `Drop` stops and joins the executor threads; `unblock` jobs are not waited for | Executor threads stop at the next await, so the join is short; waiting for a save on quit is S14's job and needs to be explicit there |
| Where it lives | `glyph` binary (`workers.rs`); `glyph-editor` gains only `is_current` | workspace.md: pure crates spawn no threads |
| Dependencies | `smol` 2.x (latest at implementation, explicit version), `default-features` as published | concurrency.md names it; std has no executor or async channel. Recorded in workspace.md with what it pulls in |
| Mutation testing | None for this change | No new module in a pure crate; `is_current` is one method with unit tests. A full run is due anyway (see Status) |
| Version | Patch, 0.1.14 → 0.1.15, untagged | Backwards-compatible change before 1.0; no config key, command or binding changes |

## Files created / modified

Created:

- `crates/glyph/src/workers.rs`
- `docs/plans/changes/017-event-loop-and-workers.md` (this file)

Modified:

- `Cargo.toml` (`smol` in `[workspace.dependencies]`, version 0.1.15),
  `Cargo.lock`, `crates/glyph/Cargo.toml`
- `crates/glyph/src/app.rs`, `main.rs`
- `crates/glyph-editor/src/editor.rs`
- `docs/architecture/concurrency.md`, `workspace.md`, `render.md`,
  `testing.md`; `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Dependency

1. `smol` in `[workspace.dependencies]` with the current 2.x version;
   `glyph` depends on it.
2. `cargo deny check` passes (licenses, `tokio` ban, duplicates as
   warnings); workspace.md row lists what `smol` pulls in and why.

## Phase B — `is_current`

1. `Editor::is_current(DocumentId, u64) -> bool`.
2. Unit tests: fresh document at version 0 is current; after an edit
   the old version is not and the new one is; undo moves the version
   on (old one not current); a closed document is never current.

## Phase C — Workers

1. `Workers`, `Done<T>`, the wake flag, `blocking`, `spawn`, `take`,
   `Drop`, generic over the result type.
2. Unit tests with a counting wake: one blocking job arrives and wakes
   once; 100 jobs arrive complete and wake at least once and at most
   100 times, with a wake after the last result whenever the flag was
   clear; a result sent after `take` cleared the flag wakes again; a
   panicking job yields its message and the next job still runs; an
   async job through `spawn` arrives; dropping `Workers` joins its
   threads (no `glyph-worker-*` thread left, checked by a shared
   counter the thread loop decrements).

## Phase D — App wiring

1. `Wake` user event, `EventLoop::with_user_event`, `user_event`
   drains `Workers::take`.
2. Font job started in `run`; `App.text`; `redraw` waits for it; font
   panic → `fail`.
3. Proxy closed (`EventLoopClosed`) after exit is ignored.
4. Check by hand on Locus (maintainer's approval): window shows text as
   before; typing right after start works; startup to first frame in a
   release build compared with render.md's 127 ms (RADV); the window
   on a hidden workspace still causes no wakeups (`GLYPH_LOG=debug`,
   no frames logged).

## Phase E — Docs, version

1. concurrency.md: channel decided, wake coalescing, `unblock` rule,
   thread count, panics, shutdown, per-kind staleness with
   `is_current`; open question closed. workspace.md `smol` row.
   render.md: fonts load on a worker, new startup number. testing.md
   rows for `workers` and `is_current`.
2. Version 0.1.15, `CHANGELOG.md`, roadmap row, plan status.

## Tests

- `glyph-editor`: `is_current` unit tests.
- `glyph`: `workers` unit tests (Phase C); app wiring by hand
  (Phase D.4).
- `make ci` green. `df -h /` showed 8.5 GiB free when this plan was
  written, under the 10 GiB floor: clear the incremental cache before
  `make ci`; if still under 10 GiB, stop and ask the maintainer to
  free space.

## Definition of done

- Worker pool in the binary; results reach the UI thread through the
  channel and a coalesced proxy wake; panicking jobs are reported, not
  fatal to the pool.
- Fonts load on a worker; the first frame shows text as before; startup
  to first frame measured.
- `Editor::is_current` with tests.
- concurrency.md, workspace.md, render.md, testing.md updated.
- Workspace version 0.1.15; `CHANGELOG.md` has `## [0.1.15] -
  YYYY-MM-DD (untagged)` with Changed (fonts load in the background
  while the window opens) and Added (`smol` worker pool; internal, one
  line).
- Roadmap row and this plan's status filled; incremental cache cleared.

## Open risks to watch during implementation

- `TextSystem` (cosmic-text `FontSystem`, `fontdb`) must be `Send` to
  come back from a worker; the compiler says so in Phase D. If not,
  load the `fontdb::Database` on the worker and build `TextSystem` on
  the UI thread with `TextSystem::with_fonts`.
- `smol::block_on` / `async-io` may start its reactor thread
  (`async-io`) even with no I/O; one idle thread, acceptable, noted in
  concurrency.md.
- `smol` may add duplicate-version warnings (`futures-lite`,
  `polling`, `rustix` next to `winit`'s `calloop`); warnings only, list
  them in workspace.md.
- Wayland maps the window only on its first commit; waiting for fonts
  delays that. If fonts arrive after the window is ready, measure the
  gap; if large, present a background-only first frame.
- Coalescing race: the flag must be cleared before the drain, not
  after, or a result can sit until the next event. The Phase C test
  covers it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Blocking jobs through `smol::unblock`, whose "idle threads exit" | A thread of its own per blocking job (`glyph-job`), exiting when done; `blocking` returns an error if the thread cannot start | `blocking` 1.7.0 keeps an idle pool thread forever below its 500-thread limit and wakes it every 500 ms (measured: 6 context switches in 3 s idle). With own threads no worker thread switches while idle. Jobs are few and short, so a spawn per job costs nothing that matters. Approved by the maintainer |
| Jobs send `Done<T>` (value or panic message) | Each job passes `on_panic: FnOnce(String) -> T`; results are plain `T` | A bare panic message does not say which job failed, so the app could not turn a font panic into `cannot load fonts`. `on_panic` keeps the result typed per job |
| Wake-coalescing tests as listed | Also a test that a pending wake is not repeated until `take`, and one for a panicking async job | Cover the flag's other side and `spawn`'s panic path |

## Status

Planned 2026-11-03. Implemented 2026-11-03 as 0.1.15 (untagged):
Phases A–E done; `make ci` green (419 tests). Phase D.4, the check by
hand on Locus, passed 2026-11-03; the release startup to first frame
was not reported separately, so render.md keeps the change 014
numbers.

| Deferred | Why | Where it would go |
|---|---|---|
| Open and save jobs, `Request` handling | Their own step | S13, S14 |
| Job cancellation | No long job yet | S19 (search) or S22 (LSP) |
| Waiting for in-flight saves on quit | Needs saves first | S14 |
