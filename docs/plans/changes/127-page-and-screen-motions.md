# Change 127 Implementation Plan — Page and screen motions, repeat motion

Some Vim and Helix motions people use every day have no command in
Glyph's editor views. There is no page or half-page scroll (`C-d` and
`C-u` exist only in panels, the explorer and hover). There is no move
to the top, middle or bottom of the screen, no move to the first
non-blank character, and no way to repeat the last `f`/`t`. This change
adds them with Helix's names and keys. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) (built-in
commands, cursor model, scrolling) and
[keymap.md](../../keymap.md).

## Scope recap

In scope (normal and select mode unless noted; select mode extends):

- **Page moves**
  - `page_down` (`C-f`, `pagedown`) and `page_up` (`C-b`, `pageup`)
    scroll the view by its height minus two rows.
  - `page_cursor_half_down` (`C-d`) and `page_cursor_half_up` (`C-u`)
    scroll it by half its height.
  - Each cursor moves by the same number of rows and keeps its sticky
    column, so the primary cursor keeps its screen row. At the text end
    or start the view stops scrolling and the cursors still move, to the
    last or first line.
  - A count multiplies the distance. These are not jumps.
  - In insert mode `pagedown` and `pageup` do the same.
- **Screen motions**
  - `goto_window_top` (`g t`), `goto_window_center` (`g c`) and
    `goto_window_bottom` (`g b`) move each cursor to the first content
    grapheme of the top, middle or bottom visible line.
  - Top and bottom are held inside the scroll-off, so the view does not
    scroll, unless the view starts at line 0 or ends at the last line.
  - A count on `g t` / `g b` counts lines from that edge (Vim `H` / `L`
    with a count). These are not jumps.
- **First non-blank**: `goto_first_nonwhitespace` (`g s`) moves each
  cursor to its line's first non-whitespace grapheme. On a blank line
  it goes to the line end, as `g l` does.
- **Repeat motion**: `repeat_last_motion` (`A-.`) runs the last
  repeatable motion again with its character and count, from the
  current selections.
  - Repeatable motions: `f` `t` `F` `T`, `] p` / `[ p`, `m i` / `m a`
    text objects and `goto_label` (change 126) with its last pair.
  - The last one is kept per editor, as Helix does. Before any
    repeatable motion it does nothing.
- **Rows**: all distances count screen rows through `RowMap` (virtual
  rows, and wrapped rows once change 125 lands), the same way scrolling
  does.
- **Docs**: `editing-model.md` (built-in commands table, a scrolling
  note), `keymap.md` (new rows, insert mode rows), `CHANGELOG.md`.

Out of scope:

- Helix view mode (`z` / `Z`: center or align the view without moving
  the cursor).
- Vim sentence motions (`(` `)`; `(` and `)` rotate selections in
  Glyph), sections (`[[`), unmatched brackets (`[(`), `gm`, `g_`.
- Smooth scrolling animation.

## Sources of truth

- Neovim `motion.txt` (neovim.io/doc/user/motion/): `H` `M` `L`, `^`,
  `CTRL-D` `CTRL-U` `CTRL-F` `CTRL-B` (in `scroll.txt`), `;`.
- Helix keymap and commands: `page_down`, `page_up`,
  `page_cursor_half_down`, `page_cursor_half_up`, `goto_window_top`,
  `goto_window_center`, `goto_window_bottom`, `goto_first_nonwhitespace`,
  `repeat_last_motion`, and the keys `C-f` `C-b` `C-d` `C-u` `g t` `g c`
  `g b` `g s` `A-.`.
- Glyph code: `crates/glyph-editor/src/motion.rs` (`BUILTIN`,
  `span_motion`, sticky column in `cursor.rs`), `mouse.rs`
  (`scroll_view`, `band`), `editor.rs` (`scroll_off`,
  `scroll_to_cursor`), `view.rs` (`RowMap`, `Top`),
  `crates/glyph-config/src/default_keymap.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Names and keys | Helix's | Glyph keeps core keys where Helix users expect them (keymap design). All the keys are free in `[normal]` |
| Page step | Height − 2 rows for a page, half the height for a half page | Vim's overlap of two lines keeps context. Helix uses the same steps |
| Cursor on page moves | Moves by the scrolled rows, keeping the screen row | Vim `C-d` behaviour. Text under the eye stays in place relative to the cursor |
| Jumps | None of them push a jump | The targets are on screen or near it (as `j` and paragraph motions), same as Vim's `C-d` |
| Repeat key | `A-.`, Helix's `repeat_last_motion` | `;` is `collapse_selection` and `,` is `keep_primary_selection` in Glyph (Helix). Vim's `;` / `,` would be breaking |
| Repeat direction | Same direction only | Helix behaviour. A reverse key would need another binding that nobody asked for |
| Version bump | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/127-page-and-screen-motions.md` (this file)

