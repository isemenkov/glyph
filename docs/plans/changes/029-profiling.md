# Change 029 Implementation Plan — Profiling and latency budgets

Step S35 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
"Profiling (revisit `tracing`) and latency regression benchmarks",
taken ahead of its phase on request. Glyph gets three ways to see where
time goes: frame phase timings collected in every session and reported
by a `:profile` command, a `make profile` target that records the
release editor under `perf` with call stacks, and latency budgets in
the `typing` bench so a regression of the key-to-submit path fails a
run instead of being read off by eye. It also settles the `tracing`
question left open since change 002.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md) (Targets and
measurements, Measurements, Typing and damage),
[files.md](../../architecture/files.md) (logging),
[workspace.md](../../architecture/workspace.md),
[testing.md](../../architecture/testing.md),
[concurrency.md](../../architecture/concurrency.md), and changes
[002](002-logging-and-paths.md) (`log` over `tracing`),
[011](011-window-and-frame-pacing.md) (K2 latency method),
[014](014-renderer.md) and [025](025-damage-and-wgpu-churn-spike.md)
(`typing` bench).

## Scope recap

In scope:

- Frame phase timings in the binary: for each presented frame, the
  time from the key that caused it (if any) to the frame start, then
  viewports + `Compositor::frame`, `Renderer::prepare`, render +
  submit + present notify, and key to present. Kept in a fixed ring
  of the last 1024 frames on the UI thread; worker job durations (open,
  save, paste, recovery) in a second ring of 256.
- `:profile` typed command: reports p50 / p99 / max per phase over the
  ring, the frame count and the build kind (debug or release), one
  short line in the status bar, the full table to the log at `info`,
  then clears the rings.
- The existing `debug!` lines "key to present" and "startup to first
  frame" stay; startup to first frame is also part of the report.
- `[profile.profiling]` in the root `Cargo.toml`: inherits `release`,
  `debug = "line-tables-only"`, no strip.
- `make profile ARGS="<file>"`: builds `glyph` with that profile
  (cargo puts it in its own `profiling/` target directory), runs it in
  a new `profile` compose service (the `gui` service plus `PERFMON`)
  under `perf record -F 999 --call-graph dwarf`, writes
  `profile/perf.data` (already in `.gitignore`); `PERF_ARGS` overrides
  the record options. `make profile-report` opens `perf report` on
  it.
- `linux-perf` in the `gui` image.
- Latency budgets in the `typing` bench: each full-redraw case's
  median sum (key, frame, `prepare`, draw) is checked against a budget
  per backend and resolution when `GLYPH_BENCH_BUDGET=1`; misses are
  printed with case, budget and measured time, and the bench exits
  non-zero after all cases ran. `make bench-check` runs it (lavapipe);
  `make bench-check` inside `make gui-shell` with
  `GLYPH_BENCH_GPU=hardware` checks RADV.
- Decision on `tracing`, written into `workspace.md` and `files.md`.
- Docs: `render.md` (profiling section, budgets), `testing.md`
  (bench-check), `workspace.md`, `files.md`, `README.md` (make
  targets), `CHANGELOG.md`.

Out of scope:

- Key to photon with `wp_presentation` feedback: needs the window's
  `wl_surface` on Glyph's own connection, which with `winit` 0.30 means
  a foreign display (`Backend::from_foreign_display`, `unsafe`).
  Deferred.
- Instrumenting pure crates: they do no I/O and their timing is
  covered by `glyph-bench`.
- Vertex caching per line, damage tracking: the 4K typing frame is
  1.0 ms against a 4 ms target (change 025); nothing to fix yet.
- Flame graph rendering inside the container (`inferno`, `samply`):
  `perf report` and host tools read `perf.data` as is.
- Running `bench-check` in `make ci`: it needs the GPU or lavapipe and
  takes minutes; it stays a separate target.
- End-to-end key replay against Locus (`wtype` scripts): manual, as in
  K2.

## Sources of truth

- `render.md` targets: key to frame submitted under 4 ms on RADV
  (release), key to frame shown ≤ 21 ms at 60 Hz, latency judged on
  release builds.
- `crates/glyph/src/app.rs` `redraw`: the phases timed here, in that
  order; `crates/glyph-bench/benches/typing.rs` `Parts` (medians per
  part) as the bench's existing report.
