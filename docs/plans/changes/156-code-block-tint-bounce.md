# Change 156 Implementation Plan — Code block tints bounce past depth 4

Code blocks take `code-block-1` to `code-block-4` by depth and wrap
around after the fourth (change [132](132-code-blocks.md)), so depth 5
gets `code-block-1`. Since [155](155-code-block-gray-steps.md) that is
the 4 % gray, almost the background: the maintainer finds the drop from
depth 4 (22 %) to depth 5 too far from the even steps before it. This
change walks the four tints back and forth instead: 1 2 3 4 3 2 1 2 3 4
…. Roadmap row: [docs/roadmap.md](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#colors) (theme keys).

## Scope recap

In scope:

- The tint of a block past depth 4, in `color_of`
  (`crates/glyph-ui/src/code_block.rs`).
- The unit test `colors_cycle_after_four_depths`.
- Doc comments that say "cycling": `Theme::code_blocks` (`theme.rs`),
  the `code_blocks` field of `Colors` (`config.rs`).
- Docs: `config.md` (the `code-block-1` … `code-block-4` row),
  `CHANGELOG.md`.

Out of scope:

- Tint values, the number of tints (four), `code-block-scope`, light
  themes' values.
- Spans, corners, gaps, the scope rule.

## Sources of truth

- `color_of` in `code_block.rs`, the one place a depth becomes a tint.
- Depth is 1-based (`depth.max(1) - 1`), as today.
- Figures from 155: Dark's neighbouring depths differ by ΔE 8.1 (from
  background), 6.9, 5.9, 5.6; depth 4 back to `code-block-1` 18.4.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer approved: it changes how the core code block feature picks a tint past depth 4; no new key or command |
| Order | Back and forth over the four tints, period 6: depth 1–4 → tints 1–4, 5 → 3, 6 → 2, 7 → 1, 8 → 2, … | Every step between neighbouring depths is one tint, so depth 4→5 is ΔE 5.6 like 3→4 instead of 18.4; a child never matches its parent (turns go 4→3 and 1→2); depth 5 text keeps depth 3's 4.6 : 1. Rejected: wrapping (today, the 18.4 drop); holding at tint 4 past depth 4 (nested blocks past 4 no longer apart) |
| Formula | `i = (depth - 1) % (2n - 2)`, tint `i` if `i < n`, else `2n - 2 - i`, with `n = colors.len()` | Written over the array length, not a literal 4; `n` is fixed at 4 by the type, so `2n - 2 > 0` |
| Version bump | Next patch, untagged | Look change of a default behaviour no one configures, like 154 / 155; not **Breaking:**, no key, command or binding changes |

## Files created / modified

Created:

- `docs/plans/changes/156-code-block-tint-bounce.md` (this file)

Modified:

- `crates/glyph-ui/src/code_block.rs` (`color_of`, test)
- `crates/glyph-ui/src/theme.rs`, `crates/glyph-config/src/config.rs`
  (doc comments)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Order

1. Change `color_of` to the formula above.
2. Rename `colors_cycle_after_four_depths` to
   `colors_bounce_back_after_four_depths`; build depths 1 to 10 and
   check tints 1 2 3 4 3 2 1 2 3 4.
3. Update the two doc comments.

## Phase B — Finish

1. Check no snapshot changes (no scene reaches depth 5, per 155's
   status); if one does, check its diff changes only depth 5+ tints.
2. Docs, changelog, version; `make ci`.

## Tests

- Changed: the unit test above covers the whole period and the turns.
- Existing: code block scenes (depths 1–4) stay unchanged.

## Definition of done

- Depths past 4 take tints 3 2 1 2 3 4 3 …; the unit test passes;
  `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `config.md` row says the tints go back
  and forth.

## Open risks to watch during implementation

- Depth 7 gets the 4 % tint next to depth 6's 9 %: ΔE 6.9, the same as
  depths 1 to 2, so fine; noted only because it is the faintest turn.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Test builds depths 1 to 10 and reads the chain's spans | Test builds depths 1 to 10 and calls `color_of` per block | In the tests' 200 px clip each nested box narrows, so depths 9 and 10 have no left span and the chain's first ten spans are not depths 1 to 10; `color_of` is the unit the order lives in |

## Status

Done in 0.9.8 (untagged). No snapshot changed.

| Deferred | Why | Where it would go |
|---|---|---|
