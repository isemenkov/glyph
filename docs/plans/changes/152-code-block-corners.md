# Change 152 Implementation Plan — Visible code block corners

Code block boxes (change [146](146-code-block-style.md), gaps since
[147](147-code-block-vertical-padding.md)) are meant to have rounded
corners, but the radius ends up at 4 logical px: `CORNER` is 4 and
`Place::radius` caps it at a quarter line height (one gap unit), since
a corner quad must fit in one slice. On 9–14 % tints at scale 1 that
reads as a square corner. Also, a block ending on the last drawn row
never gets bottom corners, even when the document ends there (the
outer `fn` box of a file always has square bottom corners). This
change rounds corners by 8 logical px, lets a corner span several
slices (gap units and rows), and rounds the bottom of blocks that end
with the document. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes) (code block geometry, slices)
and [render.md](../../architecture/render.md) (corner quads).

## Scope recap

In scope:

- **Radius** (`glyph-ui`, `code_block.rs`): `CORNER` = 8 logical px,
  clamped to half the line height (a box is at least one row high) and
  to the largest radius that keeps a nested box's corner inside its
  parent's arc: a child's edge is at least `d` = min(half a cell, one
  gap unit) in from its parent's on both axes, and its corner square
  lies inside the parent's arc while `d ≥ r (1 − 1/√2)`, so
  `r ≤ d / (1 − 1/√2)` (about 3.41 `d`; 14 px for a 8.4 px cell and a
  20 px line). The clamps only bite on small fonts.
