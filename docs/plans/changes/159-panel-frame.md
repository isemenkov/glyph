# Change 159 Implementation Plan — Framed, rounded dock panels and one `border` key

The maintainer wants the docks framed like the picker box (change
[158](158-picker-box-style.md)): a 1 px border on all four sides and
8 px rounded corners on the sides facing the panes — the left dock's
right corners, the right dock's left corners, the bottom dock's top
corners. The border color is shared with the picker, and the border
keys get one best name: `picker-border` and `popup-border` (both
`#43454a`) become one `border` key for every framed box. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md) (`DockPane`, `Picker`, popups) and
[config.md](../../architecture/config.md#colors).

## Scope recap

In scope:

- `DockPane`: a 1 px `border` frame on all four sides instead of the
  1 px `separator` line on the pane-facing edge; the pane-facing
  corners rounded by 8 px (the inner fill by 7 px), the window-edge
  corners square.
- Everything drawn inside a dock (background, header, active tab and
  its focus bar, selected row) kept inside the rounded inner box, so no
  fill squares off past an arc.
- Dock sizes: a side dock `size × cell_width + 2 px`, the bottom dock
  `(size + 1) × row + 2 px`, so the list keeps its rows and columns.
  The resize band stays centered on the pane-facing border line.
- Theme keys: `picker-border` and `popup-border` removed, `border`
  added (default `#43454a`), used by the picker box, the docks and the
  LSP popups (their box stays square).
- The rounded-box drawing moved out of `picker.rs` into a shared
  module, generalized to a chosen set of rounded corners and to
  clipping any rect to the rounded box.
- Dock and popup snapshots, unit tests, docs, changelog.

Out of scope:

- Other color keys: backgrounds (`picker-background`,
  `popup-background`, `panel-background`) stay apart, so themes can
  tint them apart.
- Picker drawing beyond the key rename and the moved helper (its
  selection keeps its 158 behaviour).
- Popup shape (stays square), tab bar, status line, minibuffer.
- A config option for radius or border width; a gap between docks and
  panes.
- An alias for the old key names (maintainer: no users yet).

## Sources of truth

- `crates/glyph-ui/src/dock_pane.rs` (`content`, `separator`, `plan`,
  `dock_cells`, `render`, `hit`).
- `crates/glyph-ui/src/picker.rs` (`push_rounded`, `inset`).
- `glyph_render::Corner`: the quad may be any part of the corner's
  square, so a rect split at the square's edges draws one continuous
  arc; `outside` transparent lets what lies under show past the arc.
- Under a dock lies the frame's clear color (`background`), the same
  as the panes beside it.
- Theme defaults: `themes/dark.toml`, `Colors::defaults`, `UserColors`,
  `Theme::default()`, `crates/glyph/src/app.rs` mapping and tests, the
  `COLOR_KEYS` lists and their error-text tests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer: visual polish, on for everyone |
| Border sides | All four, 1 px, inside the dock's area | Maintainer's choice: framed like the picker. Replaces the `separator` line |
| Rounded corners | Left dock: top-right, bottom-right. Right dock: top-left, bottom-left. Bottom dock: top-left, top-right. 8 px (`code_block::CORNER`), inner arc 7 px | Maintainer's request; same radius as picker and code blocks |
| Border key | One `border` key, default `#43454a`, replacing `picker-border` and `popup-border` | Maintainer's choice: one color for every framed box, fewer keys |
| Old keys | Removed, no alias; the unknown-key error lists `border` | Maintainer: no users yet, make the best names |
| Drawing | Shared `RoundedBox { rect, radius, corners }`: `fill` pushes the whole box, `push` pushes any rect clipped to it, split at the corner squares, the parts inside a square given that `Corner` with a transparent outside. Order: border box, inner box in `panel-background`, then header, tab, bar and selection through the inner box's `push` | Every fill follows the arc with no per-corner color guessing. Rejected: corner masks drawn last in `background` (would need the fill color under each corner), `Shape::RoundBox` (shapes draw after quads, hiding the content) |
| Dock size | +2 px per axis instead of +1 px | List keeps its rows and columns; the frame takes the extra pixels |
| Resize band | Centered on the pane-facing border line, 6 px as now | Same grab spot as the old separator |
| Version bump | Next minor, untagged, **Breaking:** for the removed keys | Renamed config keys break configs that set them (pre-1.0 rule) |

## Files created / modified

Created:

- `docs/plans/changes/159-panel-frame.md` (this file)
- `crates/glyph-ui/src/rounded.rs` (`RoundedBox`, `inset`, their unit tests)

Modified:

- `crates/glyph-ui/src/dock_pane.rs` (frame, corners, sizes, band)
- `crates/glyph-ui/src/picker.rs` (uses `RoundedBox`, `border`; helper tests moved)
- `crates/glyph-ui/src/popup.rs`, `src/theme.rs`, `src/lib.rs`
- `crates/glyph-config/src/config.rs`, `src/theme.rs`, `themes/dark.toml`
- `crates/glyph/src/app.rs` (mapping and its tests)
- `crates/glyph-ui/tests/scene.rs`, `tests/popups.rs`, snapshots of
  scenes with a dock or popup
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `docs/architecture/config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — `border` key

1. Replace `picker-border` and `popup-border` with `border` in
   `Colors`, `UserColors`, Dark, `Theme`, the app mapping, the key
   lists and the tests spelling them out; picker and popup read
   `theme.border`.

## Phase B — Shared rounded box

1. `rounded.rs`: `Corners` (which of the four are rounded),
   `RoundedBox::new(rect, radius, corners)` with radius clamped to half
   the shorter side, `fill(quads, color)`, `push(quads, rect, color)`
   clipped to the box, and `inset`.
2. Picker draws its border and background through `RoundedBox` with
   all four corners; output unchanged (picker snapshots stay).

## Phase C — Dock frame

1. `content` inset 1 px on every side; `separator` becomes the
   pane-facing border line kept for the resize band.
2. `plan` and `dock_cells` count 2 px of frame per axis.
3. `render`: outer `RoundedBox` in `border`, inner one (7 px) in
   `panel-background`; header, active tab, focus bar and selected row
   through the inner box's `push`.

## Phase D — Finish

1. Update snapshots; check each diff changes only the frame, corners
   and the 1 px shifts.
2. Render each dock side with a selected last row and an active first
   tab to PNG with a throwaway test (not kept) and look at the corners.
3. Docs, changelog, version; `make ci`.

## Tests

- Unit (`rounded.rs`): `fill` with all corners keeps the 158 tiling
  tests; with only right corners the left corners are plain quads; a
  rect pushed across a corner square is split at its edges, the part
  inside carrying the `Corner`, the parts tile the clipped rect; a
  rect outside the box pushes nothing.
- Unit (`dock_pane.rs` or scene): per side, the rounded corners are the
  pane-facing ones; the selected last row's quads in the corner band
  carry a `Corner`; a side dock of `n` cells is `n × cell + 2` wide.
- Scene: the resize band is still found over the pane-facing edge;
  existing dock size tests with the new 2 px.
- Config: `border` parses, `picker-border` and `popup-border` are
  unknown keys; Dark matches the defaults.

## Definition of done

- Docks open framed by a 1 px `border` line with 8 px rounded
  pane-facing corners, nothing inside squares off past an arc; `make
  ci` passes.
- `border` is the one documented border key; `picker-border` and
  `popup-border` are gone.
- `Cargo.toml` version one minor up, `CHANGELOG.md` entry under
  Changed (dock look) and Removed/Changed **Breaking:** (keys);
  roadmap row `done`; `ui.md`, `config.md` updated.

## Open risks to watch during implementation

- 1 px less room per axis inside a side dock: a window height right at
  a row boundary may show one row fewer. Accept; the bottom dock and
  side widths gain the pixels back.
- Snapshot churn across scenes with a dock open.
- A tab or text run crossing an arc: text is clipped to rects, not
  arcs; the 1 cell text padding keeps glyphs clear of a 7 px arc.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Unit test: the selected last row's quads in the corner band carry a `Corner` | Covered by the `rounded.rs` split tests and the PNG check (selected last row follows the arc on both side docks); the kept scene test asserts per side the rounded corners, the side dock width and that every dock fill lies inside the inner box | Reaching a selected row in the corner band from a scene needs a window cut to the exact row height; the split itself is what the unit tests pin |
| Key position unspecified | `border` sits after `separator` in `Colors`, `UserColors`, Dark and the key lists | A general key next to the other line color, not under the picker's keys |
| `DockPane::cells(&self, …)` | An associated function | Clippy `unused_self` once `content` no longer needs the side |
| Open risk: 1 px less room per axis inside a side dock | Also the bottom dock is 2 px narrower inside: at 400 px it fits 39 columns, not 40 | Accepted as the risk; the frame takes the pixels |

## Status

Done in 0.11.0 (untagged). `make ci` passes. Observed in the PNG
check: the bottom dock's rounded top corners sit under the pane's
status line, so the area past each arc shows the window background
(`background`), a small dark wedge against `status-background`, as
the plan's sources of truth (the frame's clear color under a dock)
foresaw.

| Deferred | Why | Where it would go |
|---|---|---|
