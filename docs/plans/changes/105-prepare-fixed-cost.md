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

## Status

Planned 2026-11-14, waiting for approval.

| Deferred | Why | Where it would go |
|---|---|---|
