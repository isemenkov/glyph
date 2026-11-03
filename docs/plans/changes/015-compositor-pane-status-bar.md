# Change 015 Implementation Plan — Compositor, editor pane, status bar

Step S10 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
give `glyph-ui` its first code. A `Compositor` holds a stack of
components, lays them out in the window, collects the text lines they
show, shapes them in one `TextSystem::shape_visible` call and lets each
component fill one `Layer` of the `Scene` that change 014's renderer
draws. Two components: `EditorPane`, which draws a `View`'s text,
selections and cursors at the scroll position the view holds, and a
minimal `StatusBar` (mode, file, position, line ending). `View` gains a
scroll position and a viewport height, and the editor keeps the cursor
visible without a window, as
[editing-model.md](../../architecture/editing-model.md) announces for
S10. The binary draws the compiled-in sample as a real document through
the compositor instead of change 014's stand-in scene. Scenes are
snapshot-tested with `insta`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md),
[render.md](../../architecture/render.md),
[editing-model.md](../../architecture/editing-model.md),
[testing.md](../../architecture/testing.md),
[workspace.md](../../architecture/workspace.md), and changes
[007](007-editor-documents-views-modes.md) (views),
[008](008-phase-1-commands.md) (cursor model) and
[014](014-renderer.md) (scene, renderer, bundled font).

## Scope recap

In scope:

- `glyph-editor`: `View` holds `top` (first visible line) and `height`
  (visible lines, 0 until the UI sets it). `Editor::set_view_height`;
  after `run`, `insert_text`, `undo`, `redo` and `set_selection` the
  view scrolls so its primary cursor's line stays inside, with a
  scroll-off of 3 lines (less in short views). Views a change does not
  come from keep their top line, clamped to the last line.
- `glyph-editor`: `Document::line_ending()` (`Lf` / `Crlf`), detected
  on open from the first line break, `Lf` without one. Nothing inserts
  it yet: newline and `o` keep inserting `\n` until S13.
- `glyph-editor`: public `cursor_position(text, range)` (today's
  crate-private `cursor_pos`) and grapheme column of a position, so the
  UI draws cursors and positions by the editor's cursor model instead
  of re-deriving it.
- `glyph-render`: `TextSystem::cell_width()`, the advance of `0` in the
  resolved family at the current size, measured on each settings
  change. Width of a block cursor on a line break or the end cursor.
- `glyph-ui`: `Component` trait, `Compositor` (layer stack, layout,
  one shaping pass, one `Layer` per component), `Theme` (built-in
  colors), `EditorPane`, `StatusBar`.
- `EditorPane`: visible lines from `top` for `height` rows, clipped to
  the pane; selections as quads under the text, line by line from
  `Carets`; normal-mode block cursor under the text, insert-mode bar
  over it; primary and other cursors in two colors; cursors hidden
  while the blink hides them; current-line highlight on the primary
  cursor's line.
- `StatusBar`: one row at the bottom; left mode (`NOR` / `INS`) and the
  file name (`[scratch]` without a path); right `line:column` of the
  primary cursor (1-based, column in graphemes) and `LF` / `CRLF`.
- `insta` 1.49.0 as a dev-dependency of `glyph-ui`; scene snapshots as
  text in `crates/glyph-ui/tests/snapshots/`.
- `glyph` binary: an `Editor` with the sample text as a scratch
  document; each frame `Compositor::frame` builds the scene; the pane's
  rows go to `Editor::set_view_height`; `j` / `k` run `move_line_down`
  / `move_line_up`, `i` / `Esc` switch modes (stand-in keys until S11);
  the blink drives the cursor's visibility. `stand_in_scene` and
  `Sample`'s scrolling go.

Out of scope:

- `handle_event`, actions and focus routing between components (S11
  brings key events; S14 the first component that takes input).
- Keyboard mapping through the keymap (S11), opening files from the
  command line (S13).
- Gutter with line numbers, signs, scrollbar, tab bar, full status bar
  (S30); splits and several panes (S25); popups and pickers (S23, S32).
- Horizontal scrolling and soft wrap: a cursor past the pane's right
  edge is not shown (long-line step, with K4 / S35 numbers).
- Page up / down and scroll commands (S18 motions).
- Theme files and syntax colors (S20); a `scroll-off` config key.
- A modified marker in the status bar (needs a saved revision, S13).

## Sources of truth

- [ui.md](../../architecture/ui.md) (compositor, component trait,
  components), [editing-model.md](../../architecture/editing-model.md)
  (views, cursor model), [render.md](../../architecture/render.md)
  (scene, text runs, `Carets`, logical units).
