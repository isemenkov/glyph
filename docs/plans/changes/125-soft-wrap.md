# Change 125 Implementation Plan — Soft wrap

With soft wrap on, a line wider than the text area is drawn on several
screen rows instead of scrolling sideways (change
[124](124-horizontal-scroll.md)). It is off by default, set by one
global `soft-wrap` key in `config.toml` and toggled for the run with
`toggle_soft_wrap` (`space w`). Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on the row
map of change [064](064-virtual-rows.md)
([editing-model.md](../../architecture/editing-model.md), virtual
rows), [ui.md](../../architecture/ui.md) (panes, gutter, scrollbar, hit
testing) and [render.md](../../architecture/render.md) (line cache).

## Scope recap

In scope:

- **Config**: `soft-wrap = false` (bool) in `config.toml`, applied on
  reload (change 117). `toggle_soft_wrap` flips it for every view of
  the run, shows `soft wrap on` / `soft wrap off` in the status bar,
  bound to `space w`.
- **Measuring** (`glyph-editor`): the editor gets a `Measure`
  (`Fn(&str) -> f32`, a grapheme's advance in logical pixels) from the
  binary, which builds it on `TextSystem` with a per-grapheme cache
  cleared on font, size or ligature changes. Tabs advance to the next
  stop. Tests use a fixed-cell measure.
- **Breaking**: a line wraps where the next grapheme would cross the
  text width: after the last space or tab before that point when there
  is one on the row, else at the grapheme. Continuation rows start
  with no indent (indent-preserving wrap is deferred). Wraps are
  computed per line on demand and cached per view by line text hash
  and width; cleared on width, font or toggle change.
- **Rows**: `RowMap` counts wrapped rows of a line (`ViewRow::Line {
  line, part }`); `Top { line, skip }` already scrolls inside a line, so
  scrolling, scroll-off and `set_blocks` count rows, and so do the
  page and screen motions of change
  [127](127-page-and-screen-motions.md) once both have landed.
- **Motions**: `j` / `k` (and arrow keys) move by screen rows inside a wrapped line, keeping the sticky x in pixels;
  `gj`/`gk` style line motions are not added. `x`, `%`, `gl`/`gh`,
  `home` / `end` stay line based (Helix behaviour).
- **Drawing** (`glyph-ui`): each row draws its slice of the shaped line
  at x 0; selections, hits, diagnostics and cursors are split per row.
  The gutter shows the line number on the first row only, signs on the
  first row, the diff column on every row of a changed line.
- **Scrollbar**: thumb by line position (top line and visible lines
  over the line count), so no wraps are needed for off-screen lines.
- **Hit testing**: a point maps to its row's slice, then to `Carets`.
- **Horizontal scroll** (124): `left` is 0 and the horizontal bar is
  hidden while wrap is on.
- **Docs**: `config.md`, `editing-model.md`, `ui.md`, `docs/keymap.md`,
  `CHANGELOG.md`.

Out of scope:

- Per-language or per-buffer wrap settings (maintainer chose one global
  key).
- Wrap at a fixed column narrower than the pane, wrap indicators,
  indent-preserving continuation rows.
- Virtual-text-inside-line interplay (no inlay hints exist).

## Sources of truth

- `crates/glyph-editor/src/rows.rs`, `view.rs`, `editor.rs`
  (`scrolled_top`), `commands.rs` (`vertical_motion`), `mouse.rs`.
- `crates/glyph-ui/src/pane.rs` (`Rows`), `gutter.rs`, `scrollbar.rs`,
  `hit.rs`.
- `crates/glyph-render/src/text.rs` (`TextSystem`, `Carets`).
- `crates/glyph-config` (keys), `docs/keymap.md`.
- Prior art: Helix soft wrap (row-based `j`/`k`, line-based
  `home`/`end`, scrollbar in lines), Zed wrap map.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Setting | One global `soft-wrap`, default `false` | Maintainer's answer; code editors default off |
| Toggle | `toggle_soft_wrap`, `space w`, run-wide | Every command needs a key (`keymap.md` rule 4); `space w` is free and matches the `space` toggles of docks |
| Break width | Pixels from a `Measure` the binary injects | Same reason as 124's pixel offset: fallback faces are not whole cells; the editor stays free of `glyph-render` |
| Break point | Last space or tab on the row, else any grapheme | Word wrap reads better for prose and comments; long tokens still break |
| Wrap computation | Per line on demand, cached | Whole-file wrap on each resize costs O(file); only visible and nearby lines are needed |
| Scrollbar | By lines while wrapping | Exact rows need every line's wraps; Helix does the same |
| `j` / `k` | Screen rows | What users expect when lines wrap; line motions keep line semantics |
| Version bump | Next patch, untagged | New feature, off by default, backwards compatible |

## Files created / modified

Created:

- `crates/glyph-editor/src/wrap.rs`
- `docs/plans/changes/125-soft-wrap.md` (this file)

Modified:

- `crates/glyph-editor/src/rows.rs`, `view.rs`, `editor.rs`,
  `commands.rs`, `mouse.rs`, `lib.rs`
- `crates/glyph-config` (key, reload)
- `crates/glyph-ui/src/pane.rs`, `panes.rs`, `gutter.rs`,
  `scrollbar.rs`, `hit.rs`
- `crates/glyph-render/src/text.rs` (grapheme advance)
- `crates/glyph/src/app.rs`, `mouse.rs`
- `crates/glyph-bench` (scroll a wrapped file)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `editing-model.md`, `ui.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Wraps and rows

1. `Measure`, `wrap::breaks(line, width, measure)` with unit and
   property tests (every row fits unless one grapheme is wider; rows
   cover the line exactly).
2. Wrap cache per view; `RowMap` line parts; `Top`, `scrolled_top`
   in rows; page and screen motions in rows if change 127 landed first.

## Phase B — Motions, config, toggle

1. `vertical_motion` by rows with pixel sticky x.
2. `soft-wrap` key, reload, `toggle_soft_wrap`, `space w`, status
   message.

## Phase C — Drawing, hits, scrollbar

1. `Rows` row slices; selections, hits, diagnostics, cursors per row;
   gutter on first rows.
2. Hit testing per row; drag across rows.
3. Scrollbar by lines; 124's offset and bar off while wrapping.

## Tests

- `glyph-editor`: breaks at spaces, at graphemes for long tokens, tabs,
  wide graphemes; `j`/`k` through wrapped rows keep x; scroll-off in
  rows; toggle on/off keeps the cursor line on screen; blocks above a
  wrapped line.
- `glyph-ui`: a wrapped line draws on N rows, cursor and selection on
  the right row, gutter number once, hits map to the right offset.
- `glyph-config`: key parses, reload applies.
- `glyph-bench`: scroll one wheel notch in a 100 000-line file of long
  lines with wrap on, against off.

## Definition of done

- With `soft-wrap = true` or after `space w`, no text of a line is
  past the right edge; `j`/`k` walk the rows; off restores 124.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  entry under Added; roadmap row `done`; config, editing-model, ui and
  keymap docs updated.

## Open risks to watch during implementation

- Measuring graphemes alone ignores kerning and ligatures; a row could
  come out a pixel or two wider than measured. Clip, and leave one
  pixel of slack in the width.
- Rows that start mid-ligature or mid-cluster: breaks must sit on
  grapheme boundaries and slices on cluster boundaries.
- Bidi lines: slices are logical ranges; RTL runs within a row reorder
  per row. Visual order across rows is not handled (logical, as today).
- Cache invalidation on edits of lines above the top must keep `Top`'s
  `skip` valid (clamp it to the line's row count).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Measure` is `Fn(&str) -> f32` | `Measure { advance, tab, cell }`: the closure plus the tab stop and the line break's cell | Breaking needs the tab stop and the break's width, which a per-grapheme closure cannot give |
| Measure built on `TextSystem` | `TextSystem::advances()` builds `Advances` with its own `FontSystem` over a copy of the font database | The editor measures inside commands, where the binary's `TextSystem` cannot be borrowed; the copy costs the faces the measure loads |
| Each row draws its slice of the shaped line at x 0 | Each row is pushed and shaped as its own line holding its slice | Same pixels with no slicing of glyph runs; ligatures, RTL runs and tab stops then work per row, as the breaks measure them |
| Tabs advance to the next stop | Stops counted from the row's start | Matches how the row's own shaped line lays tabs out |
| Wrap where the next grapheme crosses | Also the line break's cell counts on the last row, which breaks like a grapheme but never leaves the break alone on a row | An insert cursor at the end of a full row stays visible, with no empty row that normal mode cannot reach |
| — | The git log view never wraps | Its graph gutter draws one row per line |
| — | `Editor::set_view_width`, `Viewport::width` | The editor needs the text area in pixels; `set_view_size` keeps its signature |
| — | `scroll_view_to(view, top)` takes a line while the view wraps | The scrollbar counts lines then |

## Status

Done in 0.7.5 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Per-language `soft-wrap` | Maintainer chose a global key | A change when asked |
| Indent-preserving continuation, wrap marks | Not asked | A change when asked |
| Wrap at a fixed column | Not asked | A change when asked |
