# Change 146 Implementation Plan — Full-width rounded code blocks

Code block boxes (change [132](132-code-blocks.md), width since
[142](142-code-block-width.md)) end past the widest row, touch their
text with half a cell of room, have square corners, and their default
tints are so close that stacked depths blur together (blue over mauve
at 7 % differ by ΔE 8.6 on the Mocha base). The cursor block's rule is
a solid 1 px line, hard to see. This change runs the boxes to the text
area's right edge, gives them inner padding and rounded corners, picks
default tints that tell depths apart, and makes the rule a 2 px dashed
line. To pay for the wider boxes, the tints are drawn as opaque fills
precomposed over the background instead of blended quads. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes) (code block geometry),
[render.md](../../architecture/render.md) (quad pass, fill cost) and
[config.md](../../architecture/config.md#colors) (theme keys).

## Scope recap

In scope:

- **Width** (`glyph-ui`, `code_block.rs`): the outermost box ends at
  the text area's right edge less the inner padding; every deeper box
  one padding step further in. `right_edge`, `MIN_COLUMNS` and
  `PAD_COLUMNS` of change 142 go; `Rows::widest` stays for horizontal
  scroll.
- **Horizontal padding**: a box's left edge is one cell before its
  first line's indent (was half a cell), at least half a cell right of
  the box around it (was a quarter cell), never left of the text area;
  its right edge is one cell in per depth below 1 (was half a cell).
- **Rounded corners**: every box has its four corners rounded by
  `CORNER` = 4 logical px, clamped to a quarter of the line height and
  to the step between a box and the one around it, so a corner never
  leaves its parent. Corners are anti-aliased.
- **Opaque fills** (`glyph-render`): `Quad` gets an optional corner
  (`which corner`, `radius`, `outside color`); a new `Layer::fills`
  list is drawn first in the layer with blending off. The quad shader
  computes a corner's coverage from its distance to the arc and mixes
  the inside and outside colors itself, so the output stays opaque.
  `glyph-ui` composes each tint over the pane's background in linear
  light (the target is sRGB, so this matches what blending gave) and
  pushes the spans into `fills`. Each pixel is still written once; it
  is no longer read back for blending.
- **Draw order in a view**: code block fills first, then the virtual
  row backgrounds and current line (they were under the tints and
  would be hidden by opaque fills), then everything after as today.
- **Colors** (default theme, `Theme::default()`, bundled
  `catppuccin-mocha.toml`): `code-block-1` blue `#89b4fa24` (14 %),
  `code-block-2` yellow `#f9e2af17` (9 %), `code-block-3` mauve
  `#cba6f724` (14 %), `code-block-4` teal `#94e2d517` (9 %). Cool and
  warm alternate, strong and light alternate; neighbouring depths,
  the 4 → 1 wrap included, differ by ΔE 21–29 and each differs from
  the base by ΔE 23–29 (was 8.6–22 and 15–21). Themes that set the
  keys keep their values.
- **Rule**: 2 logical px wide (was 1), dashed: per drawn row one dash
  of half the line height starting a quarter line height down, so
  dashes stay put while scrolling and line up across rows. It runs one
  pixel inside the box's left edge, over the fills, in
  `code-block-scope`.
- **Docs**: `ui.md` (geometry, corners, order, rule), `render.md`
  (opaque fills, corner quads, the new 4K measurement), `config.md`
  (new defaults), `CHANGELOG.md`; 142's status points here.

Out of scope:

- **Vertical padding** (space above a box's first line and below its
  last): rows are one line height apart everywhere (layout, gutter,
  hit tests, scroll, the renderer's text runs), so room between rows
  needs variable row heights. Change
  [147](147-code-block-vertical-padding.md).
- Damage tracking or a retained texture (S35).
- Per-block colors by kind (function, loop), a config key for the
  radius, padding or dash.
- Code blocks of injected layers (132's deferral).

## Sources of truth

- `crates/glyph-ui/src/code_block.rs` (`Place::edges`, `row_spans`,
  `tints`, `rule`), `crates/glyph-ui/src/pane.rs` (`Rows::code_blocks`,
  draw order in `draw`).
- `crates/glyph-render/src/quad.rs`, `quad.wgsl`, `scene.rs` (`Quad`,
  `Layer`), `renderer.rs` (pass order).
- Change 142's measurement: on the Oland at 4K, full-width blended
  boxes add 1.55 ms to the GPU frame, boxes past the code 0.44 ms;
  cost follows the area filled. The R7 240 has DDR3 memory: a blended
  pixel is read and written, an opaque one only written, so opaque
  fills should cost about half per pixel. Phase A measures it before
  anything else lands.
- Palette contrast: CIE76 ΔE of the tints composed in linear light
  over Mocha base `#1e1e2e`, a throwaway script (not kept).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer: a restyle of the core feature of change 132 |
| Width | Text area's right edge less padding, per depth | Maintainer's choice: boxes as wide as the pane's text area, not the code |
| Fill cost | Opaque precomposed fills with corner quads, blending off | Halves memory traffic per pixel on the GPU that is fill-bound; keeps one write per pixel; corners need no overdraw. Blended rounded boxes drawn nested would fill each pixel once per depth (six deep: about four times the area) |
| Gate | Phase A measures full-width opaque against full-width blended and 142's edge on the Oland; if opaque full width adds more than 0.8 ms, stop and report before Phase B | 132 aimed at under 0.5 ms added; full width covers about 3.5 times 142's area, so meeting 0.5 ms is unlikely and the maintainer decides with the number |
| Rounded corners | Shader-side, per corner quad with an outside color | Exact and anti-aliased at any scale; the alternative, `Shape::RoundBox`, draws after `under` quads and would cover selections and search hits |
| Colors | Blue, yellow, mauve, teal at 14 / 9 / 14 / 9 % | Largest even contrast between neighbours among the Mocha accents tried; stays dim enough for text (foreground L 86 against fills L 32–35) |
| Rule | 2 px, dashes of ½ line height per row | Visible at scale 1 without hiding the box edge; row-anchored dashes do not crawl |
| Vertical padding | Deferred to its own change | Needs variable row heights across layout, hit tests and text runs; mixing it in would make this change unreviewable |
| Version bump | Next patch, untagged | New look and defaults; no key, command or binding changes |

## Files created / modified

Created:

- `docs/plans/changes/146-code-block-style.md` (this file)

Modified:

- `crates/glyph-render/src/scene.rs` (`Quad` corner, `Layer::fills`),
  `quad.rs` (instance layout, opaque pipeline, fills first),
  `quad.wgsl` (corner coverage), `renderer.rs`, render tests
- `crates/glyph-ui/src/code_block.rs` (edges, padding, corner spans,
  opaque colors, dashed rule; unit tests), `pane.rs` (order, no
  `right_edge`), `theme.rs` (defaults), `component.rs` if
  `push_clipped` needs a fills variant
- `crates/glyph-config/themes/catppuccin-mocha.toml`,
  `crates/glyph-config/src/theme.rs` tests if they pin values
- `crates/glyph-ui/tests/scene.rs` and snapshots
- `crates/glyph-bench/benches/frames.rs` (code block bench uses fills)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `render.md`, `config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`,
  `docs/plans/changes/142-code-block-width.md` (status line)

## Phase A — Measure

1. Throwaway bench (not kept), as 142's: the nested Rust 4K screen
   through compositor and `Renderer`, medians over 40 frames, three
   runs on RADV Oland: blocks off; 142's edge, blended; full width,
   blended; full width, opaque (a blend-off pipeline over the same
   quads, colors precomposed).
2. Report; apply the gate in Decisions.

## Phase B — Renderer

1. `Quad` corner field, `Layer::fills`, opaque pipeline drawn first
   per layer; shader corner coverage.
2. Render tests: a corner quad's pixels inside, outside and on the
   arc; fills under `under` quads.

## Phase C — Code blocks

1. Edges with padding and full width; spans split at box corners into
   corner quads; colors precomposed over the background; pushed into
   `fills`.
2. Draw order in `Rows`; dashed 2 px rule.
3. New default colors in theme, bundled theme, `Theme::default()`.

## Phase D — Finish

1. Snapshots updated and reviewed by eye at scale 1 and 2; bench
   numbers into `render.md`; docs, changelog, version; `make ci`.

## Tests

- `code_block.rs` unit: edges with the new padding and full width
  (nested, child on parent's line, scrolled sideways, narrow pane);
  every pixel still covered once (area sum, no overlap) with corner
  quads included; corner radius clamped by line height and by the
  step to the parent; colors precomposed match the blended result
  within one unit per channel; colors cycle after four depths; the
  rule's dashes per row (count, y, width 2, x inside the left edge),
  none for a block off screen.
- Render: corner coverage (inside color, outside color, an
  anti-aliased edge pixel between them); fills drawn before `under`.
- Scene: snapshots of the nested Rust scene, a wrapped line, virtual
  rows over fills, current line over fills, selection over fills.
- Config: the bundled theme's new values parse; the binary's
  default-equality test holds.

## Definition of done

- Boxes full width, padded, rounded; new tints; dashed 2 px rule; in
  the snapshots; `make ci` passes.
- 4K Oland numbers recorded in `render.md`.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed (look, defaults, rule); roadmap row `done`; `ui.md`,
  `render.md`, `config.md` updated.

## Open risks to watch during implementation

- Precomposing assumes the box sits on the theme background. Any
  view that draws code blocks on another fill would show wrong
  colors; today only document panes do, on `background`.
- Opaque fills hide anything earlier in the `under` list; every
  `under` quad drawn before the tints today moves after them. Missing
  one shows as a lost highlight in the snapshots.
- The opaque saving depends on the GPU being bandwidth-bound; Phase A
  decides.
- Full-width boxes on a wide screen may look heavy; colors may need a
  tweak after review by eye.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A before the renderer, a blend-off pipeline in the throwaway bench | The quad pass's corner and opaque pipeline written first, then measured with it in a throwaway bench (not kept) | The bench measured the real pipeline instead of a copy |
| Gate: stop if full width opaque adds over 0.8 ms | Headless it added 1.47–1.54 ms; reported, and the maintainer chose full width and asked for the best way to get it. Headless frames never resolve RADV's fast clear; with a 1×1 copy out of the target forcing it, as a present does, full width adds 0.16–0.22 ms (high clock) and 0.45–0.50 ms (low clock) over blocks off; presented frames in the editor (1906×1042) cost the same with 142's edge and full width within noise | Measuring what users see: presented frames already write every pixel |
| Opaque precomposed fills in `Layer::fills`, blending off, drawn first; virtual row backgrounds and current line moved after them | Dropped: corner quads drawn in the blended `under` pass, outside color the parent box's tint (or transparent); draw order unchanged | Opaque saved 1–3 % (Oland is bound by pixels written, not read); blended keeps boxes right over any fill and needs no reordering |
| Colors precomposed over the background; test that they match blending | None needed | Follows from dropping opaque fills |
| Corner radius clamped to the step between a box and its parent | Clamped to half a cell, the least step any box has (left steps are at least half a cell, right steps a cell) | Same guarantee, no per-box radius |
| Left corners always | None when the view is scrolled sideways past the block's indent, where its left edge is the text area's, cut | A cut edge is not the box's edge |
| Bottom corners on a block's last row | Not on the last drawn row, which may not be the block's last | The next row is unknown there |
| `frames.rs` code block bench uses fills | Unchanged | No fills |
| Snapshots reviewed by eye at scale 1 and 2 | Rendered to PNG with a throwaway test (not kept) and looked at | The snapshots are text dumps; the dump now prints corners |

## Status

Done in 0.8.3 (untagged), 2026-11-18. Renderer corner quads, full
width boxes with padding and rounded corners, new tints, dashed rule,
docs and changelog; measurements in `render.md`. `make ci`: fmt,
clippy, tests and doc tests pass; `cargo deny` fails on RUSTSEC-2026-0543
(`chrono` unmaintained, through `trash`), published after the last
dependency check and not touched here; it needs its own change.

| Deferred | Why | Where it would go |
|---|---|---|
| Vertical padding around boxes | Needs variable row heights | Change [147](147-code-block-vertical-padding.md) |
