# Change 164 Implementation Plan — Research: GPU cost of code block boxes

The profiling pass of 2026-11-19 (see change
[162](162-screen-rows-once.md#measurements-that-motivate-it)) found the
GPU draw of the 4K typing frame on RADV (R7 240, Oland) at 2.36 ms,
against 330 µs after change [109](109-kept-line-buffers.md). Code
blocks (change [132](132-code-blocks.md)) added about 1.1 ms, change
[142](142-code-block-width.md) won most of it back (draw 644 µs), and
full-width rounded boxes with gaps (changes
[146](146-code-block-style.md)/[147](147-code-block-vertical-padding.md),
156df45) brought it to 2.04 ms; corner pieces (change
[152](152-code-block-corners.md)) to 2.35 ms. The frame now holds about
760 quads, and `prepare`'s quad layer costs 127 µs CPU.

The boxes' spans are disjoint (one fill per pixel), but they cover the
whole text area with translucent tints (`#a8adb8` at 4–22 %) through
the premultiplied blend pipeline, which on a bandwidth-starved GPU
reads and writes every covered pixel of a 4K target. Which remedy is
best is a measurement: this change benches candidates on RADV and
lavapipe and ends with one recommendation; the fix is its own change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#profiling), changes
[142](142-code-block-width.md), [146](146-code-block-style.md),
[152](152-code-block-corners.md).

## Scope recap

In scope, offscreen 4K and 1080p frames through `Renderer` in
`glyph-bench`, draw timed apart:

- The typing scene with code blocks off, on as now, and the code
  block quads alone, to split fill, corners and quad count.
- Candidates:
  - (a) as now;
  - (b) tints composited on the CPU over the editor background into
    opaque colors, drawn by an opaque quad pipeline (no blend), where
    nothing else lies under them;
  - (c) as (b), and the background clear skipped under the boxes'
    area (or the boxes merged into the clear);
  - (d) fewer, taller quads: one per box span merged over rows, the
    gap slices as their own;
  - (e) corner pieces as one shape instance per corner instead of
    pieces per slice;
  - (f) a cap on the boxes' right edge as in change 142, measured only
    to know the price of full width; it changes the design of change
    146, so it is a recommendation only if the maintainer wants it.
- Measured: draw, `prepare` and quad count per candidate; pixels equal
  to (a) within the PNG tests' tolerance.

Out of scope: the fix; CPU code block costs (change 163); text
`prepare`.

## Sources of truth

- `crates/glyph-render/src/quad.rs`, `quad.wgsl`, `shape.rs`,
  `shape.wgsl`, `gpu.rs` (clear, pass), `renderer.rs`.
- `crates/glyph-ui/src/code_block.rs`, `rounded.rs`.
- Change 025's damage research and change 142 for the fill numbers
  of RADV and lavapipe.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before a fix | Benches and one recommendation | The remedies differ in what they assume about the layers under the boxes (selection, diff, cursor line backgrounds) and in shader work; only RADV numbers decide |
| Target hardware | RADV in `make gui-shell` with `GLYPH_BENCH_GPU=hardware`, lavapipe for reference | The budgets of `make bench-check` are for RADV |
| Version | Next patch, untagged | Bench code only |

## Files created / modified

- `crates/glyph-bench/benches/typing.rs` (`blocks_4k` cases) and
  `benches/research/fill.rs` (bench-only pipelines).
- This plan (numbers and recommendation), `docs/architecture/testing.md`
  (bench list), `CHANGELOG.md`, root `Cargo.toml` version,
  `docs/roadmap.md` row.

## Phases

1. Split today's draw: blocks off, on, alone; quad count.
2. Bench-only (b)–(e), each image compared with (a).
3. Numbers on RADV and lavapipe, two runs; recommendation here.
4. `make ci`.

## Tests

- Each candidate's image equals (a)'s within tolerance 2 per channel
  (as the damage prototype of change 025 checks).

## Definition of done

- Numbers for every candidate; one recommendation, asked, with the
  expected `full_4k type_char` sum against the 2.5 ms budget after
  changes 162 and 163; version (next patch) and changelog line;
  `make ci` passes.

## Open risks to watch during implementation

- Opaque tints are wrong wherever something is drawn under the boxes
  or the theme's background is not uniform; the scene order must be
  checked, not assumed.
- Oland timings vary with clocks; two runs and ranges, as before.

## Results

`typing` bench, `blocks_4k` and `blocks_1080p`, the `type_char`
scene kept still (no key per iteration), draw timed from encode to
`poll(Wait)`, medians over 50 iterations. RADV: R7 240 (Oland) in
`make gui-shell` with `GLYPH_BENCH_GPU=hardware`; lavapipe: the dev
image. Candidates draw through two `Renderer`s (the scene before the
tints, and after) with bench copies of `quad.wgsl` for the tints;
(a) through that path matches the product (`on`), so the harness adds
nothing. Every candidate's image but those with (f) equals the product's within
2 per channel.

The 4K scene holds 779 quads, 746 of them tints (1080p: 255, 231).
Every tint lies over the background and plain quads only (current
line, row backgrounds): (b) composites all of them, none stays
blended.

### Draw, RADV

| Case | Tint quads | 4K run 1 / 2 | 1080p run 1 / 2 |
|---|---|---|---|
| `off`: code blocks off | — | 357 / 393 µs | 228 / 263 µs |
| `on`: as now | 746 | 2403 / 2418 µs | 697 / 759 µs |
| `without`: on, tints left out | 0 | 413 / 332 µs | 234 / 262 µs |
| `alone`: the tints alone | 746 | 2159 / 2164 µs | 584 / 610 µs |
| `plain`: alone, corners square | 746 | 2213 / 2188 µs | 603 / 561 µs |
| (a) as now, through the harness | 746 | 2372 / 2364 µs | 750 / 726 µs |
| (b) opaque, composited on the CPU | 746 | 1827 / 1812 µs | 596 / 646 µs |
| (c) (b), clear skipped under them | 746 + 22 background | 2266 / 2187 µs | 707 / 742 µs |
| (d) merged over rows | 256 | 1953 / 2014 µs | 622 / 623 µs |
| (e) one quad per corner | 668 | 2365 / 2374 µs | 727 / 718 µs |
| (f) capped at 102 cells | 440 | 920 / 923 µs | 500 / 501 µs |
| (b) + (d) + (e) | 194 | 1675 / 1601 µs | 543 / 561 µs |
| (c) + (d) + (e) | 194 + 22 | 2117 / 2069 µs | 708 / 721 µs |
| (f) + (b) + (d) + (e) | 134 | 709 / 658 µs | — |

The last row is from two later runs, in which `on` drew 2339 /
2367 µs, `off` 337 / 412 µs and (b) + (d) + (e) 1653 / 1648 µs.

### Draw, lavapipe

| Case | 4K run 1 / 2 | 1080p run 1 / 2 |
|---|---|---|
| `off` | 5.80 / 5.75 ms | 2.55 / 2.57 ms |
| `on` | 16.61 / 17.43 ms | 4.88 / 5.01 ms |
| `without` | 5.45 / 5.43 ms | 2.38 / 2.42 ms |
| `alone` | 13.07 / 13.06 ms | 3.11 / 2.86 ms |
| `plain` | 13.06 / 13.10 ms | 3.07 / 3.14 ms |
| (a) | 17.63 / 17.36 ms | 4.97 / 4.58 ms |
| (b) | 14.88 / 15.11 ms | 4.67 / 4.30 ms |
| (c) | 16.39 / 15.45 ms | 5.45 / 5.21 ms |
| (d) | 15.06 / 14.68 ms | 4.61 / 4.48 ms |
| (e) | 16.81 / 16.54 ms | 5.08 / 5.04 ms |
| (f) | 8.26 / 8.10 ms | 3.80 / 3.75 ms |
| (b) + (d) + (e) | 12.47 / 12.55 ms | 4.20 / 4.11 ms |
| (c) + (d) + (e) | 13.53 / 13.28 ms | 4.92 / 4.80 ms |
| (f) + (b) + (d) + (e) | — / 7.49 ms | — / 3.35 ms |

### `prepare` and the bench transforms

- `prepare` of the 4K scene on RADV: `on` 764–988 µs, `off`
  434–493 µs, `without` 503–519 µs over four runs; the quads alone
  151 µs (`prepare_split_4k`, 779 quads). Fewer quads cut the quad
  part in proportion: about 40 µs at 194, 27 µs at 134. On lavapipe
  `on` is 80 µs over `without` at 4K; the larger RADV gap is not
  explained here and is in the noise of these runs.
- The bench transforms (composite, merge, complement) take 100–950 µs
  at 4K; they test every tint against every quad drawn before it and
  are no estimate of product code, which knows what lies under each
  row when it builds the spans.

### What the numbers say

- The tints cost the 4K draw about 2.0 ms on RADV (`on` against
  `without`), and drawn alone nearly as much: it is fill, not the
  scene around them.
- Corners cost nothing (`plain` against `alone`), so (e) gains
  nothing.
- Blending is about a quarter of it: (b) takes 0.6 ms off at 4K.
- Quad count matters too: (d) takes 0.4 ms off with a third of the
  quads; (b) + (d) + (e) 0.75 ms.
- Skipping the clear makes it worse: GCN clears by metadata, and
  background quads cost more than that clear, so (c) is out.
- Full width has a floor: the best full-width draw, 1.6–1.7 ms, is
  one write of most of the 4K target. Only covering less (f) goes
  under 1 ms; with (b) and (d) on top, 0.66–0.71 ms.

### Expected `full_4k type_char` sum

HEAD (0.11.3, change 162 in) on RADV, two runs: key 200 / 188 µs,
frame 814 / 824 µs, `prepare` 904 / 1000 µs, draw 2360 / 2445 µs,
sum 4280 / 4458 µs. With change 163's key back to about 26 µs, the
sum is about 4.2 ms against the 2.5 ms budget. Draw and quad
`prepare` deltas from the tables above (the stacks were measured with
(e), which adds nothing), nothing else changed:

| Fix | Draw | Sum |
|---|---|---|
| none | 2.40 ms | about 4.2 ms |
| (b) + (d) | 1.64 ms | about 3.3 ms |
| (f) | 0.92 ms | about 2.65 ms |
| (f) + (b) + (d) | 0.68 ms | about 2.4 ms |
| code blocks off | 0.37 ms | about 1.7 ms |

Text `prepare` (changes 165 / 166) is the other large part: what
they win comes off every row alike.

### Recommendation

The fix draws the tints opaque, composited over what lies under them
when they are built (the background, the current line, row
backgrounds), as their own unblended quad group, and merges each
span over the rows it keeps (b) + (d); a tint over anything not one
color (an image, a shape, a corner quad) stays blended. It keeps
change 146's design and takes about 0.75 ms off the 4K draw on
RADV, but leaves the typing sum about 0.8 ms over budget. Only a
cap on the right edge as in change 142 (f) brings it under (about
2.4 ms with (b) + (d)), and that changes change 146's full-width
boxes, so it is the maintainer's call. Rejected: (c) slower than
(b); (e) no gain.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `blocks_4k` cases | `blocks_4k` and `blocks_1080p`, both sizes in scope; plus `without` (on, tints left out) and `plain` (corners square) to split fill from the scene and from corners | The plan's split names fill, corners and quad count |
| (d): gap slices as their own quads | Every plain tint merged with the one below it when both look the same, gaps included | The bench merges after the fact, so this is (d)'s upper bound |
| (e): a shape instance per corner | One quad instance per corner: its pieces joined | The quad shader already draws the arc from the whole square; a shape adds nothing but another pipeline |
| (c): clear skipped or merged into it | Clear replaced by background quads where no opaque tint lies, the target loaded | One variant; both forms write the same pixels |
| Candidates alone | Also the stacks (b) + (d) + (e), (c) + (d) + (e) and (f) + (b) + (d) + (e) | The fix takes several; the stack is what it would draw |
| (f) as change 142 | Tints cut 102 cells right of the leftmost tint, one edge for every depth | Prices the fill, not the exact edge |

## Status

Done: numbers and recommendation above. Asked for the best option,
full width is kept; the fix is change [167](167-code-block-opaque-fill.md).

| Deferred | Why | Where it would go |
|---|---|---|
| The fix: opaque composited tints merged over rows | A product change | Change [167](167-code-block-opaque-fill.md) |
| Why `prepare` grows more with the tints on RADV than on lavapipe | Out of scope, inside the noise of these runs | Change 165 (text `prepare`) or its own research |
