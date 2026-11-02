# Change 011 Implementation Plan — Window and frame pacing spike

Spike K2 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
open a Wayland window on Locus with `winit` and `wgpu`, clear it to a
color, and redraw only on demand. Answer the open frame-pacing
questions with measurements: does `request_redraw` after
`pre_present_notify` wait for the frame callback, does a window on a
hidden Locus workspace block or wake the UI thread, which present mode
(Mailbox / Fifo) Glyph uses now that Locus 0.5.28 offers `wp_fifo_v1`
and `wp_commit_timing_v1`, and how long a key press takes to reach a
submitted frame. The latency targets and the results go into
[render.md](../../architecture/render.md). The window code stays as the
base that S09 (renderer), S10 (compositor) and S12 (event loop) build
on; the stand-ins used for measuring (key press changes the color, a
color "blink") are replaced in S10 / S11.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[concurrency.md](../../architecture/concurrency.md),
[files.md](../../architecture/files.md#logging),
[workspace.md](../../architecture/workspace.md),
[risks.md](../../architecture/risks.md), research
"Frame pacing and keyboard input on Locus" (frame pacing half; the
keyboard half is S11), changes [002](002-logging-and-paths.md),
[010](010-config-and-keymap.md) and
[012](012-locus-0-5-28-protocols.md) (Locus 0.5.28 in the docs).
Doubles as the "Glyph check" Locus change 038 left open.

## Scope recap

In scope:

- `winit` and `wgpu` added to `[workspace.dependencies]`, Wayland and
  Vulkan only.
- `glyph-render`: GPU setup (instance, adapter, device, queue), a
  window surface generic over `wgpu::WindowHandle` (no `winit`
  dependency in `glyph-render`), present-mode choice, reconfigure on
  resize / scale / lost or outdated surface, clear to a color and
  present. A small std-only `block_on` for `wgpu`'s async setup calls.
- `glyph` binary: after logging and config (as today), an
  `ApplicationHandler` opens one window, draws on `RedrawRequested`
  only, calls `Window::pre_present_notify()` before each present, exits
  on close. Clear errors when there is no Wayland display or no GPU
  adapter.
- Measuring stand-ins: a key press switches the clear color and
  requests a redraw (stand-in for an edit); a "blink" toggles between
  two shades every 500 ms and stops after 10 s without input (stand-in
  for the cursor blink); key-to-submit and startup-to-first-frame
  times logged at `debug`.
- Log records from other crates (`wgpu*`, `naga`, `winit`,
  `smithay_client_toolkit`, `calloop`, …) capped at `warn` unless the
  level is `trace`: the "Per-target filters" item planned for K2 in
  `files.md`.
- `GLYPH_PRESENT_MODE` (`mailbox` / `fifo`) to force a mode for
  measuring and for working around a driver.
- Measurements on Locus 0.5.28 (RADV on the maintainer's GPU, and
  lavapipe), written into `render.md` with the latency targets,
  including whether Mesa's Fifo path uses `wp_fifo_v1` /
  `wp_commit_timing_v1` on Locus.

Out of scope:

- Text, glyph atlas, quad pipeline, fractional-scale rendering
  (`wp_fractional_scale_v1` only reconfigures the surface size here),
  offscreen PNG comparisons: K3 / S09.
- Compositor, components, real cursor and its blink: S10. The `Blink`
  timer here moves there.
- Key events to `KeySequence`, keymap dispatch, text input, IME wiring:
  S11.
- Workers, `smol`, `EventLoopProxy` wake-ups: S12.
- Damage tracking: K4.
- Key-to-photon measured with `wp_presentation` feedback: `winit` does
  not expose it; the spike measures to the frame callback (see
  Decisions) and leaves exact photon timing to S35.
- Glyph binding `wp_fifo_v1` or `wp_commit_timing_v1` itself: Mesa's
  WSI drives them under `PresentMode::Fifo`; Glyph only picks the mode.
- Working around Locus before 0.5.28 (no `fifo-v1`, Fifo waits on frame
  callbacks there): `GLYPH_PRESENT_MODE=mailbox` is the escape hatch,
  nothing more.

## Sources of truth

- Research "Frame pacing and keyboard input on Locus" (frozen,
  unverified): proposed targets, present modes, hidden-workspace
  frame callbacks, the three "to verify" items. Written before Locus
  had `fifo-v1`.
- Locus 0.5.28 `docs/architecture/compositor.md` frame pacing: FIFO
  barriers clear with the frame that presents the surface; a hidden
  surface (hidden workspace, closed scratchpad, output off, never
  shown) gets no frame callbacks, and its barriers clear on a timer at
  its last output's refresh, or 1 s without one.
- Mesa `src/vulkan/wsi/wsi_common_wayland.c`: from Mesa 24.3, Fifo
  uses `fifo-v1` + `commit-timing-v1` when the compositor offers both,
  else frame callbacks.
- [render.md](../../architecture/render.md): Wayland only, `winit`
  with the `wayland` feature only, `wgpu` on Vulkan, redraw on demand,
  Locus protocol table.
- [concurrency.md](../../architecture/concurrency.md): the UI thread
  runs the `winit` loop and renders.
- `winit` 0.30.13 docs: `ApplicationHandler`, `ControlFlow::Wait` /
  `WaitUntil`, `Window::request_redraw`, `pre_present_notify`,
  `WindowEvent::Occluded`, Wayland backend frame-callback throttling.
- `wgpu` 30.0.1 docs: `Instance::create_surface` with an `Arc` window
  (safe, `'static`), `SurfaceCapabilities::present_modes`,
  `SurfaceError` / `CurrentSurfaceTexture` handling,
  `InstanceFlags::from_env_or_default`, `force_fallback_adapter`.
- `WAYLAND_DEBUG=1` output (timestamps of `wl_keyboard.key`,
  `wl_surface.commit`, `wl_callback.done`) for the frame-callback
  checks.
- `proc(5)`: `/proc/<pid>/task/*/status` `voluntary_ctxt_switches` and
  `nonvoluntary_ctxt_switches` for wake-ups.
- GTK `gtk-cursor-blink-time` (1200 ms cycle) and
  `gtk-cursor-blink-timeout` (10 s): read for the blink numbers only.

## Decisions

### Platform

| Decision | Proposal | Why |
|---|---|---|
| `winit` version | 0.30.13, `default-features = false`, features `wayland`, `wayland-dlopen`, `rwh_06` | Latest stable; 0.31 is still beta (0.31.0-beta.4) with a reworked API; moving to 0.31 final is its own planned bump. No `x11`, no `wayland-csd-adwaita` (Locus draws decorations). `wayland-dlopen` is winit's default way of loading `libwayland-client` and keeps the link line as it is today. `rwh_06` is what `wgpu` 30 takes. Apache-2.0, MSRV 1.70 |
| `wgpu` version | 30.0.1, `default-features = false`, features `std`, `vulkan` | Latest; Vulkan only per render.md; no `gles`, `metal`, `dx12`, `webgpu`. `wgsl` waits for S09, which writes the first shader (only a clear here, done by the render pass load op). MIT OR Apache-2.0, MSRV 1.87 |
| Async setup | Own `block_on` in `glyph-render` (std `Wake` + thread park, about 15 lines) | `request_adapter` / `request_device` are async but resolve at once on native; std does the job, so no `pollster`. `smol::block_on` arrives with S12 and may replace it then |
| Surface creation | `Instance::create_surface(Arc<Window>)`, generic `T: wgpu::WindowHandle + 'static` in `glyph-render` | Safe API, `unsafe_code = "deny"` stays; `glyph-render` keeps no `winit` dependency (matches the dependency graph in workspace.md) |
| Adapter | `PowerPreference::default()`, compatible with the surface; adapter name, driver and backend logged at `info`; none found is a fatal error `no GPU adapter can draw to this window` | One GPU on the target machine; lavapipe is taken when nothing else is there, so the log line says which one is drawing |
| Validation | `InstanceFlags::from_build_config().with_env()` | Validation and debug labels in debug builds, off in release; `WGPU_VALIDATION` etc. still work |

### Frame pacing

| Decision | Proposal | Why |
|---|---|---|
| When to draw | Only on `WindowEvent::RedrawRequested`; anything that changes the picture calls `request_redraw`; `ControlFlow::Wait`, or `WaitUntil(next blink)` while the blink runs | Redraw on demand (render.md); no frame loop |
| Before present | `window.pre_present_notify()` right before `SurfaceTexture::present()` | Lets `winit` ask Locus for a frame callback and hold the next `RedrawRequested` until it arrives. Locus sends no frame callbacks to hidden surfaces, so Glyph stops drawing while hidden in either present mode. To verify (Phase D) |
| Present mode | `Fifo` by default; `GLYPH_PRESENT_MODE=mailbox` / `fifo` forces one (a mode the surface lacks is a `warn` and falls back to `Fifo`) | Fifo is the one mode Vulkan guarantees, and on Locus 0.5.28 Mesa paces it with `fifo-v1` barriers that Locus clears even for hidden surfaces, so `present` no longer stalls on an occluded window. With the frame-callback gate Glyph submits at most one frame per refresh, so Fifo's queue never fills and costs no latency over Mailbox; Mailbox would only add a swapchain image. Mailbox stays the forced fallback for an older Locus or a driver bug. Phase D measures both; a change of default is recorded as a deviation |
| Frame latency | `desired_maximum_frame_latency = 1` | An on-demand editor never queues frames; the smallest queue is the lowest latency |
| Surface errors | `Lost` / `Outdated`: reconfigure and request a redraw; `Timeout`: skip the frame, `debug` log; `OutOfMemory`: fatal error | `wgpu` 30 surface error rules; resize races on Wayland give `Outdated` |
| Resize, scale | `Resized` and `ScaleFactorChanged` reconfigure the surface to the new physical size (minimum 1×1) and request a redraw | Fractional scale draws come in S09; here only the buffer size follows |
| Blink stand-in | 500 ms per phase, stops after 10 s without a key press, restarts on the next key; a hidden window keeps its timer but draws nothing until `winit` delivers the redraw | Close to GTK (1200 ms cycle, 10 s timeout) while giving a clean 2 Hz signal to count; an idle editor redraws nothing. The policy becomes the real cursor's in S10 |
| Key stand-in | `KeyboardInput` with `state: Pressed` switches the clear color and requests a redraw; the event's `Instant` is kept until that frame is presented | The cheapest edit that needs a new frame; gives key-to-submit without the text stack |

### Measuring

| Measure | How | Target (written to render.md) |
|---|---|---|
| Key to frame submitted | `Instant` at `KeyboardInput` to just after `present()`; `debug` line `key to present <µs>`; p50 / p99 over at least 200 presses (held key, Locus repeat) per present mode, on RADV and on lavapipe | Under 4 ms (research proposal; for a clear-only frame it is the floor S09 / S35 build on) |
| Key to frame shown | `WAYLAND_DEBUG=1`: `wl_keyboard.key` to the `wl_callback.done` of the commit that carried that frame | Under one refresh past submission (≤ 21 ms at 60 Hz) |
| FIFO protocols in use | `WAYLAND_DEBUG=1` under Fifo: `wp_fifo_manager_v1` and `wp_commit_timing_manager_v1` bound, `wp_fifo_v1.set_barrier` / `wait_barrier` and `wp_commit_timer_v1.set_timestamp` on commits; none under Mailbox | Yes with Mesa 25.0.7 on RADV and lavapipe |
| Redraw waits for the callback | `WAYLAND_DEBUG=1` while the blink runs and while a key is held: no second `wl_surface.commit` before the previous `wl_callback.done` | Holds with `pre_present_notify` |
| Hidden workspace | Blink running, window moved to a hidden Locus workspace for 60 s, per present mode: commits in the `WAYLAND_DEBUG` log, UI thread still handles close / workspace return at once, `Occluded` events logged | No commit while hidden (frame-callback gate), no block in `present` (Fifo: barriers cleared by Locus's timer), picture current on return |
| Idle wake-ups | Sum of context switches over all threads of the process from `/proc/<pid>/task/*/status`, 60 s apart: visible idle (blink stopped), hidden idle, blink running | Zero without input or animation; blink running about 2 per second on the UI thread |
| Startup | Process start to first `present()`; `debug` line | Recorded, no target yet |

Numbers come from `make run` on the maintainer's Locus session (the
`gui` service: Mesa 25.0.7 in the image, RADV on the Radeon R7 240 /
Oland, lavapipe via `GLYPH_PRESENT_MODE` plus
`VK_ICD_FILENAMES` pointing at the lavapipe ICD). Summaries are
`awk` over the log; nothing is committed besides the numbers in
render.md.

### Logging

| Decision | Proposal | Why |
|---|---|---|
| Other crates' records | `FileLogger` / `StderrLogger` pass a record whose target does not start with `glyph` only if it is `warn` or worse, unless the max level is `trace` | `wgpu` and `naga` log a lot at `info` / `debug`; `GLYPH_LOG=debug` should show Glyph's lines, `trace` shows everything for a driver bug. No new syntax for `GLYPH_LOG` |
| New log lines | `info`: adapter, driver, backend, present mode chosen; `debug`: surface configured (size, format, mode), startup to first frame, key to present; `warn`: forced mode not offered, surface `Timeout`s | One line per event, never per idle frame (blink frames are not logged), so the UI-thread log writes stay cheap (files.md open risk) |
| Fatal errors | No Wayland display (`cannot connect to the Wayland display: <error>`), no adapter, device request failure, surface `OutOfMemory`: logged at `error`, printed to stderr, exit code 1 | App-message rule: the fact, no doc references |

### Dependencies and version

| Decision | Proposal | Why |
|---|---|---|
| `winit`, `wgpu` | As above, in `[workspace.dependencies]`; `winit` used by `glyph`, `wgpu` by `glyph-render` and `glyph` (types for the surface target) | Named in render.md and the K2 row; std cannot open windows or talk to Vulkan |
| `deny.toml` | Only changed if `cargo deny` reports a license outside the allow list; each addition named with the crate that needs it | `winit` and `wgpu` pull `smithay-client-toolkit`, `wayland-*`, `calloop`, `ash`, `naga`, `gpu-allocator` or `gpu-alloc`, `libloading`, `parking_lot` and more; expected to be MIT / Apache-2.0 / ISC / Zlib |
| Version bump | Patch, `0.1.9` → `0.1.10`, untagged | New backwards-compatible feature (the binary opens a window) before 1.0; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-render/src/gpu.rs` (instance, adapter, device, present
  mode choice)
- `crates/glyph-render/src/surface.rs` (window surface: configure,
  reconfigure, clear and present)
- `crates/glyph-render/src/block_on.rs`
- `crates/glyph-render/tests/offscreen.rs` (clear a texture on
  lavapipe, read back the pixel)
- `crates/glyph/src/app.rs` (`ApplicationHandler`, stand-ins, timing
  lines)
- `crates/glyph/src/blink.rs` (`Blink` timer: phase, next deadline,
  idle stop)
- `docs/plans/changes/011-window-and-frame-pacing.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.10`; `winit`, `wgpu` in
  `[workspace.dependencies]`; `Cargo.lock`.
- `crates/glyph-render/Cargo.toml`, `src/lib.rs`.
- `crates/glyph/Cargo.toml`, `src/main.rs` (run the event loop after
  config), `src/log_file.rs` (cap for other crates' targets).
- `deny.toml` only if a license needs it.
- `docs/architecture/render.md`: stack no longer "proposed" for
  `winit` / `wgpu`; frame pacing section with targets, present mode,
  results; open questions answered or kept.
- `docs/architecture/workspace.md`: `winit`, `wgpu` rows, out of the
  candidates list.
- `docs/architecture/files.md`: per-target filter rule; new log lines;
  "Per-target filters" leaves "Planned"; `GLYPH_PRESENT_MODE`.
- `docs/architecture/testing.md`: `glyph-render` offscreen test,
  `glyph` blink tests.
- `docs/architecture/risks.md`: `wgpu` / `winit` row gets the pinned
  versions; Locus-bug row if Phase D finds one.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.10` section.

## Phase A — GPU setup in `glyph-render`

1. Dependencies, version `0.1.10`; `block_on.rs`, `gpu.rs` with
   `choose_present_mode(offered, forced) -> PresentMode`.
2. `tests/offscreen.rs`: fallback adapter (lavapipe in the dev image),
   clear a 4×4 texture, copy to a buffer, check the pixel. Unit tests
   for `choose_present_mode`. `make test`, `make deny`.

## Phase B — Window and surface

1. `surface.rs`: configure from capabilities (sRGB format preferred,
   mode from `choose_present_mode`, frame latency 1), reconfigure,
   `draw(color, before_present)` that calls the hook (the binary passes
   `pre_present_notify`) and presents; surface error handling.
2. `app.rs`, `main.rs`: event loop after config, window, draw on
   `RedrawRequested`, resize / scale, close, fatal errors with exit
   code 1. `log_file.rs` target cap with unit tests.
3. `make run` on Locus: window appears, resizes, closes.

## Phase C — Stand-ins and timing lines

1. `blink.rs` with unit tests on a fake clock (phases, deadline,
   stop after 10 s, restart on key).
2. Key stand-in, blink wired to `ControlFlow::WaitUntil`, `debug`
   timing lines. `make test`.

## Phase D — Measurements on Locus

Run by the maintainer on the host session (switching workspaces needs
their hands); each step's commands are written into the plan's Status
when run.

1. `GLYPH_LOG=debug WAYLAND_DEBUG=1 make run`, default mode: blink,
   held key, check commit / callback order.
2. Same with `GLYPH_PRESENT_MODE=mailbox`; same both on lavapipe;
   check the FIFO protocol requests appear only under Fifo.
3. Hidden workspace 60 s with blink running, with each mode; return.
4. Context switches: visible idle, hidden idle, blink running.
5. Summaries into render.md; present mode confirmed or changed.
6. Findings that touch Locus (FIFO protocols used, hidden-workspace
   behaviour) handed to the maintainer for Locus 038's open Glyph
   check.

## Phase E — Docs and checks

1. Architecture files, `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci` (includes `cargo deny`).
3. No mutation run: `glyph-render` and `glyph` are not pure crates.
4. Clear the incremental cache.

## Tests

`glyph-render`:

- `choose_present_mode`: Mailbox and Fifo offered → Fifo; only Fifo →
  Fifo; forced Mailbox with Mailbox offered → Mailbox; forced Mailbox
  not offered → Fifo and a "not offered" result for the warning.
- Offscreen (`tests/offscreen.rs`): device on the fallback adapter,
  clear to a known color, read-back pixel equals it (within 1 per
  channel for sRGB). Skips with a printed reason if no adapter exists,
  so `make ci` on a machine without lavapipe does not fail silently on
  the setup instead of the code. (The dev image has lavapipe, so in
  `make ci` it runs.)

`glyph`:

- `Blink`: starts visible; phase flips at each 500 ms deadline; no
  deadline after 10 s without input and the cursor stays visible; a
  key restarts it visible with a fresh deadline; deadlines never in
  the past after a long sleep (one flip, not a burst).
- Log target cap: `glyph::app` `debug` passes at `debug`;
  `wgpu_core` `info` dropped at `debug`, passed at `trace`; `naga`
  `warn` passes at `info`.

Manual (Phase D): window opens, resizes, closes; the measurement table
above.

Checks: `make ci` (`df -h /` first, 14 GiB free at planning time and
`wgpu` is a large build).

## Definition of done

- `make run` opens a Glyph window on Locus that redraws only on
  demand, follows resizes and scale changes, and closes cleanly; no
  `unsafe`.
- Every row of the measuring table has a number or a yes / no in
  render.md, the present mode is decided, and the three research
  "to verify" items are answered there.
- Other crates' log records capped as decided; new log lines as
  decided.
- All listed tests pass; `cargo deny` passes with the new crates.
- `render.md`, `workspace.md`, `files.md`, `testing.md`, `risks.md`
  updated.
- Root `Cargo.toml` version `0.1.10`; `CHANGELOG.md` has
  `## [0.1.10] - <date> (untagged)` with an `Added` entry for the
  window (redraw on demand, Fifo by default with Mailbox forced by
  `GLYPH_PRESENT_MODE`, Locus 0.5.28 or newer for Fifo on hidden
  workspaces) and a `Changed` entry for other crates' log
  lines being capped at `warn`.
- `make ci` green; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- Oland is GCN 1 (SI); RADV support there is newer and less tested
  than on later chips. A RADV bug shows as a crash or bad picture;
  check on lavapipe first, then record it and fall back with
  `VK_ICD_FILENAMES` for the measurements.
- The image's Mesa (25.0.7) is older than the host's (26.2.6); the
  container's drivers are the ones used. Numbers are recorded with the
  Mesa version; a newer Mesa in the image would be its own change.
- `pre_present_notify` may not hold the next redraw in `winit` 0.30's
  Wayland backend in every path (e.g. after `Resized`). If Phase D
  shows commits before the callback, the fix (own frame-callback gate
  or `winit` 0.31) is recorded and decided before going on.
- Mesa 25.0.7 in the image may not use `fifo-v1` on Locus (e.g. it
  wants both globals and finds a version mismatch); Phase D's
  `WAYLAND_DEBUG` row shows it. If not used, Fifo falls back to frame
  callbacks and may stall while hidden: default goes back to Mailbox
  (deviation) and the finding goes to Locus.
- Fifo on a hidden window may still block in `present` if the winit
  gate leaks a redraw and Locus's 1 s / refresh timer is the only thing
  releasing it; then the blink shows a commit per refresh while hidden.
  Recorded, and reported to Locus as the result of its 038 Glyph check.
- On a Locus before 0.5.28, Fifo stalls on a hidden workspace; the docs
  say Glyph needs 0.5.28 and `GLYPH_PRESENT_MODE=mailbox` is the
  workaround.
- `WindowEvent::Occluded` may never fire on Wayland in 0.30; then the
  spike relies on the frame-callback gate alone and says so.
- Some context switches may come from Mesa or `wgpu` threads, not the
  UI thread; the table counts them per thread so the source shows.
  Non-zero idle wake-ups from a driver thread are recorded, not fixed
  here.
- A Locus bug is possible (frame callbacks, workspace hide): reproduce
  under nested `weston` before blaming either (risks.md).
- `wgpu` 30 and `winit` 0.30 pull many crates; duplicate versions
  (`bitflags`, `rustix`, `windows-sys` on other targets) are
  warnings, a license failure stops the change until `deny.toml` is
  settled in this plan.
- When S09 adds `wgsl`, `naga` may pull a crate under CC0-1.0
  (`hexf-parse`); not this change's problem, noted for S09.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Surface errors `Lost` / `Outdated` reconfigure; `OutOfMemory` fatal | `Outdated` reconfigures; `Lost` creates the surface again; `Suboptimal` presents then reconfigures; `Occluded` skips (`debug`); `Validation` fatal | `wgpu` 30's `CurrentSurfaceTexture` has no `OutOfMemory` and adds `Occluded` / `Validation`; its docs say a lost surface must be recreated |
| `Timeout`: `debug` log (surface error row) | `warn` | The plan's logging table said `warn`; the two rows disagreed, the logging table won since a timeout is rare and worth seeing |
| Instance without a display handle | `winit`'s `OwnedDisplayHandle` passed to `InstanceDescriptor` | `wgpu` 30 asks `winit` callers to pass it; unused on Vulkan |
| Public API split as `gpu.rs` setup + `surface.rs` | `WindowSurface::open` creates instance, surface, adapter and device in one call (the adapter must be compatible with the surface); `Gpu::offscreen` for tests; `Gpu::clear` shared by both | Order forced by `compatible_surface` |
| Files list | Also `docker-compose.yml`: the `gui` service passes `GLYPH_LOG`, `GLYPH_PRESENT_MODE`, `WAYLAND_DEBUG`, `VK_ICD_FILENAMES` from the host when set | Phase D's `GLYPH_LOG=debug WAYLAND_DEBUG=1 make run` could not reach the container otherwise |
| Phase D run by the maintainer, held key by hand | Run by Claude with the maintainer's approval: `locusctl` for workspaces, keys from `wtype` (Locus virtual keyboard) installed in a throwaway root `gui` container that runs Glyph as `dev`; scripts in the session scratchpad, not committed | Same measurements without the maintainer's hands; the held key is a `wtype -P` hold with Locus repeat |
| Close handled while hidden | Not checked; the hidden UI thread kept serving its 2/s blink timer and returned at once, close was sent while visible | `close` acts on the focused window, which shows its workspace |

## Status

Planned 2026-11-02. Landed 2026-11-02 at 0.1.10 (untagged).

- Phases A–C as planned; tests: 5 present-mode, 2 `block_on`, 2
  offscreen (lavapipe, run in `make ci`), 9 blink, 3 present-mode env,
  3 log target cap.
- Phase D on Locus 0.5.28, debug build, four runs (RADV and lavapipe,
  Fifo and Mailbox), each: window opens on workspace 7, 20 `space`
  presses 300 ms apart, a 10 s held `space`, one press at 29 s,
  `locusctl action send-to-workspace 5` at 30 s, back with
  `focus-window` + `send-to-workspace 7 --follow` at 100 s, `close` at
  162 s; `GLYPH_LOG=debug WAYLAND_DEBUG=1`, lavapipe via
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`. Results in
  render.md "Targets and measurements": every row filled, present mode
  stays Fifo, the three research "to verify" items answered.
- For Locus 038's open Glyph check: Mesa 25.0.7 binds both
  `wp_fifo_manager_v1` and `wp_commit_timing_manager_v1` on Locus
  0.5.28 and uses them under Fifo only; no commit while hidden, no
  block in `present`, first frame 3–13 ms after return. No Locus bug
  found.
- Not met: key to frame shown max 23–26 ms against ≤ 21 ms (p50
  14–19 ms), in both modes; idle-blink UI wake-ups about 6.5/s visible
  against about 2/s. Both recorded in render.md; S35 revisits latency.
- No mutation run: `glyph-render` and `glyph` are not pure crates.

| Deferred | Why | Where it would go |
|---|---|---|
| Text, quads, atlas, fractional-scale drawing | Not part of the spike | K3, S09 |
| Real cursor and blink in a component | No compositor yet | S10 |
| Key events through the keymap; text input | Input handling step | S11 |
| Workers and `EventLoopProxy` wake-ups | Event loop step | S12 |
| Key-to-photon with `wp_presentation` feedback | `winit` does not expose it | S35 |
