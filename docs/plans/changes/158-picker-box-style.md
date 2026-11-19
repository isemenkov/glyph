# Change 158 Implementation Plan — Rounded, bordered, larger picker box

The maintainer wants the picker box to look like a framed panel: a
1 px border and rounded corners, and a larger box. Today it is 90 % of
the fill area's width up to 120 cells and 70 % of its height, so on a
wide window it reads as about 60 %. The box becomes 80 % of the width
and 80 % of the height with no cell cap, framed in a new `picker-border`
theme color. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md) (`Picker` overlay) and
[config.md](../../architecture/config.md#colors) (theme keys).

## Scope recap

In scope:

- `Picker::frame_box`: 80 % × 80 % of the fill area, `MAX_CELLS` gone.
- The box drawn as a rounded rectangle (8 px radius, as code blocks) in
  `picker-background` inside a 1 px rounded border in `picker-border`.
- Row highlights (selection, preview current line) kept inside the
  border.
- New theme key `picker-border`, default `#43454a` (Dark's
  `popup-border`), in every copy of the defaults and the key lists.
- Picker snapshots and the geometry test.
- Docs: `ui.md`, `config.md`, `CHANGELOG.md`.

Out of scope:

- LSP popups (hover, completion, signature): their square border stays.
- Dashboard, minibuffer, prompts.
- A config option for the box size or radius.
- A drop shadow.

## Sources of truth

- `crates/glyph-ui/src/picker.rs` (`frame_box`, `render`).
- `glyph_render::Corner`: a quad's corner arc, anti-aliased, `outside`
  mixed in beyond the arc. Blending is premultiplied alpha, so a
  transparent `outside` lets what lies under the picker show past the
  arc — the picker overlays arbitrary content, so no opaque outside
  color exists.
- `crates/glyph-ui/src/code_block.rs`: `CORNER` (8 px) and how it
  splits a rounded box into corner quads.
- Theme defaults: `crates/glyph-config/themes/dark.toml`,
  `Colors::defaults` (`config.rs`), `Theme::default()` (`theme.rs`),
  `crates/glyph/src/app.rs` (colors → theme), the `COLOR_KEYS` lists
  and their error-text tests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer: visual polish, on for everyone |
| Size | 80 % width × 80 % height of the fill area, 120-cell cap removed | Maintainer's choice; same share on every window. Preview still needs 80 cells, so narrow windows keep list-only |
| Border color | New key `picker-border`, default `#43454a` | Maintainer's choice; themes can set picker and popups apart. Default matches `popup-border` so Dark stays coherent |
| Border width | 1 px logical, inside the box | Same as popups; the box keeps its size, padding (8 / 4 px) still holds the text clear of it |
| Corner radius | 8 px, the border's inner arc 7 px | Same as code blocks, one look across the app |
| Drawing | Quads with `Corner` and a transparent `outside`, in `layer.under`: the border box first, the background box inset 1 px over it | Quads are drawn in order, so selection and other under-quads still lie over the background. Rejected: `Shape::RoundBox`, since shapes draw after all under-quads and would hide the selection; a separate frame component, an extra layer for what quads already do |
| Highlights | Selection and preview rows clipped to the box inset by the border | A full-width selection would otherwise cover the side border lines |
| Version bump | Next patch, untagged | New theme key and look, backwards compatible; existing configs keep working |

## Files created / modified

Created:

- `docs/plans/changes/158-picker-box-style.md` (this file)

Modified:

- `crates/glyph-ui/src/picker.rs` (size, rounded box, border, inner clip, geometry test)
- `crates/glyph-ui/src/theme.rs` (`picker_border`)
- `crates/glyph-config/src/config.rs`, `src/theme.rs`, `themes/dark.toml`
- `crates/glyph/src/app.rs` (theme mapping and its tests)
- `crates/glyph-ui/tests/snapshots/scene__*picker*` and other scenes
  with an open picker
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `docs/architecture/config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Theme key

1. Add `picker-border` to `Colors` (with default), the Dark theme file,
   `Theme`, the app's mapping and the key lists; fix the tests that
   spell the key list out.

## Phase B — Box

1. `frame_box`: 80 % × 80 %, drop `MAX_CELLS`; update the geometry test
   (1600 × 800 area → `Rect(160, 80, 1280, 640)`).
2. A helper in `picker.rs` that pushes a rounded rectangle as quads:
   four corner squares with `Corner` (transparent outside) and the
   strips between them; radius clamped to half the shorter side.
3. `render`: border box, then background box inset by 1 px with radius
   7; selection and preview row highlights clipped to the inset box.

## Phase C — Finish

1. Update the picker snapshots; check each diff changes only the box
   size, its corner quads and border.
2. Render a picker with a preview to PNG with a throwaway test (not
   kept) and look at the corners, border and selection.
3. Docs, changelog, version; `make ci`.

## Tests

- Unit (picker.rs): the rounded-box helper yields four `Corner` quads
  at the box corners with a transparent outside, the strips cover the
  rest without overlap, and a radius larger than half the box is
  clamped.
- Unit: the frame box at 1600 × 800 is `(160, 80, 1280, 640)`; on a
  very wide area it is 80 % wide (no cap).
- Unit: the selection quad lies inside the box inset by the border.
- Existing: `dark.toml` matches `Colors::defaults` and
  `Theme::default()`; picker scene snapshots.

## Definition of done

- Pickers open as an 80 % × 80 % box with a 1 px `picker-border`
  border and 8 px rounded corners; the content under it shows past the
  arcs; `make ci` passes.
- `picker-border` is a documented theme key.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under Added
  (`picker-border`) and Changed (box size and look); roadmap row
  `done`; `ui.md`, `config.md` updated.

## Open risks to watch during implementation

- With hints off, the last list row can end 4 px above the box bottom,
  inside the corner's 8 px band: its selection would square off past
  the arc by a pixel at the sides. If visible on the PNG, clip the
  selection's ends to the arc (corner quads in `selection` color) or
  keep the row out of the band.
- Without the cap, very wide windows give long rows; the preview takes
  the share beyond `LIST_SHARE`, so the list does not stretch
  unreadably, but check the count and path bar placement.
- Snapshot churn across scenes with an open picker.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `CORNER` reused from `code_block.rs` (file not listed) | `code_block::CORNER` made `pub(crate)`, the picker uses it | One radius constant for both boxes, as the plan's "same as code blocks" decision intends |
| `frame_box(area, frame)` | `frame_box(area)` | The frame only served the removed cell cap |
| Preview clip | The preview's whole clip (text, current line, hits) is the box inset by the border, not only the highlights | One clip for the pane; text never reaches the border, so only highlights change |
| Selection test as a unit test in `picker.rs` | Scene test `the_picker_selection_stays_inside_the_border` in `tests/scene.rs` | Rendering needs shaped lines, which the scene harness already builds |
| — | Scene asserts on row counts raised by one (`a_narrow_box…`, `hints_off…`, `a_wide_picker…`) | The taller box fits one more row |

## Status

Done in 0.10.1 (untagged). The PNG check showed the rounded corners,
the 1 px border and content under the picker showing past the arcs.
The open risk on the last row with hints off was rendered at a height
that puts the row about 6 px above the box bottom: the selection enters the
corner band by under 1 physical pixel of arc and the overshoot is not
visible, so no arc clipping was added.

| Deferred | Why | Where it would go |
|---|---|---|
