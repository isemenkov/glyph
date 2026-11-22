# Change 165 Implementation Plan — Research: text `prepare` per frame

The profiling pass of 2026-11-19 (see change
[162](162-screen-rows-once.md#measurements-that-motivate-it)) found
`Renderer::prepare` of the 4K typing frame at 815 µs on RADV (R7 240,
Oland), of which the text layers are about 530 µs
(`prepare_split_4k type_char`: text 537 µs, quads 127 µs). `perf` of
`full_4k type_char`: `glyphon`'s `prepare` 14.5 % of user cycles
inclusive, of it `LruCache::get` on the glyph cache 6.5 % self,
`HashSet::insert` into `glyphs_in_use` 2.7 %, `LayoutGlyph::physical`
2.5 %. Since change [109](109-kept-line-buffers.md) nothing is moved
any more; what is left is `glyphon` itself.

`glyphon` 0.12's `TextRenderer::prepare` clears its glyph list and,
for every glyph of every text area, computes its physical position,
looks it up in the atlas LRU (moving it to the front), marks it in use,
and pushes one instance; then it writes the whole vertex buffer. It
keeps nothing between frames, though a cursor move, a blink or a
hover changes no text, and a typed char changes one line. `render`
draws the last prepared instances, so a layer whose text is unchanged
could skip `prepare`.

This change measures the candidates with benches and ends with one
recommendation for the maintainer to approve; the fix is change
[166](166-text-prepare-kept.md) or, if a different candidate wins,
that plan is rewritten before approval.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#drawing),
[render.md](../../architecture/render.md#wgpu-and-glyphon-churn),
[workspace.md](../../architecture/workspace.md), changes
[105](105-prepare-fixed-cost.md), [109](109-kept-line-buffers.md).

## Scope recap

In scope, benches in `glyph-bench` (`typing`, `frames`) and the
analysis:

- Cases, 4K and 1080p, RADV and lavapipe: typed char, cursor move,
  blink (nothing but the cursor changes), one-line scroll, wheel
  scroll by 3 lines, two panes with a char typed in one, the picker
  open over a pane with a char typed in its query.
- What changes between consecutive frames in each case: text areas
  (line, origin, clip, color, scale) equal, moved, or changed, counted
  per layer.
- Candidates:
  - (a) as now;
  - (b) skip a layer's `prepare` when its text areas equal the last
    frame's (same shaped lines by cache entry and generation, same
    origins, clips, default colors, scale, viewport size), keep the
    renderer's instances; trim the atlas only after frames that
    prepared, so glyphs drawn from kept instances are never evicted;
  - (c) (b) with finer renderers: one `TextRenderer` per pane and per
    chrome component (tab bar, status bar, minibuffer, docks, popups,
    picker) instead of per layer, so a typed char re-prepares one pane;
  - (d) an own text pass in `glyph-render` replacing `TextRenderer`
    (own atlas with `etagere` and an LRU, or `glyphon`'s atlas if its
    API allows): each shaped line keeps its glyph instances relative to
    its origin with the atlas generation, a frame copies the visible
    lines' instances and writes only changed ranges of the vertex
    buffer;
  - (e) a change in `glyphon` itself (upstream pull request, or a
    fork until it lands): a `prepare` that keeps instances per area
    keyed by the caller; cost in the churn policy of
    [render.md](../../architecture/render.md#wgpu-and-glyphon-churn).
- Measured per candidate: `prepare` CPU, draw, memory, lines of code
  (written and removed), and for (d) and (e) what the `wgpu` upgrade
  path costs.

Out of scope: any product code change; shaping (`Compositor::shape`);
code block quads (change [164](164-code-block-fill-research.md)).

## Sources of truth

- `glyphon` 0.12.0 `src/text_render.rs` (`prepare_with_depth_and_custom`,
  `prepare_glyph`), `src/text_atlas.rs` (`trim`, `glyphs_in_use`,
  `glyph_cache`).
- `crates/glyph-render/src/text_draw.rs` (`TextPass`, one renderer per
  layer, `trim`), `text.rs` (line cache entries), `renderer.rs`.
- Bench output and `perf` reports of 2026-11-19.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before a fix | Benches and one recommendation, as changes 098 and 105 | Candidates range from a few dozen lines (b) to replacing a dependency (d); only numbers per case decide |
| Order against 162–164 | Measured after change 162 lands, numbers before it recorded too | 162 changes the frame's CPU split; the research should see the frame the fix will meet |
| Where bench-only models live | `benches/research/text_prepare.rs` | Same pattern as 098 and 105 |
| Version | Next patch, untagged | Bench code only |

## Files created / modified

- `crates/glyph-bench/benches/typing.rs` (new cases: blink, wheel,
  two panes, picker), `benches/research/text_prepare.rs` (new).
- This plan (numbers and recommendation),
  `docs/architecture/testing.md` (bench list), `CHANGELOG.md`, root
  `Cargo.toml` version, `docs/roadmap.md` row.

## Phases

1. Cases and per-frame change counts with (a).
2. (b) and (c) as bench-only wrappers over `TextPass`, each image
   compared with (a).
3. (d) as a model: instances per line kept and copied, without an own
   atlas (timing of the copy and partial writes only), to bound its
   gain before anyone writes it.
4. (e): read upstream issues and pull requests for kept instances;
   cost of a fork against the churn table.
5. Numbers on RADV and lavapipe, two runs; recommendation here;
   `make ci`.

## Tests

- Each candidate's image equals (a)'s within tolerance 2 per channel,
  over a sequence of frames (so a skipped `prepare` that should not be
  skipped shows as a wrong frame).
- A model of (b) under atlas pressure (many distinct glyphs) draws no
  evicted glyph.

## Definition of done

- Numbers for every case and candidate; one recommendation, asked,
  with the expected `full_4k` sums after changes 162–164; version
  (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- Equality of text areas must include everything `glyphon` reads
  (scale, viewport, bounds, default color, the buffer's contents);
  a missed field draws a stale frame. The image comparison over frame
  sequences catches it.
- Atlas growth: `glyphon` grows the atlas and recreates bind groups;
  kept instances must be dropped when it does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| (b) and (c) as bench-only wrappers over `TextPass` | Models in `benches/research/text_prepare.rs` that drive `glyphon` directly over one-line buffers of their own (`Lines`), shaped from `TextSystem::visible_lines` like the product but in the run's color only; the product's text-only `prepare` is timed beside them | `TextPass` and `TextSystem::fonts_and_visible` are crate-private and the plan excludes product changes; the model's (a) lands within about 10 % of the product's text `prepare` in every case, so it stands for it |
| (c) one renderer per pane and chrome component | One renderer per clip rectangle of a layer (a pane's text, its gutter, the tab bar, the picker's list and query) | The scene does not name components below layers; a clip is the finest group the scene has, so (c)'s numbers are its best case |
| (b) trims the atlas "only after frames that prepared" | Trimmed every 64th frame, the next frame preparing every renderer | `glyphon` 0.12's `trim` clears `glyphs_in_use`, and only `prepare` marks a glyph in use: after any trim a kept renderer's glyphs are evictable, whatever the frame prepared. `tests/text_prepare.rs` shows a trim after every frame drawing an overwritten glyph under atlas pressure, and the periodic trim not |
| Kept instances dropped when the atlas grows | Not needed | `glyphon`'s grow keeps every glyph's place and the shader divides by the texture size, so kept instances stay valid; only eviction breaks them |
| `typing.rs` new cases | `Case` gained `blink`, `wheel`, `two_panes`, `picker` for the text benches only (`TEXT_CASES`); `full_*`, `damage_*` and the budgets keep their three cases | Keeps `bench-check` and earlier numbers comparable |
| `make ci` over this change's files | Also `crates/glyph-editor/src/code_block.rs` and `tests/code_blocks.rs` formatted, and one `;` added after `drop_changed` in `code_block.rs` | Change 168 landed them unformatted; `make ci`'s `cargo fmt --all` reformats them and clippy's `semicolon_if_nothing_returned` then fails, so no change could pass `make ci`. Maintainer asked for the fix here; nothing behaves differently |
| The image test as unit tests | Also a check before timing in each bench case: 12 frames, (b) and (c) against (a) with a trim period of 4 | The real frames are only in the bench |

## Status

Done 2026-11-22, 0.11.8 (untagged). Numbers and recommendation below;
the maintainer's choice is recorded under it; the fix is change
[166](166-text-prepare-kept.md), rewritten for the chosen candidate
before its approval.

Host as in change [105](105-prepare-fixed-cost.md#status): `bench`
profile, dev container (lavapipe) and the `gui` container with
`GLYPH_BENCH_GPU=hardware` (RADV, R7 240 Oland). `make bench
ARGS="--bench typing -- text_prepare"`, two runs per backend, medians
of 50 frames; runs differed by up to 30 % on RADV (run 2 slower
throughout), so differences under about 40 µs at 4K are noise.

### What changes between frames

Text areas (one per shown line) per frame, at 4K; layer 0 is the tab
bar (2 areas, always equal), layer 1 the panes with gutters, layer 2
the minibuffer (empty), layer 3 the picker.

| Case | Equal | Moved | Changed | Glyphs |
|---|---|---|---|---|
| `type_char` | 188 | 0 | 2 | 3 484 |
| `move_cursor` | 189 | 0 | 1 (the gutter's current line) | 3 482 |
| `blink` | 190 | 0 | 0 | 3 482 |
| `scroll_line` | 16 | 172 | 3 | 3 484 |
| `wheel` (3 lines) | 1 | 184 | 7 | 3 654 |
| `two_panes` | 302 | 78 | 2 | 7 808 |
| `picker` | 190 + 88 in the picker | 0 | 2 in the picker | 13 349 |

- A typed char changes two of 190 areas (its line and the status
  line), a cursor move one (the gutter's current line number), a blink
  none (the cursor is a quad). A scroll moves nearly every area and
  changes the lines that enter.
- `two_panes` at 4K: besides the typed line, 78 areas of the right
  pane move 10 px up or down on every other frame (the ones traced
  were its gutter numbers from about row 62 down) while the char is typed and
  removed; at 1080p nothing moves. A half-line shift of text that did
  not change looks like a drawing bug of its own; not followed here.
- So "nothing changed" happens for blinks and hovers; typing and
  scrolling change little text but `glyphon` redoes all of it.

### `prepare` per candidate

Text-only `prepare` in µs, run 1 | run 2; (a) is the model of the
product, "product" its text-only `Renderer::prepare`.

RADV, 4K:

| Case | (a) | (b) | (c) | (d) | product |
|---|---|---|---|---|---|
| `type_char` | 352 \| 369 | 391 \| 403 | 394 \| 414 | 66 \| 68 | 383 \| 415 |
| `move_cursor` | 429 \| 433 | 414 \| 457 | 25 \| 25 | 86 \| 87 | 430 \| 452 |
| `blink` | 361 \| 484 | 8 \| 10 | 12 \| 14 | 74 \| 94 | 386 \| 497 |
| `scroll_line` | 441 \| 447 | 440 \| 434 | 446 \| 436 | 93 \| 96 | 455 \| 492 |
| `wheel` | 489 \| 475 | 491 \| 503 | 484 \| 497 | 135 \| 145 | 497 \| 503 |
| `two_panes` | 790 \| 994 | 792 \| 970 | 387 \| 470 | 143 \| 186 | 816 \| 1076 |
| `picker` | 1206 \| 1578 | 910 \| 1119 | 27 \| 36 | 182 \| 214 | 1270 \| 1592 |

RADV, 1080p:

| Case | (a) | (b) | (c) | (d) | product |
|---|---|---|---|---|---|
| `type_char` | 174 \| 177 | 175 \| 173 | 147 \| 146 | 38 \| 36 | 181 \| 183 |
| `move_cursor` | 170 \| 171 | 166 \| 173 | 17 \| 16 | 37 \| 36 | 182 \| 187 |
| `blink` | 178 \| 185 | 5 \| 5 | 7 \| 8 | 37 \| 37 | 195 \| 200 |
| `scroll_line` | 259 \| 313 | 237 \| 296 | 248 \| 301 | 79 \| 76 | 256 \| 306 |
| `wheel` | 289 \| 327 | 313 \| 326 | 292 \| 318 | 104 \| 120 | 256 \| 324 |
| `two_panes` | 390 \| 409 | 401 \| 406 | 151 \| 156 | 73 \| 74 | 408 \| 427 |
| `picker` | 505 \| 497 | 342 \| 353 | 21 \| 21 | 70 \| 70 | 510 \| 532 |

lavapipe, 4K:

| Case | (a) | (b) | (c) | (d) | product |
|---|---|---|---|---|---|
| `type_char` | 503 \| 494 | 542 \| 515 | 572 \| 532 | 143 \| 122 | 570 \| 547 |
| `move_cursor` | 484 \| 492 | 505 \| 500 | 60 \| 59 | 131 \| 129 | 553 \| 551 |
| `blink` | 487 \| 498 | 27 \| 26 | 35 \| 36 | 134 \| 135 | 546 \| 564 |
| `scroll_line` | 520 \| 514 | 548 \| 550 | 580 \| 529 | 157 \| 157 | 564 \| 550 |
| `wheel` | 566 \| 612 | 607 \| 672 | 614 \| 631 | 233 \| 226 | 618 \| 668 |
| `two_panes` | 1180 \| 1271 | 1263 \| 1192 | 711 \| 572 | 264 \| 300 | 1272 \| 1484 |
| `picker` | 1812 \| 2161 | 1379 \| 1386 | 89 \| 94 | 302 \| 326 | 1780 \| 2101 |

lavapipe, 1080p:

| Case | (a) | (b) | (c) | (d) | product |
|---|---|---|---|---|---|
| `type_char` | 237 \| 258 | 263 \| 289 | 212 \| 256 | 57 \| 61 | 268 \| 281 |
| `move_cursor` | 263 \| 250 | 276 \| 243 | 38 \| 29 | 66 \| 60 | 297 \| 290 |
| `blink` | 260 \| 270 | 8 \| 8 | 13 \| 12 | 64 \| 56 | 276 \| 274 |
| `scroll_line` | 381 \| 367 | 397 \| 362 | 391 \| 346 | 134 \| 116 | 415 \| 369 |
| `wheel` | 429 \| 441 | 440 \| 441 | 442 \| 453 | 186 \| 168 | 425 \| 416 |
| `two_panes` | 620 \| 719 | 724 \| 731 | 315 \| 289 | 172 \| 151 | 725 \| 708 |
| `picker` | 913 \| 873 | 589 \| 664 | 59 \| 51 | 149 \| 131 | 933 \| 832 |

- (b) helps only a blink: every other case changes something in the
  panes layer, which then re-prepares whole. Its key check costs up to
  40 µs at 4K on top of (a) when it cannot skip.
- (c) also helps a cursor move (the gutter is its own clip), the
  other pane of a split and the pane under the picker; but a typed
  char re-prepares its whole pane (3 464 of 3 484 glyphs at 4K) and a
  scroll moves every line of it, so on the two cases that matter most
  it gains nothing.
- (d) is 4 to 6 times faster than (a) in every case that changes
  text: 66 µs instead of 352 for a typed char, 93 instead of 441 for
  a scroll, 135 instead of 489 for a wheel notch at 4K on RADV. With
  nothing changed it still copies and compares every instance (74 µs
  for a blink), where (b) and (c) do nothing.
- (d) is a bound: it times the copy, clip, compare and the partial
  write, plus the first sight of the 2 to 6 lines a scroll brings in
  (glyph placements from `SwashCache`), but no atlas. An own atlas adds
  a lookup per glyph of those new lines only (a few hundred per
  frame), and a per-line check that its glyphs were not evicted.
  Its write is from the first to the last changed instance; a typed
  char changes the frame's instance count, so it writes from the line
  to the end (59 KB at 4K, about 15 µs on RADV per change 105), which
  per-line slots with spare room would cut.

### Draw, memory, code

- Text-only draw on RADV at 4K: (a) 250–430 µs, (b) and (c) 20 to
  70 µs less in every case. The difference is the vertex upload
  `prepare` queued and the draw's submit carries; (d)'s partial write
  should show the same. lavapipe draws are 5–12 ms whatever the
  candidate (fill bound). One renderer per clip (5 to 9 at 4K
  instead of 3 to 4) costs no measurable draw time.
- Memory: (a) keeps 166 KiB of vertex buffers at 4K (688 KiB with the
  picker); (b) and (c) the same plus their keys (7 to 12 KB); (d)
  190–740 KiB of instances per line seen plus its buffer, growing
  with the lines a session shows until the line cache evicts them.
  All under 1 MiB.
- Code, estimated from the models and `glyphon` 0.12's sources:
  (b) about 60 lines in `text_draw.rs` (keys, skip, trim policy);
  (c) (b) plus a group id on `TextRun` set by `glyph-ui`'s components,
  about 150 lines over three crates; (d) replaces `TextRenderer`,
  `TextAtlas`, `Cache` and `Viewport` (1 640 lines of `glyphon` plus
  its 130-line shader) with about 900–1 200 lines of Glyph's own: a
  mask and a color atlas over `etagere` with an LRU and growth, the
  pipeline and shader, instances per cached line in `TextSystem`'s
  entries with an atlas generation, and the partial writes; it
  removes about 200 lines of `text_draw.rs`.

### (e) A change in `glyphon`

From `glyphon`'s repository and crates.io on 2026-11-22:

- 0.12.0 (2026-07-09) is the latest release; releases come about every
  four months, one per `wgpu` major it supports (it skipped 26 and
  27, see [render.md](../../architecture/render.md#wgpu-and-glyphon-churn)).
- No issue or pull request asks for kept instances, skipping
  unchanged text or partial writes. The closest, issue #181 (a
  `prepare` that appends, and `render_range`), was closed by the
  maintainer: they prefer one `TextRenderer` per layer, prepared "with
  different frequencies", to a new API. Kept instances keyed by the
  caller would be such an API.
- Pull request #180, merged on `main` after the 0.12.0 tag (the
  published 0.12.0 still has `glyphs_in_use`), replaces the in-use set
  with a generation per glyph. The next release therefore changes what
  `trim` means, which (b)/(c)'s trim policy depends on.
- A fork carrying (e) costs a rebase on every `glyphon` release
  (`main` is already moving the code it would touch) and still waits
  for `glyphon` on every `wgpu` major; (d) costs about as much code
  once, and removes the wait: Glyph's shader and pipeline would be its
  own `wgpu` call sites (about a dozen more than the churn table
  lists), and a `wgpu` bump no longer waits for a `glyphon` release.

### Expected `full_4k` sums

`full_4k` on RADV now (after changes 162, 167, 168): `type_char`
3 019 µs (prepare 844), `move_cursor` 2 822 (732), `scroll_line`
3 024 (754). Taking off (a) − candidate from `prepare`:

| Case | Now | (b) | (c) | (d) |
|---|---|---|---|---|
| `type_char` | 3.02 ms | 3.02 | 3.02 | about 2.73 |
| `move_cursor` | 2.82 ms | 2.82 | about 2.42 | about 2.48 |
| `scroll_line` | 3.02 ms | 3.02 | 3.02 | about 2.67 |

The change 166 gate ((b)/(c) under about 150 µs on the 4K `full_*`
cases on RADV: dropped) holds for (b) everywhere and for (c) on
typing and scrolling.

### Recommendation

**(d), an own text pass with glyph instances kept per shaped line**,
replacing `glyphon`'s renderer and atlas (`cosmic-text` and `swash`
stay). It is the only candidate that cuts the cost of the frames
users wait on most, typing and scrolling (about 0.3 ms off each 4K
frame on RADV, 4 to 6 times less text `prepare`), and it ends the
`wgpu` bump's wait on `glyphon`. Costs: about 1 000 lines of own code
in place of a maintained dependency, and owning glyph rasterization
bugs `glyphon` would otherwise fix. Within it, a renderer whose areas
are all unchanged can skip the copy too, which brings blinks and
hovers down to (b)'s 10 µs. Change 166 is then rewritten for (d)
before its approval.

Fallback: (c) alone, if replacing `glyphon` is judged too much; it
saves 0.4 ms on cursor moves, splits and pickers but nothing on typing
or scrolling.

Maintainer's choice, 2026-11-22: the best option from the research, so
(d); change 166 is rewritten for it before its approval.

| Deferred | Why | Where it would go |
|---|---|---|
| (d) own text pass, instances kept per line | Research step; the fix is a change of its own | Change [166](166-text-prepare-kept.md), rewritten for (d) |
| (d) instances diffed per line slot instead of first-to-last | A typed char writes from its line to the end today (59 KB at 4K) | Inside change 166 if (d) is chosen |
