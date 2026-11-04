# Change 025 Implementation Plan — Damage tracking and `wgpu` churn spike

Spike K4 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support),
the first step of phase 2. It answers two open validation questions of
the [roadmap](../../roadmap.md) with code and numbers. Damage: does a
full redraw per key press meet the 4 ms key-to-submit target on a
typing benchmark through the real editor, compositor and renderer, and
what would redrawing only the changed rows save in CPU and GPU time
against what it costs to compute? `wgpu` churn: how much of Glyph's
code each `wgpu` major has broken, and how long `glyphon` lags behind
one. Results go into [render.md](../../architecture/render.md) and
[risks.md](../../architecture/risks.md); the damage prototype stays in
`glyph-bench` only, so `glyph-render` does not change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md) (Strategy,
Renderer, Measurements), [ui.md](../../architecture/ui.md)
(compositor), [testing.md](../../architecture/testing.md),
[risks.md](../../architecture/risks.md), research "Architecting a
Stable, Low-Maintenance Custom-Drawn Editor" (open questions 2 and 3),
and changes [013](013-text-shaping-spike.md) (4K frame bench) and
[014](014-renderer.md) (renderer, 200-quad frame).

## Scope recap

In scope:

- A `typing` bench target in `glyph-bench`: an `Editor` with a
  document of this repository's sources, the compositor with editor
  pane and status bar (as the binary builds them), one view filling a
  1920×1080 or 3840×2160 offscreen target at scale 1. Each iteration
  types one char in insert mode in the middle of the screen, then
  builds the scene, prepares and draws it. Timed in parts:
  `Compositor::frame`, `Renderer::prepare`, render + submit +
  `poll(Wait)`.
- A damage prototype inside the same bench: a retained target texture,
  a per-row diff of the previous and the new `Scene`, a reduced scene
  holding only the damaged rows, drawn with `LoadOp::Load` and a
  scissor rectangle, then a full copy of the retained texture into a
  second texture standing in for the swapchain image.
- Two more typing cases: a cursor move (`l`, no text change) and a
  scroll by one line (`j` at the bottom row, every row changes).
- Reading what damage reaches Locus: `wl_surface.damage_buffer` /
  `damage` requests of `make run` under `WAYLAND_DEBUG=1`.
- The `wgpu` churn record: inventory of the `wgpu` and `glyphon` items
  Glyph uses, breaking changes of `wgpu` 22–30 that touch them, release
  dates of each `wgpu` major and the `glyphon` release that followed,
  and a throwaway bump to a newer `wgpu` major if one has a matching
  `glyphon`.
- `render.md`: decision on damage tracking with numbers; `risks.md`:
  churn numbers and a bump cadence.

Out of scope:

- Damage tracking in `glyph-render`, `glyph-ui` or the binary. If the
  numbers call for it, it is its own step (S35 or a new one), named in
  the deferral table.
- Vertex caching per line in `TextPass` (the other lever render.md
  names): recorded as an input, not built.
- A real `wgpu` bump: dependency bumps are changes with a plan. The
  throwaway bump is not committed.
- Phase 1 exit items (full mutation run of the pure crates, risk
  review): asked for separately before this change starts.

## Sources of truth