- **Corners across slices**: a corner's square (radius × radius at the
  box's corner) is placed once per box, then cut by every slice it
  crosses (gap units and the row below or above) and by the box's span
  in that slice; each piece is a corner quad that names the whole
  square, so the arc stays continuous across pieces. A slice crossed
  by a square is split into bands at the square's top and bottom; the
  others still merge as today. Inside a square, spans of a deeper box
  stay plain (they lie inside the parent's arc by the clamp above).
- **Renderer** (`glyph-render`): `Corner` carries its `square`
  (logical `Rect`) instead of `radius`; the quad may be any part of
  it. The encoder snaps the square to physical pixels like a rect and
  puts the arc's center one radius in from its `at` corner. Instance
  layout and shader are unchanged.
- **Clipping**: a corner piece crossing the text area's edge is
  clipped like any quad (today the whole corner is dropped and the
  box drawn square there); the arc is unaffected since it comes from
  the square.
- **Bottom corners at the document's end**: `Screen` records whether
  its last drawn row is the view's last row (`end`); `Place` gets it.
  On that row, blocks covering it get bottom corners. When the
  document goes on, a block ending on the last drawn row keeps square
  bottom corners as today: its end gap units lie below, not drawn.
- **Docs**: `ui.md` (radius, corners across slices, document end),
  `render.md` (`Corner::square`), `CHANGELOG.md`.

Out of scope:

- A config key for the radius.
- Drawing the end gap units below the last drawn row when they fit in
  the area but the next row does not (today they are left blank).
- Left corners on a box cut by horizontal scroll (146's rule stays).

## Sources of truth

- `crates/glyph-ui/src/code_block.rs` (`Place::radius`, `corners`,
  `band`, `rounded`, `tints`), `crates/glyph-ui/src/pane.rs`
  (`Screen::new`, `code_blocks`).
- `crates/glyph-render/src/scene.rs` (`Corner`), `quad.rs` (`encode`,
  `arc`), `quad.wgsl`, `crates/glyph-render/tests/png.rs` (corner
  PNG tests).
- The render of the nested Rust scene to PNG at scale 1 and 2 done
  while finding the issue (throwaway, not kept): 14 corner quads, arcs
  correct, 4 physical px at scale 1, no bottom corners on the outer
  box at the end of the file.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Fixes the look change 146 set out to give the core code block feature |
| Radius | 8 logical px | Maintainer's choice; 4 px does not read as rounded at scale 1 |
| Radius clamp | min(8, half a line, `d / (1 − 1/√2)`) with `d` the least step between nested boxes | Keeps 146's guarantee that a corner stays inside its parent without per-box radii; the old clamp to one gap unit came from the one-slice limit this change removes |
| Corners across slices | Square placed per box, cut by slice and span into pieces, each naming its square | Exact and continuous arcs at any radius; keeps every pixel filled once |
| Renderer API | `Corner::square` replaces `Corner::radius` | A piece of a square cannot derive the arc from its own rect; snapping the square like a rect keeps arcs on the same pixel grid as the boxes |
| Clipped corners | Clip the pieces | A box scrolled half off the top keeps its visible corner instead of turning square |
| Bottom corners on the last drawn row | Only at the document's end (`Screen::end`) | There the box ends with the row; elsewhere its end gap lies below the drawn rows |
| Version bump | Next patch, untagged | Fix of 146's look; no key, command or binding changes |

## Files created / modified

Created:

- `docs/plans/changes/152-code-block-corners.md` (this file)

Modified:

- `crates/glyph-render/src/scene.rs` (`Corner::square`), `quad.rs`
  (arc from the square; unit tests), `tests/png.rs` (corner tests,
  references if they move)
- `crates/glyph-ui/src/code_block.rs` (radius, square placement,
  cutting by slice and span, document end; unit tests), `pane.rs`
  (`Screen::end`, `Place`)
- `crates/glyph-ui/tests/scene.rs` and snapshots
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `render.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Renderer

1. `Corner { at, square, outside }`; `encode` snaps `square` and
   derives the arc's center and radius from it.
2. Tests: a quad that is the lower half of a square draws the same
   pixels as that half of the whole square; existing corner tests on
   the new field.

## Phase B — Code blocks

1. Radius clamp; per box, its corner squares (top on its first row
   when drawn, bottom on its last row when it ends in the drawn rows
   or with the document; left ones unless cut) with their outside
   color.
2. Slices split into bands at square edges; each band's spans cut by
   the squares of their own box into corner pieces and plain rects,
   then clipped; slices no square crosses merge as today.
3. `Screen::end` and `Place::end` from `pane.rs`.

## Phase C — Finish

1. Snapshots updated; the nested Rust scene rendered to PNG at scale 1
   and 2 with a throwaway test (not kept) and looked at; docs,
   changelog, version; `make ci`.

## Tests

- `code_block.rs` unit: radius is 8 with a 20 px line and 8 px cell,
  clamped on a small font; every pixel covered once (area sum, no
  overlap) with corner pieces included, nested and `} else {`; a top
  corner crossing two gap units and the first row gives three pieces
  naming one square; a deeper box's span inside a parent's square
  stays plain; bottom corners on the last drawn row at the document's
  end, none when the document goes on; a corner half above the text
  area is clipped, not dropped; no corners on a box narrower than two
  radii.
- `quad.rs` unit: arc center and radius from the square, whatever part
  of it the quad is.
- Render PNG: a corner split into two quads matches the whole corner.
- Scene: snapshots of the nested Rust scene (scrolled to the end, so
  the outer box's bottom corners show) and a wrapped line.

## Definition of done

- Corners 8 logical px where fonts allow, across gap units and rows;
  bottom corners at the document's end; clipped corners kept; in the
  snapshots; `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under Fixed;
  roadmap row `done`; `ui.md` and `render.md` updated.

## Open risks to watch during implementation

- The clamp assumes a nested box starts and ends at least one gap
  unit from its parent. A shape that breaks it (blocks of one depth
  sharing a line, `} else {` next to a parent's end) would show a
  parent-colored notch; the unit tests on nested and `} else {` boxes
  check every pixel's owner.
- Snapping: a square and its pieces snap edge by edge, so a piece may
  differ by a pixel from the square's part; coverage comes from the
  center, so no seam, but the PNG test watches for one.
- Merging fewer slices around corners adds quads; negligible against
  the per-row spans already drawn.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Unit test: a top corner crossing two gap units and the first row gives three pieces | Two tests of two pieces each: across two gap units, and across one gap unit and the row | The radius is at most half a line, two gap units, and a square starts on a slice edge, so it crosses at most two slices; three pieces cannot happen |
| Unit test: a deeper box's span inside a parent's square stays plain | A parent's corner piece stops at its child's edge, the rest of its square in that band drawn by the child | Where a child steps half a cell in, the overlap lies in the child's own corner square, so no plain child span shows there; the test checks the cut instead |
| Bottom corners at the end: blocks on the last drawn row | Any run of slices ending on the last slice when `Place::end` | Same rule, stated per run so the `} else {` run splits keep their own corners |
| — | A box run lower than two radii gets no corners | Guards the top and bottom squares from overlapping; a run of a row or more never hits it |
| Scene snapshots: nested scene scrolled to the end | Nested scene without its trailing newline, `g e` | With the trailing empty line the outer box already ended above the last row; without it the box ends on the document's last row, the case fixed |

## Status

Done in 0.9.4 (untagged). The open risk of nested boxes sharing an
edge shows once in the nested scene: the closure block and the `if`
block end together above `} else {`; the child sits 8.4 px (one cell)
in on the right, at least a radius, so its corner stays inside the
parent's arc.

| Deferred | Why | Where it would go |
|---|---|---|
| End gap units below the last drawn row | Separate drawing gap, not a corner issue | A later change if it shows |