- Rust reference, profiles: `debug = "line-tables-only"`, `inherits`,
  output directory named after the profile.
- `perf-record(1)`: `--call-graph dwarf` (unwinds from `.eh_frame`,
  which release builds keep), `-F`;
  `perf_event_open(2)`: `CAP_PERFMON` and `perf_event_paranoid`
  (host: 2).
- Change 025 medians (render.md, Typing and damage): the base of the
  budgets.
- Docker: default seccomp profile allows `perf_event_open` only with
  `CAP_PERFMON` or `CAP_SYS_ADMIN`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Step order | **Departs from the step order:** S35 (phase 3) is done now, while phase 2 is open; implementation-plan.md S35 row points to this change once approved | Asked by the maintainer; nothing in S35 depends on phase 2 steps, and later steps (S19 search, S20 parsing) gain a way to measure their cost on the UI thread |
| `tracing` | Not adopted; `log` stays, timings are own code (`std::time::Instant`) | The phases are five fixed points on one thread; spans pay off with a viewer (Tracy, puffin), which brings a socket server or an egui app and a larger tree than everything else Glyph logs. Revisit when worker pipelines (LSP, syntax) need nested spans across threads |
| Where timings live | `glyph::profile` module in the binary: `FrameTimes` ring (1024) and `JobTimes` ring (256), percentile report | Only the binary sees the event loop and workers; pure crates stay free of clocks |
| Always on or toggled | Always on | Five `Instant::now` per frame cost well under 1 µs; a toggle would lose the frames that showed the problem |
| Report | `:profile` typed command → `Request::ProfileReport` → binary writes one status line (key to present p50 / p99, frames, build kind) and the full table to the log, then clears | Fits typed commands (`:log`, `:recover`); log holds the detail, status bar the answer. `make run` is a debug build and latency is judged on release, so the build kind stops a debug number from being read as a regression |
| Percentiles | Nearest-rank over a sorted copy of the ring | 1024 values; sorting at report time is cheap and exact |
| Sampling profiler | `perf`, `[profile.profiling]` (release + line tables) | No dependency; `perf` reads Rust symbols; line tables map samples to source lines and keep the binary small |
| Call stacks | DWARF unwinding (`--call-graph dwarf`) at 999 Hz, not frame pointers | The precompiled std and Debian's Mesa/Vulkan libraries are built without frame pointers, so `-C force-frame-pointers=yes` would still cut stacks inside `wgpu` → driver calls, where render time goes. DWARF needs no `RUSTFLAGS` (which would rebuild every dependency); 999 Hz keeps `perf.data` to tens of MB per minute |
| Container access to `perf` | New `profile` compose service extending `gui` with `cap_add: [PERFMON]` | `gui` stays unprivileged; only the profiling run gets the capability |
| Budgets | Twice the slowest change 025 median per backend and resolution, rounded up to 0.5 ms, as constants in `typing.rs` and a table in render.md: RADV 4K 2.5 ms, RADV 1080p 2.0 ms, lavapipe 4K 13 ms, lavapipe 1080p 6.0 ms | A regression check must catch a doubled cost; the 4 ms target alone would let RADV 4K (1.0–1.2 ms) get three times slower unnoticed. RADV 4K 2.5 ms is under the 4 ms target, so the target is checked too. Damage-prototype cases are not budgeted (bench-only code) |
| Whose machine | Budgets are for the maintainer's RADV (R7 240, Oland) and lavapipe in the dev image; other hardware sets `GLYPH_BENCH_BUDGET=0` or edits the constants | One developer, one target machine; stored per-machine baselines would add a file format and an update step for no second user |
| Miss handling | Misses collected during the run, reported and turned into exit code 1 after `divan::main()` returns | Every case is measured and shown even when the first one misses |
| Version | Patch, 0.1.25 → 0.1.26, untagged | New `:profile` command and make targets, backwards compatible. Assumes change 028 lands first as 0.1.25; otherwise this change takes the next free patch and records it in Deviations |

## Files created / modified

Created:

- `crates/glyph/src/profile.rs`: `FrameTimes`, `JobTimes`, `Summary`,
  percentile and report formatting, unit tests.
- `docs/plans/changes/029-profiling.md`: this plan.

Modified:

- `Cargo.toml`: `[profile.profiling]`, version.
- `crates/glyph/src/app.rs`: phase stamps in `redraw`, job durations
  in `finished`, `Request::ProfileReport` handling.
