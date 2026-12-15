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
| A new bench file in `crates/glyph-bench/benches/` | `indent_scan_key` and `indent_scan_scroll` in `frames.rs` | The code block benches and their editor, compositor and edit helpers live there |
| Smallest indentation per chunk start, a fixed look-back | The document's line signatures keep the scan's full state (open lines, last non-blank line) before every 256th line it passed; a scan resumes from the nearest state or indent-zero line above its window | Exact: blocks equal the unbounded scan's for blocks of any length, so no bound can cut one. The first scan of a region still reads up from the nearest state or the file's start, once |
| An edit drops what the scan kept | An edit changing a line's signature drops the states below its first line; one keeping every signature (a char typed in a line) keeps them | States depend only on the signatures of the lines above them |
| Docs in `render.md` | `editing-model.md`, where the block edges and signatures are described | The code block edges live there |

## Status

Done, 0.13.24 (untagged).

Phase A, in the dev image, `frames` (each sample two keys or two
scrolls, a 4K frame after each; medians):

| Case | `zero` 1 MB | `zero` 10 MB | `indented` 1 MB | `indented` 10 MB |
|---|---|---|---|---|
| `indent_scan_key` before | 503 µs | 530 µs | 1.68 ms | 16.86 ms |
| `indent_scan_scroll` before | 361 µs | 399 µs | 1.53 ms | 16.49 ms |
| `indent_scan_key` after | 510 µs | 594 µs | 613 µs | 555 µs |
| `indent_scan_scroll` after | 363 µs | 400 µs | 372 µs | 417 µs |

Before, a key or scrolled frame in 10 MB indented throughout cost
about 8 ms over the file with lines at indent zero (1 MB: about
0.6 ms), over the 1 ms threshold, so Phase B landed. After, the
indented files are within run-to-run noise of the baseline.
`code_blocks_edit_key` stays at 96–265 µs. The property test
(`kept_scan_states_find_the_blocks_of_an_unbounded_scan`) compares
kept edges with a fresh unbounded scan over random indented texts,
with and without lines at indent zero, under random line edits,
inserts, deletes and lookups; with the drop on a changing splice
disabled it fails.

| Deferred | Why | Where it would go |
|---|---|---|
| The first scan of a region of a file without lines at indent zero still reads from the file's start (8 ms at 10 MB, once) | Later scans resume from the states it kept; bounding the first one would need the states before the file is read | A change if opening such files is measured slow |
