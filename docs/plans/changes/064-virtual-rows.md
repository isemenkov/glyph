# Change 064 Implementation Plan — Virtual rows (S41a)

Let a view show rows that are not lines of the document: blocks of
read-only rows placed above a line (or below the last one). They take
screen rows, scroll with the text, show in the scrollbar, have no line
number and can never hold a cursor. The inline changes of change
[065](065-inline-changes.md) are the first user (deleted lines shown
above the change); the mechanism is generic so later features (inline
blame, LSP code lens) can use it. Nothing shows virtual rows yet in
this change except tests; it is the first half of S41 in
[055](055-phase-5-git.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#editor-state),
[ui.md](../../architecture/ui.md#panes),
[ui.md](../../architecture/ui.md#hit-testing).

## Scope recap

Today a view's rows are its lines: `View::top` is a line,
`scrolled_top` keeps the cursor line in `height` lines, the pane draws
lines `top..top + rows`, the gutter numbers them, the scrollbar counts
lines and hit testing maps a row to a line. With virtual rows, rows
and lines differ, so each of these moves to a row map.

In scope:

- **Blocks** (`glyph-editor`, `rows.rs`): `Block { line, rows:
  Vec<VirtualRow> }`, `VirtualRow { text: String, spans: Vec<Span> }`
  (spans: char range and a theme role). Placed **above** `line`;
  `line == len_lines` places it after the last line. Blocks come from
  providers per view (`Editor::blocks(view)`), sorted by line; this
  change adds the provider seam and a test provider only.
- **Row map** (`RowMap`, pure): from the blocks and the line count,
  `rows_total`, `row_of(line)` (the row of a line, after its block),
  `at(row) -> Row::Line(line) | Row::Virtual { line, index }`, in
  `O(log blocks)`, built once per (view, blocks generation, line
  count).
- **Scroll position**: `View::top` becomes a `Top { line, skip }`:
  the first shown row is row `skip` of the block above `line` (0 = the
  block's first row, block length = the line itself). `scrolled_top`
  counts rows: the cursor's line stays inside `height` rows with the
  scroll-off counted in rows, and a block above the cursor line is
  kept on screen with it when it fits (so the deleted lines show with
  the change they belong to). Mouse wheel and `scroll_view` move by
  rows; `scroll_view_to` and the scrollbar map rows.
- **Motions** stay on lines: `j`/`k`, page moves and goto line never
  land on a virtual row (they are not text). Page moves count rows.
  Sessions store `Top` as before as its line (the block may not exist
  on restore).
- **Drawing** (`glyph-ui`): `Rows` walks the row map: line rows as
  now, virtual rows with their text and spans (`Lines::push_colored`,
  so they are shaped and cached like lines), a full-width background
  quad per row from its role; selections, search hits, diagnostics and
  cursors only on line rows. The gutter leaves numbers and signs empty
  on virtual rows (the diff column of 061 may draw there: provider
  role). The scrollbar's `total` is rows; ticks map lines to rows.
- **Hit testing**: `Hit::Virtual { view, line, index }` for a virtual
  row; a click there puts the cursor at the start of `line` (the line
  the block is above); drag selection treats it as that line's start.
  `Panes`' stale check includes the blocks generation.
- **Docs**: `editing-model.md` (views, scrolling), `ui.md` (panes,
  gutter, scrollbar, hit testing), `CHANGELOG.md`.

Out of scope:

- Soft wrap (rows from one line); the row map is shaped so it can take
  it later.
- Virtual text inside a line (inlay hints).
- Any provider but the test one.

## Sources of truth

- `crates/glyph-editor/src/view.rs`, `editor.rs` (`scrolled_top`,
  `scroll_to_cursor`), `mouse.rs` (`scroll_view`, `scroll_view_to`),
  `crates/glyph-ui/src/pane.rs` (`Rows`), `gutter.rs`, `scrollbar.rs`,
  `hit.rs`, `panes.rs`.
- Zed's block map and Helix's virtual lines (`LineAnnotation`): prior
  art for blocks above a line and scroll anchors inside them.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Model | Blocks above a line, a row map, `Top { line, skip }` | One seam for every row that is not text; a scroll anchor inside a block keeps scrolling smooth through tall blocks |
| Cursor | Never on a virtual row | Virtual rows are not text; motions and edits stay line based and unchanged |
| Keep block with cursor | Yes when it fits | Deleted lines belong to the change below them; showing the change without them hides the point of the feature |
| Generic, not diff-only | Yes | Same work for blame or code lens later; diff-only would put the same changes in the same files again |
| Experiment | None for the mechanism | No user-visible behaviour without a provider; the diff provider (065) is the experiment. With no blocks every path is the current one |
| Version bump | Patch, `0.3.16`, untagged | Internal |

## Files created / modified

Created:

- `crates/glyph-editor/src/rows.rs`
- `docs/plans/changes/064-virtual-rows.md` (this file)

Modified:

- `crates/glyph-editor/src/view.rs`, `editor.rs`, `mouse.rs`,
  `session.rs`, `commands.rs` (page moves)
- `crates/glyph-ui/src/pane.rs`, `panes.rs`, `gutter.rs`,
  `scrollbar.rs`, `hit.rs`, `lines.rs`
- `crates/glyph/src/mouse.rs`
- `crates/glyph-bench` (scroll with blocks)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Row map and scroll

1. `Block`, `VirtualRow`, `RowMap` with property tests.
2. `Top`, `scrolled_top` in rows, wheel and scrollbar in rows, page
   moves, sessions.

## Phase B — Drawing and hits

1. `Rows` over the row map; gutter and scrollbar.
2. `Hit::Virtual`, drag, stale check.

## Phase C — Bench and docs

1. Bench, docs, changelog, version, roadmap, plan status.

## Tests

- `RowMap` properties: `at(row_of(line)) == Line(line)` for every
  line; rows total = lines + block rows; `at` is monotonic.
- Scroll: cursor line stays in view with blocks above, below, taller
  than the view; block kept with the cursor line when it fits; `j`/`k`
  never stop on a virtual row; page down over a tall block.
- Without blocks, every existing view, scroll and scene test passes
  unchanged.
- Scene snapshots: block at the top, middle, after the last line;
  gutter empty on its rows; selection spanning lines around a block
  draws only on line rows.
- Hit tests on virtual rows and drag across them.
- Bench: scrolling a 100 000-line file with 10 000 blocks; frame cost
  recorded.
- `make ci`.

## Definition of done

- Views with blocks scroll, draw, number and hit-test as above; with
  no blocks nothing changes.
- Version `0.3.16`, `CHANGELOG.md` `## [0.3.16] - <date> (untagged)`
  under **Changed**: "views can show read-only rows between lines
  (used by the upcoming inline git changes)."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `View::top` is read in many places (pane, LSP visible range, search
  centering, mouse); each moves to `Top` and some to rows. The largest
  part of the change; may need a deviation if a reader wants rows.
- Blocks changing while scrolled inside one (a diff result removes it):
  `Top` falls back to `skip = 0` of the line; no jump of the cursor
  line on screen beyond that block's height.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.16` | `0.5.2` | The plan predates 0.3.16 to 0.5.1; the next patch is 0.5.2 |
| `VirtualRow` spans: char range and a theme role | `RoleSpan` (bytes and the popups' `Role`) and `background: Option<Role>`, drawn in the role's color at a quarter alpha | Reuses the role set the UI already colors; bytes are what `ColorSpan` takes. 065 adds the diff roles it needs |
| Row map built once per (view, blocks generation, line count) | Built once per `set_blocks`; every query takes the line count | An edit changes the line count; this way it needs no rebuild |
| Provider seam `Editor::blocks(view)` pulling from providers | Providers push with `Editor::set_blocks(view, BlockSource, blocks)`; `Editor::blocks(view)` reads the merge | A push keeps the map built once per change, and the diff provider (065) already gets results as events |
| Page moves count rows (`commands.rs`) | Nothing changed | Glyph has no page moves for views yet; only panels page |
| `Lines::push_colored` changed (`lines.rs`), `crates/glyph/src/mouse.rs` | Unchanged; `Hit::Virtual` handled in `app.rs` | `push_colored` takes a `RopeSlice` from a `&str` as is; the click handling lives in `app.rs` |
| Cursor kept in view on every scroll | With no line inside the scroll-off band (a block taller than the view) the wheel leaves the cursor where it is, and `scroll_view_to` does not pull the block above the cursor back | Otherwise the wheel could not move through a tall block or would jump back to the block's top |
| `set_blocks` scrolls to the cursor | Only when the cursor's line was on screen before, never to show the block | A provider result must not move a view the user scrolled away from the cursor |
| Bench in `typing` | New `virtual_rows` bench, CPU frame only | Isolates scroll plus frame cost without the GPU |

## Status

Planned 2026-11-07. Implemented 2026-11-14 as 0.5.2 (untagged):
`RowMap`, `Top`, row-based scrolling, drawing, gutter, scrollbar and
`Hit::Virtual`; bench 581.5 µs median per scroll and 4K frame without
blocks, 592.6 µs with 10 000 blocks. `make ci` passed 2026-11-14.

| Deferred | Why | Where it would go |
|---|---|---|
| Soft wrap | Not asked for; row map is ready for it | Later change if asked |
| Inlay hints | Inside-line virtual text is another mechanism | Later change if asked |
