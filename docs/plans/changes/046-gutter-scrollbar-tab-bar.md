# Change 046 Implementation Plan — Gutter, scrollbar, tab bar, full status bar

Step S30 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
every pane gets a gutter left of its text with line numbers and signs
(diagnostics as today, plus marks), a scrollbar on its right edge with
the thumb and ticks for diagnostics and search hits, and the window a
tab bar listing the open documents, with keys and `:` commands to step
through them. The status bar gains the document's language. Mouse
input on all of these is S31; this change draws them.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (compositor, `Panes`,
`EditorPane`'s sign column, `StatusBar`, theme),
[config.md](../../architecture/config.md) (`config.toml`, colors,
themes), [editing-model.md](../../architecture/editing-model.md)
(views, `top`, marks, `show_document`, commands, typed commands,
keymap, search hits) and changes [034](034-lsp-foundation.md) (sign
column), [039](039-splits.md) (layout tree) and
[044](044-marks-and-jump-list.md) (marks).

## Scope recap

In scope:

- **`Gutter` component**, one per pane, drawn by `Panes` left of the
  pane's text. Replaces the sign column inside `EditorPane` (ui.md
  says the column waits for the layout tree; change 039 landed it).
  From the left: 4 px padding, the sign cell, the line numbers, one
  cell gap, then the text (the pane's own 8 px left padding goes).
  The focused pane's current-line highlight spans gutter and text, so
  the row reads as one line.
  - **Sign cell**, always there (one cell): the most severe diagnostic
    starting on the line draws `●` in its severity color, as today;
    on a line with no diagnostic, a mark whose primary cursor is on
    that line draws its letter in the `mark` color (`a`–`z` before
    `A`–`Z`, the first one wins). Marks of closed documents have no
    sign until the document reopens (change 044 reattaches them).
  - **Line numbers**, `line-numbers` in `config.toml`:
    `absolute` (default), `relative` or `off` (no number column; the
    sign cell stays). Relative: the primary cursor's line shows its
    own 1-based number, every other line its distance to it, in
    normal and select mode; insert mode shows absolute numbers (counts
    are typed in normal and select mode only, so distances help there
    alone; Helix does the same). Right-aligned in `max(3, digits of
    the line count)` cells; `line-number` color, the primary cursor's
    line in `line-number-current`. Rows below the last line show
    nothing. An unfocused pane numbers from its own primary cursor,
    every line in `line-number`, relative as in normal mode.
- **Scrollbar**, one per pane, over the right edge of the pane's text
  (no text column taken, so a view keeps its columns when its document
  grows past one screen). 6 px wide, 2 px from the edge; drawn only
  when the document has more lines than the view has rows and the
  text is at least two lines tall. No track.
  - **Thumb**: height `max(rows / total × track, 2 × line height)`
    capped to the track, top at `top / (total − rows)` of the free
    track, `total = max(len_lines, top + rows)`; `scrollbar`, the
    focused pane's in `scrollbar-focused`.
  - **Ticks**, under the thumb, 2 px tall across the bar at the line's
    place on the track (`line / total × track`): one per pixel row,
    the most important there winning — diagnostics by severity in
    their severity colors, then search hits in `scrollbar-hit`. Hits
    only while the search is not provisional. Pixel rows are computed
    once per (document version, hits identity, track height) and kept
    in the component's `RefCell` cache, like `Panes` keeps its ranges,
    so 100 000 hits cost one pass, not one per frame.
- **Tab bar**, one row at the top of the window (line height plus
  4 px, docked above `Panes`, new `Size::Top(h)` in the compositor
  layout), `tab-bar` in `config.toml`: `multiple` (default: shown
  with two or more tabs), `always`, `never`.
  - **Tabs**: one per open document in open order (`DocumentId`
    order, as `Editor::documents`), except a scratch that has no path,
    no text, no changes and no view showing it (the start-up scratch
    left behind by an open is not something to switch to). Label: the
    file name; two tabs with the same file name each get the fewest
    parent directories that tell them apart (`core/mod.rs`,
    `ui/mod.rs`); `[scratch]` without a path; ` [+]` when modified.
    One cell of padding on each side, a 1 px `separator` between tabs.
  - **States**: the focused view's document on `background` in
    `status-foreground` with a 2 px `line-number-current` bar on its
    bottom edge; documents shown in another view in
    `status-foreground` on `status-background`; the rest in
    `status-inactive-foreground` on `status-background`.
  - **Width**: a label wider than 32 cells is cut at the left with
    `…` at a grapheme boundary (the file name end stays). Tabs wider
    than the row together: the row starts at the first tab that keeps
    the current one fully visible, a `…` cell at each edge where tabs
    are hidden.
- **Tab commands**: `buffer_next` / `buffer_previous` show the next /
  previous tab's document in the focused view (wrapping; a count steps
  that many tabs; nothing happens with one tab), through
  `show_document`, pushing a jump like the buffer picker. Default keys
  `g n` / `g p` in normal and select mode (Helix's); typed
  `:buffer-next` / `:bn` and `:buffer-previous` / `:bp`.
- **Status bar**: the language name from `languages.toml` (the
  `name` of the language picked for the document) before the encoding
  on the focused line's right side; nothing for a document of no
  language.
- **Theme**: new color keys, in the Catppuccin theme's `[ui]`,
  `[colors]` and `glyph_ui::Theme`:
  `line-number` (surface1 `#45475a`), `line-number-current` (lavender
  `#b4befe`), `mark` (mauve `#cba6f7`), `scrollbar` (overlay0 at 40 %
  `#6c708666`), `scrollbar-focused` (overlay2 at 60 % `#9399b299`),
  `scrollbar-hit` (yellow `#f9e2af`).

Out of scope:

- Mouse on tabs, gutter and scrollbar (S31).
- VCS diff signs (Phase 5, change 009); the gutter's layout keeps a
  place for a column after the numbers so they slot in without
  moving the sign cell.
- Tab reordering, pinning, closing from the bar.
- Language server status or progress in the status bar (`$/progress`
  is not read yet, lsp.md).
- Horizontal scrollbar (no horizontal scroll yet).

## Sources of truth

- Helix `helix-view/src/gutter.rs` and `editor.rs`: `line-numbers =
  absolute | relative` with absolute in insert mode, width
  `max(3, digits)`; `bufferline = never | always | multiple`;
  `g n` / `g p`, `:bnext` / `:bprev`. Behaviour copied, names adapted
  to Glyph's (`tab-bar`, `buffer-next`).
- VS Code's tab labels (parent directories added until same-name tabs
  differ) and its overview ruler (diagnostic and search ticks on the
  scrollbar).
