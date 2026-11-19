# Change 163 Implementation Plan — Research: code block edges kept across edits

The profiling pass of 2026-11-19 (see change
[162](162-screen-rows-once.md#measurements-that-motivate-it)) found the
key part of one typed char at 4K on RADV grown from 26 µs to
184–191 µs with change [147](147-code-block-vertical-padding.md)
(156df45), and `frames code_blocks_key_4k` at 1.08 ms with code blocks
on against 0.78 ms off. `perf` of `full_4k type_char`: `BlockEdges::at`
8 %, `block_lines` 8.5 %, `indent_width` 9 % inclusive,
`Editor::code_blocks` inside `Editor::key` 4.7 %. Block edges are kept
in chunks of 64 lines (`Edges`), keyed by document version and tree, so
every edit drops all chunks and the next key and frame rebuild them,
measuring the indent of every line in each window again.

Which edges an edit can change depends on where blocks come from (a
grammar's tree, or indentation without one) and on whether the new
tree has arrived; keeping them needs a choice. This change measures
candidates with benches and ends with one recommendation for the
maintainer to approve; the fix is a change of its own.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[syntax.md](../../architecture/syntax.md), change
[132](132-code-blocks.md), [147](147-code-block-vertical-padding.md).

## Scope recap

In scope, benches in `glyph-bench` and the analysis:

- One typed char, backspace, line break and paste of 10 lines in a
  Rust document (tree) and a plain one (indentation), at 1 000,
  20 000 and 200 000 lines; key time and the next frame's code block
  time, apart.
- Candidates:
  - (a) as now: drop every chunk on a version change;
  - (b) map chunks through the edit: chunks wholly before the edit
    kept, those after shifted by the line delta, the edited chunks
    rebuilt; with a tree, rebuilt again for `Tree::changed_ranges`
    when the new tree arrives;
  - (c) as (b), and the indent of each line kept per line in the chunk
    so a rebuilt chunk measures only the edited lines;
  - (d) key edges by tree only for grammar blocks (unchanged until the
    reparse) and draw the old edges shifted meanwhile, as highlights
    do since change [100](100-highlights-per-line.md).
- Measured: key time, frame time, frames until edges are right after
  an edit, memory per chunk.
- Why `Editor::key` calls `code_blocks` at all (the view follow with
  gap rows): whether follow needs the full edges or only the gap units
  of the rows between old and new top.

Out of scope: any product code change; the fix; GPU fill (change 164).

## Sources of truth

- `crates/glyph-editor/src/code_block.rs` (`Edges`, `BlockEdges`,
  `block_lines`, `indent_width`, `EDGE_CHUNK`).
- `crates/glyph-editor/src/rows.rs` (gap units).
- tree-sitter `Tree::changed_ranges`; change 100's per-line highlight
  mapping as the pattern for (d).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before a fix | Benches and one recommendation, as change [098](098-profiling-research.md) | Correctness of kept edges depends on block source and reparse timing; candidates differ in staleness, not only speed |
| Where benches live | `glyph-bench` `frames` (`code_blocks_edit_*`) and bench-only candidates in `benches/research/` | Same pattern as changes 098 and 105 |
| Version | Next patch, untagged | Bench code in `glyph-bench`, no product change |

## Files created / modified

- `crates/glyph-bench/benches/frames.rs`, `benches/research/edges.rs`
  (new), `crates/glyph-bench/Cargo.toml` if a target is added.
- This plan (numbers and recommendation), `docs/architecture/testing.md`
  (bench list), `CHANGELOG.md`, root `Cargo.toml` version,
  `docs/roadmap.md` row.

## Phases

1. Bench of (a) on the cases above.
2. Bench-only models of (b)–(d), each checked against (a)'s edges once
   the tree is current (equal, or the difference named).
3. Follow on the key path: measure what it needs.
4. Numbers and recommendation here; `make ci`.

## Tests

- Each candidate model's edges equal (a)'s after the reparse, over
  generated edits (unit tests in the research module, run by
  `make ci` as `tests/walk.rs` is for change 087).

## Definition of done

- Numbers for every case and candidate in this plan; one
  recommendation, asked; version (next patch) and changelog line;
  `make ci` passes.

## Open risks to watch during implementation

- Indentation blocks depend on lines after the edit (a dedent closes a
  block far above); (b) must rebuild enough chunks, the tests catch it.
- `} else {` and sibling rules (change 153) read neighbouring chunks.

## Results

`frames` bench, medians, one run in the dev image (no GPU in these
numbers). Documents: the nested Rust of `code_blocks_key_4k` (one
module, six blocks deep, 40-line `impl` groups) and its blocks as
plain text, dedented out of the module so a line at indent zero comes
every 40 lines. The edit lands on the call line nearest the middle:
`x` typed at its end, its `;` deleted, a line break at its end, 10
call lines pasted below it. The screen is 100 rows around it.

### Editor, (a) as now

`code_blocks_edit_key` / `code_blocks_edit_frame`: the edit and its
reverse through `Editor::apply` (which follows the cursor), without
and with a 4K compositor frame after each; per edit, half the sample.

| Case | Key 1k / 20k / 200k | Key + frame 1k / 20k / 200k |
|---|---|---|
| Rust char | 65 / 98 / 104 µs | 523 / 611 / 545 µs |
| Rust backspace | 70 / 132 / 73 µs | 516 / 583 / 558 µs |
| Rust line break | 104 / 150 / 74 µs | 534 / 607 / 560 µs |
| Rust paste | 104 / 65 / 86 µs | 586 / 515 / 558 µs |
| Plain char | 116 / 239 / 134 µs | 489 / 698 / 532 µs |
| Plain backspace | 116 / 240 / 123 µs | 490 / 693 / 591 µs |
| Plain line break | 117 / 238 / 137 µs | 447 / 640 / 536 µs |
| Plain paste | 202 / 184 / 141 µs | 575 / 530 / 484 µs |

The 20k column is above the 200k one in most rows: this is one noisy
run. Size barely matters, because every key and frame costs about a
screen of chunks. On the same run, `code_blocks_key_4k` (key and
frame at 100 000 lines) takes 556 µs with code blocks on against
233 µs off.

### Candidates

Bench-only models in `benches/research/edges.rs`. The block scans
and chunk sums are copies of `code_block.rs`; (a)'s edges and blocks
equal the editor's on every line (`tests/edges.rs`). The key is the
rope edit, the tree edited (`input_edits`, `Syntax::edit`), the
candidate's step and the follow's walk over the screen's rows. The
frame is the blocks a frame tints (`Editor::code_blocks`: from the
chunks with a tree, a scan of the window without, then each block's
indent) and every row's gap. "New tree" is the parse result taken
and the frame after it. The rope and tree edit alone take about
6–7 µs, the floor of every key below.

Key, µs, 1k / 20k / 200k:

| Case | (a) now | (b) mapped | (c) + indents | (d) tree kept |
|---|---|---|---|---|
| Rust char | 52 / 84 / 87 | 29 / 35 / 33 | = (b) | 10 / 12 / 13 |
| Rust backspace | 59 / 79 / 114 | 30 / 36 / 35 | = (b) | 11 / 11 / 11 |
| Rust line break | 51 / 80 / 83 | 39 / 52 / 44 | = (b) | 11 / 13 / 15 |
| Rust paste | 54 / 88 / 89 | 37 / 44 / 44 | = (b) | 13 / 14 / 15 |
| Plain char | 212 / 404 / 372 | 8.7 / 6.8 / 8.0 | 9.5 / 7.6 / 9.5 | = (a) |
| Plain backspace | 221 / 395 / 365 | 8.9 / 6.5 / 7.0 | 9.6 / 6.6 / 8.6 | = (a) |
| Plain line break | 207 / 362 / 367 | 150 / 150 / 241 | 14 / 21 / 35 | = (a) |
| Plain paste | 278 / 494 / 372 | 193 / 277 / 198 | 31 / 40 / 54 | = (a) |

With a tree, (b) always rebuilds the chunk holding the edited line
(one tree walk, about 20–40 µs). (d) shifts that chunk instead. Plain
(b) rows for char and backspace: the indents and closings of the
edited line stayed the same, so every chunk is kept. For a line
break or a paste, the chunks holding the cursor's innermost block
are rebuilt by a scan of the rope. In (c) the per-line splice of the
kept indents is the 200k growth (an O(lines) move).

Frame after the key, µs, 1k / 20k / 200k:

| Case | (a) | (b) | (c) | (d) |
|---|---|---|---|---|
| Rust, any edit | 16–17 / 22–24 / 22–26 | 16–18 / 22–23 / 23–24 | = (b) | 16–17 / 21–23 / 24–25 |
| Plain, any edit | 121–161 / 205–217 / 212–239 | 129–137 / 198–213 / 213–222 | 5.4–5.6 / 5.4–6.1 / 6.1–6.7 | = (a) |

Without a tree, `Editor::code_blocks` scans the window again on
every version: 120–240 µs per frame in (a) and (b), whatever the
edges keep. Only kept indents (c) remove it.

New tree and its frame, Rust, µs, 1k / 20k / 200k:

| Case | (a) | (b) | (d) |
|---|---|---|---|
| char | 65 / 94 / 103 | 41 / 58 / 52 | 40 / 57 / 52 |
| backspace | 65 / 105 / 97 | 48 / 70 / 54 | 44 / 55 / 52 |
| line break | 64 / 99 / 105 | 80 / 72 / 55 | 48 / 63 / 58 |
| paste | 62 / 90 / 106 | 111 / 118 / 115 | 105 / 136 / 133 |

(b) and (d) on a new tree drop the chunks its changed ranges meet,
and also compare the blocks around each changed range, old against
new. Tree-sitter's changed ranges can leave out a block whose end
moved: the walk test found one (a block's end moved from line 253
to 236 with neither line in a changed range). That comparison is
what makes paste dearer than (a); a fix can trim it, for example by
comparing only the ranges' ends.

### Staleness and memory

- (a), (b), (c): every frame is right for the text and the edited
  tree, and right again once the new tree arrives. The walk tests
  hold (b) and (c) to fresh edges after every edit and every new
  tree: 3 seeds × 100 random edits each with and without a tree in
  `make ci`, and 20 seeds were clean when last run by hand.
- (b) is exact for the edited tree. The edited tree is itself the
  old one with its nodes shifted and grown, so a key that opens or
  closes a block shows it only once the new tree arrives, as
  highlights do.
- (d): the chunk the edit lands in stays shifted until the new tree.
  Over the walk test's random edits (300 with a tree, many of them
  braces), (d) differed from (b) before the new tree after 18 edits
  (6 %), on 38 lines, most within 2 lines of the edit. After the new
  tree they are equal. It saves 20–35 µs a key over (b) with a tree.
- A chunk holds about 0.5–0.7 KB (ranges, starts, ends, siblings);
  a screen touches 2–3, at most 8 are kept: under 6 KB. Kept indents
  (c) add 4 bytes a line, 80 KB at 20 000 lines and 800 KB at
  200 000, only for documents blocked by indentation.

### Follow on the key path

`Editor::apply` → `scroll_to_cursor` → `scrolled_top` walks
`forward_units(top, height)`, so it reads the gap of every row from
the top down to the cursor's row plus the scroll-off: the edges of
the whole screen, the same chunks the frame reads. In (a) the key
pays for rebuilding them and the frame then finds them cached. With
chunks kept (b, c), the follow costs about 100 binary searches,
1–2 µs, so no cheaper follow is needed. The follow keeps its rule.

### Recommendation

(b) + (c): chunks mapped through each edit and kept, those the edit
or the new tree may change rebuilt. With a tree, kept ranges around
the edit are grown and the ones after it moved. Without one, an edit
that keeps its lines' indents and closings keeps every chunk, and
otherwise only chunks with a block it can touch are rebuilt. On a new
tree, the chunks its changed ranges meet are dropped, as are those
with a block that differs around them. Documents blocked by
indentation keep each line's indent and closing, used both by the
edge scan and by the frame's window scan. A key costs the rope and
tree edit plus 22–45 µs with a tree (from 45–107 µs) and 1–48 µs
without (from 200–487 µs), and a plain frame 6 µs instead of
120–240 µs. Every frame matches the edited tree. (d) would cut the
key with a tree to 10–15 µs, but after about 6 % of edits it shows a
gap off near the cursor for the length of a parse, and that gap
moves the rows when the tree lands. It is the alternative if the
maintainer prefers the speed. Rejected: (a) for both, and (b) alone
without a tree, which leaves the 120–240 µs window scan in every
plain frame.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| (c): indents kept per line in the chunk | Kept per line for the whole document, spliced on each edit | The indentation scan reads lines outside the chunk (the anchor above it, the first line below it), so per-chunk indents would still read the rope |
| (b): chunks keyed by a fixed 64-line grid | Chunks carry their own lines; a missing one is built over the lines between its neighbours, from the grid | Chunks after an edit move by its line delta and no longer sit on the grid |
| (b) with a tree: rebuild for `Tree::changed_ranges` | Also the blocks around each changed range compared, old against new | Changed ranges can leave out a block whose end moved (found by the walk test) |
| (d): old edges drawn shifted | Chunks the edit touches kept shifted and stale until the new tree; an edit over two chunks or more drops them | Same staleness as highlights, without mapping every lookup back |
| Key time through the editor's key path | `Editor::apply` of the edit and its reverse | Same apply and follow as a typed key, and the reverse keeps the document the same size |
| Benches in `frames` | Also `tests/edges.rs` (the walk tests and the editor check) | The plan's tests |

## Status

Done: numbers and recommendation above. Asked for the best option,
(b) + (c) is taken; the fix is change [168](168-code-block-edges-kept.md).

| Deferred | Why | Where it would go |
|---|---|---|
| The fix: (b) + (c) | A product change | Change [168](168-code-block-edges-kept.md), done; it removed `edges_*`, `benches/research/edges.rs` and `tests/edges.rs` |
| A top-level wrapper without a tree: no line at indent zero, so the indentation scan starts at line 0 for every chunk | Not measured here (the plain document has a line at indent zero every 40 lines); (c) makes that scan cheap, it does not bound it | The fix, or its own change |
