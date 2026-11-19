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

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | | |

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| — | | |
