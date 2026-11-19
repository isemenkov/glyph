# Change 168 Implementation Plan — Code block edges kept across edits

Change [163](163-code-block-edges-across-edits.md) measured what code
blocks cost a key and the frame after it, and recommended (b) + (c):
keep a document's block edge chunks across each edit, map them
through it and rebuild only those it or the new tree may change. For
documents blocked by indentation, also keep each line's indent and
closing, and use them for the frame's window scan too. In its models,
a key with a tree went from 45–107 µs over the rope and tree edit to
22–45 µs. Without a tree it went from 200–487 µs to 1–48 µs, and a
plain frame's block lookup from 120–240 µs to 6 µs. Every frame stays
right for the text and the edited tree. The maintainer asked for the
best option: (b) + (c), not (d)'s stale gaps.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[syntax.md](../../architecture/syntax.md), changes
[132](132-code-blocks.md), [147](147-code-block-vertical-padding.md),
[153](153-sibling-block-gaps.md), [100](100-highlights-per-line.md)
(the per-document pattern), [163](163-code-block-edges-across-edits.md).

## Scope recap

In scope (`glyph-editor`, `code_block.rs`, `document.rs`, `editor.rs`):

- **Edges per document**: the chunk cache moves from the one
  `Editor::block_edges` (one document at a time, keyed by version
  and tree) into each `Document`, as its highlights live there since
  change 100. It is keyed by grammar and tab width only. Its version
  is followed edit by edit, and any version it did not see clears it.
