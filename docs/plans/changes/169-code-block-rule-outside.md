# Change 169 Implementation Plan — Cursor block rule outside the box

The dashed rule beside the cursor's code block runs one pixel inside
the box's left edge (change [153](153-sibling-block-gaps.md)). A box's
left edge is a cell before its indent but never left of the text area
(`Place::edges`), so a block at indent 0 has its edge on column zero
and the rule is drawn over the first character of each of its rows.
The maintainer asked for the rule outside the block.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (code blocks), changes
[132](132-code-blocks.md), [153](153-sibling-block-gaps.md).

## Scope recap

In scope (`glyph-ui`, `code_block.rs`, `pane.rs`):

- **Rule outside**: the rule's right edge one pixel left of the
  cursor block's left edge, at every depth. A nested block's rule
  lies on its parent's tint, half a cell or more wide there; a block
  whose edge is the text area's left edge (indent 0, or cut off
  scrolled sideways) has its rule in the gutter's last cell, the gap
  between the diff column and the text.
- **Clip**: the pane clips the rule to the text area widened left by
  that gap cell when the view has a gutter; without one, to the text
  area, as now.

Out of scope: the rule's color, width, dashes; box edges and padding;
the gutter layout.

## Sources of truth

- `crates/glyph-ui/src/code_block.rs` (`rule`, `Place::edges`,
  `RULE_WIDTH`), `crates/glyph-ui/src/pane.rs` (`code_blocks`),
  `crates/glyph-ui/src/gutter.rs` (`Gutter::width`: diff column, then
  one cell of gap), `crates/glyph-ui/src/panes.rs` (gutter drawn
  before the text into the same layer, so the rule shows on top of
  `gutter-background`).
- `docs/architecture/ui.md`, code blocks section.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core fix | Maintainer: the rule covers text; a fix to existing behaviour |
| Placement | Outside the box, 1 px gap, at every depth | Never covers text, no text shift when `code-blocks` toggles (padding before column zero would move every line and cost a column), one rule for every depth |
| Indent 0 | In the gutter's trailing gap cell | The only room left of column zero; the gap is a cell wide, the rule 3 px of it, a few px clear of the diff column; grey dashes read apart from solid colored diff marks |
| Cut box (scrolled sideways) | Same rule: in the gutter gap | Its left edge is the text area's edge, so outside lands in the gap, marking the block still runs on |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-ui/src/code_block.rs` (`rule` x, doc comment, unit
  test).
- `crates/glyph-ui/src/pane.rs` (rule clip).
- `crates/glyph-ui/tests/scene.rs` (rule left of the text).
- `docs/architecture/ui.md` (rule placement), `CHANGELOG.md`, root
  `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Rule outside, clip, tests, `make ci`

`rule` puts each dash at `edge.left - 1 - RULE_WIDTH`; the pane widens
the clip over the gutter's gap cell; tests as below; `make ci`.

## Tests

- `code_block.rs`: the nested rule test moves to the new x; a block at
  indent 0 gets its rule left of the box's left edge.
- `scene.rs`: with code blocks on, the cursor in a top-level block
  (indent 0), every rule quad's right edge is left of the text area's
  left edge and inside the gutter; the existing
  `only_the_focused_view_rules_its_cursor_block` passes.

## Definition of done

- The rule is drawn left of the cursor block's box at every depth and
  never over text; at indent 0 it shows in the gutter gap.
- Version (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- The pane may not know whether its view has a gutter; if it does
  not, the gap cell is read from the gutter's layout, not assumed.
- A gutter narrower than a cell (a pane clamped very narrow,
  `min(area.width)` in `panes.rs`): the widened clip must not reach
  past the gutter's left edge.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files: `code_block.rs`, `pane.rs`, `scene.rs` | Also `gutter.rs`: `Gutter::gap` (the trailing cell, used by `width`) and `gap_for` (none in the git log, at most the gutter's width) | The open risk: the pane reads the gap from the gutter's layout instead of assuming a cell |
| Tests as listed | Also four scene snapshots updated: only the rule's x moves, 4 px left | Existing snapshots record the rule |

## Status

Done in 0.11.24 (untagged). `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
