# Change 399 Implementation Plan — A gap before the dot of a call

Change request: in a conversation with an agent the colored dots inside
blocks have no gap to the left side of the block. Add some.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[the looks of blocks](../../architecture/agents.md#looks-of-blocks),
[soft wrap](../../architecture/editing-model.md#editor-state) and changes
[385](385-conversation-in-blocks.md), [394](394-wrapped-text-inside-boxes.md).

## What happens now

- The row of a call is written `- run ...`, and `Rendered::make` draws `●` in
  place of the `-`. Both stand in the first cell of the text.
- The box of a call starts at the edge of the text too (x 70.8 in the snapshot
  `every_block_in_boxes`), so the cell of the dot touches it.
- When such a row wraps, its further rows start at x 0 as well, under the dot.
- Calls of a helper agent start two cells in and have a gap already.
- What is under a call starts four cells in, in boxes of its own.

## Scope recap

Call in its box, `|` is the left edge of the box:

```
before                      after
|● run the tests · done     | ● run the tests · done
|for the whole project      |   for the whole project
|  ● read net.rs            |   ● read net.rs
|    $ cargo test           |    $ cargo test
```

| Part | After this change |
|---|---|
| Dot of a call | One cell right of the edge of its box |
| Its words | Move along, one space after the dot as now |
| Further rows of a wrapped call | Start under its words, not under the dot |
| Calls of helper agents | Move by the same cell, so they stay two cells further in |
| `code-blocks` off, Markdown as written | The same gap, before the `-` too |

Out of scope: commands, outputs and changes under a call; the text of prompts
and questions, which also starts at the edge of its box; the row with the step
at the end, the status boxes and lists, which have their own gaps.

## Sources of truth

- `glyph-editor`: `agent/conversation.rs` (`Transcript::dot`), `wrap.rs`
  (`Wraps`, `wraps`, `breaks`, `WrapCache`), `rows.rs` (`ViewRows::indent`,
  `lead`, `wraps_of`), `line_map.rs` (`LineMap::moved_in`),
  `lsp/inline_diagnostics.rs` (`drawn_column`).
- `glyph-ui`: `pane.rs` (`Screen`, its `indents`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, proposed; the maintainer confirms it with this plan | A fix of how a core feature is drawn |
| Size of the gap | One cell | Rows are laid out in cells. What is under a call stays further in than its words |
| How | The row is moved in when drawn, by the `indent` change 394 gave the rows after the first; now the first row of a call can have one too | Cursor, clicks, selections and search count past it already, and nothing is added to the text, so copies stay as they are |
| Not a space in the text | | It would get into search, copies and the looks that go by char |
| Not ` ●` in place of the `-` | | The cursor and selections on the mark would cover the gap too, and further rows would still start at the edge |
| Further rows | Under the words, at most half of the width in | Else they would touch the edge in place of the dot |
| Which lines | Those `Transcript::dot` names, whether rendered or not | One answer for dot and gap; switching the view of Markdown moves nothing |
| Setting | None | |
| Dependencies | None | |
| Version bump | Next patch, untagged | A fix: no key, command or setting changes |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/wrap.rs` | `Wraps` with the cells of the first row and of the others; `breaks` starts at the first; both in the key of the cache |
| `crates/glyph-editor/src/rows.rs`, `editor/rows.rs` | `ViewRows` knows the conversation it shows; `indent` and `lead` by row, the first included |
| `crates/glyph-editor/src/lsp/inline_diagnostics.rs` | The indent by row |
| `crates/glyph-ui/src/pane.rs` | `Screen` asks for the indent of each row, the first included |
| `crates/glyph-editor/tests/agents/boxes.rs`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,editing-model}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The gap

`Wraps`, `ViewRows`, `Screen`, tests.

## Phase B — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- The dot of each call is a cell right of its box: alone, several in one box,
  failed with its red bar, of a helper agent. Fails before the change.
- A call that wraps: further rows under the words, all inside the box, in a
  wide, a narrow and a very narrow view (`rows_inside_their_boxes`).
- The same with `code-blocks` off and with Markdown as written; switching
  Markdown does not move the row.
- A click on the gap, the dot and the first char of the words; the cursor on
  the mark covers the dot alone; `j` and `k` through such rows; a selection
  and a search hit on them; copied text has no added space.
- Prompts, answers, questions and what is under a call start where they did.
- Source files: breaks and indents as before.
- The changed snapshots are read: only rows of calls move.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui`,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- No dot and no further row of a call touches the left edge of its box.
- Cursor, clicks, selections, search and copies work on those rows as before.
- `CHANGELOG.md` entry (**Fixed**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The first row of a line never had an indent. Code that takes it for 0 has to
  be found: callers of `ViewRows::indent` and of `LineMap::moved_in`.
- Whether a line is the row of a call is asked for each line that is laid out.
  In a long conversation that must not get slow: ask once per line and
  `ViewRows`, as for the breaks.
- A call a cell wider may take one more row. A view at the end of its
  conversation has to stay there.
- Changes 395 and 396 touch the conversation and its snapshots too. Whichever
  lands later is adapted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The gap is one cell | None where a box leaves less than two cells for text | The dot would be drawn outside the box |
| `ViewRows` asks `Transcript::dot` for each line | Only for lines that start with a `-` after spaces, and only while the document shows the transcript's text | No walk over the items for other lines; the same check the boxes make |
| The row of a call is in the key of the cache by two indents | By the char its mark stands at (`Extras::call`) | The indents follow from it and the width, which is in the key |

## Status

Done, but for the run on `CI` and a look at it in the window. Landed as 0.14.14
(untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| A look at it in the window | The tests check the drawn scenes, not the screen | The maintainer's next use |
| A green `CI` | It runs on a push | Right after the push |
| The same gap for the text of prompts and questions | Not asked for | A change of its own, or this one if the maintainer wants it |
