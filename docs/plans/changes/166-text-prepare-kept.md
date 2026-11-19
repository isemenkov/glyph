# Change 166 Implementation Plan — Text layers prepared only when their text changed

Implementation of the expected recommendation of change
[165](165-text-prepare-research.md): candidates (b) and (c). Each
pane and each chrome component gets its own `glyphon` `TextRenderer`;
a renderer whose text areas equal the last frame's skips `prepare` and
draws its kept instances; the glyph atlas is trimmed only after frames
that prepared. A cursor move, a blink or a hover then prepares no
text, and a typed char prepares one pane.

**Gate:** this plan is approved only after change 165's numbers. If
165 recommends another candidate ((d) own text pass, (e) `glyphon`
change), this plan is rewritten for it before approval; if (b)/(c)
win less than about 150 µs on the 4K `full_*` cases on RADV, it is
dropped and marked so in the roadmap.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#drawing), changes
[109](109-kept-line-buffers.md), [165](165-text-prepare-research.md).

## Scope recap

In scope:

- `TextPass`: renderers per text group instead of per layer; a group
  is what the scene names (a pane's text, the status bar, …), drawn in
  its layer's order.
- A fingerprint per group of what `glyphon` reads: for each text area
  the shaped line's cache entry and its generation, origin, clip,
  default color; plus scale and viewport size. Equal to the last
  frame's → no `prepare` for that group.
- Atlas trim only after a frame in which some group prepared, and all
  groups re-prepared when the atlas grows or is trimmed while kept
  instances name evicted glyphs.
- Scene: text runs carry their group id; `glyph-ui` components set it.

Out of scope: an own atlas or text pipeline; shaping; quads.

## Sources of truth

- Change 165's numbers and recommendation.
- `glyphon` 0.12.0 `TextRenderer::{prepare, render}`, `TextAtlas::trim`.
- `crates/glyph-render/src/text_draw.rs`, `scene.rs`, `renderer.rs`;
  `crates/glyph-ui/src/compositor.rs` and the components' text runs.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Group granularity | One group per pane, per dock pane, per chrome component and per popup or picker; set by the component that pushes the runs | A typed char changes one pane; finer (per line) is candidate (d)'s territory |
| Fingerprint | Hash of the fields above, compared with the last frame's per group, plus an exact-equality check of the small vectors behind it | Hash alone could collide into a stale frame; the vectors are small (a few hundred entries) |
| Shaped line identity | Cache entry index plus a generation bumped whenever the entry is reshaped or evicted | A line reshaped in place must not compare equal |
| Atlas trim | Skip `trim` after a frame with no `prepare`; on atlas growth or a trim that evicts, mark every group dirty | Kept instances point into the atlas; evicting their glyphs would draw garbage |
| Renderer count | Renderers kept in a map by group id, dropped when a group is not drawn for N frames (N = 60) | Popups and pickers come and go; bounded memory |
| What a frame draws | Unchanged; PNG goldens untouched | Pure speed fix |
| Version | Next patch, untagged | Fix of a per-frame cost |

## Files created / modified

- `crates/glyph-render/src/text_draw.rs`: groups, fingerprints,
  renderers by group, trim rule.
- `crates/glyph-render/src/scene.rs`: group id on text runs.
- `crates/glyph-render/src/text.rs`: entry generation.
- `crates/glyph-ui/src/*.rs`: components set their group.
- `crates/glyph-bench/benches/typing.rs`: cases of change 165 kept as
  product benches.
- `docs/architecture/render.md` (drawing, profiling numbers),
  `CHANGELOG.md`, root `Cargo.toml` version, `docs/roadmap.md` row.

## Phases

1. Before numbers: change 165's cases on RADV and lavapipe, two runs.
2. Tests first (below), failing or not compiling.
3. Entry generation in the line cache; group id in the scene.
4. Renderers per group, fingerprints, skip; trim rule.
5. Components set groups.
6. After numbers, docs, `make ci`.

## Tests

- New, `text_draw.rs`: a group whose areas are unchanged is not
  prepared (counter in test builds); a changed origin, clip, color,
  reshaped line, scale or viewport size prepares it again.
- New PNG sequence tests: type, move, blink, scroll, open and close a
  popup, frame by frame; every frame equals the same frame drawn with
  all groups prepared.
- New: atlas pressure (thousands of distinct glyphs across frames)
  with some groups kept; no frame differs from a fully prepared one.
- Existing PNG and scene tests unchanged.

## Definition of done

- 4K `move_cursor` and blink: text `prepare` under 20 µs on RADV;
  `type_char`: text `prepare` down by at least the share of the
  unchanged groups; numbers here and in render.md.
- Tests pass, goldens untouched; version (next patch) and changelog
  entry under Fixed; `make ci` passes.

## Open risks to watch during implementation

- A field `glyphon` reads that the fingerprint misses gives a stale
  frame; the sequence PNG tests are the guard.
- More renderers mean more draw calls and vertex buffers; measure the
  draw time with 10+ groups (picker over split panes with docks).
- Scroll moves every line's origin, so a scrolled pane always
  re-prepares; that case gains nothing here and is (d)'s case.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | | |

## Status

Planned; gated on change 165.

| Deferred | Why | Where it would go |
|---|---|---|
| Kept instances per line, partial vertex writes (scroll case) | Needs an own text pass or a `glyphon` change | Change 165 candidate (d) / (e) |
