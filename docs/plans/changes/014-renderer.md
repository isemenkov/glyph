# Change 014 Implementation Plan — Renderer

Step S09 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
turn `glyph-render` from the K2 / K3 spike pieces (clear, one text
block) into the renderer S10's compositor draws through. A frame is a
`Scene` of layers in logical pixels; each layer holds rectangles under
its text, text runs, and rectangles over its text. The renderer applies
the window's (fractional) scale factor once, batches all rectangles
into one instanced quad pipeline, draws text with `glyphon` as decided
in [change 013](013-text-shaping-spike.md), and renders the same scene
offscreen on lavapipe, where tests compare it against stored PNGs.
Also taken from 013's deferral table: a bundled font (so Glyph starts
with JetBrains Mono everywhere and PNG references do not depend on
system fonts) and the `font-family`, `font-size` and `ligatures`
config keys.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[ui.md](../../architecture/ui.md),
[config.md](../../architecture/config.md),
[testing.md](../../architecture/testing.md),
[workspace.md](../../architecture/workspace.md),
[risks.md](../../architecture/risks.md), and changes
[011](011-window-and-frame-pacing.md) (surface, frame pacing) and
[013](013-text-shaping-spike.md) (text module, `TextPass`).

## Scope recap

In scope:

- `glyph_render::scene`: `Rgba` (sRGB, straight alpha), `Rect`
  (logical px), `Quad`, `TextRun`, `Layer`, `Scene`. Plain data, no
  GPU types, so `glyph-ui` (S10) builds scenes and snapshots them with
  `insta` without a device.
- `glyph_render::quad`: WGSL quad pipeline, one instance per rectangle
  (rect + linear color), triangle strip from `vertex_index`, alpha
  blending, an instance buffer that grows by doubling and is reused
  across frames.
- `glyph_render::renderer`: `Renderer` holding the quad pipeline and
  the text pass; `prepare(gpu, &mut TextSystem, &Scene, Viewport)` and
  `render(&mut RenderPass)`; `Viewport { size (physical), scale }`.
  `Gpu::draw` / `WindowSurface::draw` take the scene's background
  instead of a `wgpu::Color`.
- `TextPass` reworked for several runs: a run names a range of the
  lines from the last `shape_visible`, an origin, a clip rect and a
  color; one `glyphon` `TextRenderer` per layer (pool grown on demand,
  one shared atlas), one `Buffer` per run.
- Fractional scale: shaping and the line cache stay in logical units;
  `glyphon`'s `TextArea::scale` rasterizes at physical size; quad
  edges are snapped to physical pixels.
- Bundled font: JetBrains Mono Regular 2.304 (OFL-1.1) built into
  `glyph-render` with `include_bytes!`, loaded into the `FontSystem`
  after the system fonts, its licence file beside it.
  `TextSystem::bundled_only()` loads only it (tests, PNG references).
- `glyph-config`: `font-family` (string, default `JetBrains Mono`),
  `font-size` (number of logical px, 6–72, default 14) and `ligatures`
  (bool, default `true`; `false` turns off `calt`, `liga`, `dlig` via
  `Attrs::font_features`, part of the line-cache key). Line height
  stays derived: `round(font-size × 1.43)` logical px (20 at 14).
- PNG reference tests in `crates/glyph-render/tests/png.rs` with
  references in `crates/glyph-render/tests/png/`; `png` added as a
  dev-dependency of `glyph-render` only.
