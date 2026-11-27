# Change 210 Implementation Plan — Sharp, larger dashboard logo

The maintainer reports that the dashboard's logo looks blurry and asks
for it a little larger. The binary compiles in a 492 × 512 copy of the
art, and the GPU shrinks it to the drawn size (about 240 to 260 px high
at scale 1) by trilinear sampling of a box-filtered mip chain: level 1
(256 px), already soft, blended with level 2 (128 px). Thin strokes come
out smeared. The fix draws the logo from a copy resampled on the CPU
to exactly the physical pixels it covers, with a sharp filter, from the
full-size art, and lets it grow from 12 to at most 16 lines.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md) (Images, the logo
assets), [testing.md](../../architecture/testing.md), changes
[053](053-start-dashboard.md) and [054](054-dashboard-core.md).

## Scope recap

In scope:

- **Exact-size logo**: the dashboard lays the logo out in whole
  physical pixels (its height `round(lines × line height × scale)`,
  its width from the art's aspect, its left edge on a physical pixel),
  and the binary uploads a copy of exactly that size, drawn 1:1.
- **Resampling**: a separable Lanczos3 resize in `glyph-render` on
  premultiplied linear light, back to straight sRGB RGBA8, clamped.
- **When it resizes**: on a worker, when the drawn size differs from
  the held copy's (first show, window resize, scale or font change);
  the newest wanted size wins, an older result is dropped. Until the
  new copy is there the old one is drawn scaled, as today.
- **Source art**: the binary compiles in `assets/glyph_logo_on_dark.png`
  itself (1228 × 1281, about 512 KiB) instead of the 512 px copy, so
  the logo stays sharp at any size up to 1281 physical pixels high.
- **Size**: at most 16 lines (was 12) and 35 % of the area's lines (was
  30 %); the 24-line minimum stays.
- **Docs**: `render.md` (Images, logo assets), `testing.md`,
  `CHANGELOG.md`, roadmap.

Out of scope:

- The on-light art and a light theme.
- Other images (there are none).
- Changing the mip chain or the sampler for images in general.

## Sources of truth

- `crates/glyph-ui/src/dashboard.rs`: `plan`, `LOGO_LINES`,
  `LOGO_SHARE`, the `ImageDraw` push.
- `crates/glyph-ui/src/compositor.rs`: `set_logo`, `logo`; `Frame::logo`
  in `component.rs`.
- `crates/glyph-render/src/image.rs`: `mip_chain`, `srgb_to_linear`
  use, the sampler; `crates/glyph-render/src/scene.rs`: `to_physical`.
- `crates/glyph/src/logo.rs`: `builtin`, `decode`, `Logo`, `Step`;
  `crates/glyph/src/app.rs`: `sync_logo`, `logo_decoded`.
- Lanczos3 kernel: `sinc(x) · sinc(x / 3)` for `|x| < 3`, support
  scaled by the shrink factor when downscaling (as ImageMagick and
  `pillow` do).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | A rendering fix of an existing core feature plus a size tweak; no command, key or config |
| How to get it sharp | Resample on the CPU to the exact physical size, draw 1:1 | The only way to get a correctly filtered image at every size; GPU mips only give power-of-two steps |
| Instead: sample level 0 only, bigger asset | No | Bilinear minification of a 2–5× larger image aliases thin strokes; sharper than today but still wrong |
| Instead: smaller asset made per size at build time | No | Sizes depend on font, line height and scale at run time |
| Filter | Lanczos3, results clamped to `[0, alpha]` premultiplied | Sharpest standard downscale filter; clamping removes the overshoot halo on the transparent edge |
| Colour space | Premultiplied linear light in `f32`, back to straight sRGB `u8` | Same rule as the mip chain: no dark fringes, no darkening of thin light strokes |
| Resize code | Own function `glyph_render::resize(&Image, width, height) -> Image` (about 100 lines) | Needs linear-light premultiplied handling the crate already has; one resize per size change on a worker, so SIMD speed (`fast_image_resize`) buys users nothing; no new dependency |
| Where it runs | A blocking worker job; `Logo` keeps the decoded source (`Arc<Image>`) while the dashboard shows | Resize takes tens of ms on the full art; the UI thread stays free during a window drag |
| How the binary learns the wanted size | The dashboard computes the logo's physical size; `Compositor::logo_size() -> Option<(u32, u32)>` returns it after `frame` | The layout is the UI's; the binary only follows it |
| Aspect | Layout uses the source art's size (`Frame` gets the logo's source size), not the held copy's | A copy rounded to whole pixels would otherwise drift the aspect across resizes |
| Stale results | A resize result whose size is no longer wanted is dropped and the newest is asked for | No upload of copies nobody draws |
| Size | `LOGO_LINES` 16, `LOGO_SHARE` 0.35 | "A little bit larger": a third more at most, still under the version and menu on a 24-line window (8 lines there) |
| Compiled-in art | `assets/glyph_logo_on_dark.png` as is; `crates/glyph/assets/logo.png` removed | One source of truth, no lossy copy step; +400 KiB binary |
| Version bump | Next patch, untagged | Fix plus a cosmetic size change; no key, command or config changes |

