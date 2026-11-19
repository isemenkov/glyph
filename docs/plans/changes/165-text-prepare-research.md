# Change 165 Implementation Plan — Research: text `prepare` per frame

The profiling pass of 2026-11-19 (see change
[162](162-screen-rows-once.md#measurements-that-motivate-it)) found
`Renderer::prepare` of the 4K typing frame at 815 µs on RADV (R7 240,
Oland), of which the text layers are about 530 µs
(`prepare_split_4k type_char`: text 537 µs, quads 127 µs). `perf` of
`full_4k type_char`: `glyphon`'s `prepare` 14.5 % of user cycles
inclusive, of it `LruCache::get` on the glyph cache 6.5 % self,
`HashSet::insert` into `glyphs_in_use` 2.7 %, `LayoutGlyph::physical`
2.5 %. Since change [109](109-kept-line-buffers.md) nothing is moved
any more; what is left is `glyphon` itself.

`glyphon` 0.12's `TextRenderer::prepare` clears its glyph list and,
for every glyph of every text area, computes its physical position,
looks it up in the atlas LRU (moving it to the front), marks it in use,
and pushes one instance; then it writes the whole vertex buffer. It
keeps nothing between frames, though a cursor move, a blink or a
hover changes no text, and a typed char changes one line. `render`
draws the last prepared instances, so a layer whose text is unchanged
could skip `prepare`.

This change measures the candidates with benches and ends with one
recommendation for the maintainer to approve; the fix is change
[166](166-text-prepare-kept.md) or, if a different candidate wins,
that plan is rewritten before approval.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#drawing),
[render.md](../../architecture/render.md#wgpu-and-glyphon-churn),
[workspace.md](../../architecture/workspace.md), changes
[105](105-prepare-fixed-cost.md), [109](109-kept-line-buffers.md).

## Scope recap

In scope, benches in `glyph-bench` (`typing`, `frames`) and the
analysis:

- Cases, 4K and 1080p, RADV and lavapipe: typed char, cursor move,
  blink (nothing but the cursor changes), one-line scroll, wheel
  scroll by 3 lines, two panes with a char typed in one, the picker
  open over a pane with a char typed in its query.
- What changes between consecutive frames in each case: text areas
  (line, origin, clip, color, scale) equal, moved, or changed, counted
  per layer.
- Candidates:
  - (a) as now;
  - (b) skip a layer's `prepare` when its text areas equal the last
    frame's (same shaped lines by cache entry and generation, same
    origins, clips, default colors, scale, viewport size), keep the
    renderer's instances; trim the atlas only after frames that
    prepared, so glyphs drawn from kept instances are never evicted;
  - (c) (b) with finer renderers: one `TextRenderer` per pane and per
    chrome component (tab bar, status bar, minibuffer, docks, popups,
    picker) instead of per layer, so a typed char re-prepares one pane;
  - (d) an own text pass in `glyph-render` replacing `TextRenderer`
    (own atlas with `etagere` and an LRU, or `glyphon`'s atlas if its
    API allows): each shaped line keeps its glyph instances relative to
    its origin with the atlas generation, a frame copies the visible
    lines' instances and writes only changed ranges of the vertex
    buffer;
  - (e) a change in `glyphon` itself (upstream pull request, or a
    fork until it lands): a `prepare` that keeps instances per area
    keyed by the caller; cost in the churn policy of
    [render.md](../../architecture/render.md#wgpu-and-glyphon-churn).
- Measured per candidate: `prepare` CPU, draw, memory, lines of code
  (written and removed), and for (d) and (e) what the `wgpu` upgrade
  path costs.

Out of scope: any product code change; shaping (`Compositor::shape`);
code block quads (change [164](164-code-block-fill-research.md)).

## Sources of truth

- `glyphon` 0.12.0 `src/text_render.rs` (`prepare_with_depth_and_custom`,
  `prepare_glyph`), `src/text_atlas.rs` (`trim`, `glyphs_in_use`,
  `glyph_cache`).
- `crates/glyph-render/src/text_draw.rs` (`TextPass`, one renderer per
  layer, `trim`), `text.rs` (line cache entries), `renderer.rs`.
- Bench output and `perf` reports of 2026-11-19.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before a fix | Benches and one recommendation, as changes 098 and 105 | Candidates range from a few dozen lines (b) to replacing a dependency (d); only numbers per case decide |
| Order against 162–164 | Measured after change 162 lands, numbers before it recorded too | 162 changes the frame's CPU split; the research should see the frame the fix will meet |
| Where bench-only models live | `benches/research/text_prepare.rs` | Same pattern as 098 and 105 |
| Version | Next patch, untagged | Bench code only |

## Files created / modified

- `crates/glyph-bench/benches/typing.rs` (new cases: blink, wheel,
  two panes, picker), `benches/research/text_prepare.rs` (new).
- This plan (numbers and recommendation),
  `docs/architecture/testing.md` (bench list), `CHANGELOG.md`, root
  `Cargo.toml` version, `docs/roadmap.md` row.

## Phases

1. Cases and per-frame change counts with (a).
2. (b) and (c) as bench-only wrappers over `TextPass`, each image
   compared with (a).
3. (d) as a model: instances per line kept and copied, without an own
   atlas (timing of the copy and partial writes only), to bound its
   gain before anyone writes it.
4. (e): read upstream issues and pull requests for kept instances;
   cost of a fork against the churn table.
5. Numbers on RADV and lavapipe, two runs; recommendation here;
   `make ci`.

## Tests

- Each candidate's image equals (a)'s within tolerance 2 per channel,
  over a sequence of frames (so a skipped `prepare` that should not be
  skipped shows as a wrong frame).
- A model of (b) under atlas pressure (many distinct glyphs) draws no
  evicted glyph.

## Definition of done

- Numbers for every case and candidate; one recommendation, asked,
  with the expected `full_4k` sums after changes 162–164; version
  (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- Equality of text areas must include everything `glyphon` reads
  (scale, viewport, bounds, default color, the buffer's contents);
  a missed field draws a stale frame. The image comparison over frame
  sequences catches it.
- Atlas growth: `glyphon` grows the atlas and recreates bind groups;
  kept instances must be dropped when it does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | | |

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| — | | |
