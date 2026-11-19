# Change 167 Implementation Plan — Code block boxes drawn opaque

Change [164](164-code-block-fill-research.md) measured the full-width
code block tints at about 2.0 ms of the 4K typing draw on RADV
(R7 240, Oland), nearly all of it fill, and recommended drawing them
opaque, composited over what lies under them, with each span merged
over the rows it keeps: (b) + (d), 2.40 → 1.64 ms at 4K, the same
pixels. The maintainer asked for the best option: this change keeps
change [146](146-code-block-style.md)'s full-width boxes (the cap of
(f) would change that design) and takes the fill cost down as far as
full width allows, including the one form of (c) change 164 left
unmeasured: the clear set to the color most of the target is drawn
in, so those pixels cost no write at all.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md), changes
[146](146-code-block-style.md), [152](152-code-block-corners.md),
[164](164-code-block-fill-research.md).

## Scope recap

In scope:

- **Base quads** (`glyph-render`): a layer may carry a base: an
  opaque color and translucent quads meant to be blended in order over
  it. `prepare` flattens them on the CPU into disjoint opaque quads
  (cut at every edge, composited in the target's blend space, pieces
  of one look joined across and down) and draws them first in the
  layer, through a second quad pipeline without blending. Corner quads
  keep their arc: color and outside are both composited over the
  stack beneath them.
- **Pane** (`glyph-ui`, `pane.rs`): row backgrounds, their marks, the
  current line and the code block tints go into the pane layer's base
  over the theme background, in today's order; everything drawn after
  the tints today (cursor block rule, inline changes, conflicts,
  search hits, selections) stays in `under`.
- **Clear to the main color** (phase D, kept only if it pays): the
  renderer reports the base color covering the most pixels; the frame
  clears to it and leaves those pieces out.

Out of scope: the right-edge cap (f) (a design change to 146, not
taken); code block CPU costs (change 163); text `prepare` (changes
165 / 166); the typing budgets.

## Sources of truth

- Change 164's bench pipelines and transforms,
  `crates/glyph-bench/benches/research/fill.rs` (`flatten`, `merged`,
  `complement`), and its numbers.
- `crates/glyph-render/src/quad.rs`, `quad.wgsl`, `renderer.rs`,
  `scene.rs`, `gpu.rs`, `surface.rs` (the clear).
- `crates/glyph-ui/src/pane.rs` (`render_in`, `backgrounds`,
  `code_blocks`), `code_block.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Width | Full width kept | The design of change 146; the cap is the maintainer's call and was not asked for |
| Where compositing happens | In `glyph-render`, from a `Layer::base` of translucent quads over an opaque color | Only the renderer knows whether the target blends in linear (sRGB format) or stored values; the UI keeps building quads as now and states what lies under them |
| Base API | `Layer::base: Base { color: Rgba, quads: Vec<Quad> }`, drawn before `under`; `color` opaque; the quads cover nothing drawn by earlier layers | A pane's area lies on the theme background, under no other layer; the color is explicit so a component on another surface states its own |
| What goes into the pane's base | Row backgrounds and marks, current line, tints: all plain quads drawn before the tints today | Keeps today's blend order exactly, so pixels stay equal; what comes after the tints keeps blending over them |
| Flatten | Sweep over y bands at every quad edge, per band the x cuts of the quads crossing it, each cell composited bottom up over `color`; equal neighbors joined across, then down | Change 164's transform tested every tint against every quad (up to 950 µs); a sweep is n log n. Joining down is (d); corner pieces of one corner join too, (e) for free |
| Unblended pipeline | Second `RenderPipeline` in `QuadPass` with `blend: None`, same shader and instance layout | No shader work added; the draw writes without reading |
| Clear to the main color | Phase D, kept if 4K `full_4k type_char` draw on RADV drops by 0.2 ms or more over two runs, otherwise dropped and recorded | GCN clears by metadata, so pixels in the clear color cost nothing; change 164 did not measure this form of (c) |
| Bench | `blocks_*` and `benches/research/fill.rs` removed once the product draws this way; `full_*` and `split_4k` measure it | As change 109 removed its model; 164's numbers stay in its plan |
| Version | Next patch, untagged | A fix with no visible change |

## Files created / modified

- `crates/glyph-render/src/scene.rs` (`Base`, `Layer::base`),
  `quad.rs` (flatten, the opaque pipeline, base groups),
  `renderer.rs` (base drawn first per layer; main color in phase D),
  `gpu.rs` / `surface.rs` (clear color in phase D), `lib.rs`.
- `crates/glyph-ui/src/pane.rs` (base filled), tests of pane and
  code blocks that read `layer.under`.
- `crates/glyph-render/tests/offscreen.rs` (base against the same
  quads blended).
- `crates/glyph-bench/benches/typing.rs`, `benches/research/mod.rs`,
  `benches/research/fill.rs` (removed).
- `docs/architecture/render.md` (base quads, numbers),
  `docs/architecture/testing.md` (bench list), `CHANGELOG.md`, root
  `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Base quads in the renderer

