# Change 115 Implementation Plan — Linked windows

Request: open more than one window on the same project, all sharing the
editor's state: the open buffers, their text and undo, language servers,
git, registers and histories. A new window on the project shows the same
buffers as the others. Each window keeps its own mode, like the splits
do now. Windows on another project are not linked: they stay separate
Glyphs, as they are today. A linked window shows an icon in its bar. This
is core functionality, not an experiment.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#editor-state)
(documents, views, splits, panels, explorer, quit),
[render.md](../../architecture/render.md) (window, surface, frame pacing),
[ui.md](../../architecture/ui.md) (compositor, minibuffer),
[files.md](../../architecture/files.md#sessions) (sessions, recovery) and
[concurrency.md](../../architecture/concurrency.md) (UI thread, workers,
the project launch).

## Scope recap

In scope:

- One Glyph process per project can own any number of OS windows. Every
  window shows the same documents; edits, undo, saves, diagnostics, git
  state and registers are shared, because there is only one copy of each.
- Per-window state: layout and views, focus, mode, pending keys, prompt,
  picker, explorer, docks and panels, popups, message, dashboard, drag,
  git log.
- `new_window` command (`C-w n`, `:new-window`): opens a window on the
  same project whose one view shows the focused view's document,
  selection and scroll copied, like a split.
- Closing: `:quit` on the last view of a window and the window's close
  button close that window only while another one is open; on the last
  window both behave as today (quit with the unsaved question).
  `:quit-all` quits the whole Glyph from any window, as today.
- Joining from outside: starting `glyph` (with or without files) in a
  project that a running Glyph already owns opens a new window in that
  Glyph and the new process exits. That covers the project picker too:
  it starts a Glyph, which joins the owner when there is one.
- Indicator: with two or more windows, the minibuffer row shows a link
  icon and `<this window's number>/<count>` at its right edge.
- Sessions save and restore every window's layout.

Out of scope (deferral table in Status):

- Windows on different projects in one process (explicitly not wanted:
  another project stays another Glyph, never linked).
- Moving a view or tab from one window to another.
- A flag to force a separate Glyph on a project that already has one.
- Window titles that tell linked windows apart.
- Linking across machines or users.

## Sources of truth

- `winit` 0.30.13: several windows on one `ActiveEventLoop`
  (`create_window`, `WindowEvent` tagged with `WindowId`), per-window
  `request_redraw`, `pre_present_notify`, `with_activation_token`.
- `wgpu` 30.0.2: one `Instance`/`Adapter`/`Device` drives several
  `Surface`s; `Adapter::is_surface_supported` before configuring a new
  one.
- `xdg_activation_v1`: a token handed from the joining process to the
  owner, so the new window gets focus.
- `unix(7)`: `AF_UNIX` stream sockets, `ECONNREFUSED` on a stale socket
  file, `$XDG_RUNTIME_DIR` (XDG Base Directory spec) as the per-user
  runtime dir, mode `0700`.
- Existing code copied from: the split's view copy (`vsplit`), the
  session key (`session::key`, FNV-1a of the project root), the project
  launch (`project.rs`), the recovery dir's `flock` (`recovery.rs`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Process model | One process owns all windows of a project; another project is another process, as today. | Sharing one copy of documents, undo, LSP and git needs no sync at all. Separate processes kept in sync would need merging of edits and undo across processes and duplicate language servers; that is a collaboration engine, far worse for correctness. |
| Shared vs per-window state | Rule: what is about the project and its files is shared, what is about what the user looks at or types is per window. Shared: documents, registry, keymap, registers, `:`/search/command histories, marks, languages, projects, working dir and root, file operations, diagnostics and problem cache, locations, git status/commit/sync/branch/conflict states, the last search pattern, config settings. Per window: layout, views it holds, focus, focus count, mode, pending keys, message, prompt, picker and its room, explorer, docks, panels, panel focus, popups, preview state, pending jump, drag, dashboard, shown hits, paste waiting, recovery offer, git log. | Mode per window was asked. Marks and registers are what a user expects to carry between windows (Vim and Emacs share them). Git state is one repository with one operation at a time. |
| How `Editor` holds windows | New `glyph_editor::window` with `WindowId` (counter, never reused, like `ViewId`) and `WindowState` (the per-window fields above). `Editor` keeps the active window's state inline (`self.window`) and parks the others in a `BTreeMap<WindowId, WindowState>`; `Editor::activate(id)` swaps. Views stay in the one `views` map, each owned by exactly one window. | Commands keep working on "the" window with one field path, no map lookup and no borrow split per access; a parked window cannot be touched by a command by accident. A map lookup on every access was the other option: more code at every call site and no gain. |
| Which window an event acts on | The binary activates the window a `winit` event belongs to before handling it, and the window it draws before drawing. Requests queued during an event are drained before the next activation, so they act in that window. | Keys, pointer and IME already go to one window at a time. |
| Results of jobs | A worker result carrying a `ViewId` or `PickerId` acts in the window that owns it (`Editor::window_of_view` / `window_of_picker`, the binary activates it first). Process-wide news without one (a file changed on disk, a language server or git sync message) shows in the window focused last. | A result must land where it was asked for, also after the user switched windows. |
| Pickers in two windows | The file listing and grep runs are keyed by picker id instead of one slot each, so one window's picker does not stop another's listing. Ranking and preview keep their newest-wins slot; a picker whose answer was dropped asks again when its window is next active. | Listings take seconds and are worth keeping; ranking follows typing, which only the active window does. |
| Explorer | Per window: the explorer itself (directory, rows, selection, filter, scroll), its hidden-files toggle and the last directory per root, copied from the window that opened the new one. Shared: the entries cut or copied for a paste, and the refresh after any file operation, which reaches the explorers of every window. | Each window can browse a different part of the tree, and a cut in one window can be pasted in another, like the clipboard. |
| Undo grouping across windows | Activating another window seals the open revision of the window left, as leaving insert mode does. Its mode stays. | Two windows in insert mode on one document would otherwise mix their typing into one undo step. |
| GPU and text | One `Gpu` (device, queue) and one `TextSystem` for the process; per window its `WindowSurface`, `Renderer`, `Compositor`, scale, pointer, modifiers and IME state. `WindowSurface::attach(gpu, window, size, forced)` makes the surface of a later window, checking `is_surface_supported`. | One device avoids a second set of pipelines and font loading. A renderer per window keeps atlases and per-frame buffers apart, so one window's frame never overwrites another's before it is presented; the atlases are a few MiB. |
| Cursor blink | One blink timer; the window with keyboard focus blinks, the others draw their cursor as an unfocused window does today. | Matches what a user sees with two unlinked Glyphs now. |
| New window content | One view on the focused view's document, selection, top line and jump list copied (as `vsplit` copies), normal mode, no picker or panels open, the dashboard not shown. | "See the same buffers": every document is open in it at once (tabs), the current one in front. |
| Command and key | `new_window`, palette label `New window`, `:new-window`, key `C-w n` / `C-w C-n` (free). | `C-w` already holds the view and dock commands; keymap 114 binds every command. |
| Close behaviour | Window close button and `:quit` on a window's last view close only that window while another is open, never asking: nothing is lost, the documents stay open in the others. On the last window: as today. `:quit-all` quits everything from any window, with the quit question. | Closing one of several windows must not quit the editor. Behaviour with one window is unchanged, so nothing users rely on changes. |
| Joining a running Glyph | The owner listens on `$XDG_RUNTIME_DIR/glyph/<key>.sock` (`<key>` = the session key of the project root, dir `0700`, socket `0600`). At start, before the window, Glyph finds the project root as today and connects: a live owner gets one JSON line `{"version": 1, "files": [...absolute paths], "token": ...}` and answers `{"ok": true}`, then this process exits 0. The line's `version` stays 1 until 1.0 whatever changes. A refused connection means a stale file: it is removed and this process becomes the owner. `<key>.lock` (`flock`) is held while checking and binding, so two Glyphs started at once end as one owner and one window. No `$XDG_RUNTIME_DIR` or any socket error: log at `warn` and run alone, as today. | A shell `glyph` and the project picker both reach the owner without new flags. A unix socket in the runtime dir is per user, removed at logout, and cannot be reached by other users. |
| Files given to a joining Glyph | The owner opens a window showing the first file (others as tabs), as a fresh start with those files would. | Same result as starting Glyph with those files, now linked. |
| Indicator | With two or more windows: at the right end of the minibuffer row `cod-multiple_windows` U+EB23 (`Icon::Windows`), a space and `N/M` (this window's number in opening order, renumbered when one closes; `M` the count), in `status-inactive-foreground`; `[N/M]` with `icons = false`. Messages and the prompt are cut before it. Not shown with one window. | The minibuffer is the one row every window always has; the tab bar can be hidden and status lines are per pane. Icon chosen from every candidate, not only the ones in use: `cod-multiple_windows` (two stacked windows) says "this window is one of several" exactly; `cod-link` reads as a hyperlink, `cod-window` / `cod-empty_window` as a single window, `cod-layers` as stacking or z-order. Other Nerd Font sets (Material Design, Font Awesome) were weighed for a new icon group: none has a closer match, and mixing styles next to the codicons would look worse, so no new group. It is inside the bundled codicon block U+EA60–U+EC84, so no font cut. The number tells windows apart. |
| Session format | Workspace file stays `"version": 1` with a new shape: `{"windows": [<layout, focused view and views of one window, as now>], "active": i, "marks": …}`, marks once since they are shared. No reader for the old shape: an old file is not used, told once at start and replaced by the next write, as any unreadable file. Restore opens every saved window; closing a window drops it from the next write. | Before 1.0 incompatible format and protocol changes keep their version (maintainer's rule); Glyph is in development. Restoring only one window would lose the user's layout. |
| Recovery, LSP, disk checks | Unchanged, one per process. A focus event of any window runs the disk and git checks, as the one window's does now. | They are per project already. |
| Version bump | Patch, `0.6.0` → `0.6.1`, untagged. | New feature, backwards compatible: with one window everything behaves as before. |

## Files created / modified

Created:

- `crates/glyph-editor/src/window.rs` — `WindowId`, `WindowState`,
  `Editor::{new_window, activate, close_window, windows, window_of_view,
  window_of_picker, window_number}`.
- `crates/glyph/src/instance.rs` — the socket: connect, hand off, own,
  listen thread delivering through a `Spawner`, stale file and lock.
- `crates/glyph/src/instance/tests.rs`.

Modified:

- `crates/glyph-editor/src/editor.rs` and the command modules using
  per-window fields (`self.mode` → `self.window.mode` and so on);
  `explorer.rs`, `pickers.rs`, `panels.rs`, `dock.rs` for the split of
  their state; `commands.rs` / `request.rs` for `new_window`, the
  close rule and `Request::NewWindow`, `Request::CloseWindow`;
  `session.rs` for the windows list.
- `crates/glyph-config/src/keymap.rs` — `C-w n`, `C-w C-n`.
- `crates/glyph-render/src/surface.rs` — `WindowSurface::attach`.
- `crates/glyph-ui/src/icons.rs` — `Icon::Windows`.
- `crates/glyph-ui/src/compositor.rs` (minibuffer) — the indicator.
- `crates/glyph/src/app.rs` — `Running` split into a shared GPU and a
  `WindowId`-keyed map of per-window parts; event routing; redraw per
  window; close rule; job routing; listings keyed by picker.
- `crates/glyph/src/main.rs`, `project.rs` — join before the window.
- `crates/glyph/src/session.rs` — write and read the windows.
- Docs: `docs/architecture/{editing-model,render,ui,files,concurrency}.md`
  (the icon table in `ui.md` gets the minibuffer row),
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, root `Cargo.toml`
  version.

## Phase A — Windows in the editor

`WindowState` and `WindowId`; the per-window fields move out of `Editor`
into `self.window`; `activate`, `new_window`, `close_window`,
`window_of_view` / `window_of_picker`; sealing on activation; explorer
state split. No behaviour change with one window: the whole existing
`glyph-editor` suite passes unchanged.

## Phase B — Several OS windows

`WindowSurface::attach`; `App` holds one GPU and a map of per-window
parts; every `WindowEvent` activates its window first; redraw, resize,
scale, pointer, IME and blink per window; `new_window` and the close
rule; job results routed by view or picker; listings keyed by picker.

## Phase C — Indicator

The minibuffer's link icon and `N/M`, with the `icons = false` text, and
the cut of long messages before it.

## Phase D — Sessions

The windows list written and read under version 1, an old-shape file
told and replaced, every window restored at start.

## Phase E — Joining a running Glyph

`instance.rs`: lock, connect, hand off with files and activation token,
stale socket, own and listen; `main` joins before opening a window; the
owner opens a window per hand-off.

## Phase F — Docs

Architecture topics, keymap, changelog, roadmap, version.

## Tests

- `glyph-editor` (pure): a new window shows the focused document with
  the selection copied and every document as a tab; an edit in one
  window is seen by a view in another; undo in window B undoes A's edit
  on the shared document; modes stay per window; activating seals the
  open revision; a picker, prompt and explorer open in A are not seen in
  B; a cut in A's explorer pastes in B; a file operation refreshes both
  explorers; registers and marks set in A read in B; `:quit` on B's last
  view closes B and leaves A untouched with modified documents; `:quit`
  on the last window asks the quit question; `:quit-all` from B asks it;
  `window_of_view` / `window_of_picker` for parked windows; a result for
  a closed window's view or picker is dropped; window numbers after a
  close; ids never reused.
- Sessions: round trip with three windows; an old-shape file told once,
  left on disk and replaced by the next write; a closed window gone from
  the next write; a scratch-only window left out.
- `instance` (temp runtime dirs): first start owns and binds `0600` in a
  `0700` dir; a second connects and its files and token arrive at the
  owner; a stale socket file is replaced; two starts at once give one
  owner (the lock); no runtime dir runs alone; a garbage line or a
  wrong shape is refused with an error answer and logged; the owner's exit
  removes the socket.
- Indicator: shown with two windows (`1/2`, `2/2`) with U+EB23, not
  with one, the
  text form with `icons = false`, a long message cut before it.
- Keymap: `C-w n` and `C-w C-n` run `new_window`; the palette lists it.
- By hand on Locus: two and three windows editing one file, typing in
  both, closing in each order, the close button, a second `glyph` from a
  shell joining with focus, the project picker joining, a restart
  restoring all windows.

## Definition of done

- All phases implemented, tests above pass, `make ci` green.
- Version `0.6.1` in the root `Cargo.toml`; `CHANGELOG.md` has
  `## [0.6.1] - <date> (untagged)` with the linked windows under Added
  and the window close behaviour under Changed.
- Architecture docs and `docs/keymap.md` describe windows, the shared
  and per-window state, the join, the indicator and the new workspace shape.
- Roadmap row updated, this plan's status filled.

## Open risks to watch during implementation

- Phase A touches most of `glyph-editor`: many `self.<field>` paths
  change. Keep it mechanical, one commit-sized step, suite green before
  Phase B.
- Places that assume one window may hide in "the focused view" helpers
  used by background results; each result path is checked against the
  routing rule.
- `wgpu` on Wayland: a second surface on the same device might report a
  different preferred format; `attach` must handle a renderer per format.
- Frame callbacks per window: a hidden window must not block the others'
  redraws (`pre_present_notify` per window).
- The socket hand-off must never hang start-up: connect and answer
  with a short timeout (500 ms), else run alone and log.
- Session snapshot cost grows with windows; measure with three.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Result routing inside each module | New `crates/glyph-editor/src/route.rs`: each public `*_result` finds the owning window and runs the module's `*_here` body in it with `in_window` | One place applies the routing rule to every result path (open risk 2); the module bodies stay unchanged |
| `C-w n` in `crates/glyph-config/src/keymap.rs` | In `crates/glyph-config/src/default_keymap.toml` | Default bindings live in that file since change 114 |
| Palette label `New window` | Palette shows `new_window` | The palette lists command names since change 114 |
| Indicator in `crates/glyph-ui/src/compositor.rs` | In `crates/glyph-ui/src/minibuffer.rs` (`Minibuffer::indicator`) | The minibuffer is its own component |
| `App` holds a `WindowId`-keyed map of per-window parts | The shown window's parts inline, the others parked in a map (`Parts`), as the editor keeps its windows | Same reason as the editor's decision: one field path at every use |
| Activation token for joined windows | Also a window opened with `C-w n` asks the shown window for a token (500 ms, else opens without) | Locus gives focus to a new window only with a token |
| Socket dir `$XDG_RUNTIME_DIR/glyph` made for this | The askpass `socket_dir` (same path, `0700`, owner checked); the owner also checks the peer's uid; the lock is waited for up to 1 s; lines over 1 MiB are refused; hand-offs answered before the event loop runs are held | Reuse of the checked dir code; defence against another user's socket; two starts at once must not fail the second |
| A dropped ranking or preview is asked again when its window is next active (binary tracking drops) | `Editor::activate` resets what the window asked and has not taken, so its next requests ask again | Same effect without plumbing drops from the binary; a duplicate job is harmless (older or equal generations are refused) |
| Not covered: the project picker picking this Glyph's own project | Starts nothing: with only the scratch open the dashboard closes, otherwise a linked window opens (`project::is_own`) | Spawning raced: the child joined back while the "replaced" rule quit this Glyph, leaving nothing open. Maintainer asked for the best option |
| `main` gains the join step | The join step is `join_or_own`, the present mode parse `forced_present_mode` | `clippy::too_many_lines` |
| Files not listed | `crates/glyph-editor/src/error.rs` (`UnknownWindow`, `LastWindow`), `crates/glyph/src/disk.rs` and `crates/glyph/src/project.rs` (tests, `is_own`), the palette snapshots in `crates/glyph-ui/tests/snapshots/` | Follow-ons of the listed changes |

## Status

Done: phases A–F, `make ci` green. The by-hand checks on Locus (two
and three windows, close orders, the close button, a shell `glyph` and
the project picker joining with focus, a restart restoring all
windows) are for the maintainer; they were not run here.

| Deferred | Why | Where it would go |
|---|---|---|
| Windows on different projects in one process | Not wanted: another project is another, unlinked Glyph | — |
| Moving a view or tab to another window | Not asked; needs drag across windows | Later change |
| Flag to start a separate Glyph on an owned project | Not asked; joining is the requested default | Later change |
| Window titles telling linked windows apart | The indicator already numbers them | Later change |