- `wgpu` 30.0.1, `wgpu-hal` 30.0.1, `wgpu-types` 30.0.1 sources (read
  for this plan in the dev container's registry): no `damage`,
  `incremental_present` or `PresentRegions` anywhere, so `wgpu` cannot
  pass damage rectangles to `vkQueuePresentKHR` and gives no buffer
  age. Mesa's Wayland WSI then damages the whole buffer on every
  present (to confirm on Locus, Phase D).
- `glyphon` 0.12.0: `TextRenderer::prepare` takes the text areas to
  draw; a run left out of the reduced scene is not prepared.
- `crates/glyph-render/src/renderer.rs`, `gpu.rs`, `surface.rs`:
  `Renderer::prepare` / `render(&mut RenderPass)`; `Gpu::draw` always
  clears, so the prototype opens its own pass in the bench.
- `crates/glyph-bench/benches/text.rs`: `frame_4k`, `prepare_4k`
  set-up (headless `Gpu`, `OffscreenTarget`, `GLYPH_BENCH_GPU=hardware`
  for RADV).
- `crates/glyph-ui/src/compositor.rs`: `Compositor::frame` builds the
  whole `Scene` each frame.
- [render.md](../../architecture/render.md): "Full redraw on change
  first; damage tracking only if measurement shows it pays"; 4K frame
  with 200 quads 4.6–5.0 ms on RADV, `prepare` 2.7 ms; latency targets
  judged on release builds.
- `wgpu` `CHANGELOG.md` (22.0 to the newest release) and crates.io
  release dates of `wgpu` and `glyphon`.

## Decisions

### Damage

| Decision | Proposal | Why |
|---|---|---|
| Where the prototype lives | `glyph-bench/benches/typing.rs` only, through `glyph-render`'s public API and `wgpu` directly | A spike; nothing in the app changes until the numbers say so. `Renderer::render` takes any `RenderPass`, so the bench can open one with `LoadOp::Load` and a scissor |
| Damage unit | Screen rows of the pane plus the status bar as one row; a row is damaged when its quads, text lines or colors differ from the previous frame. One union rectangle per frame, not a list | Rows are what an edit, a cursor move or a blink changes; a union keeps the scissor to one draw. The scroll case damages every row by design |
| Diff | Hash per row of the row's quads (rect, color) and text runs (line text, origin, color) in the bench; previous hashes kept | The scene is plain data, so the diff needs no GPU; its cost is measured on its own |
| Retained contents | Own `Rgba8UnormSrgb` texture, copied whole into a stand-in swapchain texture each frame (`copy_texture_to_texture`) | `wgpu` exposes no buffer age, so the swapchain image cannot be trusted to hold the last frame. Whether the real surface offers `COPY_DST` is read from `SurfaceCapabilities::usages` on RADV and lavapipe; if not, the copy would be a blit pass, noted in render.md |
| Compositor side | Recorded, not changed: Locus gets full-buffer damage whatever Glyph draws | `wgpu` 30 has no partial present (sources above); upstream support is the only route and is named in render.md |
| Adoption rule | Damage tracking becomes a later step only if the full-redraw typing frame at 4K misses 4 ms render+CPU on RADV in a release bench **and** the prototype saves at least 1 ms there with the copy included. Otherwise full redraw stays and render.md says so with the numbers | Damage adds state that can go stale (missed rows show old text); it has to buy a clear margin. 1 ms is a quarter of the target |

### Measuring

| Measure | How | Target / output |
|---|---|---|
| Type one char, full redraw, 1080p and 4K | `typing` bench, `frame`, `prepare`, `draw` timed apart and summed | Under 4 ms on RADV at 4K (release); lavapipe recorded |
| Same, damage prototype | Diff + reduced `prepare` + scissored draw + full copy | Recorded beside full redraw; saving computed |
| Diff alone | Row hashing of a 4K scene | Recorded (cost of tracking) |
| Cursor move (`l`), scroll one line (`j` at the bottom) | Both paths | Recorded; scroll is the worst case for damage |
| Surface `COPY_DST` | `SurfaceCapabilities::usages` logged by a test run in `make gui-shell` | Yes / no per driver |
| Damage sent to Locus | `WAYLAND_DEBUG=1 make run`, 5 key presses, `damage_buffer` arguments | Whole buffer or not |

Release benches (`make bench ARGS="--bench typing"`) in the dev image
(Mesa 25.0.7); RADV (R7 240, Oland) from `make gui-shell` with
`GLYPH_BENCH_GPU=hardware`. Sources committed, raw outputs not.

### `wgpu` churn

| Decision | Proposal | Why |
|---|---|---|
| Inventory | `wgpu` and `glyphon` paths used in `glyph-render` and `glyph` (types, methods, fields), listed once in render.md | The surface a bump can break; small today (two crates touch `wgpu`) |
| History | For each `wgpu` major 22–30: release date, breaking entries that touch the inventory, `glyphon` release that supported it and the days between | Two years of majors is enough to see a cadence; earlier code would have differed too much |
| Trial bump | If a `wgpu` major newer than 30 and a `glyphon` for it exist: bump both in a scratch git worktree, count compile errors and minutes to green `make test`, then delete the worktree. If not: say so and keep the history only | A measured number for "effort per bump"; nothing committed, no lock-file change in the repository |
| Output | `risks.md` row with the numbers and a cadence (e.g. bump `wgpu` together with `glyphon`, at most once per major, never ahead of it) | Turns the research's "medium likelihood" into a fact |

### Version

| Decision | Proposal | Why |
|---|---|---|
| Dependencies | None new; `glyph-bench` gains dev-dependencies `glyph-editor`, `glyph-ui`, `glyph-config` (workspace path crates) | Std and workspace crates suffice |
| Version bump | Patch, `0.1.21` → `0.1.22`, untagged | Tooling (a benchmark target) before 1.0; no user-visible change; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-bench/benches/typing.rs` (typing bench, full redraw
  and damage prototype)
- `docs/plans/changes/025-damage-and-wgpu-churn-spike.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.22`; `Cargo.lock`.
- `crates/glyph-bench/Cargo.toml`: dev-dependencies, `[[bench]]
  typing`.
- `docs/architecture/render.md`: Strategy line on damage replaced by
  the decision; new "Damage" subsection under Measurements; `wgpu`
  inventory and bump cadence under Stack.
- `docs/architecture/risks.md`: `wgpu` / `glyphon` rows with churn
  numbers; "Performance" input from the typing bench if it misses.
- `docs/architecture/testing.md`: `typing` bench target in the
  performance row.
- `docs/roadmap.md`: row for this change; the "open validation
  questions" sentence drops damage and `wgpu` churn once answered.
- `docs/implementation-plan.md` only if the result adds a damage step
  (deferral table names where).
- `CHANGELOG.md`: `0.1.22` section.

## Phase A — Typing bench, full redraw

1. Version `0.1.22`, dev-dependencies, `[[bench]] typing`.
2. Set-up shared by all cases: headless `Gpu` (lavapipe, or hardware
   by env), `TextSystem::bundled_only`, default `Theme`, editor with
   the sources as one document, compositor with pane and status bar
   as `app.rs` builds them, `set_view_height` from `viewports`.
3. Cases `type_char`, `move_cursor`, `scroll_line` at 1080p and 4K,
   full redraw; parts timed apart.
4. `make bench ARGS="--bench typing"` on lavapipe, then RADV in
   `make gui-shell`.

## Phase B — Damage prototype

1. Row hashing of a `Scene` and the union rectangle; reduced scene of
   the damaged rows.
2. Retained texture, `LoadOp::Load` pass with scissor, background quad
   over the damaged rows, full copy into the stand-in texture.
3. Same three cases on the damage path; `diff` alone as its own bench.
4. Check: after each case the retained texture equals a full redraw of
   the same scene (read back, compared within the PNG tests' tolerance
   of 2 per channel). A mismatch is a bug in the prototype, fixed
   before any number is recorded.

## Phase C — `wgpu` churn

1. Inventory by `grep` over `crates/glyph-render` and `crates/glyph`.
2. `wgpu` changelog 22–30 and crates.io dates (`cargo info` /
   `cargo search` in the container); `glyphon` releases.
3. Trial bump in a scratch worktree if a newer major has a `glyphon`;
   worktree removed afterwards.

## Phase D — Locus check

1. `SurfaceCapabilities::usages` for `COPY_DST` on RADV and lavapipe.
2. `WAYLAND_DEBUG=1 make run`, five key presses by the maintainer (or
   `wtype` from a throwaway `gui` container as in K2/K3, only with the
   maintainer's approval and only while `locusctl` shows Glyph
   focused); `damage_buffer` arguments recorded.

## Phase E — Decision, docs and checks

1. Adoption rule applied; decision and numbers in render.md, churn in
   risks.md, testing.md, roadmap row and validation sentence,
   `CHANGELOG.md`, plan status; relative links checked.
2. `df -h /`, `make ci`.
3. No mutation run: `glyph-bench` is not a pure crate and no pure
   crate changes.
4. Clear the incremental cache.

## Tests

- Phase B 4: retained texture equals a full redraw after each typing
  case, as a `#[test]`-style assertion inside the bench set-up that
  runs once before timing (fails the bench, not `make ci`).
- `make ci` builds and lints `glyph-bench` (benches are not run there).
- No new unit tests: no library code changes.

## Definition of done

- `typing` bench runs on lavapipe and RADV; every row of the measuring
  table has a number in render.md.
- Damage decided in render.md by the adoption rule; if adopted, a step
  is named in the implementation plan and the deferral table.
- `wgpu` inventory, history and (if possible) trial-bump numbers in
  render.md / risks.md; no worktree or lock-file change left behind.
- Roadmap validation sentence updated; testing.md lists the bench.
- Root `Cargo.toml` version `0.1.22`; `CHANGELOG.md` has
  `## [0.1.22] - <date> (untagged)` with an `Added` entry for the
  typing benchmark (full redraw and row-damage variants, 1080p and 4K).
- `make ci` green; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- The compositor and pane may not be buildable outside the binary
  without its file loading; then the bench opens the document through
  the same `glyph-editor` API the binary's open request ends in, and
  says so in Deviations.
- `glyphon` keeps one `TextRenderer` per layer and trims the atlas;
  preparing a reduced scene may evict glyphs the next full frame needs
  again. The bench calls `trim` as the app does and records it.
- Scissor and fractional edges: at scale 1 rows are whole pixels; the
  prototype does not handle fractional scale, noted as a limit.
- `copy_texture_to_texture` from an sRGB texture into the surface
  format needs equal formats; the stand-in uses the same format.
- Lavapipe timings are noisy (20 worker threads); medians over runs as
  in K3.
- A newer `wgpu` major may need a newer Rust than the pinned toolchain;
  then the trial bump is recorded as blocked by the toolchain.
- Crates.io lookups need network in the container; if offline, dates
  come from the `wgpu` changelog and the `glyphon` repository tags.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Diff per screen row (row hashes of quads and text) | Hash per drawn item (each quad, each text line with its place), union of the items only one scene has | Same unit for text lines, finer for quads, and needs no row geometry of the components; still one union rectangle as decided |
| Compositor with pane and status bar | Pane, status bar and minibuffer | That is what `app.rs` pushes |
| Typing one char per iteration | Char and backspace in turn; cursor move `l` and `h` in turn | Keeps the line and cursor in place over thousands of iterations |
| Bench targets as listed | Also `copy_4k`: the whole-texture copy alone | Needed to name what makes the damage path slow |
| Surface usages logged by a test run in `make gui-shell` | A temporary `eprintln!` in `WindowSurface::new`, `make run` on RADV and lavapipe, reverted | A surface needs a window; nothing committed |
| Trial bump in a scratch worktree | Not run | No `wgpu` major after 30.0.1 on 2026-11-04 |

## Status

Planned 2026-11-04. Implemented 2026-11-04: full redraw stays (typing
frame at 4K 1.0 ms on RADV; damage prototype 3.8 ms, whole-texture
copy 2.4 ms alone); `wgpu` churn and cadence in render.md and
risks.md; Locus check done (whole-buffer damage, `COPY_DST` offered
on RADV and lavapipe). Damage tracking not adopted, so no step added
to the implementation plan. `make ci`: fmt, clippy, doc tests and
`cargo deny` pass; nextest 664 of 665, `glyph-editor`
`commands_keep_the_cursor_model` fails on a saved proptest seed
(`move_line_down`, `yank`, `insert_register` over `\r\r\n`), code
this change does not touch; landed once that is fixed. Landed
2026-11-04: the seed passes since change 026, `make ci` green.

| Deferred | Why | Where it would go |
|---|---|---|
| Damage tracking in the app | Not adopted: full redraw is 1.0 ms at 4K, the copy alone costs more | Revisit with buffer age or partial present in `wgpu` |
| Vertex caching per line in `TextPass` | Other lever for `prepare` cost | S35 |
| Partial present to Locus | `wgpu` 30 has no API for it | Upstream `wgpu`; revisit on each `wgpu` bump |