- Existing code: `glyph_editor::cursor` (cursor model),
  `glyph_editor::view` / `editor`, `glyph_render::scene`, `text`,
  `text/map.rs` (`Carets`), the binary's `stand_in_scene` and `blink.rs`.
- `insta` 1.49.0 docs (`assert_snapshot!`, `INSTA_UPDATE`,
  `cargo insta` not required: `INSTA_UPDATE=always` in the container).
- Helix `helix-view/src/view.rs` `ensure_cursor_in_view` (scroll-off
  behaviour), read for comparison only.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where scroll lives | `View { top, height }` in `glyph-editor`; the editor scrolls after each change; the UI only reports the height | editing-model.md: scroll and viewport height join `View` in S10, "keep the cursor visible" runs without a window; ui.md: `glyph-ui` reads editor state, does not change it |
| Who sets the height | The binary, from the pane's rows in the compositor's layout, through `Editor::set_view_height` before the frame is built | Keeps `glyph-ui` read-only; one extra call per resize |
| Scroll-off | Constant 3 lines, `min(3, (height − 1) / 2)` in short views; no config key | Helix default is 5, Vim's 0; 3 keeps context on a small window. A key when someone asks |
| Other views on an edit | Keep `top`, clamped to the last line | Text above them may move; jumping a view that is not being edited would be worse |
| Line ending | `Document::line_ending()` detected on open (first break `\r\n` → `Crlf`, else `Lf`); not used for inserting yet | The status bar shows it (S10's done-when); S13 then keeps and inserts it. Detection on open costs one line scan |
| Cursor model access | `glyph_editor::cursor_position` and `grapheme_column` public | The pane must draw the cursor where the editor's model puts it; a second copy in `glyph-ui` would drift |
| Component trait | `size(&self, &Frame) -> Size` (intrinsic), `lines(&self, &Editor, area, &mut Lines)` pushes the lines it shows, `render(&self, &Editor, area, &Shaped, &mut Layer)`; no `handle_event` yet | ui.md names `render`, `handle_event`, `size`. Text must be shaped before x positions exist, and all components share one `shape_visible` per frame (render.md: runs name lines of the last call), so `render` splits into `lines` and `render`. `handle_event` comes with S11's events; a stub now would be guessed. ui.md is updated to the split |
| Frame flow | `Compositor::frame(&Editor, &mut TextSystem, FrameInput { logical size, cursor_visible }) -> Scene`: layout → `lines` of every component → one `shape_visible` → `render` per component into its own `Layer` | One pass, layer order is stack order, no GPU type in `glyph-ui`'s API besides `TextSystem` (CPU only) |
| Layout | Status bar takes its intrinsic height (line height + 2 × 2 px) at the bottom, the pane the rest; pane rows `floor((height − padding) / line height)` | Only two components; a layout tree comes with splits (S25) |
| Lines from the rope | Each visible line as `Cow<str>` without its break (`RopeSlice::as_str` when contiguous, else a `String` into a reused buffer) | `shape_visible` takes `&str`; ~60 lines per frame, allocation only for lines split across rope chunks |
| Cursor drawing | Normal block: under the text, opaque cursor color, text stays readable; insert bar: 2 logical px over the text; block on a line break or the end cursor is `cell_width` wide | Per-span text colors (an inverted glyph in the block) need S20; under-text block keeps the glyph visible without them |
| Selections | Quads under the text per visible line, from `Carets::x`; a selected line break adds a `cell_width` quad at the line end | Phase 1 ranges are cursors only, but S17 adds longer ones; drawing them now costs a few lines and is tested now |
| Theme | `glyph_ui::Theme` struct with the binary's current colors as `Default`; no file | Theme files come with S20; one struct now gives them a target |
| Cell width | `TextSystem::cell_width()`, advance of `0` measured on settings change, kept beside the settings | The binary's `font_size × 0.6` fallback is a guess; the pane needs a width for empty-line and end cursors |
| Snapshot format | Own text dump of a `Scene` (one line per quad / run: layer, kind, rect at 0.01 px, color hex, run line texts) via `insta::assert_snapshot!` | Readable diffs in review; no `serde` on scene types; `insta` default features (`colors`) off |
| Shaping in tests | `TextSystem::bundled_only` on the CPU | Deterministic x positions from the bundled font, no device |
| `insta` | 1.49.0, dev-dependency of `glyph-ui` only, no default features | testing.md names it for S10; std has no snapshot tool with review and update mode |
| Mutation testing | No diff run: `glyph-editor` changes are in existing modules (`view`, `editor`, `document`, `cursor`), no new module; `glyph-ui` is not pure | process.md rule for diff runs |
| Version | Patch, 0.1.12 → 0.1.13, untagged | New backwards-compatible feature before 1.0; `j` / `k` in the binary are stand-in keys, not user config |

## Files created / modified

Created:

- `crates/glyph-ui/src/component.rs`, `compositor.rs`, `lines.rs`,
  `theme.rs`, `pane.rs`, `status_bar.rs`
- `crates/glyph-ui/tests/scene.rs`, `crates/glyph-ui/tests/common/mod.rs`
  (scene dump), `crates/glyph-ui/tests/snapshots/*.snap`
- `docs/plans/changes/015-compositor-pane-status-bar.md` (this file)

Modified:

- `Cargo.toml` (`insta` in `[workspace.dependencies]`, version 0.1.13)
- `crates/glyph-ui/Cargo.toml` (`glyph-render`, `glyph-core`; `insta`
  dev-dependency), `crates/glyph-ui/src/lib.rs`
- `crates/glyph-editor/src/view.rs`, `editor.rs`, `document.rs`,
  `cursor.rs`, `lib.rs`; `crates/glyph-editor/tests/editor.rs` (or a
  new `tests/scroll.rs`)
- `crates/glyph-render/src/text.rs` (`cell_width`)
- `crates/glyph/src/app.rs` (compositor, editor, stand-in keys),
  `sample.rs` (text only, no scrolling)
- `docs/architecture/ui.md`, `editing-model.md`, `render.md` (frame
  pacing paragraph on the stand-in), `testing.md`, `workspace.md`
  (`insta`, `glyph-ui` → `glyph-render` / `glyph-core` edges);
  `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Scroll and line ending in `glyph-editor`

1. `View { top, height }`, getters; `Editor::set_view_height(view,
   rows)`; private `scroll_to_cursor(view)` with the scroll-off rule;
   called at the end of `run`, `insert_text`, `undo`, `redo`,
   `set_selection` for the view concerned; `land` clamps the other
   views' `top`.
2. `LineEnding { Lf, Crlf }`, detected in `Document::new`;
   `Document::line_ending()`.
3. Public `cursor_position`, `grapheme_column`.
4. Tests: unit (cursor below / above / inside, height 0, 1, 2, 7,
   scroll-off shrink, last line, other view clamped after a delete);
   `proptest`: random text, selection, height ≥ 1 → after
   `set_selection` the primary cursor's line is in `top..top + height`
   and `top` ≤ last line; line ending on empty, LF-only, CRLF-first,
   mixed text.

## Phase B — Cell width in `glyph-render`

1. `TextSystem::cell_width()` measured in `resolve_family`.
2. Unit test on the bundled font: equals a line `"00"`'s caret step;
   changes with `font-size`.

## Phase C — Compositor and components

1. `Lines` (reused line buffer, ranges per component), `Shaped` (view
   on `TextSystem` for one component's range: line, carets, width).
2. `Component` trait, `Compositor { components: Vec<Box<dyn
   Component>> }`, `Compositor::frame`, layout.
3. `Theme` defaults from the binary's colors plus selection, primary
   and secondary cursor colors.
4. `EditorPane::new(ViewId)`: lines, current line, selections,
   cursors by mode and blink.
5. `StatusBar`: left and right runs, right one placed by its shaped
   width.

## Phase D — Snapshots

1. `tests/common/mod.rs`: scene dump, editor builders, a fixed
   `TextSystem::bundled_only` at 14 px.
2. Cases (one `.snap` each): empty scratch; normal block at line start
   and mid-line; insert bar at line end; end cursor on the empty last
   line; two cursors (primary and other); a selection over two lines
   with its line break; cursor hidden by the blink; scrolled view
   (cursor near the bottom, scroll-off visible in `top`); tab and a
   ZWJ emoji under the cursor (block width = cluster); line wider than
   the pane clipped; status bar with path and `CRLF`, scratch and
   `LF`; tiny window (status bar only, pane height 0).
3. Snapshots generated with `INSTA_UPDATE=always`, read by eye,
   committed.

## Phase E — Binary

1. `Editor::with_builtin_commands`, sample text opened as a document
   and shown in the focused view; `Compositor` with pane and status
   bar; `Theme::default()`.
2. Redraw: layout → `set_view_height` → `frame` → `Renderer::prepare`
   / `render` as today.
3. Stand-in keys `j`, `k`, `i`, `Esc` through `Editor::run`; text keys
   in insert mode through `insert_text` (so typing is visible); command
   errors logged at `warn`.
4. Check by hand with `make run` on Locus (maintainer's approval):
   scrolling follows the cursor with scroll-off, block and bar cursors,
   blink, status bar values, resize and a fractional scale. Covers
   change 014's pending Phase E.3 too.

## Phase F — Docs, version

1. ui.md (trait split, frame flow, layout, theme), editing-model.md
   (scroll, scroll-off, line ending), render.md (stand-in replaced),
   testing.md (`glyph-ui` row, `glyph-editor` scroll tests, snapshot
   update command), workspace.md (`insta`, edges).
2. Version 0.1.13, `CHANGELOG.md`, roadmap row, plan status.

## Tests

- `glyph-editor`: scroll unit tests and property test, line ending
  detection, `cursor_position` / `grapheme_column` (existing cursor
  tests reused).
- `glyph-render`: `cell_width`.
- `glyph-ui`: layout unit tests (status bar height, pane rows at
  several heights, zero-height pane), `Lines` ranges, and the `insta`
  scene snapshots of Phase D.
- `glyph`: redraw wiring is covered by hand (Phase E.4); the stand-in
  key mapping unit-tested (key → command name).
- `make ci` green (check `df -h /` first: 9.7 GiB free when this plan
  was written, so the incremental cache is cleared before the run). No
  mutation run (see Decisions).

## Definition of done

- `View` scrolls with its cursor in `glyph-editor`, tested without a
  window; documents report their line ending.
- `glyph-ui` has the compositor, `EditorPane`, `StatusBar` and theme;
  snapshots committed and passing.
- The binary draws the sample document through the compositor at any
  scale; stand-in keys move the cursor and switch modes.
- ui.md, editing-model.md, render.md, testing.md, workspace.md updated.
- Workspace version 0.1.13; `CHANGELOG.md` has `## [0.1.13] -
  YYYY-MM-DD (untagged)` with Added (editor pane, status bar, view
  scrolling, line ending detection) and Changed (sample shown as a
  document; `j` / `k` move the cursor instead of scrolling).
- Roadmap row and this plan's status filled; incremental cache cleared.

## Open risks to watch during implementation

- Per-frame rehash of all visible lines (render.md, option B) now also
  copies rope lines into strings; watch the debug key-to-present log on
  Locus against change 011's floor.
- `Carets` x for an offset inside a grapheme maps to its start (render.md):
  the block over a ZWJ emoji must take the whole cluster; covered by a
  snapshot.
- RTL lines: selections drawn per logical range may look split; bidi
  stays out of scope, Arabic sample line only checked by eye.
- Snapshot churn: any change to the bundled font or `cosmic-text`
  moves x values in every snapshot; such a bump regenerates them in its
  own change.
- Scroll on `set_selection` may surprise a later mouse-driven
  selection (S31) that should not scroll; revisit there.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `lines(&Editor, area, &mut Lines)`, `render(&Editor, area, &Shaped, &mut Layer)`; the binary takes the pane's rows from the layout | Every method also takes a `Frame` (size, line height, cell width, cursor visibility, theme); a `viewport` method (default `None`) and `Compositor::viewports` give each pane's view and rows | Rows, cursors and colors need the metrics and theme; `viewports` keeps the binary from knowing which component is a pane |
| Each line as `Cow<str>`, a `String` only for lines split across chunks | Every visible line copied chunk by chunk into one `String` reused across frames | No allocation per frame at all, and one code path |
| Scroll after `run`, `insert_text`, `undo`, `redo`, `set_selection` | Also after `apply` (all edits land through one function); `set_view_height` scrolls only when the height changes | `apply` changes the view's selection like the others; the binary sets the height every frame |
| Theme defaults from the binary's colors | Background, foreground and current line kept; the cursor is an opaque blue (`#526fa0`), not the stand-in's translucent foreground | An opaque block of the text color under the text would hide the glyph |
| Selections as quads for every range | Only ranges longer than one grapheme | A normal-mode cursor is a one-grapheme range; drawing it as a selection would show a second block while the blink hides the cursor |
| Pane shows its whole rows | Draws one more, partial row at the bottom (clipped); the view's height counts whole rows only | No empty strip above the status bar; the cursor still stays in whole rows |

## Status

Planned 2026-11-03. Implemented 2026-11-03, `make ci` green (371
tests). Phase E.4, the check by hand with `make run` on Locus, passed
2026-11-03 (also covers change 014's Phase E.3). Landed 2026-11-03.

| Deferred | Why | Where it would go |
|---|---|---|
| `handle_event`, actions, focus routing | No events reach components before S11 | S11, S14 |
| Horizontal scroll, soft wrap | Needs long-line handling | Long-line step |
| Gutter, line numbers | Listed with signs and scrollbar | S30 |
| `scroll-off` config key, theme files | Nobody asked / S20 | When asked, S20 |
| Inserting the detected line ending | Belongs with open and save | S13 |
| Modified marker in the status bar | Needs a saved revision | S13 |
