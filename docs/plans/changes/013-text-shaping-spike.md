# Change 013 Implementation Plan — Text shaping spike

Spike K3 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
shape and draw text in the K2 window with `cosmic-text`, and answer the
open text questions with code and measurements: shape only the visible
lines from the rope (research option B) or keep one `cosmic-text`
`Buffer` per document (option A); draw with `glyphon` or an own glyph
atlas; find fonts with `fontdb` alone or with fontconfig; how tabs,
ligatures, ZWJ emoji and Arabic map between shaped clusters and char
offsets; and how long 200 lines take at 4K on RADV and on lavapipe.
Results go into [render.md](../../architecture/render.md). The shaping
module (per-line cache, cluster ↔ char mapping) stays as the base S09
(renderer) and S10 (editor pane) build on; the stand-ins (compiled-in
sample text, a key scrolling it one line) are replaced in S10 / S13.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[core.md](../../architecture/core.md),
[workspace.md](../../architecture/workspace.md),
[testing.md](../../architecture/testing.md),
[risks.md](../../architecture/risks.md), research "Text positions,
layout and fonts for a code editor" (layout and fonts halves), and
change [011](011-window-and-frame-pacing.md) (window and surface).

## Scope recap

In scope:

- `cosmic-text` and `glyphon` added to `[workspace.dependencies]`.
- `glyph-render` `text` module: a `FontSystem` wrapper (family by name,
  size, line height), a per-line shape cache keyed by line content and
  font settings, `shape_visible(lines)` taking `(line index, &str)`
  pairs (no rope type in `glyph-render`), and cluster ↔ char offset
  mapping (x for a char offset, char offset for an x).
- Drawing through `glyphon` into the K2 surface and into an offscreen
  texture; the clear stays as the background.
- `glyph` binary: the window shows a compiled-in sample (about 400
  lines of Rust from this repository plus a line each of tabs,
  ligatures, ZWJ emoji, Arabic); `j` / `k` scroll it one line (the
  stand-in for an edit: every press shapes one new line and redraws).
  The K2 color switch on key press goes; the blink stays.
- Benchmarks in `glyph-bench`: option A vs B shaping cost and memory,
  and an offscreen 4K frame.
- Dev image: emoji and Arabic fonts so the mapping tests run in
  `make ci`.

Out of scope:

- Quad pipeline, cursor and selection drawing, offscreen PNG
  comparisons, fractional-scale text: S09.
- Editor pane, status bar, real scroll from a `View`: S10.
- Font family and ligature keys in `config.toml`: S09 (font) / S10
  (ligatures); the spike uses a constant family.
