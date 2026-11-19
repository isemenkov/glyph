# Change 153 Implementation Plan — Gaps between sibling code blocks

Two code blocks of one depth that follow each other draw in the same
tint and touch: consecutive siblings (`fn a {…}` then `fn b {…}`) meet
where the first one's end gap unit and the second one's start gap unit
([147](147-code-block-vertical-padding.md)) touch, and an `if` block
runs straight into its `} else {` block, which takes the shared row
and leaves the `if` block no gap at all. Only the rounded corners
([152](152-code-block-corners.md)) tell them apart. This change puts
one gap unit between siblings, showing the box around them (or the
background), the same step a nested box keeps from its parent. It
also retunes the cursor block's dashed rule: longer dashes with
shorter gaps, in a lighter color. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes) (code block slices and rule)
and [editing-model.md](../../architecture/editing-model.md#editor-state)
(gap units).

## Scope recap

In scope:

- **Separator unit** (`glyph-editor`, `code_block.rs`, `rows.rs`): at
  a line boundary where the outermost block ending above and the
  outermost block starting on the line have the same depth (siblings
  under one parent, or both top level), the gap gets one more unit
  between the ending and starting units. `ViewRows::gap` returns it
  as a third count; the existing caps on ends and starts stay (at
  most `MAX_GAP` = 2 of them), so a boundary has at most 3 units.
  Scroll math reads units through `gap`/`units`, so it follows.
- **`} else {`**: a block whose last line is the first line of a
  block of the same depth now ends above that line, like any sibling:
  its last row is the row before, it gets its end unit, then the
  separator, then the later block's start unit above the shared row.
  `Edges` stops leaving such ends out; `covers` in `glyph-ui` treats
  the shared row as the later block's only. A block whose last line is
  the first line of a deeper block (a child opening on its parent's
  closing line does not happen in trees; by indentation it does not
  either) keeps today's rule.
- **Drawing** (`glyph-ui`, `code_block.rs`, `pane.rs`): `Screen::gaps`
  and `Place::gaps` carry `(ends, between, starts)`; a separator
  slice shows the blocks covering both sides only, so the parent's
  tint (or nothing) fills it and the siblings round their corners at
  it as at any run's end.
- **Rule**: each dash covers three quarters of its row, an eighth of a
  line down (15 px dash, 5 px gap on a 20 px line; was half a line,
  a quarter down). `code-block-scope` default `#868a91` (Dark's `hint`
  gray; was `#6f737a`, the whitespace gray, too faint on the tints).
- **Docs**: `ui.md`, `editing-model.md`, `config.md` (default),
  `CHANGELOG.md`.

Out of scope:

- Dashes in the gap units (the rule stays per row).
- A config key for the separator.
- Separators between blocks of different depths (they already differ
  in tint and step in by half a cell).

## Sources of truth

- `crates/glyph-editor/src/code_block.rs` (`Edges`, `Chunk`,
  `BlockEdges::at`), `rows.rs` (`ViewRows::gap`, `units`, `MAX_GAP`).
- `crates/glyph-ui/src/code_block.rs` (`Place`, `slices`, `Unit`,
  `shown`, `covers`, `rule`), `pane.rs` (`Screen`, `code_blocks`),
  every other reader of `Screen::gaps`.
- `crates/glyph-config/themes/dark.toml`, `src/config.rs` and
  `crates/glyph-ui/src/theme.rs` (`code_block_scope` defaults).
- `crates/glyph-editor/tests/code_blocks.rs` (the `RUST` nested scene
  with `} else {`), `crates/glyph-ui/tests/scene.rs` snapshots.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer asked to fix the look; refines core code blocks (146, 147, 152) |
| Separator size | One gap unit (a quarter line) | Maintainer: same as a block's inner gap; equals the vertical step a nested box keeps from its parent |
| What shows in it | The blocks covering both sides: parent's tint or background | Reads as two boxes on their parent, like nested boxes do |
| Separator as layout unit, not carved from the end/start units | Extra unit | Keeps both siblings' padding equal to every other box's; costs a quarter line per sibling boundary |
| Sibling test | Outermost ending and outermost starting block of the same depth | Cheap from the chunk's ranges; covers `}` then `fn` and `}}` then `fn` alike |
| `} else {` | Earlier block ends above the shared row, gets end unit, separator, later block's start unit | Same look as consecutive siblings; today the two read as one box |
| Dash | Three quarters of a row, an eighth down | Shorter gaps (a quarter line within a row) while dashes stay put on scroll |
| Rule color | `#868a91` | Lighter than `#6f737a`, still under the text color; already in Dark's palette |
| Version bump | Next patch, untagged | Look change; no key, command or binding changes. A few fewer rows fit with many sibling blocks; called out in the changelog |

## Files created / modified

Created:

- `docs/plans/changes/153-sibling-block-gaps.md` (this file)

Modified:

- `crates/glyph-editor/src/code_block.rs`, `rows.rs` (separator
  unit, `} else {` ends; unit tests), `tests/code_blocks.rs`
- `crates/glyph-ui/src/code_block.rs` (slices, `shown`, `covers`,
  rule; unit tests), `pane.rs` and other `Screen::gaps` readers,
  `theme.rs`
- `crates/glyph-config/themes/dark.toml`, `src/config.rs`
- `crates/glyph-ui/tests/scene.rs` and snapshots
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `editing-model.md`, `config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Editor

1. `Chunk` keeps, per boundary line, whether the outermost ending and
   starting blocks have one depth; ends of blocks closing on a
   same-depth block's first line are kept.
2. `BlockEdges::at` and `ViewRows::gap` return `(ends, between,
   starts)`; `units` sums them.
3. Tests: consecutive siblings and `} else {` give `(1, 1, 1)`;
   nested end then sibling (`}}` then `fn`) caps ends as before plus
   one; parent and child boundaries give no separator; scrolling
   with separators keeps the cursor on screen.

## Phase B — Drawing

1. `Screen::gaps` triple; every reader updated (gap height in units
   sums the three).
2. `slices` emits the separator unit between end and start units;
   `shown` puts in it only blocks covering both sides; `covers` gives
   a shared `} else {` row to the later block alone.
3. `rule`: dash 3/4 line, 1/8 down.
4. Defaults of `code-block-scope` in `dark.toml`, `config.rs`,
   `theme.rs`.

## Phase C — Finish

1. Snapshots updated; the nested Rust scene rendered to PNG at scale 1
   with a throwaway test (not kept) and looked at; docs, changelog,
   version; `make ci`.

## Tests

- `glyph-editor` unit and `tests/code_blocks.rs`: gap triples above;
  the `RUST` scene's `} else {` boundary gets a separator; the `if`
  block's last row is the one above `} else {`.
- `glyph-ui` `code_block.rs` unit: the separator slice shows the
  parent's color only, or nothing at top level; siblings get bottom
  and top corners at it; every pixel filled once with separators; the
  rule's dashes are 3/4 line high, 1/8 down.
- Scene: snapshots of the nested Rust scene and two top-level
  functions in a row.

## Definition of done

- Siblings and `} else {` blocks separated by one gap unit in the
  parent's tint, with their corners; rule dashes 3/4 line in
  `#868a91`; in the snapshots; `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `ui.md`, `editing-model.md` and
  `config.md` updated.

## Open risks to watch during implementation

- `} else {` ends: the `if` block's lines still include the shared
  line for folding and motions; only drawing and gaps treat it as
  ending above. Watch that `Editor::code_blocks`' cursor block lookup
  on the shared line still picks the later block.
- Indentation blocks (no tree): sibling detection must give the same
  answer from the chunk's ranges; tested with a plain-text scene.
- Separator units shift rows: snapshots of earlier scenes with code
  blocks on change; checked by eye, not just accepted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `} else {` rule for a later block of the same depth | For a later block no deeper (same depth or shallower) | `if a { if b { … }} else {`: the inner block ends on the shared line too; ending it above with its parent keeps the boxes nested |
| Separator wherever the outermost ending and starting blocks share a depth | Only when no virtual rows lie between the end and start units | Virtual rows already part the boxes; the units sit on either side of them |
| — | One-line blocks never end above their line | Guards the line above a block's first, which is not its own |

## Status

Done in 0.9.5 (untagged). The nested Rust scene rendered to PNG at
scale 1 shows the parent's tint between the `if` and `else` boxes,
each with its corners, and the rule of the `if` block stopping above
`} else {`.

| Deferred | Why | Where it would go |
|---|---|---|
