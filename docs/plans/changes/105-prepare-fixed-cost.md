# Change 105 Implementation Plan — Research: the fixed cost of `Renderer::prepare`

Change [098](098-profiling-research.md) R4 found that
`Renderer::prepare` costs about 110 µs whatever the scene: a scene
holding only the empty minibuffer layer takes 106 µs on RADV, the tab
bar's two lines 131 µs, the whole 4K typing scene 525 µs. That fixed
part is a fifth of `prepare` and a fourteenth of the typing frame. The
maintainer approved a research step: time `prepare`'s parts apart,
name the fixed cost and end with a recommendation; a fix is a change
of its own.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#renderer).

## Scope recap

In scope, benches in `glyph-bench` (bench-only code) and the analysis:

- `prepare` of an empty scene, of one quad, one image, one shape and
  one text line, each alone, on lavapipe and RADV.
- The four sub-prepares (quads, images, shapes, text) timed apart on
  the typing scene, through a bench copy of `Renderer::prepare`'s body
  over the public pieces, or through `perf` where the pieces are not
  public.
- `perf` over the empty-scene case: which calls (buffer writes,
  `glyphon` atlas or viewport updates, allocations) make the fixed
  part.
- One recommendation, with the candidates found (skip unchanged
  uploads, keep buffers between frames, update the viewport only on
  resize) measured where a bench can model them.

Out of scope: any product code change; draw time; shaping.

## Sources of truth

- Change 098 Status, R4: split numbers.
- `crates/glyph-render/src/renderer.rs` `prepare`; `quad.rs`,
  `image.rs`, `shape.rs`, `text_draw.rs`; `glyphon` 0.12 `prepare`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before a fix | Benches and a recommendation, no product change | The fixed part's cause is not known yet |
| Bench placement | New cases in `typing` (`prepare_*`), off the budget check | Next to the frame they belong to |
| Version | Patch, untagged, next free at landing | Tooling (benches) |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-bench/benches/typing.rs` | `prepare_*` cases |
| This plan | Numbers, analysis, recommendation |
| `docs/architecture/render.md`, `testing.md` | Measured numbers, bench targets |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md` | Version, entry, row |

## Phases

1. Benches of the single-item and empty scenes on both backends.
2. Sub-prepare split and `perf` of the empty case.
3. Analysis and recommendation in Status.

## Tests

- Benches build in `make ci` (clippy over all targets).

## Definition of done

- The fixed cost named by call with numbers, one recommendation, the
  maintainer's choice recorded and the fix listed as deferred.
- Version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- The fixed part sits inside `glyphon` or `wgpu`: the recommendation
  then names the upstream call and what Glyph can avoid calling.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Sub-prepares timed through a bench copy of `Renderer::prepare` or `perf` | The typing scene with every layer cut to its quads, images, shapes or text alone (`prepare_split_4k`), and `perf` inside the text part | The passes are crate-private; a scene of one kind runs the same calls through the public `prepare` without copying product code |
| `prepare_*` cases only | Also `prepare_write_buffer` (one `Queue::write_buffer` of 16 B to 1 MiB) and `prepare_lines_4k` over a bench-only model in `benches/research/lines.rs` | `write_buffer` is the call every pass makes; the candidates for the text part can only be measured outside product code |
| `perf` as in change 098 | `perf record -e cpu-clock:u --call-graph dwarf --user-callchains` in the `profile` service | The host's `perf_event_paranoid` is 2 and the container user has no effective `CAP_PERFMON`: kernel samples and kernel call chains are refused |
| Candidates "keep buffers between frames", "update the viewport only on resize" measured | Not measured | Already done: every pass keeps its instance buffer (grown, never shrunk) and writes its uniform, and `glyphon` its viewport, only when the size changes |

## Status

Done 2026-11-14, 0.5.26 (untagged). Recommendation below;
the maintainer's choice is recorded under it; the fix is its own
change.