- `crates/glyph/src/workers.rs`: submit time carried with each job's
  outcome.
- `crates/glyph/src/main.rs`: `mod profile`.
- `crates/glyph-editor/src/typed.rs`, `request.rs`: `profile` typed
  command and `Request::ProfileReport`; tests.
- `crates/glyph-bench/benches/typing.rs`: budgets and the check.
- `Makefile`: `profile`, `profile-report`, `bench-check`.
- `docker-compose.yml`: `profile` service.
- `docker/dev/Dockerfile`: `linux-perf` in the `gui` stage.
- `docs/architecture/render.md`, `testing.md`, `workspace.md`,
  `files.md`; `docs/implementation-plan.md` (S35 row points here);
  `docs/roadmap.md`; `README.md`; `CHANGELOG.md`.

## Phase A — Frame and job timings

- `profile.rs`: a ring of `FrameSample { key_wait, layout, prepare,
  draw, key_to_present: Option<Duration> }` and of `JobSample { kind,
  duration }`; `Summary` with p50 / p99 / max per field.
- `redraw` stamps after viewports + frame, after `prepare`, after
  `surface.draw`; pushes a sample on `Drawn::Presented` only.
- Job durations from submit to `finished`.

## Phase B — `:profile`

- Typed command `profile` (no argument, no bang) returning
  `Request::ProfileReport`.
- Binary: status line, log table at `info`, rings cleared. With no
  frames yet: a status line saying no frames were drawn.

## Phase C — `perf` profiling

- `[profile.profiling]`, `profile` service, `linux-perf` in `gui`,
  make targets (`profile`, `profile-report`). Image rebuild, old containers and replaced images
  removed.
- One recorded session typing in a source file, `perf report` checked
  for resolved Glyph symbols and call stacks through `redraw`.

## Phase D — Budgets in the `typing` bench

- Budget table, misses collected per case, exit code 1 after
  `divan::main()` under `GLYPH_BENCH_BUDGET=1`; without it the bench
  behaves as today.
- `make bench-check` on lavapipe and on RADV in `make gui-shell`.

## Phase E — Docs

- `render.md`: "Profiling" section (what is timed, `:profile`,
  `make profile`), budget table; `testing.md`: `bench-check`;
  `workspace.md` / `files.md`: `tracing` decision, S35 rows closed;
  `README.md` make targets; changelog; plan status, roadmap row.

## Tests

- `profile.rs`: percentiles of known sets (one value, even and odd
  counts, ring wrap-around keeps the newest 1024), empty summary,
  report text with and without key samples.
- `glyph-editor`: `:profile` parses and returns `ProfileReport`;
  `:profile!` and `:profile x` rejected like other no-argument
  commands.
- Bench budget check: no unit test (bench targets do not run under
  nextest); checked by hand once by lowering one budget below its
  measured time, which must fail the run, then restoring it.
- Manual: `make run`, type, `:profile`, status line and log table
  plausible against render.md numbers and shows `debug`; the same
  under `make profile` shows `release` and key to present within the
  render.md release figures.
- `make ci`. No mutation run: no new module in a pure crate, the
  `glyph-editor` change is one table entry and an enum variant.

## Definition of done

- `:profile` reports frame phases and jobs in a running editor.
- `make profile` writes `profile/perf.data` with resolved symbols and
  call stacks; `make profile-report` opens it.
- `make bench-check` passes on RADV and lavapipe at today's code and
  fails when a budget is lowered below the measured time (checked by
  hand once).
- `tracing` decision recorded in `workspace.md` and `files.md`.
- Version 0.1.26 in `[workspace.package]`, `## [0.1.26] - YYYY-MM-DD
  (untagged)` on top of `CHANGELOG.md` (Added: `:profile`, `make
  profile`, `make bench-check`).
- `make ci` passes; incremental cache cleared; old images pruned.
- Plan status, roadmap row, architecture files updated.

## Open risks to watch during implementation

- S35 is a phase 3 step taken while phase 2 is open (change 028
  planned). The version assumes 028 lands first.
- `perf` inside the container with `PERFMON` may still be refused by
  the host (`perf_event_paranoid` 2 allows it for own processes only
  with the capability); fallback: host `perf record -p <pid>` against
  the container process (same UID), symbols through `/proc/<pid>/root`.
  Record which one worked.
