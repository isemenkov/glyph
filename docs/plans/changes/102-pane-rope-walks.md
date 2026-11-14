# Change 102 Implementation Plan — Pane: one rope walk for the visible lines

Change [098](098-profiling-research.md) R4 found that
`EditorPane::lines` is two thirds of the 4K typing frame (186 of
292 µs on RADV, 100 000-line document): for each visible line it
descends the rope from the root four times (`line_to_char`,
`line_content_len`, `slice`, `char_to_byte`), about 1.7 µs a line.
The same pane's `render` looks lines up from the root again for every
search hit, selection and diagnostic drawn (`Rows::row`,
`Rows::spans`, `underline`, `char_to_line` per item): about 1.6 µs
per drawn hit, 160 µs with 100 hits on screen. The maintainer approved
fixing both ("one rope walk in `EditorPane::lines`" and the per-hit
cost); both have one cause, so they are one change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md),
[render.md](../../architecture/render.md#profiling).

## Scope recap

In scope:

- `Screen` (built by `lines` and by `render`) computes, once, the char
  start, content end, break end and byte start of every visible text
  line, walking the rope from the first visible line with one
  iterator.
- `EditorPane::lines` takes the line slices and offsets from that walk.
- `Rows::row`, `visible`, `spans`, `underline` and the cursor lookups
  take line offsets from the table and find a char's line by a binary
  search over it; chars outside the visible lines keep the rope lookup.

Out of scope: the gutter, status bar and scrollbar (1 % of the frame's
samples); shaping; `prepare` (change [105](105-prepare-fixed-cost.md)).

## Sources of truth

- Change 098 Status, R4: split and `perf` numbers.
- `crates/glyph-ui/src/pane.rs`: `Screen`, `EditorPane::lines`,
  `Rows`, `Row`.
- `ropey` 1.6 `RopeSlice::lines_at`: sequential lines from one
  descent.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the table lives | `Screen`, as `Vec<LineSpan { start, content_end, end, byte }>` indexed by visible line, built in `Screen::new` | Both `lines` and `render` build a `Screen`; one walk each, no state between components |
| How it is walked | `lines_at(first)` and running sums of each line's chars and bytes; virtual rows and folds skip lines in `screen.rows`, so the walk covers `screen.lines()` and the rows index into it | One descent per frame per pane instead of four per line |
| Char to line | `partition_point` over the table's starts; the rope's `char_to_line` only for chars outside it | Hits, selections and diagnostics overlapping the screen are found without the rope |
| Version | Patch, untagged, next free at landing | Performance fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-ui/src/pane.rs` | Line table in `Screen`; `lines`, `Rows` use it; tests |
| `docs/architecture/render.md` | Profiling section: the frame split after |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. The table with unit tests (CRLF and lone `\r` breaks, the last line
   without a break, an empty document, wide chars, virtual rows).
2. `lines` and `Rows` on the table.
3. `split_4k` and `hits_type_char` before and after; docs; `make ci`.

## Tests

- Table entries equal the rope's own `line_to_char`,
  `line_content_len` and `char_to_byte` for every visible line, over
  generated text with mixed breaks and widths.
- The existing scene snapshots and PNG references unchanged (they draw
  hits, selections, diagnostics, virtual rows, folds and CRLF text).

## Definition of done

- `split_4k type_char` (RADV): panes `lines` under 40 µs (186 µs
  before); `hits_type_char 100000` frame within 40 µs of the 0-hit
  frame (163 µs above it before); numbers in Status and render.md.
- Tests pass; version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- Rows whose line is not in `screen.lines()` order (folds, virtual rows
  between lines): the table is by line, the rows map to it; the
  snapshot tests with virtual rows cover it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Table in `Screen`, built in `Screen::new` | `LineTable` beside `Screen`, built by `EditorPane` from `screen.lines()` in `lines` and `render`; `caret` builds one for the cursor's line | The gutter and `Panes` build a `Screen` too and use no line offsets; the walk would cost each about 10 µs a frame for nothing |
| Walked with `lines_at` | One pass over the rope's chunks from the first line's byte, scanning for `\n`, `\r\n` and `\r` (`cr_lines`); a line inside one chunk keeps its text as that chunk's `&str`, one across chunks is sliced from the rope when drawn | With `lines_at`, each line's `slice` and `char` still descended the rope: panes `lines` 88 µs, `render` 67 µs |
| Files: `pane.rs` only in `glyph-ui` | Also `lines.rs`: `Lines::push_str_colored` | A `RopeSlice` made from a `&str` counts its chars and breaks again; about a quarter of what was left in `lines` |
| Tests over generated text | Every text of up to 4 parts from `a`, `日`, `👍`, U+0085, `\r`, `\n`, `\r\n` over every line range, plus a 30-line text across many chunks with lines longer than a chunk; no `proptest` in `glyph-ui` | Exhaustive over the small cases without a new dev dependency; U+0085 fails the test if `unicode_lines` is ever enabled |

## Status

Landed 2026-11-14 as 0.5.23 (untagged).

`make bench ARGS="--bench typing -- split_4k hits_type_char"` in the
`gui` service with `GLYPH_BENCH_GPU=hardware` (RADV, R7 240), medians
of 50, before → after (two runs after):

| Case | Before | After |
|---|---|---|
| `split_4k type_char` panes `lines` | 190.5 µs | 38.4 / 41.6 µs |
| `split_4k type_char` panes `render` | 34.1 µs | 24.6 / 25.8 µs |
| `split_4k type_char` frame | 310.2 µs | 133.9 / 144.3 µs |
| `hits_type_char 0` frame | 257.7 µs | 110.9 / 112.2 µs |
| `hits_type_char 100000` frame | 444.0 µs | 147.9 / 124.0 µs |

The 100 000-hit frame is 37 / 12 µs above the 0-hit frame (186 µs
before): within the 40 µs bound. Panes `lines` is at the 40 µs bound
(one run under, one 1.6 µs over); `perf` puts about half of it in the
gutter and status bar lines, out of scope here, and about 19 µs in
`EditorPane::lines` (186 µs before).

| Deferred | Why | Where it would go |
|---|---|---|
| Scrollbar ticks look up each hit's line in the rope | Out of scope; the largest part left of panes `render` with many hits | A change on the scrollbar |
| Gutter and status bar lines, about 20 µs of panes `lines` | Out of scope | A change on the gutter |
