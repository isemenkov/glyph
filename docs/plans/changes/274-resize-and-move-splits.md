# Change 274 Implementation Plan — Resize and move splits

Splits get sizes: `C-w A-h` / `C-w A-l` make the focused view narrower /
wider, `C-w A-k` / `C-w A-j` shorter / taller, `C-w =` makes them equal
again, and the separator can be dragged with the mouse. `C-w H J K L`
move the focused view to the far left / bottom / top / right, as in
Vim.

Deferred in changes [039](039-splits.md) and [049](049-mouse.md).
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#splits) and
`layout.rs`.

## Scope recap

- The layout tree keeps a weight per child; areas are shared by
  weight, remainders as today. New splits halve the focused view.
- `grow_view_width` / `shrink_view_width` / `grow_view_height` /
  `shrink_view_height`: `count` cells (default 2 columns or 1 row)
  taken from or given to the neighbour on the split axis; the nearest
  ancestor split on that axis acts. No such split: nothing happens.
- `equalize_views` (`C-w =`): all weights equal.
- Mouse: dragging a separator moves it, clamped so no view gets under
  a minimum width and height.
- `move_view_far_left` / `_down` / `_up` / `_right` (`C-w H J K L`):
  the view leaves its place and becomes a full-height / full-width
  split at that edge of the window.
- Weights are kept in the session with the layout.

Out of scope: moving a view to another window, zooming a view.

## Sources of truth

- Vim `CTRL-W =`, `CTRL-W H` etc.; Helix `C-w H` (swap).
- `crates/glyph-editor/src/layout.rs`, `src/mouse.rs`,
  `crates/glyph-editor/src/session.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Resize keys | `C-w A-h/j/k/l` | Vim's `C-w < > + -` already resize docks; taking them would be a breaking change |
| Alternative: `C-w < > + -` resize the focused view, docks only when a dock is focused | Not taken | Breaking for users of the dock keys; can follow if wanted |
| Move keys | `C-w H J K L` | Vim's meaning; free |
| Unit | Cells | Predictable; percent depends on window size |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/layout.rs` (weights, move to edge),
  `src/editor/views.rs`, `src/mouse.rs` (separator drag),
  `src/session.rs` (weights), `src/commands.rs` (registry),
  `crates/glyph-ui/src/` separator hit area,
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`, `ui.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Weights

Weighted shares in `layout.rs` with tests; sessions keep them.

## Phase B — Keys

Resize, equalize and move commands with keys.

## Phase C — Mouse

Dragging separators.

## Tests

- Shares by weight with remainders; minimum sizes respected.
- `C-w A-l` in a vertical split widens the focused view; in nested
  splits the nearest split on the axis acts.
- `C-w =` after resizing; `C-w H` from a nested view.
- Session round trip keeps weights.
- Mouse drag on a separator in a scene test.
- `cargo nextest run -p glyph-editor -p glyph-ui -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Splits resize and move as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Old sessions without weights must load with equal weights (no
  compatibility reader needed: missing field defaults).
- `C-w` with `A-` may not reach the editor on some layouts; check.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
