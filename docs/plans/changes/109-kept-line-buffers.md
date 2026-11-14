# Change 109 Implementation Plan — Shaped lines kept in their own buffers

Change [105](105-prepare-fixed-cost.md) found that `TextPass::prepare`
moves every line of the last `shape_visible` out of the line cache
into one `Buffer` per run, hands them to `glyphon`, and moves them back:
116 µs of the 4K typing frame's 490 µs `prepare` on RADV (215 lines),
paid whether a run names a line or not. The maintainer chose candidate
(c): each cache entry keeps its line in a one-line `Buffer`, and a
frame borrows them, one text area per visible line.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#drawing).

## Scope recap

In scope, `glyph-render` only:

- `TextSystem`'s cache entry holds a one-line `Buffer` in place of a
  bare `BufferLine`; `ShapedLine` and every reader of the line read it
  from there.
- `TextPass::prepare` builds one `glyphon` `TextArea` per line of each
  run, borrowing the entry's buffer: no line moves, no clone of a line
  shown twice (its one buffer is drawn at each place).
- Removed: `take_visible`, `restore_visible`, `fill_buffers`, the pool
  of per-run buffers, and `empty_line` where only they used it.

Out of scope: `glyphon`'s per-glyph `prepare` (the rest of the 490 µs);
shaping; the public API of `glyph-render` (`Scene`, `TextRun`,
`Renderer`, `TextSystem`'s public methods stay as they are).

## Sources of truth

- Change 105 Status: numbers, the candidates, the choice.
- `crates/glyph-render/src/text.rs` (cache, `ShapedLine`,
  `take_visible` / `restore_visible`), `text_draw.rs` (`TextPass`).
- `glyphon` 0.12 `TextRenderer::prepare`: reads `TextArea::buffer`'s
  `layout_runs()` and positions glyphs at `top + line_y * scale`.
- `cosmic-text` 0.19 `Buffer::layout_runs`: line `k`'s `line_top` is the
  sum of the earlier lines' heights (`line_height_opt` of their layout
  line, else the buffer's `Metrics::line_height`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the line lives | `Entry { buffer: Buffer, .. }`, the line its only element (`buffer.lines[0]`), the buffer's metrics set when the line is shaped | `glyphon` takes a `&Buffer`; one buffer per entry lets a frame borrow instead of move. 104 B per entry beside the 328 B line (change 105) |
| Borrowing fonts and buffers together | A crate-private `TextSystem` method returning `&mut FontSystem` and the visible lines' `&Buffer`s at once (disjoint fields) | `glyphon`'s `prepare` needs `&mut FontSystem` while the areas borrow the buffers; today's moves exist only to get around this |
| Where a run's line `k` is drawn | Its area's `top` is the run's origin plus the heights of the run's lines before it, each the layout line's `line_height_opt` or the metrics' line height, as `layout_runs` adds them now | Glyphs land on the same pixels as with one buffer per run; the PNG tests check it |
| Clip | Every area of a run gets the run's clip as `TextBounds` | Same cut as now; `glyphon` skips lines outside it per area |
| A line in two runs, or shown twice | The same buffer in two areas | No clone; what change 105 counted as 34 clones in the 4K frame |
| Errors | `check_runs` (`LinesOutOfRange`) and `glyphon`'s errors unchanged | Same contract for callers |
| Change 105's model bench | `prepare_lines_4k` and `benches/research/lines.rs` removed; `prepare_alone_4k`, `prepare_split_4k`, `prepare_write_buffer` stay | Its "now" no longer matches the product, and "kept" is the product; the kept benches show the result |
| Version | Patch, untagged, next free at landing (0.5.27 now) | Fix of a per-frame cost; nothing user-visible changes but speed |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-render/src/text.rs` | `Entry` holds a `Buffer`; `ShapedLine` reads from it; the borrow method; `take_visible` / `restore_visible` removed; tests |
| `crates/glyph-render/src/text_draw.rs` | One area per run line over borrowed buffers; buffer pool and `fill_buffers` removed; tests |
| `crates/glyph-bench/benches/typing.rs`, `benches/research/mod.rs`, `benches/research/lines.rs` | `prepare_lines_4k` and the model removed |
| `docs/architecture/render.md` | Drawing: no moves; profiling: before / after numbers |
| `docs/architecture/testing.md` | Bench list without `prepare_lines_4k` |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. Before numbers on RADV and lavapipe: `prepare_alone_4k`,
   `prepare_split_4k`, `full_4k` (two runs each).
2. Tests first: the new unit tests below, failing or not compiling.
3. Cache entry holds a `Buffer`; `ShapedLine` and the carets read it.
4. `TextPass` over borrowed buffers; removals.
5. Bench removals, after numbers, docs, `make ci`.

## Tests

- Existing PNG tests (`tests/png.rs`: text at scales 1 and 1.5, clipped,
  two colors, quads, images and shapes around text) pass unchanged:
  pixels as before.
- New, `text_draw.rs`: the areas built for runs `0..3`, `1..2` and an
  empty run: one per line, `top` stepping by the line height from each
  run's origin, each with its run's clip and color; a line in two runs
  gives two areas over the same buffer.
- New PNG test: a run whose line is shown twice and a line in two runs
  draw like the same text in separate shaped lines.
- `text.rs`: the visible-line test that used `take_visible` /
  `restore_visible` checks the borrowed buffers instead (each holds
  its one shaped line, a line shown twice is one buffer); cache
  eviction and settings change tests unchanged.
- `run_past_the_shaped_lines_fails_but_quads_draw` unchanged.

## Definition of done

- `prepare_split_4k type_char` on RADV: "every layer emptied" under
  5 µs, whole `prepare` about 110 µs lower than phase 1; `full_4k`
  `type_char` sum lower by about the same; numbers in render.md.
- Tests pass, PNG goldens untouched; version 0.5.27 (or next free) and
  changelog entry; `make ci` passes.

## Open risks to watch during implementation

- Float order: `top + k * line_height` per area against `line_top`
  inside one buffer may round a glyph to the next pixel at fractional
  scales. The PNG tests at 1.5 catch it; if they differ, compute the
  area's `top` exactly as `glyphon` adds `line_y` (or, failing that,
  ask before touching goldens).
- `Buffer::set_metrics` on a settings change: entries are reshaped on a
  settings change today (key includes settings); a buffer must never
  keep the old metrics. A test changes the line height and checks the
  drawn lines' spacing.
- 215 areas cost `glyphon` about 26 µs more (change 105); if it is
  more in the product, record it here.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The borrow method returns the visible lines' `&Buffer`s | It returns `VisibleBuffers`, a view over the cache that looks a line's buffer up when an area asks for it | Collecting all 215 buffers up front cost 7–8 µs on RADV every frame (one hash lookup per visible line, named by a run or not), above the 5 µs of the definition of done; the view costs nothing for lines no run names |
| Glyph count taken before `glyphon`'s `prepare` | Counted while `glyphon` reads the areas | One lookup per line instead of two; the count is a diagnostic only |
| Tests written before the code (phase 2) | Written with it | The new tests use `fonts_and_visible` and `areas`, which did not exist before; none of the old tests changed but the one over `take_visible` |

## Status

Done 2026-11-14, 0.5.27 (untagged). `make ci` passes; PNG goldens
untouched.

Host as in change [105](105-prepare-fixed-cost.md#status): `bench`
profile, dev container (lavapipe) and the `gui` container with
`GLYPH_BENCH_GPU=hardware` (RADV, R7 240 Oland). Before: the bench
binary built from 0.5.26; after: from this change. Medians of the
bench's own per-iteration times, two runs each, ranges over the runs.

| Case | RADV before | RADV after | lavapipe before | lavapipe after |
|---|---|---|---|---|
| `prepare_split_4k type_char`: every layer emptied | 116–125 µs | 0.8–0.9 µs | 159–172 µs | 2.2–3.6 µs |
| `prepare_split_4k type_char`: text, one run per line | 540–619 µs | 398–458 µs | 633–659 µs | 447–632 µs |
| `prepare_split_4k type_char`: whole | 501–578 µs | 388–447 µs | 580–604 µs | 453–643 µs |
| `prepare_split_4k move_cursor` / `scroll_line`: emptied | 113–127 µs | 0.8 µs | 146–184 µs | 1.9–2.6 µs |
| `prepare_alone_4k visible_110` / `visible_400` | 34–40 / 148–167 µs | 0.4–0.5 / 0.4–0.6 µs | 56–61 / 208–221 µs | 2.0–2.1 / 2.1–2.7 µs |
| `full_4k type_char`: `prepare` | 549–604 µs | 427–468 µs | 708–721 µs | 517–549 µs |
| `full_4k type_char`: sum | 1036–1123 µs | 913–970 µs | 6552–6677 µs | 6367–6532 µs |
| `full_4k move_cursor` / `scroll_line`: sum | 1065–1115 / 1248–1253 µs | 1037–1045 / 1124–1161 µs | 6744–6808 / 7289–7371 µs | 6263–6654 / 6931–7039 µs |

- "Every layer emptied" is under 1 µs on RADV: the per-line cost of
  the last `shape_visible` is gone. Whole `prepare` of the typing frame
  is about 110–130 µs lower on RADV, and the full frame's sum about
  120–150 µs lower.
- One run per line now costs no more than the frame's 8 runs (it cost
  about 30 µs more before): 215 text areas over kept buffers are as
  cheap for `glyphon` as 8 buffers of many lines.
- The second lavapipe run of `prepare_split_4k type_char` (642 µs
  whole) is an outlier against its `move_cursor` / `scroll_line` rows
  (482 / 443 µs) and the first run (453 µs).
- Open risks: glyphs land on the same pixels at scales 1 and 1.5 (PNG
  tests unchanged, and a line shown twice draws like two shaped
  lines); a line height change reaches the buffers and the areas'
  spacing (unit tests); the extra areas cost nothing measurable.

| Deferred | Why | Where it would go |
|---|---|---|
| — | | |