- **Chunks mapped through edits** (163's (b)), in
  `Document::edited`. Chunks carry their own lines instead of a fixed
  grid.
  - With a tree, kept ranges around the edit grow and the ones after
    it move. A chunk is dropped when it reads an edited line (its own
    lines or the one above) or has a block starting or ending on one.
  - Without a tree, an edit that keeps its lines' indents and closings
    keeps every chunk. Otherwise only chunks with a block the edit can
    touch are dropped, and all of them go when an edited line could
    open or close a block past the edit.
  - An edit of several regions (several cursors) maps region by
    region from the last.
- **New tree** (`Editor::parse_result`): the chunks its changed ranges
  meet are dropped, as are those holding a block whose ends differ
  around those ranges (old against new). Tree-sitter's changed ranges
  can leave out a block whose end moved.
- **Kept line signatures** (163's (c)): documents blocked by
  indentation keep each line's indent and whether it closes a block,
  measured on first read and spliced on each edit. They live in leaves
  of up to 1024 lines, so a splice does not move every line, and they
  are read by the edge chunks and by `Editor::code_blocks`' window
  scan.

Out of scope: (d); the follow on the key path (163: it costs 1–2 µs
once chunks are kept); bounding the indentation scan of a file with no
line at indent zero (163's deferral); GPU fill (167); text `prepare`
(165 / 166).

## Sources of truth

- Change 163's models and rules, `benches/research/edges.rs`, held
  to fresh edges by `tests/edges.rs` over random edits, and its
  numbers.
- `crates/glyph-editor/src/code_block.rs` (`Edges`, `BlockEdges`,
  `Blocked`, `block_lines`, `indent_blocks`, `anchor`),
  `document.rs` (`edited`, `before_edit`, `line_spans`),
  `editor.rs` (`parse_result`, `forget_view_caches`, `layout_of`).
- `glyph_syntax::code_blocks`, `changed_bytes`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Candidate | (b) + (c) | 163's recommendation, asked for the best option: every frame right for the edited tree, key and plain frame at a fraction of now |
| Where edges live | `Document::block_edges: RefCell<Edges>`, as `line_spans` | Every edit path (apply, undo, redo, workspace edits, history jumps) already goes through `Document::edited`; two views on two documents no longer drop each other's chunks |
| Text before the edit | `before_edit` also gives it when the edges hold chunks or signatures | A plain document has neither syntax nor git nor server, but the indentation rule reads the old lines; a rope clone is O(1) |
| Key | Grammar and tab width; the version followed by `edited`, cleared on any other | Reload, revert and a version change outside `edited` stay safe without each caller knowing about edges |
| Several regions | Mapped region by region from the last; more than 16 regions drop all | Each region's lines stay valid while earlier ones are unmapped; many cursors edit many chunks, so a rebuild costs no more than mapping |
| Chunk lines | Each chunk carries its lines; a missing one is built from the grid between its neighbours, at most 64 lines; 8 kept, oldest dropped | 163's model, tested |
| Reparse rule | Changed ranges plus a comparison of old and new blocks over each merged changed range, ends only | 163 found blocks the changed ranges miss; comparing ends alone is what decides, and keeps paste's new tree near (a) (163: 111–118 µs, above (a)) |
| Signature storage | Leaves of up to 1024 packed `u32` (indent, closes, blank), split and merged on splice | 163's flat vector moved every line on each line-count edit (about 20 µs at 200 000 lines) |
| Signature memory | 4 bytes a line, only for documents without a grammar giving blocks, allocated on the first lookup with code blocks on, dropped when they are turned off | 800 KB at 200 000 lines next to a rope of several MB; Rust and other grammar documents pay nothing |
| Bench | `edges_*` and `benches/research/edges.rs`, `tests/edges.rs` removed once the product maps; `code_blocks_edit_*` measure it; the walk tests move into `glyph-editor` against the product | As change 109 removed its model; 163's numbers stay in its plan |
| Version | Next patch, untagged | A fix, nothing a user sees but the speed |

## Files created / modified

- `crates/glyph-editor/src/code_block.rs` (`Edges` per document,
  mapping, reparse rule, signatures, window scan through them).
- `crates/glyph-editor/src/document.rs` (`block_edges`, `edited`,
  `before_edit`).
- `crates/glyph-editor/src/editor.rs` (`block_edges` field gone,
  `parse_result`, `forget_view_caches`, `set_tab_width` /
  `set_code_blocks` clearing).
- `crates/glyph-editor/tests/code_blocks.rs` (walk tests).
- `crates/glyph-bench/benches/frames.rs`,
  `benches/research/edges.rs` and `tests/edges.rs` (removed).
- `docs/architecture/render.md` (code block edges), `syntax.md` if
  the reparse note lands there, `docs/architecture/testing.md` (bench
  list), `CHANGELOG.md`, root `Cargo.toml` version,
  `docs/roadmap.md` row, change 163's status (fix in this change).

## Phase A — Edges per document

`Edges` with chunks that carry their lines into `Document`; `Editor`
reads them through `BlockEdges` as now; key and version as in
Decisions. No mapping yet: an edit clears, so behaviour and numbers
equal today's. Existing tests pass unchanged.

## Phase B — Mapping with a tree

`Document::edited` turns the change set into line regions and maps
each; `parse_result` applies the reparse rule with `changed`, and
clears when `changed` is `None`.

## Phase C — Indentation rule and signatures

The rule of 163's `edit_by_indent`; the signature leaves; the window
scan of `Editor::code_blocks` and the chunk builds read them.

## Phase D — Measure, bench cleanup, `make ci`

`code_blocks_edit_key`, `code_blocks_edit_frame`,
`code_blocks_key_4k` and `typing` `full_4k type_char` (dev image,
two runs); numbers into this plan and `render.md`; the research
model and its tests removed.

## Tests

- Walk tests in `glyph-editor`, ported from 163, through
  `Editor::apply` and `parse_result`. Three seeds × 100 random edits
  (chars, backspaces, line breaks, pastes, whole lines deleted,
  indents changed, `}` lines, ` {`), each with and without a tree,
  and some edits with several cursors. After every edit and every new
  tree, every line's `ViewRows::gap` and `Editor::code_blocks` over
  windows must equal those of the same editor with its caches dropped.
- Unit tests in `code_block.rs`:
  - region mapping: before, after, around, at a chunk's first line;
  - a dedent that cuts a block far below;
  - a line that opens a block past the edit;
  - `} else {` siblings across a chunk edge;
  - a signature splice across a leaf boundary;
  - a version change outside `edited` clears.
- Existing `code_blocks.rs` and pane image tests pass unchanged.

## Definition of done

- Edges are kept per document and mapped through edits and new
  trees. The walk tests and every existing test pass.
- `code_blocks_edit_key` per key with a tree is at least 25 µs below
  163's (a) at 20k and 200k lines. Plain char and backspace are at
  least 80 µs below it, and plain line break and paste at least 60 µs
  below.
- `code_blocks_edit_frame` plain is at least 100 µs per frame below
  163's (a).
- The new tree with its frame is no slower than (a) in any case.
- `full_4k type_char`'s key on the dev image is recorded against
  163's motivating 184–191 µs. Numbers for every case go in this plan.
- Version (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- Indentation blocks depend on lines far from the edit (a dedent
  closes a block far above, a new opener reaches far below). 163's
  rule held over 20 seeds in the model; the product walk tests must
  include several-region edits, which the model did not test.
- Edits that reach `Document` without `edited` (reload, revert, set
  text): the version key must clear them, and the tests must show it.
- `} else {` and sibling rules read neighbouring chunks (change 153).
- The reparse comparison walks the new tree over each changed range.
  A large changed range (a pasted file, a reformat) must cost no more
  than dropping everything: it falls back to clearing above a size
  set in phase B from the measurements.
- A file with no line at indent zero still scans from line 0 for each
  chunk, now over kept signatures (163's deferral). It gets cheaper
  but is not bounded.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | | |

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| (d): edited chunk kept shifted until the new tree | Rejected for stale gaps near the cursor (163) | — |
| Bounded indentation scan for a file with no line at indent zero | Not measured in 163 | Its own change |
