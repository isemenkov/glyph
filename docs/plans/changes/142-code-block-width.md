# Change 142 Implementation Plan — Code blocks as wide as the code

Change [132](132-code-blocks.md) draws every code block box out to the
text area's right edge. On the Oland (RADV, Radeon R7 240) that fill
is the frame's main cost: a 4K screen of Rust nested six deep goes
from 0.68 ms to 2.4 ms a frame with blocks on, against the 0.3 ms
change 132 aimed at. The GPU is bound by the pixels it fills, and
full-width tints cover about 8 Mpx a frame. This change ends the boxes
a little past the code instead: one right edge per view at its widest
drawn row, never short of 100 cells. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes) (code block drawing) and
[render.md](../../architecture/render.md) (fill cost).

## Scope recap

In scope:

- **Right edge** (`glyph-ui`, `code_block.rs`): the right edge of a
  block of depth `d` is the text's column zero (scrolled sideways)
  plus `max(widest drawn row, 100 cells) + 2 cells`, less
  `(d − 1) × ½ cell`, and never past the text area's right edge. The
  widest drawn row is `Rows::widest()`, the width horizontal scroll
  already measures. Every block of the view shares the edge, so the
  boxes still read as nested frames on both sides.
- **Unchanged**: left edges, the quarter-cell step, the flattened fill,
  colors, the cursor rule, which views draw, the config key, toggle
  and theme keys.
- **Docs**: `ui.md` (geometry, measurement), `render.md` (the 4K Oland
  frame with blocks), `CHANGELOG.md`.

Out of scope:

- A per-block right edge (block.nvim's widest line of each block):
  it jumps while typing and needs the widths of lines off screen.
- A configurable minimum width or a ruler column.
- Faster fill in the renderer (opaque quads, fewer blended pixels by
  other means): the cost is pixels filled, not blending (see
  Measurements below).

## Sources of truth

- Measurement of 2026-11-15, a throwaway bench (not kept) rendering
  the editor's own 4K scene of `glyph-bench`'s nested Rust text on
  RADV Oland through `Renderer` with `poll(Wait)`, medians over 40
  frames, three runs: blocks off 0.66–0.72 ms, on 2.34–2.56 ms (148
  block quads); the same quads cut at x 800 px: 0.99 ms, against
  0.62 ms off. Cost follows the area filled.
- `crates/glyph-ui/src/code_block.rs` (`Place::edges`),
  `crates/glyph-ui/src/pane.rs` (`Rows::widest`, `Rows::code_blocks`).
- block.nvim: the right edge at the widest line plus padding growing
  by level.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | A fix of the core feature of change 132 |
| Right edge | One per view: widest drawn row, at least 100 cells, plus 2 cells, less ½ cell per depth, clamped to the text area | Cuts the fill about four times at 4K. Shared by every block, so it does not move while typing inside lines narrower than the widest; the 100-cell floor (rustfmt's width) keeps it still while scrolling through ordinary code. In windows narrower than 100 cells nothing changes |
| Minimum width | 100 cells, a constant | Covers rustfmt, Prettier and Black widths (80–100) so the edge stays put in most code; a key can follow if asked |
| Version bump | Next patch, untagged | Performance fix; no key, command or binding changes |

## Files created / modified

Created:

- `docs/plans/changes/142-code-block-width.md` (this file)

Modified:

- `crates/glyph-ui/src/code_block.rs` (`Place` gets the right edge,
  `edges` uses it; unit tests)
- `crates/glyph-ui/src/pane.rs` (passes the widest drawn row)
- `crates/glyph-ui/tests/scene.rs`, snapshot of the nested Rust scene
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `render.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `docs/plans/changes/132-code-blocks.md` (status
  line pointing here)

## Phases

1. `Place` takes `right: f32`, the shared right edge before depth
   padding; `Rows::code_blocks` computes it from `widest()`, the cell
   width and the scrolled origin, clamped to the clip.
2. Tests, snapshot update, docs, changelog, version.
3. GPU measurement on the Oland again with the throwaway bench, kept
   out of the tree, recorded in `render.md` and `ui.md`.

## Tests

- `code_block.rs` unit: short lines give the 100-cell edge plus 2
  cells; a row wider than that moves the edge to it plus 2 cells; the
  edge never passes the text area; depth padding still steps ½ cell;
  scrolled sideways the edge follows the origin; fill still covers
  each pixel once.
- Scene: the nested Rust snapshot shows boxes ending at the edge; a
  window narrower than 100 cells draws them as before.

## Definition of done

- At 4K on the Oland, the nested Rust screen with blocks costs under
  0.5 ms more than with blocks off (code within 100 columns).
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `ui.md` and `render.md` updated;
  change 132's status notes the measurement and points here.

## Open risks to watch during implementation

- A long line scrolling into view widens every box at once. Accepted:
  it happens only past 100 cells, and the edge comes back when the
  line leaves.
- The edge sits in empty space on wide screens with short code; if it
  reads as cut off by eye, the floor can grow.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Rows::code_blocks` computes the right edge | `code_block::right_edge(origin, widest, cell, clip)`, called from `Rows::code_blocks` | Unit-testable beside `Place::edges`; the inputs are the planned ones |
| Scene: nested Rust snapshot shows boxes ending at the edge | Scene assertion test at 2000 and 3000 px wide (same edge, well short of the window) and at the 400 px test size (to the text area's edge); the existing snapshot is unchanged | The scene tests draw 400 px wide, under 100 cells, so the snapshot rightly stays as drawn; a 2000 px snapshot would be mostly empty text |
| Measurement as the source's bench (0.66–0.72 ms off) | The throwaway bench times `render` + submit + `poll(Wait)` after one `prepare`, through the editor's compositor: off 0.17–0.25 ms, before this change on 1.72–1.81 ms, after 0.61–0.64 ms (184 quads) | Timing the GPU side alone; both before and after measured the same way |

## Status

Done in 0.7.7 (untagged), 2026-11-15. Phases 1 to 3 landed with the
deviations above: `right_edge`, `Place::right`, unit and scene tests,
docs and changelog. Measured on RADV (R7 240, Oland) at 4K with the
nested Rust screen, medians over 40 frames, three runs: blocks add
0.43–0.47 ms (before: 1.48–1.62 ms), under the 0.5 ms of the
definition of done. `make ci` passes.

Superseded by change [146](146-code-block-style.md): measured on
presented frames, full-width boxes cost about the same, so they run to
the text area's edge again.

| Deferred | Why | Where it would go |
|---|---|---|
| Configurable minimum width | 100 cells fits the usual formatters | A config change adding a key |