Host as in change [098](098-profiling-research.md#status): `bench`
profile, dev container (lavapipe) and the `gui` container with
`GLYPH_BENCH_GPU=hardware` (RADV, R7 240 Oland). Medians of the
bench's own per-iteration times; differences under about 15 µs moved
between runs.

### Single items

`make bench ARGS="--bench typing -- prepare_alone prepare_write"`: a
fresh renderer at 4K, `prepare` of the scene timed, an untimed draw
after each. `visible_N` is one empty layer with N lines shaped.

| Scene | RADV | lavapipe |
|---|---|---|
| No layers | 0.6 µs | 2.1 µs |
| One empty layer | 0.7 µs | 3.0 µs |
| Three empty layers | 0.8 µs | 2.9 µs |
| One quad | 5.1 µs | 14.1 µs |
| One image | 5.4 µs | 14.8 µs |
| One shape | 4.9 µs | 13.9 µs |
| One text line | 8.3 µs | 24.0 µs |
| Empty layer, 1 line shaped | 1.4 µs | 5.5 µs |
| Empty layer, 110 lines shaped | 32.8 µs | 57.4 µs |
| Empty layer, 400 lines shaped | 140.4 µs | 203.3 µs |

| `Queue::write_buffer` into a kept buffer | RADV | lavapipe |
|---|---|---|
| 16 B | 3.1 µs | 2.1 µs |
| 4 KiB | 4.5 µs | 2.6 µs |
| 64 KiB | 16.6 µs | 8.7 µs |
| 1 MiB | 206.7 µs | 103.6 µs |

- An empty scene costs under 1 µs on RADV: there is no fixed cost per
  frame. A pass with one item costs about 5 µs, most of it its one
  `write_buffer` (3 µs on RADV).
- What grows is the number of lines the text system holds from its
  last `shape_visible`: 0.3 µs a line at 110, 0.35 µs at 400, with no
  text run naming any of them.

### The typing scene split

`make bench ARGS="--bench typing -- prepare_split"`: per iteration a
key, a frame, then `prepare` of the scene with every layer emptied,
with only its quads, images, shapes or text, the text split into one
run per line, and whole. 3 layers, 13–40 quads, no images or shapes,
8 text runs, 215 shaped lines.

| `prepare` of | RADV `type_char` | RADV `move_cursor` / `scroll_line` | lavapipe `type_char` |
|---|---|---|---|
| Every layer emptied | 116 µs | 111 / 115 µs | 161 µs |
| Quads only | 118 µs | 119 / 119 µs | 141 µs |
| Images only | 94 µs | 100 / 102 µs | 121 µs |
| Shapes only | 94 µs | 95 / 101 µs | 117 µs |
| Text only | 500 µs | 516 / 534 µs | 654 µs |
| Text, one run per line | 526 µs | 544 / 552 µs | not run |
| Whole | 490 µs | 514 / 520 µs | 591 µs |

- The 110 µs that change 098 R4 took for a fixed part is this "every
  layer emptied" row: the 215 lines of the frame moved out of the
  line cache and back, which `prepare` does whatever the runs name.
  In R4's per-layer split each layer's `prepare` paid it again.
- Quads, images and shapes add nothing measurable on top; the text
  part is the whole `prepare`.
- 215 one-line text areas in place of 8 runs cost `glyphon` and
  `fill_buffers` about 26 µs more.

### The calls

`perf` over `prepare_alone_4k visible_400` on RADV (`cpu-clock:u`,
DWARF call chains, user space only; some chains unwind wrongly, so
shares are rough). Of the samples under `TextPass::prepare`:

- `TextSystem::restore_visible`: 13 %, a third of it its
  `Vec::contains` over the keys restored so far, quadratic in the
  visible lines.
- `take_visible`'s per-frame `HashMap` of first occurrences: 10 %
  growing it (`reserve_rehash`) and 6 % SipHash of its keys.
- `take_visible` itself and its `empty_line()` placeholder per line
  (an `AttrsList` with an owned family each): 7 %.
- `TextPass::prepare`'s own moves (slots, homes, the collect into
  `restore_visible`'s list with a placeholder per empty slot): 18 %.
- The rest is `malloc`, `wgpu` frames unwound into it by mistake and
  frames `perf` could not name.

Nothing in `wgpu` or `glyphon` makes the cost: with no runs,
`glyphon`'s `prepare` returns before writing, and its viewport is
written only on a size change.

### Candidates

`make bench ARGS="--bench typing -- prepare_lines"`: a copy of the
hand-over over the 215 lines of the 4K typing frame (181 distinct;
CPU only, no GPU call). Two runs.

| Way | Time |
|---|---|
| (a) now: take, `fill_buffers`, move back, restore | 143–162 µs |
| (b) the same moves; each cache entry notes the slot its line went to, so no per-frame map, no placeholders, a linear restore | 80–88 µs |
| (c) nothing moved: each cache entry keeps its line in a one-line `Buffer`, a frame borrows one per visible line, one text area each | 5.6–6.0 µs |

- (b) keeps the design and saves about 60 µs; the moves themselves
  and the clones of repeated lines (34 here) stay.
- (c) drops `take_visible`, `restore_visible`, `fill_buffers` and the
  clones (a repeated line is its one buffer drawn twice), for about
  26 µs more inside `glyphon` (the split's one-run-per-line row). Net
  about 110 µs off the 4K typing frame's 490 µs `prepare` on RADV.
  It costs one `Buffer` per cache entry, 104 B beside the 328 B
  `BufferLine` it holds (the line moves into it, nothing is copied):
  about 67 KB at the 4K frame's cache of 3 × 215 entries; and a
  `TextArea` per visible line, its clip taken from the run.

**Recommendation: (c)**, one-line buffers kept in the line cache and
one text area per visible line. It removes the per-line cost instead
of making it smaller; (b) is the fallback if keeping a `Buffer` per
entry is judged too heavy.

Maintainer's choice, 2026-11-14: the best option from the research,
so (c).

| Deferred | Why | Where it would go |
|---|---|---|
| (c) one-line buffers kept in the line cache, one text area per visible line | Research step; a fix is a change of its own | Next free change |
