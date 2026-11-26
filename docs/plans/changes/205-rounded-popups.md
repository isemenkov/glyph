# Change 205 Implementation Plan — Rounded popup corners

The popups (hover, the completion menu, the documentation box beside
it, the signature box) are square boxes of a 1 px `border` around
`popup-background`, while the picker and the dock panels already have
rounded corners. The maintainer asked for rounded corners on the
completion menu and its documentation box; the maintainer's answers
extend it to every popup box, with the menu and its documentation
drawn as one joined shape.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#popup) (popup boxes),
[ui.md](../../architecture/ui.md#picker) (rounded picker box), changes
[050](050-lsp-popups.md) (popups) and the `RoundedBox` helper used by
the picker and `DockPane`.

## Scope recap

In scope:

- **Rounded boxes**: every box `Popup` draws (hover, completion menu,
  documentation, signature) is a `RoundedBox` of `CORNER` (8 px, the
  picker's) in `border`, with a `RoundedBox` of `CORNER - BORDER` in
  `popup-background` 1 px inside it, as the picker draws its frame.
  The radius is clamped to half the shorter side, so a one-row box
  stays a valid shape.
- **Selection row**: the menu's selected row is pushed through the
  inner `RoundedBox`, so a selected first or last row is cut by the
  corner arcs instead of poking out square.
- **Menu and documentation joined**: the documentation box touches the
  menu (right of it, else left, as today). On the side where they
  touch, a corner is square when the other box covers it and rounded
  when it is exposed:
  - menu below the cursor (tops aligned): the two top join corners are
    square; of the bottom join corners, the one of the taller box is
    rounded, the shorter box's is square; equal heights leave both
    square;
  - menu above the cursor (bottoms aligned): the same with top and
    bottom swapped.
  The outer corners of both boxes are always rounded. One function
  (`join_corners(menu, doc) -> (Corners, Corners)`) decides from the
  two rects, so the rule is tested without a scene.
- **Clipping**: a box's pieces are still cut to the popup area
  (`RoundedBox::push` with the box rect clipped to `area`).
- **Docs**: `ui.md` (Popup section), `CHANGELOG.md`.

Out of scope:

- The 2 px line where the menu's and the documentation's borders meet
  (both draw their own border today): not asked, unchanged.
- Concave (inverse) fillets where a shorter box meets a taller one:
  the shorter box's join corner stays square.
- Rounded corners elsewhere (minibuffer, status bar, tab bar, inline
  diagnostics).
- A config key for the radius: not asked.

## Sources of truth

- `crates/glyph-ui/src/popup.rs` (`render`, `draw`, `box_size`,
  `place`, the documentation box placement).
- `crates/glyph-ui/src/rounded.rs` (`RoundedBox`, `Corners`, `inset`).
- `crates/glyph-ui/src/picker.rs` (`render`: rounded frame and inner
  box), `dock_pane.rs` (`inner.push` for rows cut by corners).
- `crates/glyph-ui/src/code_block.rs` (`CORNER`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Which boxes | Hover, completion menu, documentation, signature | Maintainer's pick: one drawing path, no square popups beside round ones |
| Menu and documentation | One joined shape: touching corners square, exposed corners rounded | Maintainer's pick; reads as one box, no notches at the join |
| Radius | `CORNER` (8 px), clamped to half the shorter side | Maintainer's pick; same as picker, dock and code blocks |
| Drawing | Existing `RoundedBox` (corner quads transparent beyond the arc) | Already used by the picker and dock; no new render primitive |
| Selected row | Pushed through the inner `RoundedBox` | Same as dock rows; a square highlight would cover the corner |
| Test box rects | `borders` in `tests/popups.rs` unions each run of consecutive `border` quads in the layer into one rect | A rounded box is several quads; each box pushes its border pieces together, then its background, so runs separate the menu from a touching documentation box without a test-only API |
| Version bump | Next patch, untagged | Look only; no key, command or default behaviour users rely on |

## Files created / modified

Created:

- `docs/plans/changes/205-rounded-popups.md` (this file)

Modified:

- `crates/glyph-ui/src/popup.rs` (rounded boxes, `join_corners`,
  selection through the inner box, unit tests)
- `crates/glyph-ui/src/rounded.rs` (a `Corners` constructor or consts
  if `join_corners` needs them)
- `crates/glyph-ui/tests/popups.rs` (`borders`, new cases),
  `crates/glyph-ui/tests/snapshots/popups__*.snap` (updated quads)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Rounded boxes

1. `draw` fills the box and its inner box with `RoundedBox`, cut to
   the area; the selected row goes through the inner box.
2. Every box uses `Corners::ALL`, except the menu and documentation
   when both are drawn.

## Phase B — Joined menu and documentation

1. `join_corners(menu, doc)` from the two rects (side from their x,
   exposed corners from their tops and bottoms).
2. `render` passes the result to both boxes.

## Phase C — Docs

1. `ui.md`, changelog, version, roadmap row, plan status.

## Tests

- `popup.rs` unit tests for `join_corners`: documentation right and
  left, menu below and above, menu taller, documentation taller, equal
  heights.
- `tests/popups.rs`: `borders` returns one rect per box (existing
  placement tests keep passing on it); a hover box's border has four
  corner quads; a menu with documentation has square join corners and
  rounded outer ones; a selected first row is cut by the inner corner.
- Updated popup snapshots, reviewed for corner quads only.
- `make ci`.

## Definition of done

- All four popup boxes drawn with rounded corners, menu and
  documentation joined as above.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)`: **Changed** "Popups (hover,
  completion menu and its documentation, signature help) have rounded
  corners; the completion menu and its documentation read as one box."
- `ui.md` Popup section updated, roadmap row and plan status filled,
  `make ci` passes.

## Open risks to watch during implementation

- Text at 4 px padding next to an 8 px corner: the arc is
  `8 (1 - 1/√2)` ≈ 2.3 px in at 45°, so text and the selection's
  text stay clear; check at scale 1 and 2 in a snapshot.
- Corner quads are transparent beyond the arc: what lies under the
  popup (pane text, the menu under a documentation box) shows there,
  which is the intent; check nothing draws a square popup background
  under the boxes.
- A box clipped by the area edge: corner squares cut by `clipped`
  keep their arc square, as `RoundedBox::push` already handles.
- Hit testing stays on the box rects: a click in a transparent corner
  counts as the popup; acceptable at 8 px, noted, not changed.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `rounded.rs` gains a `Corners` constructor if needed | Unchanged; `join_corners` uses `..Corners::ALL` | Struct update syntax was enough |
| Documentation placement inline in `render` | Moved to `beside(menu, size, area, above)` | `render` passed clippy's line limit; same rule |

## Status

Done in 0.11.52 (untagged). `join_corners` and the rounded `draw` in
`popup.rs`; `borders` in `tests/popups.rs` unions runs of border
quads; six popup snapshots updated (corner splits only). Text sits
5 px in from the box edge against an arc ≈ 2.3 px deep at 45°, so it
clears the corners at any scale; the snapshots are logical geometry,
so no separate scale-2 snapshot was added.

| Deferred | Why | Where it would go |
|---|---|---|
| Single 1 px border at the menu–documentation join | Not asked | A follow-up change if wanted |
| Concave fillets where a shorter box meets a taller one | Not asked; square reads fine at 8 px | A follow-up change if wanted |
