# Change 212 Implementation Plan — Mip chain panic on some odd sizes

The maintainer reports Glyph panicking at start:

```
thread 'main' panicked at crates/glyph-render/src/image.rs:140:45:
index out of bounds: the len is 11984 but the index is 11984
```

`downsample` reads past the last texel of a level. Its `taps` computes
each output texel's span in floating point: `end = n * ratio + ratio`
with `ratio = from / to`. For the last output texel `end` should be
exactly `from`, but rounding can land it a hair above, so the loop
takes one more texel, index `from`, with a weight near zero. 329 of
the sizes 2 to 3999 do this (21, 27, 29, 31, 39, 55, 75, 107, …). The
panic is a 112 × 107 level (11984 texels): row 107 of 107. Change
[210](210-sharp-dashboard-logo.md) uploads the dashboard logo at its
exact pixel size, so such sizes now reach `mip_chain` at ordinary
window sizes and scales.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md) (image mip chain)
and change [210](210-sharp-dashboard-logo.md).

## Scope recap

In scope:

- **`taps` in exact integer arithmetic**: output texel `n` of `to`
  covers `[n·from, (n+1)·from)` and source texel `x` covers
  `[x·to, (x+1)·to)`, both in units of `1/(from·to)` of a row; the
  overlap is an integer and the weight is `overlap / from`. No texel
  past `from - 1` can appear, and weights of each output sum to one
  up to one `f32` rounding.
- Tests for the failing sizes.

Out of scope:

- `resize.rs` `taps` (Lanczos): it already clamps its range to
  `from`, so it cannot overrun.
- The box filter itself, the sampler, how the logo is sized.

## Sources of truth

- `crates/glyph-render/src/image.rs`: `downsample`, `taps`, tests.
- `crates/glyph-render/src/resize.rs`: `taps` (checked, not changed).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | A crash fix in existing code |
| Fix | Integer overlap of source and output spans | Exact for every size; removes the cause, not one symptom |
| Instead: clamp `end` to `from` (or the index to `from - 1`) | No | Hides rounding that also skews weights slightly; the integer form is as short and exact |
| Integer width | `u64` products (`u32 · u32` fits) | No overflow for any image size |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-render/src/image.rs`: `taps` rewritten, unit tests.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Exact taps

- `taps(from, to, n)`: for `x` in `n·from / to ..= ((n+1)·from - 1) / to`
  (integer division), overlap `min((x+1)·to, (n+1)·from) - max(x·to, n·from)`,
  push `(x, overlap as f32 / from as f32)` when the overlap is
  positive. Same signature and callers.

## Tests

- `mip_chain` of a 112 × 107 image builds every level without panic
  (the reported case).
- For every `from` in 1..=4096 with `to = (from / 2).max(1)` and every
  `n`: all taps index below `from`, weights are positive and sum to
  one within `1e-6`, and each source texel's weights over all outputs
  sum to `to / from` within `1e-6` (every texel counted, none twice).
- Existing mip tests (odd sizes down to one, colour space, alpha) keep
  passing.

## Definition of done

- No panic for any image size; reported size covered by a test.
- `make ci` passes.
- Version raised one patch in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with a Fixed line (a crash when
  drawing an image of certain odd sizes, such as the start dashboard's
  logo at some window sizes).
- Roadmap row updated.

## Open risks to watch during implementation

- Mutation tests on the old float `taps` may have relied on its exact
  output; a changed weight in the last decimal can move existing
  expected values. Update such asserts only if the new value is the
  exact one, and record it in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.12.2 (untagged). The reported 112 × 107 case and every size
up to 4096 are covered by tests. No existing assert moved.

| Deferred | Why | Where it would go |
|---|---|---|
