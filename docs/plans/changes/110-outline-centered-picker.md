# Change 110 Implementation Plan — Outline as a centered picker

Change [079](079-symbol-picker.md) docks the outline (`exp_symbols`) at
the right of the fill area like a side panel, without a preview pane,
and moves the focused view behind it to each selected symbol (live
follow). The maintainer wants it as a regular picker: the centered box
with 081's preview pane of the selected symbol, as the workspace symbol
picker and the other pickers have. Choice made in the session that
wrote this plan: preview pane, live follow dropped.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers)
(pickers, previews, spots and jumps) and
[ui.md](../../architecture/ui.md#picker) (box geometry, preview pane).

## Scope recap

In scope, experiment `symbols` only:

- The outline opens in the centered picker box (`WIDTH_SHARE`,
  `HEIGHT_SHARE`, `MAX_CELLS`), as every picker but none docked.
- `PickerKind::Symbols` has previews: `previews()` true, the box splits
  when wide enough, `A-p` toggles it, the hint row ends with
  `A-p preview`. The pane shows the outline's document at the selected
  symbol's line, its selection range marked, from the open rope as for
  any `Target::Spot` in an open document.
- No live follow: moving through the outline leaves the focused view,
  its selection and top line alone. `ret` closes the picker, pushes one
  jump from the cursor and goes to the symbol's selection range (fitted
  to the mode), as `ret` on any spot. `esc` / `C-c` close with nothing
  to put back. `C-v` / `C-s` open the symbol in a new split, as today.
- Refresh, folds, kind filter, query, resume, context rows: unchanged.
  After a refresh the preview shows the new spot, as rows are rebuilt.
- Workspace symbol picker: unchanged.

Out of scope: a real outline side panel (079's deferral to change 080
stays); any change to rows, cells, icons or sources.

## Sources of truth

- Change 079: scope (Placement, Live follow), Decisions (Placement),
  deferral of the sidebar panel.
- `crates/glyph-ui/src/picker.rs`: `frame_box(.., docked)`, `docked`,
  `DOCK_*` constants, `geometry` / `geometry_with` / `picker_rows` /
  `caret`.
- `crates/glyph-editor/src/picker/action.rs`: `previews()`, `hints()`.
- `crates/glyph-editor/src/symbols.rs`: `follow_outline`,
  `SymbolState::followed`, `accept_symbol`, `close_outline`,
  `open_outline` (`save_place`).
- `crates/glyph-editor/src/pickers.rs`: `preview_of` (`Target::Symbol`
  gives `None`), `accept` (Symbols branch), `open_target`.
- `crates/glyph-editor/src/editor.rs`: `follow_outline` calls in
  `dispatch_key` and `take_requests`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Placement | Centered box, same as every picker; the docked geometry and its constants removed | Maintainer's request: the right dock reads as a panel. One box shape keeps pickers alike |