- A bundled default font and its OFL licence file: S09 (see Decisions).
- Soft wrap, bidi cursor motion, long-line windowing (research "Long
  lines"): later steps; the spike only records the shaping time of one
  10 000-char line.
- Opening a file: S13.
- Removing `libfontconfig-dev` / `libfreetype-dev` from the dev image:
  a config-only change after S09 confirms they are unused.

## Sources of truth

- Research "Text positions, layout and fonts for a code editor"
  (frozen, unverified): options A / B, what B owns, fonts table, the
  three "to verify" items.
- `cosmic-text` 0.19.0 source (read for this plan):
  `BufferLine::new` / `shape` / `layout` / `layout_runs` work on one
  line; `Buffer::lines` is a public `Vec<BufferLine>`; `LayoutGlyph`
  carries `start` / `end` byte offsets of its cluster in the line,
  `x`, `w` and the bidi `level`; `shape.rs` shapes a tab as a space and
  moves it to the next stop at `tab_width × space advance` (columns in
  a monospace font). Shaping is `harfrust`, outlines `skrifa`, raster
  `swash`, fonts `fontdb` 0.23.
- `fontdb` 0.23 features: `fontconfig` is `fontconfig-parser`, a pure
  Rust reader of `fonts.conf` for font directories; it is not the C
  library and gives no aliases or fallback order.
- `glyphon` 0.12.0 source: `TextArea` borrows a `&Buffer`;
  `TextAtlas` (mask and color atlases, `etagere`, LRU trim),
  `TextRenderer::prepare` / `render`; depends on `wgpu` ^30 with
  `wgsl` and on `cosmic-text` ^0.19 with default features.
- [render.md](../../architecture/render.md): stack table, "glyphon
  could replace the text half; decide in the first rendering plan",
  fonts open question, frame-pacing targets (key to submit under 4 ms).
- [core.md](../../architecture/core.md): positions are char indices;
  motions snap to graphemes.

## Decisions

### Layout

| Decision | Proposal | Why |
|---|---|---|
| A or B | B: shape visible lines only. Text lives once (the rope); the caller passes `(line index, &str)` for the visible lines; `glyph-render` keeps a `BufferLine` per line in an LRU cache keyed by a hash of the line text plus font family, size and tab width | Research proposal; cost bounded by the screen, no second copy of a 1 GB file. Phase C measures A beside it; a switch to A is a deviation |
| Cache size | Visible lines × 3, at least 256 entries; evicts least recently used | Scrolling back and forth and splits stay warm; bounded memory. Number checked in Phase C |
| Bridge to `glyphon` | One `Buffer` per pane whose `lines` are filled each frame from the cache (moved in, moved back after `prepare`) | `TextArea` needs a `&Buffer`; `Buffer::lines` is public, so no reshape and no text copy beyond the visible lines. If moving lines in and out breaks `cosmic-text`'s layout state, fall back to `set_text` of the visible lines only and record it |
| Char ↔ x mapping | From `LayoutGlyph::start` / `end` (bytes) to char offsets; a cluster covering several graphemes (ligature) is split evenly by grapheme count; inside a ZWJ or combining cluster there is one position; an RTL cluster maps its start to its right edge | Research "What B has to own"; even split keeps the cursor drawable inside `->` without turning ligatures off |
| Bidi | Logical order only; `cosmic-text` reorders for display | Research proposal, Helix does the same; documented as a limit in render.md |
| Tabs | `cosmic-text`'s own tab handling with `tab_width` in columns | Source shows stops at `tab_width × space advance`; Phase B tests confirm it in JetBrains Mono |

### Drawing

| Decision | Proposal | Why |
|---|---|---|
| Atlas | `glyphon` 0.12 for the spike; an own atlas only if `glyphon` misses the frame target or the line bridge fails | It already has mask and color atlases, LRU trim and a `wgpu` 30 build; an own one is several hundred lines S09 would have to test. Against: `glyphon` releases follow `wgpu` majors, so every `wgpu` bump waits for it (risks.md row). The decision is final in render.md after Phase D |
| Colour emoji | Through `glyphon`'s color atlas (`swash` reads CBDT / COLR) | No extra code; checked with Noto Color Emoji |
| Placement | Integer physical pixels per glyph (`glyphon` default); scale 1.0 here | Fractional scale is S09 |

### Fonts

| Decision | Proposal | Why |
|---|---|---|
| Discovery | `fontdb` through `cosmic-text`'s `FontSystem`, with `fontdb`'s `fontconfig` feature (pure Rust `fonts.conf` reader, comes with `glyphon`'s default `cosmic-text` features anyway); no C fontconfig | Finds the user's font directories without a C library; fallback order is `cosmic-text`'s per-script lists. The research table treats "fontconfig" as the C library only; recorded in render.md |
| Family | Constant `JetBrains Mono` in the spike; missing family falls back to `cosmic-text`'s monospace choice with a `warn` | In the dev image and on the maintainer's host; config key in S09 |
| Bundled font | Not in this change; S09 decides with the config key and the OFL licence file | The spike needs no fresh-setup guarantee; tests rely on the dev image's fonts |
| Test fonts | Dev image adds `fonts-noto-color-emoji` and `fonts-noto-core` (Arabic) next to `fonts-dejavu-core` and `fonts-jetbrains-mono` | Mapping tests for ZWJ emoji and Arabic run in `make ci`; Debian packages, nothing committed |

### Measuring

| Measure | How | Target (written to render.md) |
|---|---|---|
| Shape 200 visible lines (B) cold / warm / one line changed | `divan` bench, sample text, JetBrains Mono 14 px | Warm and one-changed under 1 ms; cold recorded |
| Option A | `divan`: `Buffer::set_text` of a 100 000-line file, then shape the first 200 lines; one-line edit synced into the buffer; peak memory with the K1 allocator counter | Recorded beside B |
| One 10 000-char line | `divan`: shape it once | Recorded (input for the long-line step) |
| Frame at 4K | `divan` offscreen bench: 3840×2160 `Rgba8UnormSrgb` target, 200 lines × 120 columns, warm cache; `prepare` + `render` + `queue.submit` + `poll(Wait)`; lavapipe in `make bench`, RADV in `make gui-shell` | Under 4 ms on RADV; lavapipe recorded |
| Key to frame submitted with text | K2 `debug` line `key to present`, `j` held 10 s (Locus repeat), RADV and lavapipe | Under 4 ms (same target as K2) |
| Atlas | Glyph count, atlas size after the sample and after the emoji line, logged at `debug` | Recorded |

Numbers come from the dev image (Mesa 25.0.7) on the maintainer's
Locus session, as in K2; benchmark sources are committed, raw outputs
are not.

### Dependencies and version

| Decision | Proposal | Why |
|---|---|---|
| `cosmic-text` | 0.19.0, `default-features = false`, features `std`, `swash` in `glyph-render` | Latest; shaping, fallback, raster. `glyphon` turns its default features back on (adds `fontconfig`, i.e. `fontconfig-parser`, and `sys-locale`); the explicit list keeps our own intent visible. MIT OR Apache-2.0, MSRV 1.89 |
| `glyphon` | 0.12.0 in `glyph-render` | Latest; built for `wgpu` 30 and `cosmic-text` 0.19. MIT OR Apache-2.0 OR Zlib. Enables `wgpu`'s `wgsl` feature (S09 needs it anyway) |
| `deny.toml` | Only changed if `cargo deny` reports a licence outside the allow list, each addition named with its crate | Expected: `harfrust`, `skrifa`, `swash`, `fontdb`, `ttf-parser`, `etagere`, `lru`, `unicode-*` are MIT / Apache-2.0 / Unicode-3.0; `naga`'s `wgsl-in` may pull `hexf-parse` (CC0-1.0, noted in 011) |
| Version bump | Patch, `0.1.10` → `0.1.11`, untagged | New backwards-compatible feature (the window shows text) before 1.0; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-render/src/text.rs` (`TextSystem`: fonts, metrics,
  line cache, `shape_visible`)
- `crates/glyph-render/src/text/map.rs` (cluster ↔ char offset
  mapping)
- `crates/glyph-render/src/text_draw.rs` (`glyphon` atlas, renderer,
  `Buffer` bridge)
- `crates/glyph-render/tests/text.rs` (offscreen draw on lavapipe,
  mapping tests on real fonts)
- `crates/glyph-bench/benches/text.rs` (A vs B, long line, 4K frame)
- `crates/glyph/src/sample.rs` (compiled-in sample, scroll stand-in)
- `docs/plans/changes/013-text-shaping-spike.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.11`; `cosmic-text`, `glyphon` in
  `[workspace.dependencies]`; `Cargo.lock`.
- `crates/glyph-render/Cargo.toml`, `src/lib.rs`, `src/surface.rs`
  (text pass after the clear), `src/gpu.rs` if the offscreen path needs
  a shared target helper.
- `crates/glyph/src/app.rs` (text in the window, `j` / `k` stand-in,
  color switch removed).
- `crates/glyph-bench/Cargo.toml`.
- `docker/dev/Dockerfile`: `fonts-noto-color-emoji`, `fonts-noto-core`.
- `deny.toml` only if a licence needs it.
- `docs/architecture/render.md`: stack table (`cosmic-text`,
  `glyphon` versions, no longer "proposed"); new "Text" section
  (option B, cache, mapping rules, tabs, ligatures, bidi limit, fonts);
  measurements; open questions answered or kept.
- `docs/architecture/workspace.md`: `cosmic-text`, `glyphon` rows, out
  of the candidates list.
- `docs/architecture/testing.md`: `glyph-render` text tests,
  `glyph-bench` text benchmarks.
- `docs/architecture/risks.md`: `cosmic-text` pinned version;
  `glyphon` lockstep with `wgpu`.
- `docs/architecture/ui.md` only if the mapping API changes what the
  pane section says.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.11` section.

## Phase A — Dependencies and fonts

1. Dependencies, version `0.1.11`; Dockerfile fonts; rebuild the
   image, remove old containers and replaced images.
2. `TextSystem::new` loads system fonts, picks JetBrains Mono, logs
   family and font count at `debug`. `make deny`.

## Phase B — Shaping and mapping

1. Line cache and `shape_visible`; cluster ↔ char mapping.
2. Unit tests on JetBrains Mono, Noto Color Emoji, Noto Sans Arabic
   (list under Tests). `make test`.

## Phase C — Benchmarks on the CPU

1. `benches/text.rs`: B cold / warm / one changed, A, long line;
   `make bench ARGS="--bench text"`.
2. A vs B decided from the numbers; cache size checked.

## Phase D — Drawing

1. `text_draw.rs`: atlas, renderer, `Buffer` bridge; text pass in
   `surface.rs` and offscreen.
2. `tests/text.rs` offscreen draw; 4K frame bench on lavapipe, then
   RADV from `make gui-shell`.
3. `app.rs`: sample text, `j` / `k`, key to present on Locus on RADV
   and lavapipe (held key from `wtype`, as in K2, with the
   maintainer's approval).
4. Atlas decided (glyphon kept or own atlas named as a deviation and a
   follow-up step).

## Phase E — Docs and checks

1. Architecture files, `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci`.
3. No mutation run: `glyph-render` and `glyph` are not pure crates.
4. Clear the incremental cache.

## Tests

`glyph-render` unit and integration tests (fonts from the dev image;
a missing font prints `skipped: …` and passes, as the offscreen test
does for a missing adapter):

- Cache: same text and settings hit; changed text, size or tab width
  miss; eviction drops the least recently used; `shape_visible` of a
  scrolled window reshapes only the new line.
- ASCII: char offset → x → char offset round-trips at every offset;
  x past the end maps to the line end.
- Tabs: `\tx` and `ab\tx` with `tab_width` 4 put `x` at column 4;
  `abcd\tx` at column 8.
- Ligature: `a->b` and `!=` in JetBrains Mono form one cluster for
  `->` / `!=` (or the test records that the font did not ligate);
  offsets inside it get evenly split x values, strictly increasing.
- Combining and ZWJ: `e\u{301}x` and `👩‍💻x` each give one cluster for
  the first grapheme; no position inside it; the emoji glyph comes from
  the color font.
- Arabic: `مرحبا abc`: RTL clusters have an odd level; mapping offsets
  stay in logical order and each x lies inside its cluster.
- Offscreen (`tests/text.rs`): draw `Hg` on a 64×32 target on
  lavapipe; pixels differ from the background inside the text box and
  equal it outside.

`glyph`: sample scroll stand-in — `j` past the end and `k` before the
start stay in range.

Benchmarks (`glyph-bench`, not run by `make ci`): the measuring table.

Manual (Phase D): text appears in the window on Locus, `j` / `k`
scroll, blink still works; key-to-present lines.

Checks: `make ci` (`df -h /` first).

## Definition of done

- `make run` shows the sample text in the Glyph window on Locus,
  `j` / `k` scroll it, nothing else from K2 regresses; no `unsafe`.
- Every row of the measuring table has a number in render.md; A vs B,
  glyphon vs own atlas and font discovery are decided there; the three
  research "to verify" items are answered.
- All listed tests pass in `make ci`; `cargo deny` passes with the new
  crates.
- `render.md`, `workspace.md`, `testing.md`, `risks.md` updated.
- Root `Cargo.toml` version `0.1.11`; `CHANGELOG.md` has
  `## [0.1.11] - <date> (untagged)` with an `Added` entry for text in
  the window (sample text, `j` / `k` scroll, JetBrains Mono with
  fallback, color emoji) and a `Removed` entry for the key-press color
  switch.
- `make ci` green; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- Moving `BufferLine`s in and out of a `glyphon` `Buffer` may not be
  supported (layout state, scroll, `redraw` flag); then the bridge sets
  the visible lines' text each frame and the per-line cache only saves
  shaping where `cosmic-text` keeps it. Measured and recorded.
- `cosmic-text`'s shape cache and our line cache may double-cache;
  keep `shape-run-cache` off and check memory in Phase C.
- `glyphon` pulls `cosmic-text` default features; `sys-locale` reads
  `LANG` and may change fallback order between machines. Recorded if
  tests differ host vs container.
- JetBrains Mono's ligatures come from `calt`; `harfrust` must apply
  it by default. If not, the ligature test records it and S10 decides.
- `fonts-noto-core` is large (about 100 MB in the image); if the image
  grows too much, swap it for a single Arabic font package and say so.
- Lavapipe 4K frames may be slow (tens of ms); recorded, not a target.
- RADV on Oland (GCN 1) and atlas texture limits: check the max 2D
  texture size is not hit by the 4K bench.
- A 10 000-char line may take long enough to stall a frame; recorded
  for the long-line step, not fixed here.
- `naga`'s `wgsl-in` (via `glyphon`) may need a licence entry
  (`hexf-parse`, CC0-1.0); added to `deny.toml` with its crate named if
  so.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `deny.toml` only for a licence | Advisory ignore `RUSTSEC-2026-0192` (`ttf-parser` unmaintained) with reason | `fontdb` 0.23 under `cosmic-text` 0.19 still uses it, no release without it; licences needed no change. The mitigation risks.md already names |
| Files list: no new dependency for `glyph-render` beyond the two crates | `glyph-render` also uses the existing `unicode-segmentation` workspace dependency | Grapheme boundaries inside clusters; no new crate |
| Atlas size logged at `debug` | Glyph count only | `glyphon` 0.12 keeps its atlas sizes private |
| 4K bench: 200 lines at 14 px / 20 px | Lines 10.8 px apart, 14 px glyphs | 200 lines × 20 px do not fit 2160 px; glyph size and count unchanged. A second bench, `prepare_4k`, splits the CPU part out |
| Ligature test: one cluster for `->` / `!=`, or recorded | Recorded: JetBrains Mono applies `calt` one glyph per char; the even split is tested on synthetic glyphs in `text/map.rs` | Real fonts in the image never form a multi-char ligature cluster |
| Key to present on Locus in the debug build (as K2) | Debug and release builds | Debug misses 4 ms with text (RADV p50 5.6 ms), release meets it (p99 2.2 ms); both recorded so the target is judged on release |
| Held key by `wtype` as in K2 | Same, from a throwaway root `gui` container, keys sent only while `locusctl` showed Glyph focused, window closed with `locusctl action close`; scripts in the session scratchpad | Keys must not reach another window |
| — | `Gpu::draw` (clear plus a render pass callback), `Gpu::headless`, `OffscreenTarget` with read back in `gpu.rs`; `WindowSurface::draw` takes the pass callback, `format()` and `size()` | Text pass in the clear's render pass; offscreen target shared by the test and the 4K bench |

## Status

Planned 2026-11-02. Implemented 2026-11-02: Phases A–C and D 1–2, 4
done; option B and `glyphon` kept, fonts through `fontdb` without C
fontconfig (render.md). `make ci` green 2026-11-02 (306 tests). D 3 run on
Locus with the maintainer's approval: text, scroll and blink work; key
to present in render.md. Landed 2026-11-02.

| Deferred | Why | Where it would go |
|---|---|---|
| Quads, cursor, selection, PNG comparisons, fractional scale | Not part of the spike | S09 |
| Font family and ligature config keys, bundled font | Need config and licence handling | S09, S10 |
| Long-line windowing, soft wrap, bidi cursor motion | Separate steps | Later phase 1–2 steps |
| Drop `libfontconfig-dev` / `libfreetype-dev` from the image | Confirm after S09 | Config-only change |
