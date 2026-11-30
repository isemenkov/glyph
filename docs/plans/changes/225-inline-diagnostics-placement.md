# Change 225 Implementation Plan — Inline diagnostic rows placed without per-grapheme rope walks

Change request: the maintainer asked for an optimization from the last
`Profile` run, 46418350890 (2026-11-30, commit `9c41789`).

Pick: `virtual_rows` `diagnostics_rows`, 44.2 ms median on the
profile server. It is the UI thread's work after a language server
publishes 10 000 diagnostics on a 100 000-line file with
`other-lines` on (`Editor::set_diagnostics` →
`sync_diagnostic_blocks` → `sync_view_diagnostics`), and it runs
again for each publish, so a large project's checker freezes the
window for about three 60 Hz frames each time. Change 136 recorded
87 ms on the dev container. Every other user-facing case in the run
stays within a frame: `panels` 0.1–0.2 ms, `popups` under 1 ms
except the 100 000-line word index (12.7 ms, on open), the 4K frames
0.1–0.5 ms.

A local `perf` profile of that bench alone (dev container,
`make bench-profile ARGS="virtual_rows diagnostics_rows --hot"`),
inclusive shares of the measured loop:

| Share | Where | Why |
|---|---|---|
| 26 % | `text.slice(start + part..)` in the placement closure (`RopeSlice::new_with_range`) | Slices from the row's start to the **end of the document** for every diagnostic, so ropey walks the tree and sums the info of the whole tail, 10 000 times |
| 25 % | `column` | Per grapheme: `next_grapheme_boundary` (char→byte and chunk lookup from the root each time), `text.slice(at..next)` and a slice compare against `"\t"` |
| 8.5 % | `by_line`'s iterator | `char_to_line` and `line_to_char` per line with diagnostics |
| 3 % | `line_to_char(line)` again in the loop | `by_line` already found it |
| ~10 % | `set_blocks` (clone of all sources' blocks, old `RowMap` drop) | Shared with every block source; out of scope |
| rest | `layout`, vector growth, the loop itself | |

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
change [136](136-inline-diagnostics.md) and
[editing-model.md](../../architecture/editing-model.md#editor-state).

## Scope recap

- `glyph-core::grapheme` gains `graphemes(slice) -> Graphemes<'_>`,
  an iterator over the graphemes of a `RopeSlice` walking its chunks
  once: each item a `Cow<str>`, borrowed from the chunk, owned only
  for a grapheme that crosses a chunk edge; boundaries the same as
  `next_grapheme_boundary` (it reuses the module's
  `GraphemeCursor` context handling).
- `inline_diagnostics::column` takes the bounded slice from the
  row's start to the diagnostic's start and sums cells over
  `graphemes`, inlays merged by their char offsets as now.
- The placement closure slices `start + part .. item.start`, never
  to the document's end.
- `by_line` yields each line's first char with its diagnostics, so
  the loop drops its own `line_to_char`; it steps from line to line
  by the next diagnostic's line as now.
- Proptest: `column` equals the old per-grapheme reference on
  generated text with tabs, wide chars, combining marks, regional
  indicators and CRLF, on ropes large enough to cross chunk edges,
  with and without inlays; `graphemes` concatenates back to the slice
  and agrees with `next_grapheme_boundary` at every step.

Out of scope:

- `set_blocks` cloning all sources' blocks and dropping the old
  `RowMap` (~10 %): every block source pays it; a change of its own.
- Laying out only the visible lines' rows: the row map needs every
  block's height for scrolling; a larger design.
- `wrap.rs`'s `graphemes`, which allocates a `String` per grapheme
  and could use the new iterator: a follow-up, listed below.

## Sources of truth

- Run 46418350890 `summary.md` (`virtual_rows` medians).
- Local profile `profile/virtual_rows-diagnostics_rows.folded`
  (2026-11-30, `9c41789`).
- `crates/glyph-editor/src/inline_diagnostics.rs`,
  `crates/glyph-core/src/grapheme.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Target | `diagnostics_rows` | Largest UI-thread stall per event in the run that users hit (each publish); a clear cause, not a guess |
| Kind | Core performance change, no behaviour change, no experiment | Same rows and columns; nothing to switch on |
| Grapheme walk | Chunk iterator in `glyph-core` | Removes the per-grapheme root lookups for every caller; a local `as_str()` fast path would keep the slow path for rows crossing a chunk edge, and collecting the prefix into a `String` would copy up to a whole long line |
| Slice | Bounded to the diagnostic's start | The tail slice is pure waste |
| Goal | `diagnostics_rows` median down by at least half on the profile server (≤ 22 ms), aiming under 16 ms | The two fixed parts are about half the loop; a frame at 60 Hz is the line where a publish stops being visible |
| Version bump | Next patch, untagged | Performance fix, no new behaviour |

## Files created / modified

- `crates/glyph-core/src/grapheme.rs` (`graphemes`, `Graphemes`,
  tests).
- `crates/glyph-editor/src/inline_diagnostics.rs` (`column`,
  placement slice, `by_line`, tests).
- `docs/architecture/core.md` (the grapheme iterator),
  `docs/architecture/editing-model.md` (the measurement line),
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Grapheme iterator

`Graphemes` over a `RopeSlice`: holds the chunk iterator and a
`GraphemeCursor`; a grapheme inside one chunk is borrowed; at a chunk
edge it carries the pending bytes into a small owned buffer. Unit
tests and proptest against `next_grapheme_boundary`.

## Phase B — Placement

Bounded slice, `column` over `graphemes`, `by_line` with line starts.
Existing `inline_diagnostics` tests unchanged and passing; the new
proptest against the old `column` kept as a test-only reference.

## Tests

- `cargo nextest run -p glyph-core -p glyph-editor` and
  `cargo clippy -p glyph-core -p glyph-editor` in the dev container.
- `virtual_rows diagnostics_rows` before and after in the dev
  container (median), and the profile again to confirm the two parts
  are gone from the top.
- After the maintainer commits and pushes: a `Profile` dispatch on
  `virtual_rows` against the parent (with change 224, otherwise base
  set to the parent).
- Full check left to CI.

## Definition of done

- No slice to the document's end and no per-grapheme rope lookup in
  `inline_diagnostics`.
- `diagnostics_rows` median at least halved in the dev container;
  the number recorded in `editing-model.md` and here.
- Proptests pass; `graphemes` documented in `core.md`.
- `Cargo.toml` at the next patch; `CHANGELOG.md` `(untagged)` heading
  with a Changed entry ("Inline diagnostic rows are built about N×
  faster after a language server publishes many diagnostics");
  roadmap row updated.

## Open risks to watch during implementation

- Grapheme boundaries across chunk edges: `glyph-core` already
  handles regional indicators carried across an edge
  (`scan_chunk_forward`); the iterator must reuse that, and the
  proptest has to build ropes whose chunks split clusters.
- `glyph-core` is a pure crate: new code there makes the next
  mutation run cover it; mutants found go to a follow-up as usual.
- If the goal is missed after both parts are fixed, `layout` and
  `set_blocks` are next; record the numbers and ask before widening.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Graphemes` holds the chunk iterator | It holds the current chunk and looks the next one up by byte when a step reaches its end (once per chunk), reusing `next_boundary_after`'s loop with the chunk given | The same scan code as `next_grapheme_boundary`, so boundaries (cap points included) agree by construction |
| Placement slices `start + part .. item.start` | It slices from the row's start to the line's end (`by_line` yields each line's char range); `column` stops at `to` | A diagnostic starting inside a grapheme still counts that whole grapheme, as before; the slice stays bounded |
| `column` matches the old per-grapheme code exactly | A grapheme crossing a rope chunk edge is measured as one string, not chunk by chunk | The old sum could differ for sequences `unicode-width` measures together (an emoji with U+FE0F split by a chunk edge); the proptest's reference measures whole graphemes |
| `diagnostics_rows` median at least halved (≤ 45 ms in the dev container) | 90 ms → about 53–60 ms (about 1.7×); goal missed, landed on the maintainer's choice | After the fix the profile spreads over `by_line`'s line lookups (22 %), `set_blocks` (17 %, out of scope), `layout` (12 %) and the line slice (7 %); none of the planned parts remains on top |

## Status

Done in 0.12.14 (untagged). `virtual_rows diagnostics_rows`, dev
container median: 90.2 ms before, 53.0–60.6 ms after (three runs).
In the profile after, the slice to the document's end and the
per-grapheme rope lookups are gone; what is left is listed in
Deviations. Tests: `cargo nextest run -p glyph-core -p glyph-editor`
(2032 passed) and `cargo clippy -p glyph-core -p glyph-editor
--all-targets` in the dev container; the full check is left to CI.
The `Profile` dispatch on `virtual_rows` is the maintainer's after
the push.

| Deferred | Why | Where it would go |
|---|---|---|
| `set_blocks` clones every source's blocks and drops the old `RowMap` per update | Shared by all block sources | A follow-up performance change |
| `wrap.rs` `graphemes` allocates a `String` per grapheme | Could use `glyph_core::grapheme::graphemes`; not in this hot path | A follow-up performance change |
| Rows laid out for visible lines only | Row map needs all heights | A design change if publishes stay slow |
| `by_line`'s three line lookups per line (22 % after this change) | Goal missed but the maintainer chose to land; finding a line's number and bounds from one chunk lookup needs its own care (LF, CR, CRLF) | A follow-up performance change |