1. `Base` and `Layer::base`; `Layer::default` has none.
2. `quad::flatten(base, scale, srgb) -> Vec<instance>`: physical
   edges, the sweep, composite, joins.
3. `QuadPass`: base instances per layer in their own ranges, drawn
   by the unblended pipeline; `Renderer::render` draws a layer's base
   before its `under`.

## Phase B — The pane fills its base

`render_in` pushes row backgrounds, marks, current line and tints to
`layer.base` with the theme background as its color; the gutter and
everything after the tints unchanged.

## Phase C — Measure

`full_4k` and `full_1080p` (all cases), `split_4k type_char` on RADV
(two runs) and lavapipe; numbers into `render.md` and this plan.

## Phase D — Clear to the main color

`Renderer` reports the base color covering the most pixels when it
covers more than the scene background would show; `Gpu::draw` and the
window surface clear to it and the pieces of that color are left out.
Measured as in phase C; kept or dropped by the rule in Decisions.

## Phase E — Bench cleanup and `make ci`

## Tests

- `quad.rs` unit tests: flatten of nested, touching and crossing
  quads; corner pieces keep their square; joins across and down.
- `proptest`: random quads over a color flatten into disjoint quads
  whose union is the quads' union, and whose color at sampled pixels
  equals blending the quads in order (in linear and stored space).
- Offscreen PNG test: a scene with a base equals the same quads in
  `under` within tolerance 2 per channel, sRGB and non-sRGB targets,
  with corners.
- `pane.rs` tests: the base holds backgrounds, current line and tints
  in order; existing code block and pane image tests pass unchanged
  or within tolerance 2.
- Phase D: a scene cleared to its main color equals the plain draw
  within tolerance 2.

## Definition of done

- Panes draw backgrounds, current line and tints as opaque base
  quads; images equal to before within tolerance 2.
