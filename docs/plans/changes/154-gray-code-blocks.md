# Change 154 Implementation Plan — Gray code block tints

The Dark theme tints code blocks blue, yellow, mauve and teal by depth
(change [146](146-code-block-style.md), carried into Dark by
[148](148-dark-theme.md)). The colors compete with syntax highlighting
and read as meaning something they do not. This change makes the four
depth tints a ramp of cool grays, each depth lighter than the one
around it, so nesting reads as elevation. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#panes) (code block spans) and
[config.md](../../architecture/config.md#colors) (theme keys).

## Scope recap

In scope:

- New Dark defaults for `code-block-1` to `code-block-4`, in
  `crates/glyph-config/themes/dark.toml`, `Colors::defaults`
  (`config.rs`) and `Theme::default()` (`theme.rs`).
- Snapshots that record the old tints.
- Docs: `config.md` (defaults and why), `ui.md` if it names colors,
  `CHANGELOG.md`.

Out of scope:

- `code-block-scope` (stays `#868a91`), the background, current line
  and every other key.
- Drawing: spans, corners, gaps, cycling after four depths unchanged.
- Per-kind colors, a light theme.

## Sources of truth

- `crates/glyph-config/themes/dark.toml`, `crates/glyph-config/src/config.rs`
  (`Colors::defaults`), `crates/glyph-ui/src/theme.rs` (`Theme::default`).
- `crates/glyph-render` blends on an sRGB surface, so tints mix in
  linear light; every figure below is measured that way over Dark's
  `background` `#1e1f22`.
- `crates/glyph-ui/tests/snapshots/scene__*` with code blocks.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer: core default; theme colors cannot sit behind a flag, and users override them in `[colors]` |
| Hue | Cool gray `#a8adb8` at rising alpha | Matches Dark's blue-gray UI grays (`#868a91`, `#bcbec4`) instead of a flat white haze |
| Shape | Monotonic ramp, lighter per depth | Depth reads as elevation; the jump back at depth 5 (ΔE 11.6) still parts it from depth 4. Alternating two grays (ΔE 7.9) was rejected: depths 1 and 3 look alike |
| Values | `#a8adb80d`, `#a8adb816`, `#a8adb81f`, `#a8adb828` (5 / 9 / 12 / 16 %) | Composed `#323438`, `#3c3e43`, `#45474c`, `#4c4e54` (L 21.7 to 33.2) |
| Text contrast | Foreground `#bcbec4` on the fills 6.7, 5.8, 5.0, 4.5 : 1 | Keeps WCAG AA (4.5) through depth 4; a stronger ramp (`#ffffff0a`…`#ffffff21`) fell to 3.0 |
| Neighbour contrast | ΔE 9.9 background to depth 1, then 4.6, 4.0, 3.1 | Subtler than today's 27–45, above a just-noticeable 2.3; the gap units and rounded corners mark the edges too |
| Version bump | Next patch, untagged | Look change of defaults, no key, command or binding change, like 146 |

## Files created / modified

Created:

- `docs/plans/changes/154-gray-code-blocks.md` (this file)

Modified:

- `crates/glyph-config/themes/dark.toml`, `src/config.rs`
- `crates/glyph-ui/src/theme.rs`
- `crates/glyph-ui/tests/snapshots/` (code block scenes)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Colors

1. Set the four values in `dark.toml`, `Colors::defaults` and
   `Theme::default()`.
2. Update the code block snapshots; check each diff changes only the
   tint colors.

## Phase B — Finish

1. Render the nested Rust scene to PNG at scale 1 with a throwaway
   test (not kept) and look at depths 1 to 4 and the cursor rule on
   them.
2. Docs, changelog, version; `make ci`.

## Tests

- Existing: the test that `dark.toml` matches `Colors::defaults` and
  `Theme::default()` covers the three copies; the code block scenes
  take the colors from the theme.
- No new tests: the change is data.

## Definition of done

- Dark's code blocks are the four cool grays above, in the snapshots;
  `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Changed; roadmap row `done`; `config.md` updated.

## Open risks to watch during implementation

- Comments (`#7a7e85`) lose contrast on the deeper grays (3.1 to
  2.0 : 1, about what the colored tints gave); judged on the PNG.
- The `code-block-scope` rule (`#868a91`) shows less on depth 4;
  judged on the PNG, the key stays out of scope unless the
  maintainer widens it.
- Selection `#214283` and search hits sit over the tints; check they
  still stand out on the lightest gray.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| PNG of the nested Rust scene | PNG of a four-depth Rust source with comments at each depth, a selection and search hits, in Dark's syntax colors | The nested scene reaches depth 3 only and `Theme::default()` has no syntax colors, so it could not show the comment and depth-4 risks |

## Status

Done in 0.9.6 (untagged). The PNG of four nested depths (throwaway
test, removed) shows the ramp lighter per depth; comments on depth 4
are dim but legible, the `code-block-scope` rule shows on depth 4,
selection and search hits stand out on every gray. The snapshot
diffs change only the tint colors (depth 4 appears in none).

| Deferred | Why | Where it would go |
|---|---|---|
