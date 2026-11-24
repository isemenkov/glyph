# Change 170 Implementation Plan — Dashed diagnostic underline

Each diagnostic draws a solid 2 px line under its text in the severity
color (change [034](034-lsp-foundation.md)). The maintainer asked for a
dashed line instead, like the dashed rule beside the cursor's code
block (change [132](132-code-blocks.md)), keeping the severity color.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (diagnostics), changes
[034](034-lsp-foundation.md), [132](132-code-blocks.md).

## Scope recap

In scope (`glyph-ui`, `pane.rs`):

- **Dashes**: a diagnostic's underline is a row of dashes, one per
  cell column, each three quarters of a cell wide with an eighth of a
  cell free on both sides, the rule's proportions turned sideways.
  Same height (2 px), place (bottom of the line box) and color.
- **Grid**: dashes sit on the text area's cell grid (cell `k` from the
  row's x zero), not on the range's start, so they stay put as text
  and the view move, and two diagnostics side by side keep one
  rhythm. At a range edge off the grid (after an inlay) the dash is
  cut to the range; a cut piece of no width is not drawn.
- **Empty range / lone break**: still one cell, now one dash.

Out of scope: snippet tabstop marks (they share `Rows::underline` and
stay solid); colors, height, the gutter signs, inline diagnostics, a
config key for the style.

## Sources of truth

- `crates/glyph-ui/src/pane.rs` (`Rows::underline`, `UNDERLINE`,
  diagnostics and snippet loop in the text drawing),
  `crates/glyph-ui/src/code_block.rs` (`rule`: dash 3/4 of the
  period, 1/8 offset).
- `docs/architecture/ui.md`, diagnostics paragraph.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Dash shape | Per cell column, 3/4 cell dash, 1/8 cell gap each side | Maintainer's choice; matches the rule's proportions, reads as one dash per char in a monospace grid |
| Anchor | Cell grid of the row's x, not the range start | Dashes do not shift while typing inside a range or scrolling; neighbours line up |
| Snippet tabstops | Stay solid | Request names diagnostics only; a solid line keeps tabstops apart from diagnostics |
| Shape of the code | `underline` takes a dashed flag (or a `Stroke` enum) used by both callers | One routine for row splitting, empty range and clipping; only the quad emission differs |
| Version | Next patch, untagged | Visual change to an existing feature, nothing users configure or bind |

## Files created / modified

- `crates/glyph-ui/src/pane.rs` (`underline` dashes, callers).
- `crates/glyph-ui/tests/scene.rs` (dash test; snapshots with
  diagnostics updated).
- `docs/architecture/ui.md` (diagnostics paragraph), `CHANGELOG.md`,
  root `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Dashes, tests, `make ci`

`underline` splits each row's `x1..x2` into the cells it crosses and
pushes `[k·cw + cw/8, k·cw + 7cw/8] ∩ [x1, x2]` per cell, clipped as
now; diagnostics pass dashed, snippet marks solid; tests as below;
`make ci`.

## Tests

- `scene.rs`: a diagnostic over four cells draws four quads in its
  severity color, each 3/4 cell wide, 2 px high, starting an eighth
  of a cell into its cell; an empty diagnostic draws one; a snippet
  tabstop still draws one solid quad over its range.
- Existing snapshots holding diagnostic underlines are reviewed and
  updated: only the underline quads change.

## Definition of done

- Diagnostic underlines are dashed per cell in the severity color;
  snippet tabstops stay solid.
- Version (next patch) and changelog line; `make ci` passes.

## Open risks to watch during implementation

- A fractional cell width: dash edges from `k·cw` must not drift or
  leave a dash touching the next one.
- Wide chars (two cells) get two dashes; inlays inside a range break
  the grid only at their edges.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `scene.rs` tests only | Snippet tabstop test in `tests/popups.rs` (it needs the completion menu helpers there); unit test of the dash grid with an 8.4 px cell in `pane.rs` | Snippets start only from an accepted completion; the unit test covers the fractional-width risk directly |

## Status

Done in 0.11.25 (untagged). Diagnostic underlines are dashed per cell
(`Stroke::Dashed`, `strokes` in `pane.rs`); snippet tabstops stay solid;
16 snapshots holding diagnostic underlines updated, only their
underline quads changed.

| Deferred | Why | Where it would go |
|---|---|---|
