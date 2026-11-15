# Change 118 Implementation Plan — Line height

A `line-height` key in `config.toml` sets the height of a text line as
a factor of `font-size`. Today the line height is fixed at
`round(font-size × 1.2)`; users who want looser or tighter lines cannot
change it. The default stays `1.2`, so nothing changes until the key
is set. Core functionality, not an experiment. Asked for while
planning change [117](117-config-reload.md), after which it also
applies on reload.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#configtoml) (font
keys, `FontSize` range check), [render.md](../../architecture/render.md)
(`TextSettings`, shaping and drawing) and
[ui.md](../../architecture/ui.md) (rows sized by the line height).

## Scope recap

In scope:

- `line-height` in `config.toml`: a number from 1.0 to 2.0, default
  `1.2`; the line height in logical pixels is
  `round(font-size × line-height)`.
- Every place that sizes by the line height follows it: views, gutter,
  status line, tab bar, minibuffer, docks, popups, pickers, dashboard,
  scrollbar, git log graph, mouse hit testing and scrolling. They all
  read `TextSettings::line_height` already, so the work is the key and
  checking each one at the ends of the range.
- Applied on config reload once change 117 has landed (through
  `text_settings`, which 117 calls on a font change).
- Tests, docs, changelog, version.

Out of scope:

- A line height in pixels, or both forms on one key (decided below).
- Per-component line heights (a taller status line, tighter popups).
- Text-height-only cursors or selections (they keep filling the line).
- Letter spacing or other font metrics.

## Sources of truth

- `crates/glyph-config/src/config.rs` (`FontSize`, `FONT_SIZE_MIN` /
  `MAX`, `Config`, `UserConfig`, `apply`, the error-span lookup).
- `crates/glyph/src/app.rs` (`LINE_HEIGHT_FACTOR`, `line_height`,
  `text_settings`).
- `crates/glyph-render/src/text.rs` (`TextSettings`, `Metrics::new`,
  `settings_key`) and cosmic-text 0.19 `buffer.rs`, which centres each
  run's glyphs in the line (`centering_offset = (line_height -
  glyph_height) / 2`), so extra height is split above and below.
- `crates/glyph-ui/src/` users of `line_height` (`pane.rs`,
  `picker.rs`, `gutter.rs`, `dock_pane.rs`, `panes.rs`,
  `dashboard.rs`, `popup.rs`, `graph.rs`, `minibuffer.rs`,
  `tab_bar.rs`, `status_bar.rs`, `scrollbar.rs`) and
  `crates/glyph/src/mouse.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's call. An ordinary font key next to `font-size` |
| Value form | A factor of `font-size`, `1.0` to `2.0`, integer or float, default `1.2` | Maintainer's call. It keeps its meaning when `font-size` changes (and with zoom later); pixels would need re-tuning per size, and one key meaning two things by magnitude is a trap |
| Range | `1.0` to `2.0` | Below 1.0 the centred glyphs of adjacent lines overlap (descenders into the next ascenders) and the cursor block clips them; above 2.0 is more space than text. Out of range reads like `font-size`: `config.toml:4: line-height: must be between 1 and 2, got 2.5` |
| Rounding | `round(font-size × line-height)` to whole logical pixels, as today | Whole-pixel rows keep text, cursor and quads on the pixel grid; same rule as the current derived height |
| Type | `LineHeight(f32)` newtype with `TryFrom<f64>` like `FontSize`; `Config::line_height: f32`; `LINE_HEIGHT_MIN`, `LINE_HEIGHT_MAX` and `LINE_HEIGHT_DEFAULT` constants in `glyph-config` | Same range-check path and error wording as `font-size`; `app.rs` drops `LINE_HEIGHT_FACTOR` for the config value |
| Vertical placement | Glyphs stay centred in the line by cosmic-text; cursor, selection, current line and search-hit quads keep filling the whole line | Centring is already what cosmic-text does; full-height highlights read as rows, as in other editors |
| Icons | The icon face keeps its size from the font size, not the line height; checked at 1.0 and 2.0 | An icon growing with line spacing would look off; check that `icon_size` uses the font size |
| Version bump | Patch, untagged: `0.7.2` if it lands after change 117 (`0.7.1`), else the next patch at the time | New backwards-compatible feature before 1.0; the default keeps today's look |

## Files created / modified

Created:

