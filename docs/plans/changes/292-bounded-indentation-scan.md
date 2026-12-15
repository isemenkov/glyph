# Change 292 Implementation Plan — Bounded indentation scan for code blocks

Code blocks without a syntax tree are found by scanning indentation
back to a line at indent zero. In a file with no such line (a wrapper
indented throughout, as in a top-level `<template>` or an indented
config file) the scan starts at line 0 for every chunk. This change
measures that cost and bounds it if it exceeds the frame budget.

Deferred in changes [163](163-code-block-edges-across-edits.md) and
[168](168-code-block-edges-kept.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[render.md](../../architecture/render.md) (code blocks) and
`crates/glyph-editor/src/code_block.rs`.

## Scope recap

- Phase A measures `code_blocks` edges on 1 MB and 10 MB files with no
  line at indent zero, typing and scrolling, against the same files
  with one, with a bench added to `glyph-bench`.
- If a typed key or a scrolled frame costs more than 1 ms over the
  file with a zero-indent line: the scan keeps the smallest indentation
  seen per chunk start so later chunks start from the nearest known
  outer line, bounded by a fixed look-back; blocks drawn stay the same.
- Under budget: the bench stays, Status records the numbers and no code
  changes.

Out of scope: blocks with a tree (they use the tree).

## Sources of truth

- `crates/glyph-editor/src/code_block.rs`, change 168's design.
- `crates/glyph-bench/` benches and `docs/architecture/testing.md`
  profiling.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Performance fix, measured first | Change 163 left it unmeasured |
| Threshold | 1 ms per key or frame over the baseline | The typing budget of change 029 |
| Version | Next patch, untagged | A fix or a bench (tooling) |

## Files created / modified

- `crates/glyph-bench/benches/` (new bench),
  `crates/glyph-editor/src/code_block.rs` if fixed.
- `docs/architecture/render.md`, `testing.md` (bench); `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Measure

Bench and numbers in this plan.

## Phase B — Bound (only if over the threshold)

Remembered outer lines, look-back bound, property test that blocks
equal the unbounded scan's.

## Tests

- Property test: blocks equal the unbounded scan's for random indented
  texts.
- Bench before and after.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- Numbers recorded; if over budget, fixed and equal blocks shown.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged;
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A bounded look-back can disagree with the full scan for blocks longer
  than the bound; the property test decides the bound.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