- `glyph` binary: draws a `Scene` (sample text, a current-line quad, a
  blinking block cursor quad at the top visible line's first column);
  the cursor blink replaces the background-dimming stand-in; follows
  `ScaleFactorChanged`; reads the three font keys.
- `glyph-bench` `text` bench: the 4K frame with 200 extra quads.

Out of scope:

- Compositor, components, `EditorPane`, real cursor and selection from
  a `View`, status bar (S10). The binary's cursor and current-line quad
  are stand-ins that S10 replaces.
- Per-span text colors / syntax highlighting (S20), themes (S20),
  bold and italic faces (bundled with themes, when something asks for
  them).
- Rounded corners, borders, shadows, images, clipping of quads (no
  component needs them yet).
- Damage tracking (K4), vertex caching per line (S35 if the 4K frame
  misses its target).
- Long-line windowing, soft wrap, bidi cursor motion (later steps).
- Dropping `libfontconfig-dev` / `libfreetype-dev` from the dev image:
  this change checks the build does not need them; removing them is a
  config-only change after it.

## Sources of truth

- `wgpu` 30.0.1 docs and examples (render pipeline, instancing, WGSL),
  `glyphon` 0.12.0 `src/text_render.rs` (how `TextArea::scale` and
  `TextBounds` are applied), `cosmic-text` 0.19.0 `Attrs::font_features`
  and `src/shape.rs`.
- `wp_fractional_scale_v1` as surfaced by `winit` 0.30.13
  (`Window::scale_factor`, `WindowEvent::ScaleFactorChanged`).
- sRGB transfer function (IEC 61966-2-1) for `Rgba` → linear.
- JetBrains Mono 2.304: the dev image's `fonts-jetbrains-mono
  2.304+ds-5` `JetBrainsMono-Regular.ttf`, checked against the upstream
  release (`JetBrains/JetBrainsMono` v2.304) by SHA-256, and its
  `OFL.txt`.
- `png` crate docs (encoder, decoder, 8-bit RGBA).
- Existing code: `gpu.rs` (`OffscreenTarget`), `text_draw.rs`,
  `tests/text.rs` (offscreen `Hg` test), `glyph-config` `config.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Scene shape | `Scene { background, layers }`; `Layer { under: Vec<Quad>, text: Vec<TextRun>, over: Vec<Quad> }`, drawn in order | Covers S10–S32 without a z-index sort: selections and current line under text, bar cursor over it; popups and pickers are later layers that cover lower ones |
| Units | Logical px everywhere in the scene and `TextSystem`; `Viewport::scale` applied once in `Renderer` | render.md "scale factor applied once in the renderer"; a scale change does not empty the line cache |
| Text at fractional scale | `glyphon` `TextArea::scale = scale`, glyphs rasterized at `font_size × scale` | `glyphon` already scales positions and raster size (`text_render.rs` 172–264); shaping at physical size instead would reshape everything on a scale change |
| Quad edges | Each edge `round(v × scale)` separately | 1 px selection edges and cursors stay crisp at 1.25 / 1.5; adjacent quads share an edge with no gap or overlap |
| Colors | `Rgba([u8; 4])` sRGB with straight alpha; converted to linear on the CPU when the target format is sRGB, passed as-is otherwise; same for the background | One color type for theme files later; matches `glyphon`'s `ColorMode::Accurate` on the sRGB surface K2 picked |
| Quad pipeline | Own WGSL, instanced, `TriangleStrip` of 4 vertices from `vertex_index`, premultiplied-alpha blend, viewport uniform | One draw call per layer range; no index or vertex buffer; `wgsl` is already on through `glyphon` |
| Instance bytes | Written with `f32::to_ne_bytes` into a reused `Vec<u8>` | `bytemuck` is only in the tree through `glyphon`; std does the job for one 32-byte struct |
| Text runs | A run is a range of the lines of the last `shape_visible`, one `glyphon` `Buffer` per run, one `TextRenderer` per layer, one atlas | Keeps 013's "shape once per frame" path; pane and status bar text share a cache; per-layer renderers keep layer order |
| Bundled font | JetBrains Mono Regular only (≈270 KB), loaded after system fonts so an installed newer copy wins; `bundled_only()` for tests | 013 deferred it here; makes the default family exist on any system and PNG references independent of the image's font packages |
| Font licence | `crates/glyph-render/fonts/OFL.txt` beside the TTF; README licence section names it | OFL-1.1 allows bundling with software; `cargo deny` does not see assets, so the record is the file and the README |
| Config keys | `font-family`, `font-size`, `ligatures` in `config.toml`; tab width stays a constant until the editor uses it (S13 / S26) | config.md lists font and size for `config.toml`; ligature key deferred by 013; tab width is an editing setting too and belongs with its first editing use |
| `font-size` range | 6–72 logical px, out of range is a config error with line and key | A value of 0 or 1000 makes the window useless or the atlas full |
| Line height | Derived, `round(font-size × 1.43)` | Keeps today's 20 px at 14; a key only when someone asks |
| PNG references | `png` 0.18 as `glyph-render` dev-dependency; tolerance: every channel within 2, no pixel over; `GLYPH_UPDATE_PNG=1` rewrites the references; a failure writes `<name>.actual.png` and `<name>.diff.png` under `target/png-diff/` | testing.md names stored PNGs; references stay viewable in any image viewer and in review; lavapipe and `swash` are deterministic, so the tolerance only absorbs blend rounding |
| PNG cases | Quads at scale 1.0 / 1.25 / 2.0 (edges, alpha over alpha, layer order), text with the bundled font at 1.0 / 1.5, text clipped by a run's clip rect, quads under and over text | Each case checks one thing the renderer decides; emoji and Arabic stay in `tests/text.rs` (system fonts) |
| No adapter | PNG tests print `skipped: …` and pass, as `tests/offscreen.rs` | Same rule as today; the dev image always has lavapipe, so `make ci` runs them |
| Binary stand-in | Background blink removed; block cursor quad blinks (013's blink policy); a current-line quad | Shows quads and layer order on Locus before S10; the blink policy moves to the real cursor there |
| Mutation testing | No diff run: `glyph-config` gains three keys in an existing module, no new module in a pure crate | process.md: diff run only for a new module or a large rewrite of a pure crate |
| Version | Patch, 0.1.11 → 0.1.12, untagged | New backwards-compatible feature (config keys, bundled font) before 1.0 |

## Files created / modified

Created:

- `crates/glyph-render/src/scene.rs`
- `crates/glyph-render/src/quad.rs`, `crates/glyph-render/src/quad.wgsl`
- `crates/glyph-render/src/renderer.rs`
- `crates/glyph-render/fonts/JetBrainsMono-Regular.ttf`,
  `crates/glyph-render/fonts/OFL.txt`
- `crates/glyph-render/tests/png.rs`, `crates/glyph-render/tests/png/*.png`
- `docs/plans/changes/014-renderer.md` (this file)

Modified:

- `Cargo.toml` (`png` in `[workspace.dependencies]`, version 0.1.12)
- `crates/glyph-render/Cargo.toml` (`png` dev-dependency)
- `crates/glyph-render/src/lib.rs`, `gpu.rs`, `surface.rs`
  (background `Rgba`), `text.rs` (bundled font, `bundled_only`,
  ligature setting in the cache key), `text_draw.rs` (runs, layers,
  scale)
- `crates/glyph-render/tests/offscreen.rs`, `tests/text.rs` (new API)
- `crates/glyph-config/src/config.rs` (three keys, range check)
- `crates/glyph/src/app.rs`, `blink.rs` (cursor instead of background),
  `sample.rs` if its API changes
- `crates/glyph-bench/benches/text.rs` (quads in the 4K frame)
- `docs/architecture/render.md`, `config.md`, `testing.md`,
  `workspace.md` (`png` dev-dependency and why), `risks.md` if a risk
  changes; `README.md` (font licence); `docs/roadmap.md`;
  `CHANGELOG.md`

## Phase A — Scene types and color math

1. `scene.rs`: `Rgba`, `Rect`, `Quad`, `TextRun { lines: Range<usize>,
   origin, clip: Rect, color }`, `Layer`, `Scene`; `Rgba::to_linear`.
2. Snapping helper `Rect::to_physical(scale) -> [i32; 4]` (edge-wise
   rounding, empty when an edge pair collapses).
3. Unit tests: sRGB → linear at 0, 0.04045 boundary, 0.5, 1; snapping
   at 1.0 / 1.25 / 1.5 / 2.0, adjacent rects share an edge, sub-pixel
   rect collapses, negative origin.

## Phase B — Quad pipeline

1. `quad.wgsl`: viewport uniform, instance `rect` (physical px) and
   `color` (premultiplied linear), 4-vertex strip.
2. `QuadPass::new(gpu, format)`, `prepare(gpu, quads by layer,
   viewport)` filling one instance buffer and per-layer ranges,
   `render(pass, range)`. Buffer grows by doubling, never shrinks.
3. Offscreen test on lavapipe: one opaque quad's pixels read back
   inside / outside within 1 per channel (before PNG tooling).

## Phase C — Renderer, text runs, scale

1. `TextPass`: one `Buffer` per run (pool), one `TextRenderer` per
   layer (pool), `prepare` moves each run's line range in and back as
   today; `TextArea { left, top: origin × scale, scale, bounds: clip
   snapped }`.
2. `Renderer::prepare` / `render`: per layer, under quads → text →
   over quads. `Gpu::draw` and `WindowSurface::draw` take `Rgba`.
3. Errors: `RenderError` wraps `TextDrawError`; text failure still
   draws the quads (as today the clear is kept).
4. Update `tests/text.rs` `Hg` case and `tests/offscreen.rs` to the new
   API.

## Phase D — Bundled font and PNG references

1. Copy `JetBrainsMono-Regular.ttf` and `OFL.txt`, check SHA-256
   against the upstream 2.304 release; load in `TextSystem::new` after
   system fonts; `TextSystem::bundled_only`.
2. `ligatures: bool` in `TextSettings`, applied through
   `Attrs::font_features`, included in the cache key; unit test that
   `->` keeps its default glyph id with ligatures off and gets the
   `calt` one with them on (bundled font).
3. `tests/png.rs` helpers: render a `Scene` into an `OffscreenTarget`
   (`Rgba8UnormSrgb`), compare, update mode, diff output.
4. The cases from Decisions; references generated with
   `GLYPH_UPDATE_PNG=1`, looked at by eye, committed with the change.

## Phase E — Config keys and binary

1. `glyph-config`: `font-family`, `font-size`, `ligatures` with
   `deny_unknown_fields` errors as today; range error for `font-size`
   (`config.toml:3: font-size: must be between 6 and 72, got 200`).
2. Binary: `TextSettings` from config; `Viewport { size, scale:
   window.scale_factor() }`; `ScaleFactorChanged` updates scale and
   redraws; scene with sample text, current-line quad, blinking block
   cursor; background blink removed.
3. Check by hand with `make run` on Locus (maintainer's approval): text
   and quads at output scale 1.0 and a fractional scale, scale change
   when moving between outputs if available, blink, `j` / `k`, a bad
   `font-size` logged.

## Phase F — Bench, docs, version

1. `text` bench: 4K frame with 200 extra quads; record next to 013's
   numbers (lavapipe in `make bench`, RADV in `make gui-shell`).
2. Confirm the image builds and tests pass without
   `libfontconfig-dev` / `libfreetype-dev` (temporary local Dockerfile
   edit, reverted); record the result for the config-only follow-up.
3. render.md (Stack, Strategy, new "Renderer" section, Fonts, Text
   measurements), config.md (keys), testing.md (`glyph-render` row,
   PNG tests), workspace.md (`png`), README licence line.
4. Version 0.1.12, `CHANGELOG.md`, roadmap row, plan status.

## Tests

- Unit: color conversion, snapping, quad instance encoding (bytes for
  one instance), instance buffer growth (capacity doubles, ranges per
  layer), run → line range mapping (out-of-range run is an error, not
  a panic), cache key differs with `ligatures`.
- `glyph-config`: each new key valid, wrong type, `font-size` out of
  range both ends, defaults.
- Integration on lavapipe: `tests/png.rs` cases; updated
  `tests/offscreen.rs` and `tests/text.rs`.
- Binary: config → `TextSettings` mapping; existing blink tests moved
  to the cursor.
- Bench: `text` 4K frame with quads.
- `make ci` green. No mutation run (see Decisions).

## Definition of done

- Scene, quad pipeline, renderer and multi-run text pass in
  `glyph-render`; binary draws its stand-in through them at any scale.
- PNG references committed and passing in `make ci` on lavapipe.
- Bundled font and licence file in place, README names the licence.
- `font-family`, `font-size`, `ligatures` read from `config.toml`.
- 4K frame with quads measured and recorded in render.md.
- render.md, config.md, testing.md, workspace.md updated.
- Workspace version 0.1.12; `CHANGELOG.md` has `## [0.1.12] -
  YYYY-MM-DD (untagged)` with Added (config keys, bundled font, scale
  handling, cursor stand-in) and Changed/Removed (background blink).
- Roadmap row and this plan's status filled; incremental cache cleared.

## Open risks to watch during implementation

- `glyphon` rasterizes with `scale` but places glyphs with `as i32`
  truncation of `line_top × scale` (`text_render.rs` 248): at 1.25
  lines may land a pixel off between rows. Check in the 1.5 PNG; if
  visible, round line origins in the runs instead.
- Atlas growth at 2.0 scale with a large font (72 px): `AtlasFull`
  should not happen at 4K; watch the PNG and bench runs.
- PNG determinism: lavapipe and Mesa versions in the image change the
  blend rounding; a tolerance of 2 may be too tight on an image bump.
  An image bump that breaks references regenerates them in its own
  change.
- `ligatures = false` with features off may change advances in some
  fonts; JetBrains Mono's alternates keep the cell width, other
  families are not tested.
- One `TextRenderer` per layer costs a pipeline bind and a draw each;
  fine for a few layers, revisit if S30 adds many.
- Bundled font loaded after system fonts still costs a parse at start
  (≈270 KB); measure startup against 013's numbers.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Bundle the dev image's `fonts-jetbrains-mono` TTF, checked against upstream 2.304 by SHA-256 | Bundled the upstream v2.304 release's `fonts/ttf/JetBrainsMono-Regular.ttf` (SHA-256 `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f`, 273 900 bytes) and its `OFL.txt` | Debian's `2.304+ds` file is rebuilt from source and matches no upstream hash (`9fd21a62…`, 264 884 bytes); the maintainer chose the upstream file |
| `Renderer::new(gpu, format)` beside a public `TextPass` | `TextPass` and `TextFrame` are crate-private / removed; tests and the bench draw through `Renderer` | `Renderer` is the one entry point S10 needs; a second public text path would only be kept in sync |
| `Gpu::draw` / `WindowSurface::draw` take the background `Rgba` | `Gpu::draw` and `Gpu::clear` also take the target's `TextureFormat` | Whether `Rgba` is converted to linear depends on the target format, which a `TextureView` does not expose |
| `Rgba::rgba` constructor | `Rgba::new(r, g, b, a)` beside `Rgba::rgb` | Clippy `self_named_constructors` |
| Phase F.2: confirm the image builds and tests pass without `libfontconfig-dev` / `libfreetype-dev` (temporary Dockerfile edit) | Checked without rebuilding the image: no crate in `cargo tree` links fontconfig or freetype (`fontconfig-parser` is pure Rust) and `ldd` of the `glyph` binary lists neither | The disk had about 10 GiB free; a second image build would have filled it. The config-only follow-up that removes the packages rebuilds the image and runs `make ci` anyway |
| Phase F.1: 4K frame with quads under the 4 ms target on RADV | Measured 4.6–5.0 ms median on RADV (Oland), `prepare` 2.7 ms | Recorded, not fixed: 200 blended quads of 1280 px are far more fill than an editor frame; vertex caching and damage tracking stay with S35 |

## Status

Planned 2026-11-03. Implemented 2026-11-03: `make ci` green (338
tests, 8 PNG cases on lavapipe), references looked at by eye. Phase
E.3, the check by hand with `make run` on Locus, passed 2026-11-03
together with change 015's. Landed 2026-11-03.

| Deferred | Why | Where it would go |
|---|---|---|
| Remove `libfontconfig-dev` / `libfreetype-dev` from the dev image | Config-only; this change only confirms they are unused | Config-only change after this one |
| Bold / italic faces, per-span colors | No user before themes and highlighting | S20 |
| Tab-width config key | An editing setting as well | S13 or S26 |
| Line-height config key | Nobody asked | When asked |