- `docs/plans/changes/118-line-height.md` (this file)

Modified:

- `crates/glyph-config/src/config.rs` (`LineHeight`, constants, key,
  default, merge, tests)
- `crates/glyph-config/src/lib.rs` (exports, if the constants are
  public there)
- `crates/glyph/src/app.rs` (`line_height`, `text_settings`, tests)
- `crates/glyph-ui/src/*` only where a check at the range ends shows
  a fixed-pixel assumption
- Scene snapshot tests in `glyph-ui` for 1.0 and 2.0
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md` (key row; "line height follows the
  size" sentence), `docs/architecture/ui.md` if it states 1.2,
  `docs/architecture/testing.md` (config → `TextSettings` row),
  `CHANGELOG.md`, `docs/roadmap.md`

## Phase A — Config

1. `LineHeight` with the range check, `Option<LineHeight>` in
   `UserConfig`, `line_height: f32` in `Config` (default `1.2`),
   merged in `apply`.
2. Tests: default, integer `1` and `2` accepted, `0.9` and `2.5`
   rejected with line and key, a string rejected with serde's message.

## Phase B — Binary

1. `line_height(font_size, factor)` = `round(font_size × factor)`;
   `text_settings` passes `config.line_height`.
2. Tests: `11.5 × 1.2 = 14` (today's value), `11.5 × 1.4 = 16`,
   `11.5 × 2.0 = 23`, `6 × 1.0 = 6`.

## Phase C — UI at the range ends

1. Scene snapshots at `line-height` 1.0 and 2.0 for a view with
   gutter, status line, tab bar, a picker and a popup: rows step by the
   line height, text centred, no overlap at 1.0.
2. Fix any component that adds a fixed pixel offset that only works
   near 1.2 (found by the snapshots).
3. Mouse: a click in the lower half of a tall line hits that line, not
   the next (`mouse.rs` tests at 2.0).

## Phase D — Docs and check

1. config.md row and sentence, ui.md, testing.md, changelog, version,
   roadmap row, plan status.
2. `df -h /`, `make ci`, clear the incremental cache.

## Tests

- Config parsing and range errors as in Phase A.
- `text_settings` heights as in Phase B; default config gives the
  same `TextSettings` as before the change.
- Scene snapshots at 1.0 and 2.0; existing snapshots unchanged at the
  default.
- Mouse hit testing at 2.0.
- With change 117 landed: a reload changing `line-height` reaches
  `TextSystem::settings()`.
- `make ci`.

## Definition of done

- `line-height` in `config.toml` sets the line height as a factor of
  `font-size`; the default looks as today.
- Version `0.7.2` (or the next patch), `CHANGELOG.md`
  `## [0.7.2] - <date> (untagged)`, **Added**: "`line-height` in
  `config.toml`: the height of a line as a factor of `font-size`, 1.0
  to 2.0, default 1.2."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Components that mix the line height with fixed pixels (`+ 4 px` of
  the status line and dock rows) may look unbalanced at 2.0; the
  snapshots decide whether that needs a change.
- The dashboard logo and its rows are sized for the default; check it
  still fits at 2.0 in a small window.
- Rounding at small sizes: `6 × 1.0` gives 6 px rows; descenders of
  the bundled font must not clip at 1.0.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Mouse hit test at 2.0 in `crates/glyph/src/mouse.rs` | In `crates/glyph-ui/tests/hit.rs` (`the_lower_half_of_a_tall_line_hits_that_line`) | Hit testing lives in the compositor; `mouse.rs` only turns wheel and touchpad travel into lines and already takes the line height as an argument |
| A test that a reload changing `line-height` reaches `TextSystem::settings()` | Covered in parts: `text_settings` maps `line-height`, and `TextSystem::set_settings` with a new line height reaching the buffers was already tested | `apply_config` runs on `App`, which needs a Wayland event loop; change 117 has no harness for it either |
| Fixes in `crates/glyph-ui/src/*` if a component assumed 1.2 | None needed | The snapshots at 1.0 and 2.0 show every row stepping by the line height with its padding split evenly; the dashboard fits a 400 × 200 window at 2.0 |

## Status

Planned 2026-11-15. Done 2026-11-15 in 0.7.2 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Line height in pixels | Factor chosen; one form per key | Not planned |
| Per-component line heights | Not asked for | Follow-up if asked |