- Catppuccin style guide (editor roles: `LineNr` surface1,
  `CursorLineNr` lavender) for the new colors.
- Custom-drawn research, "Custom-Drawing UI Component Architecture"
  (`Gutter`, `Scrollbar`, `TabBar`), as input only.
- `crates/glyph-ui/src/gutter.rs` (`signs`), `pane.rs`, `panes.rs`,
  `status_bar.rs`, `picker.rs` (left cut with `…`);
  `crates/glyph-editor/src/typed.rs` (aliases).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Gutter as its own component | `Gutter` in `glyph-ui`, laid out by `Panes` per pane, like `StatusBar` | ui.md planned it once the layout tree existed; keeps `EditorPane` to text |
| Sign cell always shown | One cell for every document | Today the column appears with a server or a diagnostic, so the first mark or diagnostic would shift the text by a cell |
| Marks in the sign cell | Letter of the mark, under diagnostics | The letter says which mark; a diagnostic is the more urgent sign; a second cell per kind costs width on every pane |
| Line numbers default | `absolute` | Helix and most editors default to it; `relative` is one key away |
| Relative in insert mode | Absolute | Distances serve counts, typed only in normal and select mode; Helix does this |
| Current-line highlight | Spans gutter and text in the focused pane | The number and its text read as one row; the brighter number alone is easy to lose |
| Where UI-only settings live | `glyph_ui::Options { line_numbers, tab_bar }` in `Frame`, filled by the binary from `config.toml` | `glyph-ui` does not depend on `glyph-config`; the editor has no use for them; S34 reload builds a new `Options` |
| Scrollbar over the text | Overlay on the text's right 8 px, no column taken | A scrollbar that takes a column would change `Viewport::columns` when a document crosses one screen |
| Scrollbar ticks | Diagnostics and search hits, one per pixel row, cached | Where the errors and matches are in the file is the information a scrollbar can give that the status bar cannot; the cache keeps big hit sets off the frame path |
| Scrollbar input | Draw only | Mouse is S31; ui.md's "click and drag" moves to S31's row |
| Tab bar default | `multiple` | No bar for the common one-file start (today's look), a bar once there is something to switch between |
| Tab order | Open order (`DocumentId`) | Stable and what `Editor::documents` yields; MRU order moves tabs under the eye |
| Leftover scratch | Not a tab | Otherwise opening the first file shows two tabs, one an empty buffer nobody asked for |
| Same-name tabs | Fewest parent directories that tell them apart | `mod.rs` × 3 is common in Rust trees; a tab bar of identical labels is no help |
| Tab commands | `buffer_next` / `buffer_previous`, `g n` / `g p`, `:bn` / `:bp` | Helix names and keys, all free in the default keymap and typed commands; a tab bar without a way through it is decoration |
| Language name source | `Document::language()`, the `name` `pick_language` found, kept on the document | The name is looked up there already; the status bar must not search `languages.toml` per frame |
| New colors | Six keys listed in scope, also in `Theme::default()` | Reusing existing keys would tie the gutter and scrollbar to the status bar's look; follows how 039 added `separator` |
| Experiment | No: a planned Phase 3 step, on by default | Not a trial feature |
| Version | 0.2.6, patch, untagged | New backwards-compatible feature before 1.0: no key, command or binding changes; panes show line numbers and the sign cell by default, a new look, not behaviour users rely on |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.6 |
| `crates/glyph-config/src/config.rs` | `line-numbers`, `tab-bar` keys and enums; the six colors |
| `crates/glyph-config/src/theme.rs` | The six colors in `[ui]` |
| `crates/glyph-config/themes/catppuccin-mocha.toml` | Their Mocha values |
| `crates/glyph-config/src/default_keymap.toml` | `g n`, `g p` in normal and select |
| `crates/glyph-editor/src/document.rs` | `language: Option<String>`, `Document::language()` |
| `crates/glyph-editor/src/editor.rs` | `pick_language` keeps the name; `Editor::tabs()` (the tab list rule); `Editor::marks_on(document, lines)`; `buffer_next` / `buffer_previous` |
| `crates/glyph-editor/src/jump.rs` | `Marks` iteration by document and line |
| `crates/glyph-editor/src/commands.rs` | The two commands registered with docs |
| `crates/glyph-editor/src/typed.rs` | `buffer-next` / `bn`, `buffer-previous` / `bp` |
| `crates/glyph-editor/src/search.rs` | A hits identity (generation) the scrollbar cache keys on, if `Hits` has none |
| `crates/glyph-ui/src/gutter.rs` | `Gutter` component: width, numbers, signs (diagnostic and mark), `signs` kept |
| `crates/glyph-ui/src/scrollbar.rs` | New: thumb and tick geometry (pure fns), tick cache, drawing |
| `crates/glyph-ui/src/tab_bar.rs` | New: labels with same-name parents, cut, the visible window of tabs, drawing |
| `crates/glyph-ui/src/pane.rs` | Sign column and left padding out; text area given by `Panes`; current line from the pane's left edge |
| `crates/glyph-ui/src/panes.rs` | Per pane: gutter, text, scrollbar over the text, status line |
| `crates/glyph-ui/src/compositor.rs` | `Size::Top(h)`; tab bar in the stack |
| `crates/glyph-ui/src/component.rs` | `Options`, `LineNumbers`, `TabBarMode` in `Frame` |
| `crates/glyph-ui/src/status_bar.rs` | Language name |
| `crates/glyph-ui/src/theme.rs` | Six colors |
| `crates/glyph-ui/src/lib.rs` | New modules, exports |
| `crates/glyph-ui/tests/` and snapshots | Draw-command snapshots below |
| `crates/glyph/src/app.rs` | `Options` from config; color conversion; the theme equality test |
| `crates/glyph-bench` | `Frame` gets `Options`; a frame bench case with gutter, ticks and tab bar |
| `crates/glyph-editor/tests/` | Tab list, tab command and marks-by-line tests |
| `docs/architecture/ui.md`, `config.md`, `editing-model.md` | As in the scope; `Scrollbar` row's click and drag noted as S31 |
| `docs/implementation-plan.md` | S31 row names scrollbar drag and tab clicks |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Config and theme

`line-numbers`, `tab-bar` and the six colors in `glyph-config`, the
theme file and `glyph_ui::Theme`; `Options` in `Frame`, filled in the
binary; bench and tests updated to build. No drawing change yet.

## Phase B — Editor side

`Document::language()`, `Editor::tabs()`, `Editor::marks_on`,
`buffer_next` / `buffer_previous` with count and jump, typed commands,
default keys; hits identity if needed; editor tests.

## Phase C — Gutter

`Gutter` component; `Panes` lays out gutter and text; sign column
moved out of `EditorPane`; current line across the gutter;
`Viewport::columns` from the narrower text area. Snapshots for
absolute, relative (normal and insert), off, signs and marks, an
unfocused pane, a document of 1000+ lines (four-digit width).

## Phase D — Scrollbar

Thumb and tick geometry as pure functions with unit tests; the tick
cache; drawing in `Panes`; snapshots.

## Phase E — Tab bar and status bar

`Size::Top` in the compositor; `TabBar` labels, same-name parents,
cut, visible window, the three states; status bar language. Snapshots
and unit tests. Frame bench before and after, numbers in Status.

## Phase F — Docs and release

ui.md (gutter, scrollbar, tab bar, `Options`, components table),
config.md (keys, colors), editing-model.md (tab list, commands, keys,
typed commands), implementation-plan S31 row, changelog, version,
roadmap, status.

## Tests

- `glyph-config`: the two keys parse each value and reject others
  with file and line, the message listing the values; the colors
  default from the theme and are overridable in `[colors]`.
- `glyph-editor`:
  - `tabs()` leaves out the leftover scratch, keeps it once it has a
    path, text, changes or a view;
  - `buffer_next` / `buffer_previous` wrap, take a count, push a jump,
    do nothing with one tab, from keys and from `:bn` / `:bp`;
  - `marks_on` returns marks of that document only, by primary-cursor
    line, in letter order;
  - `language()` follows `set_path` to another extension.
- `glyph-ui` unit:
  - line-number text for absolute and relative at the first, last and
    middle line, insert mode absolute; width at 9, 99, 999, 1000 lines;
  - mark under a diagnostic hidden;
  - thumb: short document (none), top, middle, end, minimum height,
    scrolled past the end, text under two lines (none);
  - ticks: severity wins over a hit on the same pixel row, hits left
    out while provisional, cache reused for the same key and rebuilt
    on a new version, hits or height;
  - tab labels: same-name tabs get parents until they differ, three
    deep included; label cut at a grapheme boundary; visible window
    keeps the current tab at either end.
- `glyph-ui` snapshots (`insta`): one pane with gutter, scrollbar and
  ticks; two side-by-side panes (focused and unfocused gutter and
  thumb); `line-numbers = off`; tab bar under `multiple` with one and
  three tabs, same-name tabs, overflowing tabs, `always`, `never`;
  status bar with and without a language.
- Binary: the theme equality test covers the new colors.
- Existing pane snapshots change (text moves right by the gutter);
  each reviewed, not blindly accepted.

## Definition of done

- Scope implemented; tests above pass; `make ci` green.
- Version 0.2.6 in `Cargo.toml` and `Cargo.lock`; `## [0.2.6] -
  YYYY-MM-DD (untagged)` in `CHANGELOG.md`: Added (gutter with line
  numbers and mark signs, `line-numbers`, scrollbar with diagnostic
  and search ticks, tab bar with `tab-bar`, `g n` / `g p`, `:bn` /
  `:bp`, language in the status bar, new colors), Changed (the
  diagnostic sign cell is always shown; the current-line highlight
  covers the gutter).
- ui.md, config.md, editing-model.md, implementation-plan updated.
- Frame bench numbers before and after in Status.
- Roadmap row and this plan's status filled; checked on Locus or
  marked pending.
- Incremental cache cleared.

## Open risks to watch during implementation

- **Pane snapshot churn**: every existing pane snapshot moves. Review
  a diff per snapshot for anything but the shift.
- **Frame cost**: line numbers are one shaped line per visible row
  more; the line cache (render.md) should make repeated digits cheap.
  Measure with the frame bench; if it costs more than 10 % of a frame,
  shape the digits once per pane and place glyph runs.
- **Relative numbers redraw every row on each cursor move**: fine with
  full redraws (K4); recheck if damage tracking lands.
- **`Size::Top`** is a new layout case: the picker overlay must stay
  over the fill area only, and `viewports` must leave the tab row out.
- **Tab bar toggling** under `multiple` changes the fill height when
  the second tab appears or the last but one closes; the views' rows
  change then, and a view's top line must stay clamped as with any
  resize.
- **Leftover-scratch rule vs the buffer picker**: the picker lists
  every document. If the two lists disagreeing looks wrong in use,
  the follow-up is the editor closing that scratch when an open
  replaces it in its only view (a separate change, since it alters
  `Editor` behaviour).
- **Width jump at 1000 lines** changes `Viewport::columns` mid-edit;
  no horizontal view state exists yet, but soft wrap later must handle
  it.
- **Hits identity**: if `Hits` has no generation, adding one must not
  change search behaviour; the search tests guard it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Tabs list the open documents, `show_document` unchanged | Showing a document in a view no longer closes the one it replaces; only a pristine scratch (no path, no text, unmodified, in no other view) still closes. New `buffer_close` command, `:buffer-close` / `:bc` (`!` closes a modified document); each view showing the closed document shows the most recently shown other one, or a new scratch | Found while implementing (maintainer asked for the best option): `show` closed every unmodified document it replaced, so the open documents were the shown ones plus modified ones; the bar would rarely appear and `g n` would close the tab it left |
| Version 0.2.6, patch | 0.3.0, minor, **Breaking:** entry | Opening a file no longer closes the unmodified one it replaces, default behaviour users rely on |
| A shown document lands at 0, as before | A document keeps where its last view left it (`Document::left`, selection and top line, mapped through later edits); `show` lands there, clamped; showing the document a view already shows changes nothing | With documents kept open, stepping through tabs would put the cursor back at the file start every time |
| Leftover scratch: no path, no text, no changes, no view | No path, unmodified, no view (the sample scratch included) | Matches the closing rule: such a document holds only the text it opened with |
| `Hits` generation for the cache key | `Hits::serial()`, raised by every result taken and every mapping through an edit | The search generation identifies the request, not the ranges |
| `Component::size(frame)` | `size(editor, frame)`; `Compositor::picker_rows(editor, …)` | The tab bar's height depends on the tab count |
| Scrollbar as a component | `scrollbar` module drawn by `Panes` into each pane's layer | It has no lines of its own and needs the pane's text area and view; ui.md's table names it as a module |
| Frame bench case of its own | The `typing` bench setup gets a second document (tab bar shown) and a search's hits (ticks); every case measures the new UI | One setup the binary's start-up resembles; before and after compare the same cases |
| One tick per pixel row | Touching ticks of one kind drawn as one quad | Measured: ~1 000 tick quads cost 2.2 ms of draw at 4K on lavapipe |
| Scene harness keys without text | `Case::keys` gives printable keys their text | `M a` waits for the letter, which comes from the key's text |

## Status

Implemented, 0.3.0 (untagged); check on Locus pending. `make ci`:
the first run passed all 1317 tests; the second failed one, glyph-core's
`search::tests::find_all_equals_a_string_search` proptest, which drew a
failing input in code this change does not touch (`find_all` gives
`(0, 4)` where a string search gives `(0, 6)` for text
`"\u{301}é\u{301}\u{301}é\u{301}"`, literal `"\u{301}é\u{301}"`; seed
kept in `crates/glyph-core/proptest-regressions/search.txt`). Open, see
the deferral table.

Frame bench (`cargo bench -p glyph-bench --bench typing -- full_`,
lavapipe in the dev container, 50 iterations; key / frame / `prepare` /
draw = sum in µs). Before: this change's parent with the same bench
setup (a second document and the search hits, no tab bar); after:
this change.

| Case | Before | After |
|---|---|---|
| Cursor move, 4K | 26 / 418 / 551 / 5 139 = 6 136 | 27 / 498 / 722 / 5 694 = 6 942 |
| Scroll one line, 4K | 29 / 620 / 597 / 5 488 = 6 736 | 30 / 708 / 777 / 5 831 = 7 347 |
| Type one char, 4K | 211 / 413 / 540 / 5 231 = 6 397 | 221 / 494 / 709 / 5 653 = 7 079 |
| Cursor move, 1080p | 16 / 214 / 245 / 2 011 = 2 488 | 17 / 254 / 320 / 2 349 = 2 942 |
| Scroll one line, 1080p | 18 / 359 / 338 / 2 114 = 2 831 | 22 / 411 / 471 / 2 527 = 3 432 |
| Type one char, 1080p | 177 / 212 / 252 / 2 036 = 2 679 | 195 / 264 / 348 / 2 328 = 3 136 |

The compositor's frame stage (where shaping the numbers lands) grows
by 40–90 µs, about 1–3 % of a frame, under the 10 % that would have
called for shaping the digits once per pane; the rest is `prepare` and
draw of the extra glyphs and quads on the software rasterizer
(+9–13 % at 4K, +17–21 % at 1080p in total). A first version drew one
tick quad per pixel row: with the ~1 000 hit ticks of the bench that
cost 2.2 ms of draw at 4K, so touching ticks of one kind are merged
into one quad (`scrollbar::runs`). Numbers on RADV pending with the
Locus check. Without the search (the parent's own setup) the parent
measured 297 / 436 / 302 µs frame at 4K.

| Deferred | Why | Where it would go |
|---|---|---|
| Mouse on tabs, gutter, scrollbar | Mouse input is its own step | S31 |
| VCS diff signs | No VCS support yet | Phase 5 (change 009) |
| LSP status and progress in the status bar | `$/progress` not read | With S32 or its own change |
| Closing the leftover scratch on open | Changes editor behaviour beyond drawing | Follow-up if the tab rule is not enough |
| Tab reordering, pinning, close buttons | Need the mouse and a design of their own | After S31, when asked |
| Open documents no view shows in the session | Sessions keep views, jump lists and marks only; hidden tabs are not restored | A sessions follow-up |
| `find_all` match ends with combining marks (proptest seed above) | Found by `make ci` during this change, in glyph-core search, unrelated | A fix change of its own |
| A default key for `buffer_close` | Helix has none either; `:bc` is short | When asked |