- Debian's `linux-perf` is older than the host kernel 7.2; usually
  harmless, watch for unknown-event warnings.
- DWARF unwinding copies 8 KiB of stack per sample; at 999 Hz the
  editor itself slows a little and `perf report` takes seconds. If
  stacks come out cut (deep `wgpu` frames), raise the size with
  `PERF_ARGS="--call-graph dwarf,32768"` and record it here.
- Budgets on a shared or throttled machine may flake; if a run misses
  by noise, widen the budget in Deviations rather than adding
  retries.
- The `debug!` per-frame "shaped" line and the profile ring both run
  each frame; check the ring adds no allocation per frame (fixed
  array, no `Vec` growth).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `profile.rs` with `FrameTimes`, `JobTimes` | `FrameSample`, `JobKind`, a generic `Ring`, `Profile` (`frame`, `job`, `first_frame`, `first_frame_shown`, `report`) and `Report { status, table }` | Written against the code of 2026-11-04, checked against today's workers when the rest landed |
| Job kinds: open, save, paste, recovery | 24 kinds, one per worker answer of 2026-11-14: fonts, open, save, disk check, paste, recovery write / scan / restore, session write, search, file list, directory list, picker rank, preview, parse, file operations, git, git status / log / commit / branch / sync / operation, logo; language server messages, file watches, the clipboard's own events and copied locations are not timed | The workers grew since the plan (changes 031–071); a job left out would be invisible in the report |
| Submit time carried with each outcome in `app.rs` | `Workers` times every `blocking` and `spawn` job from start to delivery and hands it out with `take_timed`; `Spawner::deliver` results carry none; a system paste (delivered by the clipboard thread) is timed from the request to its answer | One place times every job instead of a field in 24 outcome types |
| `first_frame_shown` flag kept | Dropped; `Profile::first_frame_shown` answers it | Same fact held once; also keeps `run` under clippy's line limit |
| `PERF_ARGS` default `-F 999 --call-graph dwarf` | `-e cycles:u --user-callchains -F 999 --call-graph dwarf` | Host `perf_event_paranoid` 2 refuses any call-graph record that asks for kernel callchains, even with `PERFMON` in the container; user-only cycles and callchains are allowed. Without `PERFMON` the event is refused (seccomp), so the `profile` service stays |
| Version 0.1.26 | 0.5.14 | Next free patch at landing |

## Status

Planned 2026-11-04, approved 2026-11-04, landed 2026-11-14 as
0.5.14 (untagged): phases A–E. `make profile` records with user-space
call stacks (see Deviations). `make ci` passes (the three command
palette snapshots count one more command). `make bench-check` passes
on lavapipe (slowest: 4K cursor move 7.3 ms against 13 ms) and on RADV
(4K 1.46–1.63 ms against 2.5 ms, 1080p 0.81–0.99 ms against 2.0 ms);
with the RADV 1080p budget lowered to 0.5 ms by hand the run listed
three misses and exited 1.

The profiling pass over the benches and the per-frame and per-key code
found costs that grow with what is open rather than with what is
shown. Local fixes: change [097](097-frame-hot-paths.md). Costs whose
fix needs a design choice: research change
[098](098-profiling-research.md).

| Deferred | Why | Where it would go |
|---|---|---|
| Key to photon with `wp_presentation` feedback | Needs a foreign Wayland display from `winit` (`unsafe`) | A spike when `winit` 0.31 or a safe handle exposes it |
| `tracing` spans with a viewer (Tracy, puffin) | Not needed for one-thread frame phases | When LSP and syntax workers need cross-thread spans (S20, S22) |
| Flame graph output | `perf report` and host tools suffice | A follow-up change when asked |
| Automated key replay on Locus | Needs `wtype` and a live session | A follow-up change when asked |
| `bench-check` in `make ci` | Needs a GPU or minutes of lavapipe | Revisit if regressions slip through |
| Vertex caching per line | Typing frame meets target (change 025) | When a budget fails |
| Highlight answer per view, visible cursors only | Found by this change's profiling | Change [097](097-frame-hot-paths.md) |
| Search hit remap, picker ranking, highlight per edit, typing frame growth, huge clusters | Need measurements and a design choice | Research change [098](098-profiling-research.md) |