Modified:

- `crates/glyph-editor/src/motion.rs`, `mouse.rs` (shared scroll
  helper), `editor.rs` (last motion), `command.rs`, `object.rs` (records
  the text object as last motion), `lib.rs`
- `crates/glyph-config/src/default_keymap.toml`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Page and screen motions

1. Page moves on top of `scroll_view`, which scrolls the view and moves
   cursors by rows with the sticky column; count; clamping at the ends;
   insert-mode keys.
2. `goto_window_top`, `goto_window_center`, `goto_window_bottom` with
   scroll-off and count; `goto_first_nonwhitespace`.

## Phase B — Repeat motion

1. `LastMotion` on `Editor` (command name, character arguments, count)
   recorded by the repeatable commands; `repeat_last_motion` replays it.
2. Keys in `default_keymap.toml`, `keymap.md`; docs.

## Tests

- `glyph-editor` integration:
  - Page moves keep the cursor's screen row and stop scrolling at the
    text end (cursor moves on to the last line) and at the start.
  - Count multiplies. Select mode extends. Several cursors each move.
    Virtual rows count as rows.
  - `g t` / `g b` land inside the scroll-off except at the text ends,
    and with a count land N lines from the edge. `g c` lands on the
    middle line. `g s` with tabs, spaces and on a blank line.
  - `A-.` after `f x` finds the next `x`, after `m i (` grows to the
    next pair, after `] p` goes on, after `g w` uses the last pair, and
    does nothing first.
- Keymap test: `keymap.md` lists the new keys.

## Definition of done

- Every listed command works in normal and select mode, page keys in
  insert mode too.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` with an Added entry. Roadmap row
  `done`. `editing-model.md` and `keymap.md` updated.

## Open risks to watch during implementation

- Soft wrap (change 125): whichever of 125 and 127 lands later makes
  page and screen motions count wrapped rows. Both plans say so.
- If change 126 lands after this one, `goto_label` registers itself as
  repeatable in 126. If before, here.
- Page moves on a view whose height is not known yet (zero height
  before the first frame) must do nothing rather than move by zero
  forever.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `A-.` repeats once | A count on `A-.` runs the motion that many times, each with its own count | Helix's `repeat_last_motion` does so |
| Page moves keep the primary's screen row | They do, and the primary is also held inside the scroll-off band of the new top (`C-d` from line 0 lands on the band's first row) | Otherwise the scroll to the cursor after the command would pull the view back, as the wheel avoids the same way |
| Screen motions go to the line's "first content grapheme" | The first grapheme of the text row, so a wrapped row's own start | Helix does so; the first non-blank is `g s` |
| `goto_label` repeatable, test "after `g w`" | Not here | Change 126 has not landed; it registers `goto_label` itself |
| Test "after `m i (` grows to the next pair" | Tested with `m a (` | `m i (` on the inside of a pair finds that same pair, so its repeat keeps the selection, as typing `m i (` twice does; changing that is a text-object change |
| Files: `lib.rs` | Not touched; `commands.rs` holds the shared row motion (`screen_row_motion`, `text_row_near`), `mouse.rs` the shared wanted-column code (`Wanted`) and `top_within`; tests in `tests/pages.rs` and `tests/wrap.rs`, palette snapshots count the new commands | Where the code it shares lives |

## Status

Done in 0.7.8 (untagged). `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| View mode (`z`, `Z`) | Not asked | A change when asked |
| Sentence, section and unmatched-bracket motions | Low value in code; `(` `)` are taken | A change when asked |
| Reverse repeat | Needs a key, not asked | A change when asked |
