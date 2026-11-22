# Change 166 Implementation Plan — Own text pass with glyph instances kept per line

Change [165](165-text-prepare-research.md) measured `glyphon` 0.12
redoing every glyph of every visible line each frame (352 µs of text
`prepare` for a typed char at 4K on RADV, 441 µs for a one-line
scroll) and recommended candidate (d): an own text pass in
`glyph-render` that keeps each shaped line's glyph instances, copies
the visible lines' instances into place per frame and writes only the
changed part of the vertex buffer (66 and 93 µs in 165's model). The
maintainer chose it on 2026-11-22 ("the best option"). It replaces
`glyphon`'s `TextRenderer`, `TextAtlas`, `Cache` and `Viewport`;
`cosmic-text` and `swash` stay.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#drawing),
[render.md](../../architecture/render.md#wgpu-and-glyphon-churn),
[workspace.md](../../architecture/workspace.md),
[risks.md](../../architecture/risks.md), changes
[105](105-prepare-fixed-cost.md), [109](109-kept-line-buffers.md),
[165](165-text-prepare-research.md).

This plan was first written for candidates (b)/(c); 165's numbers
showed they gain nothing on typing and scrolling, and that their trim
rule would draw evicted glyphs, so it is rewritten for (d) before its
approval.

## Scope recap

In scope:

- An own glyph atlas in `glyph-render`: a mask texture (`R8Unorm`)
  and a color texture (`Rgba8UnormSrgb`, color emoji), packed with
  `etagere`, rasterized with `cosmic-text`'s `SwashCache`, grown by
  doubling up to a cap, and reset whole when full (below).
- Glyph instances kept per line cache entry in `TextSystem`, relative
  to the line's origin, for one scale, origin fraction and atlas epoch.
- `TextPass::prepare`: per text area, the line's instances moved to the
  area's origin and clipped as `glyphon` clips them; areas equal to the
  last frame's at the same place reuse their bytes; only the changed
  byte ranges are written; a layer whose areas all equal the last
  frame's is skipped whole.
- An own pipeline and WGSL shader drawing one instanced quad per glyph,
  one vertex buffer for all layers, a draw range per layer.
- `glyphon` removed from the workspace; `wgpu`'s `wgsl` and
  `cosmic-text`'s `fontconfig` features, which `glyphon` turned on,
  turned on explicitly so nothing else changes.
- What is drawn stays the same: PNG goldens untouched.
- Change 165's bench-only models and their test removed; its seven
  cases kept as product benches.

Out of scope: shaping, the line cache's keys and eviction, quads and
images, subpixel (LCD) text, custom glyphs (Glyph draws none), the
two-pane half-line shift change 165 saw (its own change).

## Sources of truth

- `glyphon` 0.12.0 `src/text_render.rs` (`prepare_glyph`: placement,
  clip, `line_y` rounding, color choice), `src/text_atlas.rs` (atlas
  formats, growth keeping places), `src/shader.wgsl` (vertex layout,
  sRGB conversion in `ColorMode::Accurate`): the behaviour to match.
  The code is written anew in Glyph's style, not copied; if a part is
  copied, its MIT notice goes with it.
- `crates/glyph-render/src/text_draw.rs`, `text.rs` (line cache
  entries), `quad.rs` and `quad.wgsl` (pipeline and instance-buffer
  conventions, `to_ne_bytes` packing), `renderer.rs`.
- Change 165's numbers and `benches/research/text_prepare.rs`
  (`KeptModel`) for the copy, clip and diff.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Candidate | (d), an own text pass with kept instances | Change 165: the only candidate that cuts typing and scrolling (4–6× less text `prepare`); maintainer's choice |
| Kind | Core functionality, no experiment flag | A speed fix of the existing drawing; nothing to try or turn off |
| Where instances live | In the line cache `Entry`, beside its `Buffer`: a small list keyed by (scale, origin fraction in x and y quantized to `glyphon`'s 4 subpixel bins, atlas epoch), usually one item | Lines are cached already (change 109); a line drawn at integer origins, the common case, is computed once; a cached line leaving the cache drops its instances with it |
| Subpixel origins | Instances computed for the origin's subpixel bins, then moved by whole pixels | `CacheKey::new` bins by the fractional position; whole-pixel moves keep the bins, so the glyphs and their places equal `glyphon`'s |
| Atlas growth | Start at 256², double on a failed allocation, keeping places (copy into the larger texture), up to the device limit or a cap of 4096² for mask and 2048² for color (16 MiB each) | `glyphon` grows the same way; the cap bounds memory |
| Atlas full | Reset the texture's allocator, bump its epoch, rebuild the instances of the lines drawn this frame; if one frame's glyphs do not fit at the cap, `TextDrawError::AtlasFull` as today | An LRU needs per-glyph use marks every frame, which is the cost this change removes; a reset at the cap is rare (an editor's glyph set is small) and costs one frame of today's work |
| Unchanged areas | Per layer, the last frame's list of (line entry, generation, origin, clip, color) with its byte range; an area equal at the same index reuses its bytes; a layer equal throughout skips its copy | A blink or hover costs about 10 µs instead of 74 (165: (b) vs (d)) |
| Line identity | Cache entry key plus a generation bumped when the entry is reshaped | A line reshaped under the same key must not compare equal |
| Vertex writes | Changed byte ranges merged across gaps under 4 KiB, one `write_buffer` each; buffer grown by doubling | 165: a typed char writes from its line on (59 KB at 4K, about 15 µs on RADV); slots with spare room per line would save that but cost memory and code |
| Vertex format | `glyphon`'s instance less its unused depth: position, size, atlas position, color, content type, 24 bytes instead of 28 | Same math, smaller; the shader is ours |
| Color | Text colors as sRGB bytes, converted to linear in the shader for an sRGB target, as `glyphon`'s `ColorMode::Accurate` and the quad pipeline's `for_target` | Goldens unchanged |
| `TextDrawError` | Keep `AtlasFull` and `LinesOutOfRange`; drop `RemovedFromAtlas` and `ResolutionChanged` | They were `glyphon`'s render errors; the own pass cannot raise them |
| Dependencies | Remove `glyphon`; add `etagere` 0.3 (already in the tree through `glyphon`) to `[workspace.dependencies]` for `glyph-render`; turn on `wgpu`'s `wgsl` and `cosmic-text`'s `fontconfig` features explicitly | `etagere` is what `glyphon` packs with; best fit, no new crate in the tree. `lru` and `rustc-hash` (through `glyphon`) leave the tree unless something else pulls them |
| `wgpu` cadence | `risks.md`: a `wgpu` bump no longer waits for `glyphon`; the churn table gains the text pipeline's call sites | The pass is Glyph's own code |
| Change 165's models | Remove `benches/research/text_prepare.rs` and `tests/text_prepare.rs`; `text_prepare_4k` / `_1080p` time the product's text `prepare` and draw on the seven cases | As changes 109, 167 and 168 did with their models |
| Version | Next patch, untagged | Fix of a per-frame cost; dependency change inside it |

## Files created / modified

- `crates/glyph-render/src/glyph_atlas.rs` (new): textures, packer,
  growth, epoch, rasterizing through `SwashCache`.
- `crates/glyph-render/src/text.wgsl` (new): instanced glyph quads.
- `crates/glyph-render/src/text_draw.rs`: `TextPass` rewritten over
  the atlas and the kept instances; frame assembly, diff, writes, draw
  ranges per layer; `TextDrawError` trimmed.
- `crates/glyph-render/src/text.rs`: per-entry instances and
  generation; access for `TextPass`.
- `crates/glyph-render/src/renderer.rs`: `Renderer::trim` removed (the
  atlas no longer trims per frame), with its call sites in
  `crates/glyph` and the benches.
- `crates/glyph-render/Cargo.toml`, root `Cargo.toml`, `Cargo.lock`,
  `deny.toml` (if an exemption named `glyphon`'s tree).
- `crates/glyph-render/tests/png.rs` (sequence tests),
  `crates/glyph-render/tests/text.rs` as needed.
- `crates/glyph-bench/benches/typing.rs`, `benches/research/mod.rs`;
  `crates/glyph-bench/Cargo.toml` (no `glyphon`);
  `benches/research/text_prepare.rs`, `tests/text_prepare.rs` deleted.
- `docs/architecture/render.md` (stack, churn, drawing, numbers),
  `risks.md`, `workspace.md`, `testing.md`, `CHANGELOG.md`, root
  `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Before numbers and tests

Change 165's `text_prepare_*` and `full_4k` on RADV and lavapipe, two
runs, recorded here. The tests below written first; the sequence and
pressure tests run against today's `glyphon` pass to prove they pass
there.

## Phase B — Atlas

`glyph_atlas.rs` with its unit tests: allocate, grow keeping places,
reset at the cap with the epoch bumped, mask and color glyphs, empty
glyphs (spaces) skipped.

## Phase C — Instances and frame assembly

Per-entry instances with the generation; `TextPass::prepare` building
the frame from them, the per-area reuse, the layer skip and the merged
writes. Unit tests against a straight reimplementation of
`glyphon`'s placement for the same areas.

## Phase D — Pipeline and switch

`text.wgsl`, the pipeline, draw ranges per layer; `Renderer` on the new
pass; `glyphon` removed, features turned on; goldens pass unchanged.

## Phase E — Benches, docs, after numbers

165's models removed, benches pointed at the product; after numbers;
docs; `make ci`.

## Tests

- PNG goldens unchanged, tolerance 2 as today.
- New sequence tests (`tests/png.rs`): type, move, blink, scroll by one
  and three lines, open and close a popup, split panes, a scale
  change; every frame drawn by one long-lived pass equals the same
  frame drawn by a fresh pass.
- New atlas pressure test: a cap small enough that a few frames of
  distinct glyphs (four subpixel origins, as in 165's test) force
  resets; every frame equals a fresh pass's.
- New unit tests: atlas (Phase B); instance placement and clipping
  equal to `glyphon`'s math for integer and fractional origins, at
  scale 1, 1.5 and 2; per-area reuse and layer skip; merged ranges.
- Existing render, scene and UI tests unchanged.

## Definition of done

- 4K on RADV, text `prepare` (product): `type_char` at most 120 µs,
  `scroll_line` at most 150 µs, `blink` at most 20 µs, and no 165 case
  slower than today on RADV or lavapipe; `full_4k` sums lower by
  about 0.25 ms for typing and scrolling; numbers here and in
  render.md.
- PNG goldens untouched; all tests pass; `glyphon` gone from
  `Cargo.lock`; `cargo deny` passes; version (next patch) and a
  changelog entry under Fixed; `make ci` passes.

## Open risks to watch during implementation

- A pixel difference from `glyphon` (rounding of `line_y`, clip
  edges, sRGB conversion) fails goldens; the placement unit tests
  against `glyphon`'s math find it before the goldens do.
- A field the area comparison misses draws a stale frame; the
  sequence tests drawing with a fresh pass are the guard.
- Fractional origins (scale 1.5) multiply the instance lists per
  entry; bounded by the 16 bin pairs, measured with the scale test.
- Atlas reset storms with many distinct glyphs (CJK, emoji) near the
  cap; logged at `debug` with the epoch, and the cap raised if a real
  file hits it.
- Line cache entries grow by their instances (165: under 1 MiB at
  4K); measured in Phase E.

## Results

2026-11-22, `make bench ARGS="--bench typing -- text_prepare full_4k"`,
dev container (lavapipe) and the `gui` container with
`GLYPH_BENCH_GPU=hardware` (RADV, R7 240 Oland), two runs each, medians
of 50 frames. "Before" is change 165's "product" column (the same
renderer code, measured the same day; see Deviations).

Text-only `prepare` in µs, before (run 1 | run 2) → after (run 1 |
run 2):

| Case | RADV 4K | RADV 1080p | lavapipe 4K | lavapipe 1080p |
|---|---|---|---|---|
| `type_char` | 383 \| 415 → 86 \| 54 | 181 \| 183 → 23 \| 23 | 570 \| 547 → 87 \| 94 | 268 \| 281 → 25 \| 26 |
| `move_cursor` | 430 \| 452 → 29 \| 33 | 182 \| 187 → 18 \| 18 | 553 \| 551 → 59 \| 59 | 297 \| 290 → 24 \| 30 |
| `blink` | 386 \| 497 → 16 \| 16 | 195 \| 200 → 8 \| 9 | 546 \| 564 → 30 \| 30 | 276 \| 274 → 11 \| 13 |
| `scroll_line` | 455 \| 492 → 106 \| 94 | 256 \| 306 → 77 \| 87 | 564 \| 550 → 166 \| 166 | 415 \| 369 → 94 \| 107 |
| `wheel` | 497 \| 503 → 128 \| 125 | 256 \| 324 → 88 \| 99 | 618 \| 668 → 203 \| 210 | 425 \| 416 → 118 \| 115 |
| `two_panes` | 816 \| 1076 → 79 \| 99 | 408 \| 427 → 34 \| 34 | 1272 \| 1484 → 158 \| 148 | 725 \| 708 → 50 \| 54 |
| `picker` | 1270 \| 1592 → 73 \| 72 | 510 \| 532 → 32 \| 32 | 1780 \| 2101 → 143 \| 129 | 933 \| 832 → 48 \| 43 |

`full_4k` on RADV, `prepare` and sum in µs, before (change 165) →
after (run 1 | run 2):

| Case | `prepare` | Sum |
|---|---|---|
| `type_char` | 844 → 256 \| 368 | 3 019 → 2 228 \| 2 669 |
| `move_cursor` | 732 → 293 \| 268 | 2 822 → 2 407 \| 2 370 |
| `scroll_line` | 754 → 350 \| 358 | 3 024 → 2 601 \| 2 634 |

On lavapipe `full_4k` `prepare` is 240–334 µs; its sums (13.1–13.7 ms)
are fill bound.

- Every definition-of-done bound holds: `type_char` 54–86 µs (≤ 120),
  `scroll_line` 94–106 µs (≤ 150), `blink` 16 µs (≤ 20) at 4K on RADV;
  no case slower than before on either backend; `full_4k` sums lower
  by 0.35–0.79 ms for typing and 0.39–0.42 ms for scrolling.
- Text-only draws on RADV are 150–540 µs as before (165: 250–430);
  runs differ by up to 2× on RADV draws (clock states), so no draw
  change is claimed.
- Instances kept per line: 28 bytes per glyph for each kept variant;
  the 4K typing screen's 3 484 glyphs are about 95 KiB per variant,
  and with the cache holding up to three screens of lines and usually
  one variant per line, under 1 MiB.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A: before numbers measured again, two runs | Change 165's "product" column taken as "before" | Same renderer code (only plan 166 landed after 165), measured the same day with the same bench |
| Variants keyed by the origin's fraction quantized to `glyphon`'s 4 subpixel bins, bounded by 16 bin pairs | Keyed by the exact fraction left after splitting the origin towards zero; at most 4 variants per line, the most recently used kept | Bins of the origin alone do not decide a glyph's bin (its own fraction adds), so only the exact fraction places glyphs as `glyphon` did; splitting towards zero matches `glyphon`'s truncation of `y` and the sign rule of subpixel bins for negative origins. Four variants cover a scale change and back |
| Atlas epoch per atlas | Epochs drawn from one counter for all atlases | Two renderers over one `TextSystem` (the sequence tests, the bench check) must not take each other's kept instances |
| A layer whose areas all equal the last frame's skips its copy | Layers equal at the same place from the first layer on are left in place (no copy, no write); any later layer copies its equal areas one by one | A first version copying whole equal layers made `blink` 31 µs at 4K on RADV, over its 20 µs bound; leaving the unchanged prefix in place brought it to 16 µs, and one path for the rest kept `assemble` short |
| — | `Renderer::render` keeps its `Result`, though nothing in it fails now; `TextPass::render` returns nothing | Keeps every caller unchanged; dropping it is a separate API change |
| — | The fragment shader reads texels with `textureLoad`, no sampler | Equal to `glyphon`'s nearest sampling at pixel centres, one binding less |
| Colors converted to linear in the shader "as `glyphon`'s `ColorMode::Accurate`" | Converted on an sRGB target only | `glyphon` converted on every target, drawing text too dark on a non-sRGB surface; quads already follow the target. Glyph picks an sRGB surface whenever one is offered, so nothing changes there |
| Atlas pressure test in `tests/png.rs` | A unit test in `text_draw.rs`; atlas tests in `glyph_atlas.rs` | A small atlas cap is crate-private |
| Line cache entry growth measured in Phase E | Computed from the instance size and the glyph counts the bench prints | The bench has no access to crate-private sizes; the bound is far under the 1 MiB of the risk |

## Status

Done on 2026-11-22. Glyph draws text with its own pass; `glyphon`,
`lru` left the tree, `etagere` is a direct dependency. PNG references
are unchanged, the sequence tests also matched `glyphon`'s own frames
before the switch, and every bound of the definition of done holds.

| Deferred | Why | Where it would go |
|---|---|---|
| Per-line slots with spare room in the vertex buffer | Merged ranges cost little: a typed char is 54–86 µs of text `prepare` at 4K on RADV | A follow-up if a profile shows the write |
| The two-pane half-line shift seen in change 165 | Not a text-pass issue | Its own change |
| `Renderer::render` returning `()` | No error is left, but changing it touches every caller | A follow-up API change |
