# Change 147 Implementation Plan — Vertical padding in code blocks

Change [146](146-code-block-style.md) gives code block boxes room on
the left and right; above and below, a box still starts at its first
line's top and ends at its last line's bottom, so a nested box's edge
touches the text of the line above and stacked boxes meet edge to
edge. This change adds a gap of a quarter line height between rows
where a box starts or ends, so each box has room above its first line
and below its last. Rows are then no longer one line height apart: a
view's rows get heights, and everything that maps rows to pixels and
back (drawing, gutter, hit tests, scrolling, the scrollbar, popups,
the IME area) goes through them. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes),
[editing-model.md](../../architecture/editing-model.md#editor-state)
(view rows, scrolling) and [render.md](../../architecture/render.md)
(text runs).

## Scope recap

In scope:

- **Gap model** (`glyph-editor`): heights in quarter rows, integers,
  so scroll math stays exact. A row is 4 units; before a drawn row
  sits a gap of 1 unit per code block whose first line starts on that
  row (the line's first row, after its virtual rows) plus 1 unit per
  block whose last row is the row before, at most 2 units per
  boundary. No gaps inside a wrapped line, none with code blocks off,
  none in views that draw no code blocks (git log, pickers, previews,
  panels). Gaps come from the same block list `Editor::code_blocks`
  gives, so drawing and scrolling agree.
- **View rows** (`glyph-editor`, `rows.rs`, `ViewRows`): walks
  measured in units: `forward_units(top, units)`, `backward_units`,
  the units between two tops. `View::height` stays in rows of the pane
  (what `set_view_size` gets) and is read as `height × 4` units.
- **Scrolling** (`scrolled_top`, scroll-off, page and half-page moves,
  `zz`/`zt`/`zb`, `set_blocks` keeping the cursor on screen, the
  git log fit): count units instead of rows, so the cursor stays on
  screen with gaps above it. Page moves keep moving by rows of the
  pane (a page is still `height` rows of text, the screen shows a
  few fewer).
- **Screen** (`glyph-ui`, `pane.rs`): `Screen` gets each drawn row's
  y (prefix sums of rows and gaps from the area's top padding) and
  draws rows while they start inside the area. `line_y`, `Rows::y`,
  `gutter::row_y` and every `n × line_height` in pane, gutter, panes
  and dock panes go through it.
- **Text** (`glyph-render` unchanged, `glyph-ui`): a view's
  `TextRun` is split at each gap into runs of consecutive rows, each
  with its own origin; the renderer already draws runs one line
  height apart.
- **Code block boxes** (`code_block.rs`): a box's top moves up into
  its own gap units above its first row, its bottom down into the gap
  below its last row; nested boxes starting or ending on one boundary
  share its units outermost first, so an outer box shows above an
  inner one. Spans, corners and the rule of 146 follow.
- **Everything over the rows**: cursors, selections, search hits,
  diagnostics underlines, inline changes, conflicts, virtual row
  backgrounds, the current line, label jump labels, the gutter's
  numbers, signs, diff and conflict bars, `-` dashes, popups anchored
  to the cursor (completion, hover, signature), the IME cursor area.
  Highlights span their row only, not the gaps (the gap shows the
  box's color).
- **Hit tests** (`panes.rs`, `mouse.rs`): y to row through the row
  ys; a click in a gap goes to the row below it; autoscroll and wheel
  pixel deltas keep using the line height.
- **Scrollbar**: thumb size and position in units of the whole text
  would need gaps of every line; it keeps counting rows (a small,
  accepted mismatch, see risks).
- **Docs**: `ui.md`, `editing-model.md`, `render.md` (split runs),
  `CHANGELOG.md`.

Out of scope:

- A config key for the gap size or turning the gaps off apart from
  `code-blocks` itself.
- Smooth (pixel) scrolling.
- Gaps in the git log, pickers, previews, panels.
- A scrollbar measured in pixels with gaps.

## Sources of truth

- `crates/glyph-editor/src/rows.rs` (`RowMap`, `ViewRow`, `Top`),
  `editor.rs` (`scrolled_top`, `set_view_size`, `set_blocks`,
  `fit_git_log`), `code_block.rs` (`Editor::code_blocks`).
- `crates/glyph-ui/src/pane.rs` (`Screen`, `rows_in`, `line_y`,
  `Rows`), `gutter.rs` (`row_y`, `mark`, `old_mark`), `panes.rs`
  (`row`, `shown_at`, cursor rect), `dock_pane.rs`.
- `crates/glyph/src/mouse.rs`, `app.rs` (IME area).
- Change 146's geometry (padding, corners, fills).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Part of the restyle the maintainer asked for as core (change 146); off with `code-blocks` off |
| Gap size | ¼ line height per boundary and box, at most ½ line height per boundary | Visible room (5 px at 20 px lines) without spreading code; the cap stops `}}}}` or `f(g(h(` from opening a large hole |
| Units | Integer quarter rows in the editor | Exact scroll math and tests; pixels only in the UI |
| Gaps owned by | The editor, from its code blocks | Scrolling must see the same gaps the UI draws; the UI only places them |
| Page size | Still `height` rows of text | Keeps `ctrl-f`/`ctrl-d` predictable; the extra rows the gaps push off show on the next page |
| Scrollbar | Rows, gaps not counted | Counting gaps needs the blocks of the whole text every frame |
| Click in a gap | The row below | The gap is the top of the box that row's line opens |
| Version bump | Next patch, untagged | Look change; no key, command or binding changes. Fewer rows fit a screen with code blocks on; called out in the changelog |

## Files created / modified

Created:

- `docs/plans/changes/147-code-block-vertical-padding.md` (this file)

Modified:

- `crates/glyph-editor/src/rows.rs`, `editor.rs`, `code_block.rs`,
  tests in `crates/glyph-editor/tests/` (scrolling, code blocks)
- `crates/glyph-ui/src/pane.rs`, `gutter.rs`, `panes.rs`,
  `dock_pane.rs`, `code_block.rs`, `popup.rs` if anchors use row
  math; `crates/glyph-ui/tests/scene.rs`, `popups.rs`, snapshots
- `crates/glyph/src/mouse.rs`, `app.rs`
- `crates/glyph-bench/benches/frames.rs`, `typing.rs` if they build
  row ys themselves
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `editing-model.md`, `render.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Editor

1. Gaps from the view's code blocks; unit walks on `ViewRows`.
2. Scrolling, page moves, `set_blocks`, git log fit in units.
3. Editor tests: cursor stays on screen with gaps, scroll-off kept,
   no gaps with blocks off, the cap.

## Phase B — Screen and drawing

1. `Screen` row ys; every row-to-pixel site through them; text runs
   split at gaps.
2. Boxes grow into their gaps.
3. Gutter, popups, IME area.

## Phase C — Input

1. Hit tests through row ys; a click in a gap.
2. Mouse drag and autoscroll checked by hand and in tests.

## Phase D — Finish

1. Snapshots reviewed by eye at scale 1 and 2; the 4K code block and
   typing benches rerun (frame and key-to-frame must not regress
   beyond noise); docs, changelog, version; `make ci`.

## Tests

- Editor unit: gap units per boundary (start, end, both, nested,
  wrapped line, virtual rows above a first line, cap at 2); unit
  walks forward and back; `scrolled_top` keeps the cursor and
  scroll-off inside `height × 4` units with gaps; toggling code blocks
  off removes gaps and keeps the cursor on screen.
- UI unit: row ys; text runs split exactly at gaps; boxes cover
  their gap units, outer above inner on a shared boundary; highlights
  span rows, not gaps.
- Scene: nested Rust snapshot with gaps; cursor, selection,
  diagnostics and a completion popup over a padded view; gutter
  numbers aligned with their lines; the git log unchanged.
- Hit: clicks on a row, in a gap (goes below), on the last partly
  drawn row; drag selection across gaps.

## Definition of done

- Gaps drawn and scrolled as above; the screen never hides the
  cursor; snapshots reviewed; benches recorded; `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `ui.md`, `editing-model.md`,
  `render.md` updated.

## Open risks to watch during implementation

- Row math is spread over many sites (about 200 `line_height` uses);
  any one left on `n × line_height` misplaces something by the gaps
  above it. Grep for them in review; the scene tests with gaps catch
  most.
- Scroll math reads code blocks for rows off screen (between top and
  cursor): a long jump computes blocks for up to a screen of lines,
  as drawing already does; watch the key-to-frame bench.
- The scrollbar counts rows, so its thumb drifts by the gaps' share
  (a few percent in nested code).
- Gaps change while typing (a new `{` opens a block): lines below
  shift by a quarter row. Accepted as the cost of the padding; watch
  it by hand.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Gap before every drawn row | The first row on screen does not show its own gap | With it a row alone could not fit a view one row tall, and the cursor could leave the screen |
| Ends count every block whose last row is the row before | A block whose last line is another block's first (`} else {`) is not counted; it ends above that row | The later block is drawn on that row; counting the earlier one opened a gap inside the `else` box |
| Cap at 2 per boundary | At most 2, at least one unit of each kind when blocks end and start on one boundary | Neither box loses its room to the other |
| Gaps from `Editor::code_blocks` | From the same block lookup, cached per text version and tree in 64-line chunks (eight kept); with a grammar `Editor::code_blocks` reads its blocks from those chunks too | Scroll walks and every `Screen` of a frame would query the tree again otherwise; static frames cost as before |
| Key-to-frame bench within noise | `code_blocks_key_4k` on: 1.05–1.24 ms against 0.85 ms before (still far under the 4 ms key target); `code_blocks_4k` within noise | Each key changes the text, so the edges are looked up again and the walks read a gap per row; cutting hash lookups and re-clamping and sharing the tree queries took it from 1.8–2.3 ms down to this. Recorded for a follow-up |
| `zz` / `zt` / `zb` | No such commands; `goto_window_top` / `center` / `bottom` (H, M, L) count units | Those are the screen-relative moves Glyph has |
| `dock_pane.rs`, `popup.rs`, `crates/glyph/src/mouse.rs`, `app.rs`, benches changed | Unchanged | Docks and popups draw no code blocks; popups and the IME area take the caret, which follows the row tops; the binary's mouse code uses the line height only for wheel and autoscroll speed |
| Snapshots at scale 1 and 2 | Nested Rust snapshot updated; a throwaway PNG render at scale 2 checked by eye (not kept) | The snapshots are text dumps |
| Mouse drag and autoscroll by hand | A hit test of a drag across a gap; not run by hand | No interactive session in this run |

## Status

Done in 0.8.4 (untagged), 2026-11-18. Gaps in the editor's row walks
and scrolling, `Screen` row tops through drawing, gutter, hit tests and
the caret, boxes growing into their gap units; editor, UI, hit, popup
and scene tests; docs and changelog. `make ci`: fmt, clippy, 2687
tests and doc tests pass; `cargo deny` fails only on RUSTSEC-2026-0543
(`chrono` unmaintained, through `trash`), as in change 146.

| Deferred | Why | Where it would go |
|---|---|---|
| Scrollbar measured with gaps | Needs blocks of the whole text | A follow-up if the drift shows |
| Gap size key | Not asked | A follow-up if asked |
