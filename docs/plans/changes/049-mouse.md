# Change 049 Implementation Plan — Mouse

Step S31 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
the pointer works on everything Glyph draws. Clicking in a pane's text
places the cursor (and focuses that pane), dragging selects, double and
triple clicks select a word and a line, the wheel and touchpad scroll
the view under the pointer, the scrollbar thumb can be clicked and
dragged, and a click on a tab shows its document. Hit testing goes top
layer first, so a picker over the panes takes the pointer.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (compositor, layout,
`Panes`, `EditorPane`, gutter, scrollbar, tab bar, "mouse events are
hit-tested top layer first"),
[editing-model.md](../../architecture/editing-model.md) (views, `top`,
scroll-off, selections and modes, `show_document`, focus, tabs),
[render.md](../../architecture/render.md#text) (`Carets`: x of every
offset and offset of every x), [config.md](../../architecture/config.md)
and changes [039](039-splits.md) (layout tree) and
[046](046-gutter-scrollbar-tab-bar.md) (what this change makes
clickable).

## Scope recap

In scope:

- **Hit testing** in `glyph-ui`: `Compositor::hit(point)` asks the
  components top of the stack first and returns what lies under a
  logical-pixel point in the **last drawn frame**, as plain data:
  - `Hit::Text { view, pos }` — a char offset in the view's document:
    the grapheme boundary nearest the x on that row (`Carets::offset`),
    the line's end (before its line break) right of the text, the last
    line's end below the last line;
  - `Hit::Gutter { view, line }`;
  - `Hit::Scrollbar { view, part }` with `part` the thumb (and the
    grab offset inside it) or the free track (with the line it maps
    to);
  - `Hit::Status { view }`, `Hit::Tab { document }`,
    `Hit::TabEdge(side)` (the `…` cells), `Hit::Minibuffer`,
    `Hit::Picker` (the box; swallows the event, see out of scope),
    `Hit::None` (separator, empty space).
  Components keep what they drew last (pane rows with their `Carets`,
  thumb rect, tab x ranges) in `RefCell` state, as `Panes` keeps its
  line ranges, so a hit costs no shaping and matches the pixels shown.
- **Pointer semantics** in `glyph-editor` (new `mouse` module, tested
  without a window), called by the binary with the `Hit`'s data:
  - **Left click on text**: focuses the view, then replaces its
    selection with one cursor at `pos` (a one-grapheme block in normal
    and select mode, an empty range in insert mode), mode kept.
    `shift` + click extends the primary range to `pos`; `alt` + click
    adds a cursor at `pos` and makes it primary (Helix's binding).
  - **Double click**: selects the word at `pos` (the `w` object's word
    rule); **triple click**: the whole line with its break (as `x`).
  - **Drag** (left button held): extends from the press point to the
    pointer, by grapheme, by word after a double click, by line after a
    triple click. Normal mode keeps the longer range, as `x` and
    pastes do; no mode change.
  - **Autoscroll**: while dragging with the pointer above or below the
    text area, the view scrolls one line per 50 ms (faster further
    out: one more line per line height away, up to 8) and the
    selection follows. The binary drives it from `about_to_wait`
    deadlines; the editor step is pure.
  - **Gutter**: click selects the line (as triple click on its text),
    drag extends by lines.
  - **Status line**: click focuses its view.
  - **Wheel / touchpad**: scrolls the view under the pointer (focused
    or not, focus unchanged) by `scroll-lines` per notch; pixel
    deltas (touchpads) accumulate per view and scroll whole lines.
    The scroll clamps like a resize (never past the last line); when
    the primary cursor would leave the view's scroll-off band, it
    moves to the nearest line inside it, same column (the wanted
    column kept), so the invariant "a view shows its primary cursor"
    holds (Helix behaviour). Horizontal deltas are ignored (no
    horizontal scroll).
  - **Scrollbar**: press on the thumb and drag moves the top line by
    the pointer's travel over the free track (the grab point stays
    under the pointer); press on the track jumps so the thumb centres
    on that place, then drags as on the thumb. Cursor follows as with
    the wheel. Focus unchanged.
  - **Tabs**: left click shows the tab's document in the focused view
    (`show_document`, pushing a jump, as `g n` does); middle click
    closes it (`buffer_close` without `!`: a modified document gives
    its usual message and stays). A click on an edge `…` steps one
    tab past the hidden side, as `g p` / `g n`.
- **State the editor must refuse**: while a prompt or picker is open,
  clicks and drags on panes, gutters, status lines and tabs do
  nothing; the wheel still scrolls a pane the pointer is over and the
  picker does not cover.
- **Input in the binary** (`crates/glyph/src/mouse.rs`, like
  `keys.rs`): `CursorMoved`, `CursorLeft`, `MouseInput`, `MouseWheel`
  turned into logical-pixel events (divided by the scale factor);
  click counting (same button, within 400 ms and 4 logical px of the
  last press, 1 → 2 → 3 → 1); the held button and what it pressed on
  (text, gutter, thumb) so a drag keeps its target when it leaves it;
  modifiers from `ModifiersChanged`; `after_input` after each change
  so blink, recovery and redraw behave as after a key.
- **Pointer shape**: I-beam (`CursorIcon::Text`) over text, default
  arrow elsewhere, set only when it changes.
- **Config**: `mouse` (`true` / `false`, default `true`; `false`
  ignores every pointer button and wheel event, for touchpads that
  click by accident) and `scroll-lines` (1 to 100, default 3).
- **Bench**: a hit test over a 4K frame of two panes measured next to
  the frame bench (expected a few µs; recorded in Status).

Out of scope:

- Middle-click paste of the primary selection (023 makes Glyph a
  primary-selection source; reading it at a click point is its own
  decision: paste at the click or at the cursor, and whether a click
  moves the cursor first). Deferred, see the table.
- Mouse in the picker (click a row, wheel through rows) and in the
  minibuffer (caret placement): the picker swallows pointer events so
  nothing under it reacts.
- Resizing splits by dragging the separator (needs split ratios the
  layout tree does not keep yet).
- Tab drag-reorder, close buttons, context menus.
- Hover (LSP hover is S32; this change only changes the pointer
  shape).
- Smooth pixel scrolling (the view's `top` is a whole line).

## Sources of truth

- Helix `helix-term/src/ui/editor.rs` (`handle_mouse_event`): click
  replaces the selection, `alt` + click adds a range, drag extends,
  wheel scrolls the view under the pointer by `scroll_lines` and moves
  the cursor inside scroll-off, `mouse = true` and `scroll-lines = 3`.
  Behaviour copied; double / triple click, gutter and scrollbar from
  VS Code, which Helix (a terminal UI) lacks.
- VS Code: double click word, triple click line, gutter click selects
  the line, scrollbar track click jumps to the place (its default
  `editor.scrollbar.jumpOnClick`-like behaviour), middle click on a tab
  closes it.
- `winit` 0.30 `WindowEvent::{CursorMoved, CursorLeft, MouseInput,
  MouseWheel}`, `MouseScrollDelta::{LineDelta, PixelDelta}`,
  `Window::set_cursor(CursorIcon)`; on Wayland a held button keeps
  the pointer grabbed, so motion outside the window still arrives
  (drives autoscroll).
- `crates/glyph-render/src/text/map.rs` (`Carets::offset`),
  `crates/glyph-ui/src/{pane,panes,scrollbar,tab_bar,compositor}.rs`,
  `crates/glyph/src/keys.rs` (event conversion style),
  `crates/glyph-editor/src/{object,select,editor}.rs` (word object,
  line selection, scroll-off, `show_document`, `buffer_close`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where hit testing runs | `glyph-ui`, against the last drawn frame's geometry kept in the components | Only the UI knows where things are; using the last frame means the click lands on what the user saw, not a relayout that may differ after a resize |
| Hit result | Plain `Hit` enum handed to the binary, which calls editor methods | Keeps `glyph-ui` read-only (ui.md: components return actions, never change editor state) |
| Where pointer semantics live | `glyph_editor::mouse` (click, extend, word / line units, scroll with cursor follow, scrollbar mapping) | Tested without a window, like keys; the binary only converts events and counts clicks |
| Click count in the binary | 400 ms, 4 logical px | Wayland gives no system double-click time; 400 ms is GTK's default, 4 px absorbs a shaky press |
| Click mode | Mode kept; insert-mode click is an empty range | Matches Helix; changing mode on a click surprises typing |
| Add a cursor | `alt` + click | Helix's binding; `ctrl` is free for a later go-to-definition click (S33) |
| Wheel target | View under the pointer, focus unchanged | Helix and every GUI editor; scrolling a side pane should not steal focus |
| Cursor on scroll | Moved into the scroll-off band, wanted column kept | Keeps the existing invariant that a view shows its primary cursor; letting it go off screen (VS Code) would need every "scroll to cursor" path to know about it |
| Scrollbar track click | Jump (thumb centres on the click), then drag | One move to any place in a long file; paging by clicks is slower and has no key-less equivalent here |
| Tab middle click | Closes without `!` | Browser and editor habit; a modified document is protected by the same rule as `:bc` |
| Autoscroll rate | 1 line / 50 ms, +1 line per line height outside, max 8 | Fast enough to cross a file, slow enough to stop on a line; tuned on Locus, values in Deviations if changed |
| Picker and prompt open | Picker swallows events over it; pane clicks do nothing while either is open; wheel still works | Clicks under a modal prompt would change the state it acts on; scrolling to read is harmless |
| Pointer shape | I-beam over text only | Says where a click edits; no other shapes until something else needs one |
| Config keys | `mouse = true`, `scroll-lines = 3` | Helix's names and defaults; a switch for accidental touchpad clicks is cheap |
| No `[experimental]` | Planned Phase 3 step, on by default | Not a trial feature; `mouse = false` is the way out |
| Middle-click paste | Out of scope | Needs a decision of its own (paste point, cursor move); see deferral table |
| Version | 0.3.2, patch, untagged | New backwards-compatible feature before 1.0: no key, command or binding changes; pointer events were ignored until now |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.3.2 |
| `crates/glyph-config/src/config.rs` | `mouse`, `scroll-lines` with range check |
| `crates/glyph-editor/src/mouse.rs` | New: `Unit` (grapheme / word / line), `click`, `extend_to`, `add_cursor`, `scroll`, `scroll_to_fraction`, cursor follow; pure fns on text and selection plus `Editor` methods |
| `crates/glyph-editor/src/editor.rs` | `Editor::{click, drag, scroll_view, scroll_view_to}` entry points; refusal while a prompt or picker is open |
| `crates/glyph-editor/src/object.rs`, `select.rs` | Word range at a position and line range reused (exposed in crate if private) |
| `crates/glyph-editor/src/lib.rs` | Module, exports |
| `crates/glyph-ui/src/hit.rs` | New: `Hit`, `ScrollbarPart`, `Side`; point-in-rect helpers |
| `crates/glyph-ui/src/component.rs` | `Component::hit(editor, point) -> Option<Hit>` (default `None`) |
| `crates/glyph-ui/src/compositor.rs` | `Compositor::hit`, top of the stack first |
| `crates/glyph-ui/src/panes.rs`, `pane.rs` | Keep each pane's rects and its rows' line, start offset and `Carets` from `render`; hit text, gutter, status, scrollbar |
| `crates/glyph-ui/src/scrollbar.rs` | Keep the thumb rect; point → line and drag offset → top line (pure fns) |
| `crates/glyph-ui/src/tab_bar.rs` | Keep tab x ranges and edge cells |
| `crates/glyph-ui/src/picker.rs` | Hit on its box returns `Hit::Picker` |
| `crates/glyph-ui/src/lib.rs` | Module, exports |
| `crates/glyph-ui/tests/` | Hit tests over scene-harness frames |
| `crates/glyph/src/mouse.rs` | New: event conversion, click counter, drag state, autoscroll deadline |
| `crates/glyph/src/app.rs` | Window events routed; `Hit` → editor calls; autoscroll in `about_to_wait`; pointer shape; config keys |
| `crates/glyph-bench` | Hit test case |
| `docs/architecture/ui.md` | Input section: hit testing, `Hit`, what each component answers; components table ("clicks with S31" rows updated) |
| `docs/architecture/editing-model.md` | New "Mouse" section: semantics, units, scroll and cursor follow, refusal rule |
| `docs/architecture/config.md` | Two keys |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Config and editor semantics

`mouse`, `scroll-lines` in `glyph-config`. `glyph_editor::mouse`:
click, `shift` extend, `alt` add, word and line units, drag extend
from an anchor by unit, scroll by lines with clamping and cursor
follow, scroll to a fraction of the document, refusal while a prompt
or picker is open. Editor tests.

## Phase B — Hit testing

`Hit`, `Component::hit`, `Compositor::hit`; `Panes` and `EditorPane`
keep their geometry and rows from `render`; gutter, status, scrollbar
parts, tab ranges, picker box. Unit tests on the pure parts, scene
harness tests on real frames (proportional and wide graphemes,
ligatures, tabs, split panes, a scrolled view, tab bar shown and
hidden).

## Phase C — Binary wiring

`mouse.rs` conversion, click counter, drag state; `app.rs` routing,
autoscroll deadline in `about_to_wait`, pointer shape, `mouse =
false`. Unit tests for conversion and click counting; a manual run on
the host.

## Phase D — Bench, docs and release

Hit test bench numbers; ui.md, editing-model.md, config.md; changelog,
version, roadmap, status.

## Tests

- `glyph-config`: `mouse` takes `true` / `false`; `scroll-lines`
  rejects 0 and 101 with file and line.
- `glyph-editor` (`mouse` unit and `tests/`):
  - click in normal, select and insert mode: one range of the right
    shape, mode kept, other ranges gone; click in an unfocused view
    focuses it;
  - `shift` extends the primary only; `alt` adds a range, primary is
    the new one, an `alt` click on an existing cursor does not add a
    duplicate;
  - double click selects the word, on punctuation and whitespace runs
    as the word object does; triple click selects the line with its
    break, the last line without one;
  - drag backwards and forwards by each unit, the anchor unit kept
    (dragging left after a double click keeps the first word whole);
  - scroll down / up: clamped at both ends, cursor moved into the
    scroll-off band with its wanted column, untouched when it stays
    inside; short view (scroll-off reduced); a view of the other
    document's split not affected;
  - scroll to fraction 0, 0.5, 1 on short and long documents;
  - prompt or picker open: click and drag change nothing, scroll
    works.
- `glyph-ui`:
  - pure: thumb hit vs track, track point → line, thumb drag → top
    line at both ends; tab range lookup including edge cells;
  - scene harness: a click on each of a line's graphemes returns its
    offset (ASCII, CJK wide, combining mark, a ligature split in two),
    right of the text → line end, below the last line → document end,
    on the 4 px top padding → first row; gutter, status line, separator
    (`None`), scrollbar thumb and track; second pane of a split; tab
    bar tabs and `…`; picker over the panes returns `Picker`; a hit
    before any frame is `None`.
- Binary: logical position at scale 1 and 2; click counter 1→2→3→1,
  reset by time, distance and another button; `LineDelta` and
  accumulated `PixelDelta` to lines; autoscroll rate by distance.
- Manual on the host and on Locus: click, drag across split panes,
  drag past the window edge (autoscroll), touchpad scroll, thumb drag,
  tab clicks, pointer shape.

## Definition of done

- Scope implemented; tests above pass; `make ci` green.
- Version 0.3.2 in `Cargo.toml` and `Cargo.lock`; `## [0.3.2] -
  YYYY-MM-DD (untagged)` in `CHANGELOG.md`: Added (mouse: click,
  `shift` / `alt` click, double and triple click, drag-select with
  autoscroll, gutter line select, wheel and touchpad scroll, scrollbar
  click and drag, tab click and middle-click close, I-beam pointer;
  `mouse` and `scroll-lines` keys).
- ui.md, editing-model.md, config.md updated.
- Hit test bench numbers in Status.
- Diff mutation run of `glyph-editor`'s `mouse` module when the
  maintainer asks (new module in a pure crate); until then marked
  pending in the roadmap row.
- Roadmap row and this plan's status filled; checked on Locus or
  marked pending.
- Incremental cache cleared.

## Open risks to watch during implementation

- **Hit against the last frame after a resize or edit**: a click
  arriving between an edit and the next redraw maps through old rows.
  Pane rows keep the document version they were drawn at; a stale
  hit is dropped (no move) rather than mapped wrongly. Watch whether
  that ever loses a real click; if so, redraw before handling it.
- **Carets for rows not shaped this frame**: rows from the shaping
  cache must still hand out `Carets`; keeping them per frame costs
  memory proportional to visible text only.
- **Insert-mode click and undo grouping**: a click mid-insert moves
  the cursor; the insert's undo step must end there as with a motion
  key, or one undo would revert typing at two places.
- **Wayland pointer grab**: if Locus does not keep motion flowing
  outside the surface while a button is held, autoscroll stops at the
  edge; fall back to scrolling while the pointer sits in the top or
  bottom row.
- **Touchpad deltas**: pixel deltas vary by device; accumulation uses
  the line height so one line of travel scrolls one line. Check
  direction (natural scrolling is the compositor's).
- **Pointer shape on Locus**: `winit` uses `cursor-shape-v1` when
  offered, else an xcursor theme; without either the shape stays the
  default. Not an error.
- **Scrollbar drag on huge files**: one pixel spans many lines; the
  mapping must reach the first and last line exactly at the ends.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Pane rows keep their `Carets` in `RefCell` state from `render` | Panes keep each row's index among the frame's shaped lines; a text hit builds the one row's `Carets` from the `TextSystem`, which holds the last frame's shaped lines until the next frame | No caret building on every frame for every row, only for the row clicked; still matches the pixels shown |
| `Component::hit(editor, point)` | `hit(editor, area, frame, text, point)` plus `text_at`, `text_area`, `scrollbar_top` | The picker box and the minibuffer depend on the area and frame; drags past a pane, autoscroll and thumb drags need answers about the pressed view wherever the pointer is |
| `scroll_to_fraction` in `glyph_editor::mouse` | `Compositor::scrollbar_top` maps the thumb to a top line (`scrollbar::top_at`), `Editor::scroll_view_to` takes it | The mapping depends on the drawn thumb and track; doing it where they are drawn reaches the first and last line exactly at the ends |
| `Editor::{click, drag, scroll_view, scroll_view_to}` in `editor.rs` | In `mouse.rs` as an `impl Editor` block, with `click_line`, `drag_lines`, `release`, `click_status`, `click_tab`, `close_tab` | Keeps `editor.rs` from growing; gutter, autoscroll, status and tab clicks each need their own entry point |
| `Hit::TabEdge(side)` | `Hit::TabEdge { side, document }`, the first tab hidden past that edge; the click shows it | The UI knows which tabs it hid; the binary needs no tab window logic |
| Autoscroll scrolls the view and the selection follows | `drag_lines` moves the drag head `n` lines from the primary cursor's line, and the view scrolls to keep it in sight | Same rate; one rule (a view shows its primary cursor) instead of two |
| The wheel clamps at the last line | Stops at the last line less the scroll-off | A top past that would only be pulled back by the scroll-off on the next command |
| Refused while a prompt or picker is open | Also while a system paste is awaited | A click then would move the selection the paste lands at |
| — | `release` offers the dragged selection as the primary selection, once | Offering on every drag step would send a selection request per pointer move |
| — | The scrollbar takes presses 2 px either side of the bar | A 6 px target is hard to hit |

## Status

Implemented, 0.3.2 (untagged). `make ci` green. Hit test bench
(`glyph-bench` `typing::hit_4k`, two side-by-side panes at 3840×2160,
eleven points: text, gutter, scrollbar, status line in each pane and
the tab bar): median 66 µs, about 6 µs a hit, most of it building the
clicked row's `Carets`. Checked by hand by the maintainer (click,
drag across split panes, autoscroll past the window edge, touchpad
scroll, thumb drag, tab clicks, pointer shape): all as planned.
Pending: the diff mutation run of `glyph-editor`'s `mouse` module when
the maintainer asks.

| Deferred | Why | Where it would go |
|---|---|---|
| Middle-click paste of the primary selection | Paste point and cursor move need a decision | Its own change, when asked |
| Mouse in the picker and minibuffer | Picker and prompt are keyboard-first; swallowing events keeps them safe | A follow-up after S32 popups, which need the same |
| Dragging the split separator | Layout tree keeps no ratios | With split resizing |
| Tab reorder, close buttons, context menu | Need a design of their own | When asked |
| `ctrl` + click go-to-definition | LSP navigation is S33 | S33 |
| Smooth pixel scrolling | `top` is a whole line | With soft wrap or a render change |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
