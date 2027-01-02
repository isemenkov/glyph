# Change 394 Implementation Plan — Text inside its box, lines beside it

Change request: in a conversation with an agent the text of blocks ignores
their size. That of inner blocks is drawn out of them. Code blocks have the
same problem. The vertical line of a failed block touches the block, with no
gap between them; the other lines are to be checked too.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#editor-state) (soft
wrap, code blocks), [ui.md](../../architecture/ui.md),
[agents.md](../../architecture/agents.md#looks-of-blocks) and changes
[125](125-soft-wrap.md), [132](132-code-blocks.md),
[146](146-code-block-style.md), [385](385-conversation-in-blocks.md).

## What happens now

- **Right**: lines wrap at the width of the whole text area
  (`Editor::wrap_of`), but the right edge of a box is one cell further in for
  each depth (`Place::edges` in `glyph-ui`). Text runs over the edge by up to a
  cell for each box around it.
- **Left**: every row of a line after its first starts at x 0, but a box
  starts further right. In a conversation an inner box starts half a cell in
  for each depth; in a source file one cell before the indent of its first
  line, so there the rows after the first may lie far outside.
- Seen in the snapshot `every_block_in_boxes_in_a_narrow_window`: the text
  area is 70.8 to 300, the box of a call ends at 291.6, the one of its
  command is 75.0 to 283.2, and the rows of that command start at 70.8 and
  may reach 299.
- **Without wrapping** (source files with `soft-wrap` off, the default): boxes
  stay as wide as the view while the text is scrolled under them. Text is cut
  only at the edge of the text area (`TextRun::clip`), so a long line runs on
  over the right edge of each box around it. Scrolled sideways, nested boxes
  still start half a cell in from each other (`Place::edges`), so text shows
  left of the inner ones. Scrolling to the cursor (`FollowX`) goes by the
  whole text area as well.
- Tables of rendered Markdown are fitted to the whole width as well
  (`Editor::rendered_of`), though they lie in a box.
- **Lines beside boxes**, from the code:

  | Line | Width | Gap to what it marks |
  |---|---|---|
  | Bar of a failed call, a prompt, a question that waits (`agent_marks`) | 3 px | none, with `code-blocks` off too |
  | Dashed rule of the cursor's block (`code_block::rule`) | 2 px | 1 px; beside an outermost box at the edge of the text it lies in the place of the bar, which is drawn later and hides it |
  | Marks of git changes and conflicts (`gutter.rs`) | 3 px | a cell and 1 px; nothing to do |

- Conversations always wrap; other documents with `soft-wrap` on.

## Scope recap

| Part | After this change |
|---|---|
| Right edge | A line in boxes wraps before the right edge of the innermost one |
| Left edge | The rows after the first start at the indent of their line, so inside its box |
| Code fences, quotes and tables in answers | The same; a table too wide for its box is shown as written, as one too wide for the view is today |
| Source files with `soft-wrap` on | The same |
| Source files with `soft-wrap` off | A long line is cut at the right edge of its innermost box, and scrolling sideways shows the rest. Boxes whose left edge is scrolled off all start at the edge of the text |
| Bars beside blocks | 3 px of background between bar and block |
| The cursor's dashed rule | The same gap, in source files too; where a box lies closer to the one around it, the rule is in the middle between their edges |

Out of scope: the default of `soft-wrap`; a sign that a line goes on; lines
in no box; views with
`code-blocks` off; the diff side by side, which has no boxes; the look of the
boxes.

## Sources of truth

- `glyph-editor`: `wrap.rs` (`breaks`, `x_at`, `offset_at`, `WrapCache`),
  `rows.rs` (`ViewRows`), `editor/rows.rs` (`wrap_of`, `layout_of`),
  `code_block.rs` (`Edges`, `Chunk`), `line_map.rs`, `markdown_view.rs`.
- `glyph-ui`: `code_block.rs` (`Place::edges`), `pane.rs` (`Screen`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, proposed; the maintainer confirms it with this plan | A fix of how core features are drawn |
| What gives way | The text, not the boxes | Boxes as wide as the view would lose the steps that show what is inside what |
| Width of a line | The text area less one cell for each box around it, as the box is drawn, and less half a cell of room | Text that touches the edge reads badly |
| Long lines without wrapping | Cut at the box, with all that is drawn on them: selections, search hits, underlines, hints, diagnostics after the line, the cursor | The other way, a box that grows to the edge of the view when a line in it is too long, would change its width while scrolling down; change 146 left widths that go by the text |
| What the cut costs | One cell of text less for each box around a line, in views where lines are longer than that | Nothing is lost: the cursor and sideways scrolling reach all of it |
| Scrolling sideways | The cursor's line goes by the edge of its box, and the most that can be scrolled shows the end of each drawn line inside its box | Else the cursor or the last chars could stay under the cut |
| A click right of the box | Goes to the last char shown on the row | Never to one that is not seen |
| Left edge when scrolled | No cut there: boxes scrolled past their indent start at the edge of the text. Unscrolled, as today | A line with less indent than its block, as in a long string, would lose its start to a cut |
| Where the rule lives | One function in `glyph-editor` for the right edge at a depth, used by wrapping, cutting, scrolling and drawing | The two cannot part again |
| Rows after the first | Start at the white space their line starts with, at most half of the line's width | Inside the box in conversations and in source files; a deep indent leaves room for text |
| How they are moved in | As cells in the map of the drawn row (`LineMap`), as inlays are, not in the text | Cursor, clicks, selections, search hits and labels go through that map already; search and copy see no added char |
| Room for the bars | In the last cell of the gutter, where they are now, further left. In a cell too narrow for bar and gap the gap gives way first | No text moves and no width is lost |
| Gap of bars and rule | One function for both | They look alike and cannot part |
| Cursor in a block with a bar | The rule's dashes are drawn on the bar | Two lines with gaps do not fit in one cell; today the bar hides the rule, so nothing shows which block holds the cursor |
| Lines in no box | As today | Not asked for |
| Narrow views | At least one grapheme on a row, as today; boxes deeper than the width allows never make it 0 | No loop and no empty rows |
| Setting | None | Nobody wants text outside its box |
| Dependencies | None | |
| Version bump | Next patch, untagged | A fix: no key, command or setting changes |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/{wrap,rows}.rs`, `editor/rows.rs` | Width and indent for each line; both in the key of the wrap cache |
| `crates/glyph-editor/src/code_block.rs`, `code_block/tests.rs` | The depth of a line from the kept edges; the right edge at a depth |
| `crates/glyph-editor/src/{line_map,markdown_view}.rs` | The indent of a row; the width for tables |
| `crates/glyph-editor/src/{view,mouse}.rs`, `editor/views.rs`, `edit/label.rs` | Scrolling sideways, clicks and labels by the edge of the box |
| `crates/glyph-editor/src/lsp/inline_diagnostics.rs` | Columns under rows that are moved in |
| `crates/glyph-ui/src/{code_block,pane,panes}.rs` | The shared right edge; rows drawn at their indent; the gap of bars and rule; text and marks cut at the box |
| `crates/glyph-editor/tests/`, `crates/glyph-ui/tests/{agent,scene,hit}.rs` with snapshots | Tests |
| `docs/architecture/{editing-model,ui,agents}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The right edge

The depth of a line, its width, the cache, tables.

## Phase B — The left edge

Rows after the first at the indent of their line: breaking, drawing, motions
by x, clicks.

## Phase C — Without wrapping

The cut at the right edge, the left edge when scrolled, scrolling to the
cursor, the most to scroll, clicks, labels.

## Phase D — Lines beside boxes

The gap of the bars and of the cursor's rule.

## Phase E — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Inside**: for each drawn row of a line in boxes, the text lies between the
  edges of its innermost box: a conversation with every block, a code fence,
  a quote and a table in an answer, nested blocks of a source file, each in a
  wide and in a narrow view. Fails before the change.
- **Breaking**: an indent, one wider than half the width, tabs, wide chars,
  a word longer than a row, a view of a few cells with five boxes.
- **Following**: an answer that streams in and opens a fence, a new tree,
  details after `ret`, `code-blocks` and `soft-wrap` off and on, a resize. The
  cursor's row stays in view, and a conversation at its end stays there.
- **Going through rows**: `j` and `k`, a click on each row and left of its
  text, a selection, a search hit and a label on a row that is moved in, an
  inlay and a diagnostic there.
- **Without wrapping**: a long line in no box, in one and in three, unscrolled,
  scrolled in part and to its end; a selection, a search hit, an underline, a
  hint and a diagnostic after the line over the edge; the cursor moved to the
  end and back stays inside the box; the last char of the longest line can be
  reached by the wheel; a click right of the box; labels only on chars that
  show; a line with less indent than its block keeps its start.
- **Lines beside boxes**: the gap of each bar and of the rule, beside an
  outermost box, an inner box of a conversation and a nested block of a source
  file; `code-blocks` off; a small font; the bar still runs along the gaps of
  its box; the rule shows on a bar; the marks of git changes stay apart from them.
- **As before**: lines in no box, views with `code-blocks` off, the diff side by
  side, text copied from wrapped rows.
- The benches of a frame and of a key (`glyph-bench`) with wrapping and boxes,
  before and after.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui
  -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- No wrapped text in a box crosses its left or right edge.
- Without wrapping no text crosses the right edge of its box, and scrolled
  sideways none shows left of one; each char can still be scrolled to.
- No bar or rule touches the block it stands beside.
- Cursor, clicks, selections, search and copy work on those rows as on others.
- Frames and keys are not slower beyond the noise of the benches.
- `CHANGELOG.md` entry (**Fixed**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The depth of a line must be the same whichever lines are asked for, or rows
  jump while scrolling. Without a grammar the blocks come from indentation,
  found piece by piece.
- Boxes now change how many rows a line has, so a new tree or a piece of an
  answer may move what is on screen. What holds the view when Markdown is
  rendered again has to hold it here.
- The wrap cache starts over on a new width. With a width for each line it has
  to keep them side by side.
- Rows drawn in one text run share its clip. Runs have to be split where the
  depth changes, which makes more of them: the 4K benches of nested source
  decide whether the clip goes to the lines instead.
- Cells in front of a row may show in places that take every entry of the map
  for a hint or a stand-in: selections, the caret at the start of a row. If
  that gets fragile, the row gets an x of its own instead.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The indent of a row as cells among the entries of its `LineMap` | A number of its own in the `LineMap`, drawn as spaces | The open risk: places that take every entry for a hint or a stand-in need no exception |
| A text run is split where the depth changes | Only where a row really reaches over its box | Most frames keep their runs as they were |
| Inline diagnostics get their columns under rows that are moved in | Their rows also end at the edge of the box | They lie in the box as well, and ran over its edge |
| Only a new tree or a piece of an answer may move what is on screen | Switching `code-blocks` and a new tab width hold the cursor's row too (`Editor::reflows`, `reflowed`) | With wrapping both now change how many rows a line has |
| Changes in `mouse.rs`, `editor/views.rs` and `editor/rows.rs` | None needed; `editor/highlight.rs` changed instead | Clicks go through `ViewRows` and the drawn rows; what holds the view after a parse is called there |
| Frames and keys not slower beyond the noise of the benches | 1 to 4 % slower, 2 to 13 µs, in six runs of the old and the new build in turn, also with no boxes on screen (`code_blocks_4k` 116.5 → 118.8 µs off, 221.6 → 229.2 µs on; `wheel_wrapped_4k` wrapped 511.9 → 524.6 µs) | The first version was up to 7 % slower; what is left is a depth and a cut for each drawn row |

## Status

Done, but for the run on `CI` and a look at it in the window. Landed as 0.14.13
(untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| A look at it in the window | The tests check the drawn scenes, not the screen | The maintainer's next use |
| A green `CI` | It runs on a push | Right after the push |
