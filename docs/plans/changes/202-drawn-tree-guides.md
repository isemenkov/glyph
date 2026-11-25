# Change 202 Implementation Plan — Drawn tree guides and diagnostic connectors

Tree guides in the pickers (`│ `, `├╴`, `└╴` in the git status tree and
the symbol outline) and the inline diagnostics' connectors (`│`, `├─`,
`└─`) are box-drawing characters of the text font: their weight, gaps
between rows and alignment depend on the font, and they read as text.
Glyph draws on the GPU and already draws the git log graph as vector
shapes. The maintainer asked for drawn lines instead: thin lines
joined across rows, the last child's corner rounded.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#picker) (picker rows, inline
columns), [ui.md](../../architecture/ui.md#git-log) (graph shapes),
[render.md](../../architecture/render.md#renderer) (`Shape`),
[editing-model.md](../../architecture/editing-model.md#editor-state)
(inline diagnostics, virtual rows), changes
[079](079-symbol-picker.md), [136](136-inline-diagnostics.md),
[138](138-inline-virtual-text.md), [161](161-git-status-tree.md).

## Scope recap

In scope:

- **Guide cells**: `picker::tree` gives a row's guides as parts
  (`Guide::Through`, `Past`, `Middle`, `Last`, one per depth) in a
  `CellStyle::Guides` cell whose text is two spaces per part, so
  widths, cutting, matching and layout stay as today.
- **Drawn picker guides**: `glyph-ui` turns each part into shapes in
  the picker's layer, 2 cells wide each, the line at the middle of the
  first cell (snapped to a physical pixel center), 1 px wide, in a new
  theme color `tree-guide`:
  - `Through`: a vertical line the full height of the row, so lines of
    rows above and below join;
  - `Middle`: the vertical line full height and a horizontal one from
    it at the row's middle to the end of the second cell;
  - `Last`: the vertical line from the top to the corner, a quarter
    circle (radius 4 px, a `Shape::Curve`) into the horizontal line to
    the end of the second cell;
  - `Past`: nothing.
  A context row's guides (a query) take 50 % alpha. Used by every tree
  picker: git status and the symbol outline.
- **Drawn diagnostic connectors**: `inline_diagnostics` puts spaces in
  a virtual row where it puts `│`, `├─ `, `└─ ` today, and lists the
  connectors on the row (`VirtualRow::guides`: byte offset of the
  connector's cell, `Through` / `Branch` / `Last`, its role).
  `EditorPane` draws them from the shaped line's carets in the
  severity's color, 1 px: `Through` a full height vertical line in the
  cell's middle, `Branch` that and a horizontal line at the middle to
  the end of the connector's two cells, `Last` the rounded corner as
  above. The row above the first virtual row (the code line) is not
  drawn into; the first row's lines start at its top.
- **Theme**: `tree-guide` color key (`[colors]`, theme `[ui]`), default
  the status text color's value at the contrast the text guides have
  today in `dark` (checked when implemented); `Theme::tree_guide`.
- **Docs**: `ui.md` (picker guides, pane connectors), `editing-model.md`
  (inline diagnostics rows), `config.md` (color key), `CHANGELOG.md`.

Out of scope:

- Markdown quote bars and horizontal rules in popups (not asked).
- Indent guides in the text, which Glyph does not draw.
- Box borders, separators and the git log graph: already shapes.
- Guides for the explorer (one directory at a time, no tree).
- The git status groups' look: change [201](201-git-status-groups.md).

## Sources of truth

- `crates/glyph-editor/src/picker/tree.rs` (`LAST`, `MIDDLE`,
  `THROUGH`, `PAST`, the leads), `inline_diagnostics.rs` (connector
  layout), `rows.rs` (`VirtualRow`).
- `crates/glyph-ui/src/picker.rs` (rows, inline cells), `pane.rs`
  (virtual rows), `graph.rs` (segments and curves in a row, pixel
  snapping).
- `crates/glyph-render/src/scene.rs` (`Shape::Segment`, `Curve`).
- VS Code and JetBrains tree indent guides; lsp_lines for the
  connector layout.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Which lines | Picker tree guides and inline diagnostic connectors | Maintainer's pick; Markdown quotes and rules stay text |
| Shape | 1 px lines, last child's corner rounded (radius 4 px) | Maintainer's pick of the three shown |
| Where the shapes come from | Editor gives guide parts, UI draws them | Editor stays free of pixels, as the git log's `Row` and `graph::draw`; tests on parts stay text-free |
| Text in place of a guide | Spaces of the same cells | Layout, cutting, matching and caret positions stay as they are |
| Color | New `tree-guide` key for picker guides; connectors keep the severity color | Guides need a quieter color than dim text once they are continuous lines; connectors tell the severity today |
| Pixel snapping | Vertical lines on physical pixel centers | A 1 px line between pixels draws as two half-bright pixels |
| Version bump | Next patch, untagged | Changes the look only; no key, command or default behaviour users rely on |

## Files created / modified

Created:

- `docs/plans/changes/202-drawn-tree-guides.md` (this file)
- `crates/glyph-ui/src/guides.rs` (parts to shapes, shared by the
  picker and the pane)

Modified:

- `crates/glyph-editor/src/picker/tree.rs`, `picker/item.rs`
  (`CellStyle::Guides`), `git_tree.rs` and `symbols.rs` (tests),
  `inline_diagnostics.rs`, `rows.rs` (`VirtualRow::guides`)
- `crates/glyph-ui/src/lib.rs`, `picker.rs`, `pane.rs`, `theme.rs`
- `crates/glyph-config/src/config.rs`, `themes/dark.toml`
- `crates/glyph/src/app.rs` (theme conversion)
- `crates/glyph-ui/tests/` snapshots and `png`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `editing-model.md`, `config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Guide parts

1. `Guide` parts in `picker::tree` and `CellStyle::Guides`; tree tests
   read the parts.
2. Connectors in `inline_diagnostics` as `VirtualRow::guides` with
   spaces in the text.

## Phase B — Drawing

1. `guides.rs`: a part in a cell box to segments and curves, snapped.
2. Picker rows and pane virtual rows draw them; `tree-guide` key
   through config, theme file, conversion and `Theme`.

## Phase C — Docs

1. Docs, changelog, version, roadmap, plan status.

## Tests

- `picker::tree`: parts of nested, last, folded and context rows.
- `inline_diagnostics`: connector parts and offsets for stacked,
  nested and wrapped messages, tabs and wide graphemes before the
  column; text has spaces in their place.
- `guides.rs`: shapes of each part at scale 1 and 2, snapped x, the
  corner's curve.
- Config tests: `tree-guide` parsed, layered, listed.
- Scene snapshots: outline and git status trees, inline diagnostics
  with stacked connectors; a png at scale 2 of a picker tree.
- `make ci`.

## Definition of done

- Guides and connectors drawn as above, no box-drawing characters left
  in tree rows or diagnostic rows.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)`: **Changed** "Tree guides in the git
  status and outline pickers and the inline diagnostics' connectors are
  drawn as thin lines with rounded corners instead of box-drawing
  characters." and **Added** "`tree-guide` color key."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Shapes are not clipped: a pane scrolled by part of a row could draw
  connectors over the tab bar or breadcrumbs; draw only rows fully
  inside the pane, or clip, as the git log gutter does with whole rows.
- A horizontal guide line touching the fold marker or icon at small
  font sizes: end it a pixel before the next cell.
- Proportional fallback fonts: cells are taken from the shaped line's
  carets, so the line follows the text even when spaces are not one
  cell wide.
- Copying or selecting virtual rows, if anything reads their text:
  check nothing relied on the box-drawing characters.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Picker parts `Through` / `Past` / `Middle` / `Last` and connectors `Through` / `Branch` / `Last` | One `glyph_editor::Guide` (in `rows.rs`) for both, `Middle` for a branch; `VirtualRow::guides` holds `RowGuide { byte, guide, role }` | A branch and a middle child are the same shape in the same two cells; one type, one drawing |
| Parts in a `CellStyle::Guides` cell | `CellStyle::Guides { context }` and a new `Cell::guides` field (`Cell::guides(parts, context)`) | `CellStyle` is `Copy`; the parts of a deep row do not fit in it |
| Snapped to a physical pixel center | Width one logical pixel rounded to whole physical pixels, edges on physical pixel edges | A centered line is crisp only at odd physical widths; at scale 2 a 1 px line is 2 physical pixels and must sit between them |
| Scale not named | `scale` added to `FrameInput` and `Frame` (`compositor.rs`, `component.rs`, the benches) | Snapping needs the window's scale; components did not have it |
| Draw only rows fully inside the pane, or clip | Straight lines cut to the list or pane rect, a corner outside it left out | A half-scrolled row keeps its lines up to the edge instead of losing them |
| Tests read the parts | `Guide::sketch`, `Guide::connector`, `Cell::sketch`, `VirtualRow::sketch` give the old box-drawing text, so the tree and diagnostics tests keep reading rows as text | Readable expectations; the parts are asserted separately |
| A png of a picker tree | The png helpers moved from `tests/graph.rs` to `tests/common/png.rs`; the tree png is `tests/guides.rs` (`guides_2.png`) | Shared by both png tests |
| `tree-guide` default checked when implemented | `#6f737a` | Between the box and the status text color: continuous lines read heavier than the font's thin glyphs did |

## Status

Done in 0.11.49 (untagged): guides and connectors drawn as lines,
`tree-guide` color key, docs and changelog updated, `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Markdown quote bars and horizontal rules in popups | Not asked | A follow-up change if wanted |
