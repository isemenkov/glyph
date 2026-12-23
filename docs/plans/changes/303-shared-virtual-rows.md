# Change 303 Implementation Plan — A view's blocks are shared, not copied

Change request: the maintainer asked for places to optimize, from the
last `Profile` run (51114309799, 2026-12-22, `e90d1fe`).
`virtual_rows/diagnostics_rows`, 10 000 diagnostics published with
`other-lines` on, takes 28.0 ms on the UI thread, more than a 60 Hz
frame. Change
[225](225-inline-diagnostics-placement.md) brought it down from 45 ms,
short of its aim of 16 ms, and deferred both causes below.

- **Blocks copied twice.** `RowMap::with` clones every source's blocks
  with their rows, the ones about to be replaced too, then clones all of
  them again for the merged list. In the flamegraph `RowMap::with` is
  about a quarter of the time under this bench, and dropping blocks
  about a fifth.
- **Three rope lookups per line.** `by_line` asks for a line's number,
  its start and the next line's start one by one: 22 % after change 225.

Code lenses, inline git changes and side-by-side diffs go through the
same `RowMap::with`, each time any one of them changes.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) and
[core.md](../../architecture/core.md).

## Scope recap

- `RowMap` shares rows between its sources and its merged list, and
  between one map and the next.
- A line's number and bounds come from one lookup.

Out of scope: laying out only the visible lines' rows (the row map needs
every block's height); the text and layout of the rows; `wrap.rs`'s
`String` per grapheme, still deferred from change 225.

## Sources of truth

- `crates/glyph-editor/src/rows.rs` (`Block`, `RowMap::with`),
  `editor/rows.rs` (`set_blocks`), `lsp/inline_diagnostics.rs`
  (`by_line`).
- `crates/glyph-core/src/line_table.rs`: how line breaks across chunks
  are read (`Walk::run`).
- Change 225's deferral table.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Rows | `Block::rows: Arc<[VirtualRow]>` | A copy of a block is then a reference count; rows never change once built |
| Sources | `BTreeMap<BlockSource, Arc<[Block]>>` | Replacing one source leaves the others uncopied |
| Two sources on one line | A new `Arc<[VirtualRow]>` of both rows' clones | Only those lines pay, and the merged list keeps one block per line |
| Line lookup | `line_at(text, char) -> (usize, Range<usize>)` in `glyph_core::line_table`: from the chunk holding the char, falling back to the rope when the line leaves the chunk | One tree descent for nearly every line; the core crate already owns the `\r\n` rules |
| Alternative: one `LineTable` over all lines | No | It walks the whole document for a handful of diagnostics |
| Goal | `diagnostics_rows` under 16 ms on the profile server | One 60 Hz frame; the two causes add up to about that, so it may be missed narrowly |
| Experiment | No: performance of core behaviour | — |
| Version bump | Next patch, untagged | Performance fix, nothing visible changes |

## Files created / modified

- `crates/glyph-editor/src/rows.rs`, `lsp/inline_diagnostics.rs`,
  `lsp/code_lens.rs`, `git/diff.rs`, `git/diff_split.rs` (they build
  blocks).
- `crates/glyph-core/src/line_table.rs`.
- Tests and benches that build a `Block`: `crates/glyph-editor/tests/`,
  `crates/glyph-ui/tests/` and `src/pane.rs`,
  `crates/glyph-bench/benches/virtual_rows.rs`.
- `docs/architecture/editing-model.md`, `docs/architecture/core.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Shared rows

`Block`, `RowMap::with` and the places that build blocks. Measure
`diagnostics_rows` and `scroll_frame_4k/true`.

## Phase B — One line lookup

`line_at` with its tests, then `by_line` on it. Measure again.

## Tests

- `RowMap`: replacing one source keeps the other sources' rows as the
  same `Arc`; two sources on one line keep their order; an empty source
  drops out.
- `line_at` against `char_to_line` and `line_to_char` by `proptest`:
  `\n`, `\r`, `\r\n` split across chunks, an empty last line, the end of
  the text.
- The existing `rows`, `inline_diagnostics`, `code_lens` and `git_inline`
  tests keep their expectations.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph-ui`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- No clone of a `VirtualRow` in `RowMap::with` except on a line two
  sources share.
- `diagnostics_rows` under 16 ms on the profile server, or −40 % in the
  dev container; a miss is reported with the new breakdown.
- `scroll_frame_4k` not slower beyond its noise.
- The figure in `editing-model.md` updated; `line_at` in `core.md`;
  `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- The old rows are still freed on the UI thread when the last map
  holding them goes: one drop of 10 000 rows remains.
- `line_at` is new code in a pure crate, so the next mutation run covers
  it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `diagnostics_rows` −40 % in the dev container | −28 % | Both causes are gone or small, the rest is laying out the rows; breakdown under Status |
| `line_at` from the chunk holding the char | It looks for the breaks outward from the char, not with `ropey`'s line functions | The first version asked them for both bounds and read the whole chunk several times: 3 % slower than the three lookups it replaced |
| — | `OldRows`, the cache of the old lines of inline changes, holds `Arc<[VirtualRow]>` too | It cloned a hunk's rows for every rebuild |

## Status

Done, 0.13.59 (untagged); the goal is missed. `cargo nextest run -p
glyph-core -p glyph-editor -p glyph-ui` passes (2783 tests) and `make
lint` is clean; the full check is left to `CI`. Medians in the dev
container, three runs taken in turns:

| `diagnostics_rows` | Median |
|---|---|
| Before | 41.4–45.2 ms |
| Phase A, shared rows | 35.1–40.1 ms |
| Phase B, one line lookup | 30.8–32.3 ms |

`scroll_frame_4k` is the same within its noise (431–434 µs with blocks,
438–443 µs before). The time on the profile server waits for a `Profile`
run; the same share off its 28.0 ms would be about 20 ms, over the 16 ms
aimed for.

What is left, from a profile of the final code: laying out the rows
(`layout`: wrapping messages, building strings) 36 %, the columns of the
diagnostics (slicing the line, its graphemes) 19 %, `by_line` with
`line_at` about 15 %, setting the blocks and freeing the old rows about
6 %. `RowMap::with` is under 1 %, from about a quarter.

| Deferred | Why | Where it would go |
|---|---|---|
| Fewer allocations in `layout`, or a diagnostic's rows kept while its message and column stay | Now the largest part; the plan leaves the text and layout of the rows out | A follow-up performance change |
