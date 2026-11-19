# Change 155 Implementation Plan — Wider code block gray steps

Change [154](154-gray-code-blocks.md) made Dark's code block tints a
ramp of cool grays (`#a8adb8` at 5 / 9 / 12 / 16 %). The maintainer
finds the depths too close to tell apart: past depth 1 neighbours
differ by ΔE 4.6, 4.0 and 3.1. This change spreads the ramp into even,
larger steps. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[config.md](../../architecture/config.md#colors) (theme keys).

## Scope recap

In scope:

- New Dark defaults for `code-block-1` to `code-block-4`, in
  `crates/glyph-config/themes/dark.toml`, `Colors::defaults`
  (`config.rs`) and `Theme::default()` (`theme.rs`).
- Snapshots that record the old tints.
- Docs: `config.md` (defaults and why), `CHANGELOG.md`.

Out of scope:

- Hue `#a8adb8`, `code-block-scope`, the background and every other key.
- Drawing: spans, corners, gaps, cycling after four depths.

## Sources of truth

- The three copies of the defaults named above.
- Figures blend in linear light over `background` `#1e1f22` (the sRGB
  surface of `glyph-render`), as in 154; ΔE is CIE76, contrast WCAG.
- `crates/glyph-ui/tests/snapshots/scene__*` with code blocks.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Retunes 154's core default; users override in `[colors]` |
| Values | `#a8adb80a`, `#a8adb817`, `#a8adb826`, `#a8adb838` (4 / 9 / 15 / 22 %) | Maintainer asked for the best option. Composed `#2e3034`, `#3d3f44`, `#4a4d52`, `#575a60` (L 19.9 to 38.2) |
| Neighbour contrast | ΔE 8.1 background to depth 1, then 6.9, 5.9, 5.6; depth 4 back to 5 is 18.4 | Even steps, each depth clearly apart (was 9.9, 4.6, 4.0, 3.1). Depth 1 drops 9.9 → 8.1 to buy room for the deeper steps |
| Text contrast | Foreground `#bcbec4` 7.1, 5.6, 4.6, 3.7 : 1 | WCAG AA (4.5) through depth 3; depth 4 (rare, four nested blocks) trades AA for a visible step. Rejected: 5 / 11 / 18 / 26 % (ΔE up to 9.9 / 7.2 / 6.4 / 5.6, but text 4.1 from depth 3, comments 1.5); 5 / 10 / 15 / 22 % (depth 2→3 only 4.6) |
| Version bump | Next patch, untagged | Look change of defaults, like 154 |

## Files created / modified

Created:

- `docs/plans/changes/155-code-block-gray-steps.md` (this file)

Modified:

- `crates/glyph-config/themes/dark.toml`, `src/config.rs`
- `crates/glyph-ui/src/theme.rs`
- `crates/glyph-ui/tests/snapshots/` (code block scenes)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Colors

1. Set the four values in the three copies.
2. Update the code block snapshots; check each diff changes only the
   tint colors.

## Phase B — Finish

1. Render a four-depth Rust source with comments, selection and search
   hits to PNG with a throwaway test (not kept), as in 154, and look at
   the steps and depth 4 text.
2. Docs, changelog, version; `make ci`.

## Tests

- Existing: the test that `dark.toml` matches `Colors::defaults` and
  `Theme::default()`; code block scenes take colors from the theme.
- No new tests: the change is data.

## Definition of done

- Dark's code blocks are the four grays above, in the snapshots;
  `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `config.md` updated.

## Open risks to watch during implementation

- Comments (`#7a7e85`) fall to 2.1 : 1 on depth 3 and 1.7 on depth 4;
  judged on the PNG.
- The `code-block-scope` rule (`#868a91`) on depth 4 `#575a60` shows
  less; judged on the PNG, the key stays out of scope unless the
  maintainer widens it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.9.7 (untagged). The PNG of a four-depth Rust source with
comments at each depth, a selection and search hits in Dark's syntax
colors (throwaway test, removed) shows each depth clearly apart from
the next; the depth 4 comment is dim but legible, the
`code-block-scope` rule shows on depth 4, selection and search hits
stand out on every gray. The snapshot diffs change only the tint
colors (depth 4 appears in none).

| Deferred | Why | Where it would go |
|---|---|---|
