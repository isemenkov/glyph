# Change 092 Implementation Plan — Default font size 11.5, line height 1.2

The default `font-size` goes from 14 to 11.5 logical px, and the line
height Glyph derives from the font size goes from `round(font-size ×
1.43)` to `round(font-size × 1.2)`, for a denser editor.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#configtoml) and
[render.md](../../architecture/render.md) (font settings, change 014).

## Scope recap

In scope:

- `Config::defaults().font_size`: `14.0` → `11.5`.
- `LINE_HEIGHT_FACTOR` in the binary: `1.43` → `1.2`. Line height stays
  rounded to whole logical px: 14 at 11.5 (13.8), 17 at 14 (16.8), 19 at
  16 (19.2), 7 at 6, 86 at 72.
- Tests that assert the default size or derived heights.
- Docs: `config.md` (default, formula), `render.md` (formula and its
  example), `CHANGELOG.md`.

Out of scope:

- A `line-height` key in `config.toml` (see deferrals).
- Test and bench fixtures that build `TextSettings` at 14 / 20 directly
  (`glyph-render` tests, `glyph-bench`, `glyph-ui` icons and dock pane
  tests): they don't read the defaults, and their measured baselines in
  `render.md` and `testing.md` stay comparable.

## Sources of truth

- `crates/glyph-config/src/config.rs` (`Config::defaults`).
- `crates/glyph/src/app.rs` (`LINE_HEIGHT_FACTOR`, `line_height`).
- Maintainer's request: 11.5 and 1.2.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Size and factor | Default `font-size` 11.5, factor 1.2 | As asked |
| Rounding | Keep `round()` to whole logical px | Rows stay on the pixel grid; cursor, selection and gutter quads stay crisp; unchanged rule |
| Line height configurable | No; factor stays a constant | Not asked; deferred below |
| Version bump | Minor, `0.5.0`, untagged | Breaking by the process table: default behaviour users rely on changes. Users without `font-size` get smaller text, and every user gets tighter lines with no key to restore 1.43 |

## Files created / modified

Created:

- `docs/plans/changes/092-smaller-default-font.md` (this file)

Modified:

- `crates/glyph-config/src/config.rs` (default, `defaults` test)
- `crates/glyph/src/app.rs` (factor, `line_height` and
  `config_maps_to_text_settings` tests)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `docs/architecture/render.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Defaults

1. Change the default size and the factor; update the tests'
   expected values.
2. Docs, changelog, version, roadmap row, plan status.

## Tests

- `glyph-config` `defaults`: `font_size` is 11.5.
- `app` `line_height_is_derived_from_the_font_size`: 14 → 17, 6 → 7,
  72 → 86, plus 11.5 → 14 for the new default.
- `app` `config_maps_to_text_settings`: 16 → line height 19.
- `make ci`.
- Manual look in the app: no clipped descenders or accents between
  rows, cursor and selection fill the row.

## Definition of done

- Default size 11.5, factor 1.2, tests above pass, `make ci` green.
- `Cargo.toml` version `0.5.0`; `CHANGELOG.md` has
  `## [0.5.0] - YYYY-MM-DD (untagged)` with under **Changed**:
  "**Breaking:** the default `font-size` is 11.5 (was 14) and line
  height is 1.2 × the font size (was 1.43)."
- `config.md` and `render.md` show the new default and formula;
  roadmap row filled.

## Open risks to watch during implementation

- JetBrains Mono's ascent + descent is about 1.32 em, above 1.2: tall
  glyphs (`gjpqy`, accents on capitals, `|`) may reach into the
  neighbouring row. `cosmic-text` positions by line height, so glyphs
  still draw, but a highlighted row or selection band may cut them.
  If it shows, stop and ask (options: 1.25 or 1.3, or centre the
  baseline differently).
- UI pieces sized off the line height (popups, picker rows, tab bar,
  dashboard, git log graph spacing) get shorter; check they still lay
  out and the git log graph's curves stay readable.
- Icon cells scale with `font-size × cell / advance` and follow the
  size; check Nerd Font icons at 11.5 px.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files listed above only | Also `crates/glyph-ui/tests/scene.rs` and the five `scene__dashboard_*` snapshots: `versionless` now also writes the centred version run's x as `<x>` | The bump to `0.5.0` shortens the version by one glyph and moved its centred x by 4 px; the helper already meant a bump to leave snapshots alone |

## Status

Landed in 0.5.0 (untagged). Clippy, tests, doc tests and `cargo deny`
pass; `cargo fmt --check` fails only on unrelated uncommitted
`git_diff` work in `glyph-editor`. The manual look in the app is left
to the maintainer.

| Deferred | Why | Where it would go |
|---|---|---|
| `line-height` key in `config.toml` | Not asked; would let users restore 1.43 | A later change if wanted |
