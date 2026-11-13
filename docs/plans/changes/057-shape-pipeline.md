# Change 057 Implementation Plan — Shape pipeline (S43)

Give `glyph-render` anti-aliased vector shapes next to its rectangles
and images: line segments with round caps, cubic curves, circles
(filled or rings) and rounded boxes, drawn by one new WGSL pipeline
from signed distance fields. The commit graph of the git log (change
[059](059-git-log-view.md)) is the first user: lanes, the curves of
forks and merges, commit dots, ref badges and the arrows of cut lines.
Nothing draws shapes yet in this change except the tests.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#renderer),
[055](055-phase-5-git.md).

## Scope recap

In scope:

- **Scene**: `Shape` enum in `scene.rs`, logical pixels, straight
  sRGB color like `Quad`:
  - `Segment { from, to, width, color }`: a line with round caps;
  - `Curve { from, c1, c2, to, width, color }`: a cubic Bézier;
  - `Circle { center, radius, ring: Option<f32>, color }`: filled, or
    a ring of that stroke width;
  - `RoundBox { rect, radius, color }`.
  
  `Layer` gains `shapes: Vec<Shape>`, drawn after `under` quads and
  images and before text, so text lies over badges and lines.
- **Pipeline** (`shape.rs`, `shape.wgsl`): one instance per shape (kind,
  points, width, radius, premultiplied color), a quad covering the
  shape's bounds plus 1 px from `vertex_index`; the fragment shader
  computes the signed distance (segment and capsule, circle and ring,
  rounded box exact; cubic by splitting it on the CPU into quadratic
  pieces and using the exact quadratic Bézier distance), and coverage
  is `clamp(0.5 - d, 0, 1)` in physical pixels, so edges are 1 px soft
  at any scale. Premultiplied blending, viewport uniform, one instance
  buffer per frame grown by doubling, one draw per non-empty layer
  group, as quads.
- **Scale**: points are multiplied by the scale and not rounded
  (rounding would bend curves); widths under half a physical pixel are
  raised to it so thin lines never vanish.
- **Clip**: none, as images; the UI keeps shapes inside its area.
- **Docs**: `render.md` (scene, pipeline, order in a layer),
  `testing.md` if the PNG list is kept there, `CHANGELOG.md`.

Out of scope:

- Dashes, gradients, shadows, arbitrary paths, text along paths.
- Using shapes for existing UI (rounded popups, scrollbar thumb):
  later changes if wanted.
- The graph itself (058, 059).

## Sources of truth

- Inigo Quilez, 2D distance functions (segment, circle, ring, rounded
  box, quadratic Bézier).
- `crates/glyph-render/src/quad.rs`, `quad.wgsl`, `image.rs`: buffer
  growth, blending, viewport uniform, layer order, which this copies.
- `crates/glyph-render/tests/png.rs`: the PNG reference tests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Technique | Signed distance fields in one shader | No new dependency; crisp at any scale; instancing like quads; `lyon` (tessellation) is a new crate and needs MSAA for smooth edges, `tiny-skia` (CPU raster) is a new crate and re-uploads on every scroll |
| Cubic curves | Split into quadratics on the CPU (2 per cubic, more if the error over 0.25 physical px), exact quadratic distance in the shader | The exact cubic distance needs a root solve per pixel; the graph's S-curves are smooth, so two quadratics are visually the same |
| Order in a layer | under quads, images, shapes, text, over quads | Badges and lanes lie under text; selection and cursor quads (over) stay on top |
| Experiment | None | No user-visible behaviour; only the experiment `git_log` (059) draws shapes. If that experiment is removed and nothing else uses shapes, its removal plan removes this pipeline too |
| Version bump | Patch, next free (`0.3.9` after 056), untagged | New internal capability, nothing changes for users |

## Files created / modified

Created:

- `crates/glyph-render/src/shape.rs`, `src/shape.wgsl`
- PNG references in `crates/glyph-render/tests/png/` for shapes
- `docs/plans/changes/057-shape-pipeline.md` (this file)

Modified:

- `crates/glyph-render/src/scene.rs` (`Shape`, `Layer::shapes`),
  `renderer.rs` (prepare and draw), `lib.rs`
- `crates/glyph-render/tests/png.rs`
- `crates/glyph-bench` (shape bench)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/render.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Scene and CPU side

1. `Shape`, `Layer::shapes`; every existing `Layer` literal gains
   `shapes: Vec::new()` (or `..Default::default()`).
2. Instance encoding; cubic split with its error bound; bounds per
   shape.

## Phase B — Pipeline

1. `shape.wgsl` with the four distance functions and coverage.
2. `shape.rs`: buffer, pipeline, draw per layer in the order above.

## Phase C — Tests, bench, docs

1. PNG references, bench, `render.md`, changelog, version, roadmap,
   plan status.

## Tests

- Unit: instance encoding; cubic split stays within 0.25 physical px of
  the cubic (property test over random control points); bounds contain
  every point of the shape plus the stroke.
- PNG references on lavapipe at scale 1 and 2: a segment at 0°, 30°,
  90°, a fork S-curve, filled circle, ring, rounded box with text over
  it, a 1 px line at scale 1.25; compared as the existing PNG tests
  are.
- Bench: 10 000 shapes prepared and drawn at 4K; result recorded in
  `render.md`.
- `make ci`.

## Definition of done

- Shapes draw with soft 1 px edges at scales 1, 1.25, 2; order in the
  layer as decided; existing scenes unchanged (their PNGs still pass).
- Version `0.3.9`, `CHANGELOG.md` `## [0.3.9] - <date> (untagged)`
  under **Added**: the renderer draws anti-aliased lines, curves,
  circles and rounded boxes (used by the upcoming git log graph).
- `render.md` updated, roadmap row and plan status filled, `make ci`
  passes.

## Open risks to watch during implementation

- lavapipe and a real GPU may differ by a little at edges; the PNG
  comparison's tolerance may need a per-test value.
- Overlapping shapes of one color (lane meeting a dot) blend twice at
  their soft edges; the graph draws dots after lines, so a dot covers
  the joint.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.9` | `0.4.11` | Changes up to 0.4.10 landed after this plan was written; the next patch, as in 056 |
| — | `proptest` added to `glyph-render`'s dev-dependencies | The property tests need it; already a workspace dependency, no new crate |
| Exact quadratic Bézier distance | The closed form, then two Newton steps on each root, and the nearer end | The closed form loses precision on curves close to straight; nearly straight quadratics (`\|start − 2 control + end\|²` under 1e-6) use the segment distance |
| — | Cubic pieces capped at 64; a ring's stroke is centered on its radius; a box radius is clamped to half the shorter side; non-finite values, a disc of no radius and a box of no area are dropped | Choices the plan left open; 64 pieces keep 0.25 px for any curve a screen can hold |
| Bench result recorded | RADV and lavapipe recorded in `render.md` | — |

## Status

Planned 2026-11-07. Implemented 2026-11-13: `Shape`, `Layer::shapes`,
the SDF pipeline drawn between images and text, unit, property and PNG
tests, the `shapes_4k` bench (RADV 3.7 ms for 10 000 shapes at 4K);
`make ci` passes (1937 tests). Version 0.4.11, untagged.

| Deferred | Why | Where it would go |
|---|---|---|
| Rounded popups, scrollbar thumb on shapes | Not asked for | Later UI change if wanted |
| Dashes, gradients, shadows | Not needed by the graph | Later change if needed |