| Showing the symbol | 081's preview pane of the symbol's place, live follow removed | Maintainer's choice. A centered box hides the code a follow would move; the pane shows it inside the box, as the workspace picker does |
| Preview of `Target::Symbol` | `preview_of` treats it as its `spot` (same arm as `Target::Spot`) | The spot already holds the document and the selection range; no new preview kind |
| `ret` | The generic single-target path: close, `open_target` → `open_spot` (pushes a jump, lands the selection fitted to the mode); `accept_symbol` removed | Same behaviour as `ret` on any spot; without the follow there is no place to keep |
| `esc` | Nothing put back: `save_place` / `end_preview` no longer used by the outline | The view never moved |
| `Component::picker_rows` taking the editor | Kept if another component still needs it, else back to the signature before 079 | 079 added the parameter only for the docked rows (079 Deviations); decided when the code is in front of me, recorded under Deviations if changed |
| Experiment | Same experiment `symbols`, same commands; its keep-criterion in `config.md` reads "the preview and the fold keys feel right" instead of "the follow, the right-docked box and the fold keys" | Changing an experiment is a patch, never **Breaking:** |
| Version | Patch, 0.5.29 (or next free), untagged | Change to an experimental feature |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-ui/src/picker.rs` | Docked geometry and `DOCK_*` removed; `frame_box`, `geometry*`, `caret_rect`, `picker_rows` without `docked`; dock tests removed or turned to centered checks |
| `crates/glyph-editor/src/picker/action.rs` | `Symbols` previews; hint row test |
| `crates/glyph-editor/src/symbols.rs` | `follow_outline`, `followed`, `accept_symbol` removed; `open_outline` / `close_outline` without place saving; module doc |
| `crates/glyph-editor/src/pickers.rs` | `preview_of` for `Target::Symbol`; Symbols branch in `accept` removed |
| `crates/glyph-editor/src/editor.rs` | `follow_outline` calls removed |
| `crates/glyph-editor/tests/symbols.rs` | Follow tests replaced (below) |
| `crates/glyph-ui/src/component.rs`, `compositor.rs`, `crates/glyph-bench/benches/typing.rs` | Only if `picker_rows` drops the editor |
| `docs/architecture/ui.md`, `editing-model.md`, `config.md` | Placement, preview, no follow, keep-criterion |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. Tests first: the editor tests below, failing.
2. Editor: previews, `preview_of`, follow and `accept_symbol` removed.
3. UI: docked geometry removed; UI tests.
4. Docs, version, changelog, `make ci`.

## Tests

- `glyph-editor/tests/symbols.rs`:
  - `the_view_follows_the_selection_without_jumps_and_esc_puts_it_back`
    becomes: moving through the outline leaves the focused view's
    selection, top line and jump list unchanged; the picker's preview
    is the outline document at the selected symbol's line with its
    selection range; `esc` leaves the view as it was.
  - `ret_keeps_the_place_and_pushes_one_jump_back` becomes: `ret`
    selects the symbol's selection range, pushes one jump, `C-o`
    returns to the cursor before the outline opened.
  - The split test and every fold / filter / refresh / resume test
    pass unchanged or with the follow assertions dropped.
  - `A-p` turns the outline's preview off and on.
- `action.rs`: `Symbols` previews; its hint row ends with
  `A-h/A-l fold  A-H/A-L all  A-p preview`.
- `glyph-ui/src/picker.rs`: the outline's box equals the centered box
  of any other picker at the same area, and splits into list and
  preview when wide enough.

## Definition of done

- Outline opens centered with a preview pane; moving does not touch
  the view; `ret` / `esc` / splits as above.
- Docs updated; version 0.5.29 (or next free) and changelog entry
  under **Experimental:**; `make ci` passes.

## Open risks to watch during implementation

- The preview pane's line: `preview_of` puts the cursor line of the
  spot's primary selection; for a symbol it is the name's line, not the
  range start (the follow put the range start a third from the top).
  Kept as the name's line, which is what the row's line number shows.
- Tests elsewhere (`commands.rs`, benches) may assert the outline has
  no preview or a docked box; fix them with the change.

## Deviations

- `Component::picker_rows` is back to `(area, frame)`: no component
  needs the editor without the docked box (`component.rs`,
  `compositor.rs`, `glyph-bench/benches/typing.rs`).
- `crates/glyph-editor/src/picker/mod.rs` (not listed): 079 made `A-p`
  do nothing in an outline; that arm is removed so `A-p` toggles the
  preview.
- `Editor::keep_preview` removed (only `accept_symbol` used it);
  `Outline::symbol` kept for unit tests only; the `Preview` struct's
  doc no longer names the outline.
- `crates/glyph-config/src/experimental.rs` (not listed): the
  experiment's one-line description reads "with a preview of each
  symbol's code" to match `config.md`.
- The `a_change_while_open_asks_again_and_keeps_the_selection` test
  checks the preview's range instead of the followed selection;
  `select_mode_keeps_the_symbols_name_selected` presses `ret`.

## Status

Done, 0.5.29 (untagged).

| Deferred | Why | Where |
|---|---|---|
| Outline sidebar panel | Needs a side panel layout | Change 079's deferral, on change [080](080-panels.md)'s right dock if the experiment stays |