- 4K `full_4k type_char` draw on RADV at or below 1.7 ms (change
  164's (b) + (d): 1.60–1.67 ms), lower with phase D if kept; numbers
  for every `full_*` case in this plan and `render.md`.
- Version (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- Something drawn under the tints that is not a plain quad in the
  pane's layer, or a pane on a surface other than the theme
  background: the base would be wrong there. The scene order must be
  checked, not assumed; such a component keeps blending.
- Flatten cost in `prepare`: the sweep must stay well under the
  quad `prepare` it replaces (151 µs at 4K) or it eats the win.
- 8-bit rounding of composited colors: equal within tolerance 2, not
  bit-exact.
- The budget: change 164 expects about 3.3 ms for `full_4k
  type_char` with this fix and change 163, still over 2.5 ms;
  changes 165 / 166 and phase D are what is left at full width.

## Results

`typing` bench, release, medians over 50 iterations, 2026-11-19.
RADV: R7 240 (Oland) in the `gui` container with
`GLYPH_BENCH_GPU=hardware`; lavapipe: the dev image. Before: 0.11.5
(HEAD); after: this change. "Resolved": `GLYPH_BENCH_RESOLVE=1`, one
pixel copied out of the target after each draw, so RADV resolves its
fast clear as a presented frame does; before and after alternated in
one sitting.

| `full_*` draw, RADV | Before | After run 1 / 2 | Before resolved 1 / 2 | After resolved 1 / 2 |
|---|---|---|---|---|
| 4K `type_char` | 2412 µs | 1634 / 1595 µs | 2828 / 2821 µs | 2045 / 2007 µs |
| 4K `move_cursor` | 2363 µs | 1681 / 1586 µs | 2819 / 2766 µs | 2051 / 2113 µs |
| 4K `scroll_line` | 2453 µs | 1684 / 1609 µs | 2779 / 2811 µs | 2024 / 2059 µs |
| 1080p `type_char` | 779 µs | 588 / 558 µs | 842 / 845 µs | 642 / 646 µs |
| 1080p `move_cursor` | 776 µs | 586 / 532 µs | 854 / 873 µs | 644 / 679 µs |
| 1080p `scroll_line` | 883 µs | 668 / 656 µs | 916 / 958 µs | 707 / 725 µs |

- 4K `full_4k type_char` sum: 4391 µs before, 3325 / 3002 µs after
  (key, frame and `prepare` vary between runs by clocks).
- Quad `prepare` (`prepare_split_4k type_char`, quads alone): 150 µs
  before, 213 / 201 µs after, for 747 base quads flattened; the sweep
  adds about 55 µs, well under the 151 µs the plan allowed.
- `split_4k type_char`: panes layer 747 quads in the base, 11 under,
  17 over; draw 1628 / 1629 µs.
- lavapipe, one run: 4K `type_char` draw 12.2 ms, `prepare` 657 µs
  (change 164's product: 16.6–17.4 ms; its (b) + (d) + (e):
  12.5 ms).
- Phase D, `clear_4k` / `clear_1080p` (bench-only, removed), two
  runs: at 4K no base color covers more than the background shows,
  so the clear stays the background (draw 1626 / 1610 µs against
  1617 / 1616 µs plain; resolved 1998 / 2035 against 2053 /
  2024 µs, noise). At 1080p the depth-one tint wins: headless
  547 / 532 against 605 / 526 µs, resolved 706 / 652 against 655 /
  644 µs. Under 0.2 ms either way, so dropped.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Base::color` opaque, composited as a premultiplied color | Any color, composited as the clear stores it (`Rgba::for_target`, straight) | Themes may set `#rrggbbaa` backgrounds; the base then equals what the clear leaves under the quads, alpha included |
| Every cell one opaque piece | A cell under a second corner keeps its quads from that corner on as pieces blended over the opaque one (drawn right after it, before `under`) | One instance draws one arc; two arcs in a cell blend quadratically in coverage. The pane's tints never stack two corners, so this stays a fallback |
| `quad::flatten(base, scale, srgb) -> Vec<instance>` | `flatten(base, scale, srgb, &mut Flat)`, buffers kept across frames | No allocation per frame |
| Phase D judged by the headless `full_4k type_char` draw | Prototyped in the product (main color picked from the flattened pieces, the background drawn where no base lies) and judged headless and with the resolve forced; dropped, prototype removed | Headless frames never resolve RADV's fast clear, so pixels left to the clear look free there but are written when a frame is presented ([render.md](../../architecture/render.md#measurements)); the maintainer asked for the best measure. It paid in neither |
| — | `GLYPH_BENCH_RESOLVE=1` in the `typing` bench and `OffscreenTarget::texture` in `glyph-render` | To judge phase D and report what the change saves in presented frames |
| Files: tests reading `layer.under` | Also the scene dump of `glyph-ui`'s tests (a `base` line and the base quads), 94 snapshots whose quads moved from `under` to `base` (checked by script: same quads, same order, nothing else), the damage prototype's item diff and scene cut and `text.rs`'s scene in `glyph-bench`, and `docs/architecture/ui.md` | They read or build layers |

## Status

Done in 0.11.6 (untagged). 4K `full_4k type_char` draw on RADV
2412 → 1595–1634 µs, 2821–2828 → 2007–2045 µs with the resolve forced;
images equal to the blended ones within 2 per channel. Phase D dropped.

| Deferred | Why | Where it would go |
|---|---|---|
| Right-edge cap (f) | Changes change 146's full-width design | Its own change, if the maintainer wants it |
| Clear to the main color (phase D) | Measured: no gain at 4K or 1080p, headless or resolved | Not planned; a scene whose bases cover most of the target with one color would need it measured again |