## Files created / modified

- `crates/glyph-render/src/resize.rs` (new): `resize`, unit tests;
  `lib.rs` exports it.
- `crates/glyph-ui/src/dashboard.rs`: physical-pixel layout, new sizes,
  source aspect.
- `crates/glyph-ui/src/component.rs`, `crates/glyph-ui/src/compositor.rs`:
  the logo's source size in `Frame`, `logo_size()`.
- `crates/glyph/src/logo.rs`: full art, source kept, `Step::Resize`,
  stale-result rule, tests.
- `crates/glyph/src/app.rs`: resize jobs and their outcome.
- `crates/glyph/assets/logo.png`: removed.
- `crates/glyph-ui/tests/` dashboard snapshots (larger logo rect).
- `docs/architecture/render.md`, `docs/architecture/testing.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Resize

- `resize` in `glyph-render`: two passes (horizontal, then vertical)
  with precomputed weights per output column / row, normalized to sum 1,
  premultiplied linear `f32`, clamped, back to straight sRGB.

## Phase B — Layout in physical pixels

- `Frame` carries the logo's source size; `plan` computes the logo's
  physical width and height and an `x` on a physical pixel, converts
  back to logical for `ImageDraw`.
- `LOGO_LINES` 16, `LOGO_SHARE` 0.35.
- `Compositor::logo_size()` from the last frame.

## Phase C — Binary

- `builtin()` decodes the full art; `Logo` holds the source and the
  held copy's id and size; `step(shown, wanted)` yields `Resize` when
  the wanted size differs from the held and no resize for it runs;
  results for other sizes dropped.
- `sync_logo` after the frame; upload the new copy, then remove the
  old one.

## Tests

- `resize`: a flat colour stays flat (alpha and colour within 1 of the
  input); output has the asked size; a half-transparent edge keeps its
  colour (no dark fringe); 1:1 returns the input; upscaling works;
  a single-pixel line stays visible when shrunk 3×; clamping keeps
  values in range on a hard black/white edge.
- Dashboard layout: the logo's physical rect has whole-pixel edges and
  the source aspect at scales 1, 1.25, 1.5 and 2; 16 lines at most, 35 %
  of the lines, none under 24 lines; snapshots updated.
- `Logo`: decode once, resize to the wanted size, a second wanted size
  while one runs resizes again after it, a stale result dropped, the
  same size wanted twice resizes once, close removes the copy and drops
  the source, a failure not retried.
- The built-in art decodes to 1228 × 1281 with transparent and opaque
  pixels (replaces the 512 px test).
- PNG reference (`glyph-render/tests/png.rs`): an image drawn at its own
  size is pixel-exact.
- By hand on Locus: the logo sharp at scale 1 and 2, while dragging the
  window edge it settles sharp.

## Definition of done

- Logo drawn from an exact-size Lanczos3 copy, at most 16 lines.
- `make ci` passes.
- Version raised one patch in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with a Fixed line (sharp logo)
  and a Changed line (larger logo).
- `render.md`, `testing.md` and the roadmap row updated.

## Open risks to watch during implementation

- Lanczos ringing inside the letters on the dark background; if it
  shows by eye, switch to Catmull-Rom and record it in Deviations.
- Resize time on the full art in a debug build (tests): keep test
  images small.
- A window drag starts many resizes; the newest-wins rule must keep at
  most one job running.
- Binary size +400 KiB; if the maintainer objects, compile in a 1024 px
  high copy instead.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Compositor::logo_size()` from the last frame; `sync_logo` after the frame | `Compositor::logo_size(editor, text, input)` for a frame input, like `viewports`; `redraw` builds the frame input first and `sync_logo` runs before the frame with it | The size of the frame about to be drawn starts its resize at once, and a frame drawn without a later redraw never leaves a stale size |
| `Frame` gets the logo's source size | `Frame::logo_source` and `Compositor::set_logo_source`, set from `Logo::source_size()` on every sync | The art's size is known once decoded, before any copy is held |
| `resize` signature `-> Image` | Same; a zero side counts as one | No error case left for callers |
| Test: hard black/white edge stays in range | Checks alpha stays opaque and both ends exact; not that values rise monotonically | Lanczos3 rings by design (about 35/255 two pixels from a hard edge in a 7:1 shrink); checked by eye on the real art at 220, 320 and 640 px high on a dark background: no visible halo |
| Source art 1229 × 1280 (in `render.md`) | 1228 × 1281 | The file's real size; `render.md` corrected |

## Status

Done in 0.11.60 (untagged). The by-hand check on Locus (sharp at scale
1 and 2, settling sharp while dragging the window edge) is left to the
maintainer.

| Deferred | Why | Where it would go |
|---|---|---|
