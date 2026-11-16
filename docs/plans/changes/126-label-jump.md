# Change 126 Implementation Plan — Label jump

Moving the cursor to a place that is visible but far away costs many
keys today: `f`/`t` count one character, `/` needs a pattern and
`ret`, word motions step. This change adds a leap-style label jump:
`g w`, two characters, and a label typed on the target. It works in
every visible view, extends selections in select mode and pushes a jump.
It also adds the label machinery (target collection, label assignment,
drawing) that changes [129](129-syntax-node-labels.md) and
[130](130-search-labels.md) reuse. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) (motions, jumps
and marks, keymap, pending input), [ui.md](../../architecture/ui.md)
(panes, drawing over text), [config.md](../../architecture/config.md)
(keys, theme colors).

## Scope recap

In scope:

- **Command** `goto_label` (`g w`, normal and select mode). The status
  bar shows it waiting as for `f`.
  1. **First character.** Any printable character, `ret` for a line
     break or `tab`. Glyph then collects the candidate targets in the
     visible rows of every view in the focused window: each place where
     that character starts a two-grapheme pair. It highlights those
     places and **previews** their labels in a dimmed color (leap). The
     labels are given per distinct pair, so the preview label is the
     label that becomes live once the pair is typed.
  2. **Second character.** The pattern is the two graphemes. Matching
     is case-insensitive unless the typed character is uppercase (smart
     case, as `/`). The second character may be `ret`, which matches the
     first character as the line's last content grapheme. The live
     targets are the pair's matches.
  3. **Labels.** One match: Glyph jumps to it at once. Otherwise targets
     are ordered by distance from the primary cursor (screen rows first,
     then columns, the focused view before others). The nearest target
     gets no label, and Glyph **auto-jumps** to it at once when every
     other target fits in the **safe labels**. Safe labels are the
     label characters that have no single-key binding in the current
     mode, so a key pressed after the auto-jump runs as a normal
     command. Typing a label jumps there. With more targets than safe
     labels Glyph does not auto-jump and uses the full label set.
     `space` shows the next group of labels and `backspace` the
     previous one, wrapping. Any other key ends the jump: after an
     auto-jump that key then runs as a command; without one it is
     dropped and the selection stays.
  4. **Repeat.** `g w ret` jumps with the last pair again.
  5. **`esc` / `C-c`** cancel before a jump (the selection stays). After
     an auto-jump they only clear the labels; `C-o` goes back.
- **Landing.** In normal mode the target's first grapheme becomes the
  only range (a block cursor there, as `f` does with one hit). In select
  mode the primary range is extended to the target and the other ranges
  stay. Select mode collects only the focused view: a selection cannot
  span views. A target in another view focuses that view. Each jump
  pushes a jump-list entry from where the cursor was.
- **Targets.** These are visible rows only, using `RowMap` so virtual
  rows (inline diffs, conflicts) are skipped. Folded or off-screen text
  is never a target. Pairs that overlap one already taken (`aaa` for
  `aa`) are skipped, as in leap. A document without whole-file features
  (huge files) still works, because only visible lines are scanned.
- **Config**: `jump-labels` in `config.toml`, the characters labels use
  in order of preference. Default `"sfnjklhodweimbuyvrgtaqpcxz"`
  (leap's list, home row first). It is validated as unique, printable,
  single-grapheme characters, at least two. A bad value is an error that
  names the duplicate or bad character. It is applied on reload (change
  117).
- **Theme**: `jump-label` (label text), `jump-label-background`,
  `jump-label-preview` (dimmed preview text), `jump-target` (background
  of a highlighted pair), in Catppuccin Mocha and the built-in defaults.
- **Drawing** (`glyph-ui`): `EditorPane` draws the targets of its view.
  Each label is one cell placed right after the pair (over the third
  grapheme, or in the empty space after the line end), so the typed pair
  stays readable. Labels are drawn over the text layer (text, cursors
  and selections under them), clipped to the text area. A wide grapheme
  under a label is covered at its full width.
- **Label module** (`glyph-editor/src/label.rs`): `Target { view,
  range }`, `assign(targets, origin, labels, safe) -> Assigned` (order,
  groups, the auto-jump decision), `Labels` state on `Editor` with
  routing in `route.rs` (keys go to the labels while they are shown, as
  for pickers). It is shared by changes 129 and 130.
- **Docs**: `editing-model.md` (new `### Label jump` under motions,
  jumps list), `keymap.md` (`g w`), `config.md` (`jump-labels`, theme
  keys), `ui.md` (label drawing), `CHANGELOG.md`.

Out of scope:

- Labels across windows (several OS windows, change 115). Each window
  keeps its own focus.
- Jumping into insert mode or acting at the target and coming back
  (leap "remote", flash "remote"). Because Glyph selects first, the user
  can already jump, act, then press `C-o`.
- A backdrop that dims the text not targeted (flash). Possible later as
  a theme key.
- Flash's search of any length with labels: that is change 130 for `/`.
- Labels on `f`/`t` hits.
- Empty-line targets (leap `space space`).

## Sources of truth

- leap.nvim (codeberg.org/andyg/leap.nvim): two-character input, label
  preview, safe labels and auto-jump, label groups, `<enter>` repeat,
  default label list.
- flash.nvim (github.com/folke/flash.nvim): labels by distance, label
  next to the match, multi-window targets.
- vim-sneak (github.com/justinmk/vim-sneak): the two-character model,
  smart case.
- Helix `goto_word` (`g w`): key choice and the extend behaviour in
  select mode.
- Glyph code: `crates/glyph-editor/src/input.rs` (`wait_for_char`,
  `wait_for_second_char`), `motion.rs` (`find_char`, `span_motion`),
  `jump.rs`, `route.rs`, `view.rs` / `RowMap`, `editor.rs`
  (`scroll_off`, focus), `crates/glyph-ui/src/pane.rs`, `theme.rs`,
  `crates/glyph-config/src/config.rs`, `default_keymap.toml`, themes.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Model | Leap: fixed two characters, preview, safe labels and auto-jump | The key count is always known (3–4 keys). Flash's any-length search must keep labels from matching the next query character, which is harder to predict. Sneak is leap without the preview. Helix `g w` labels every word without typing, so labels are two characters and you must read before you type |
| Key | `g w` | The maintainer asked for the best key. `g` is the go-to prefix (design rule 1) and Helix users know `g w` as a label jump. `s` (leap) would move `select_regex`, a core Helix/Kakoune key: breaking, and it would split it from `S`. `g w` is free |
| Safe labels | Label chars with no single-key binding in the mode, worked out from the live keymap | They stay correct under user keymaps. A fixed list like leap's would clash with rebinding |
| Label place | One cell after the pair | The typed pair stays readable. The label sits where the eye already is |
| Order | Rows, then columns from the primary cursor; focused view first | Nearest labels are the easiest keys, as in flash |
| Select mode | Extends the primary range, focused view only | Matches every other motion in select mode |
| Jump list | Each jump is pushed | The target is far, the same as `g g` or `n`. `C-o` replaces an undo of the jump |
| Config | `jump-labels` string | Users of other keyboard layouts (Colemak, Dvorak) need their home row first |
| Version bump | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/126-label-jump.md` (this file)
- `crates/glyph-editor/src/label.rs`

Modified:

- `crates/glyph-editor/src/motion.rs` (`goto_label` in `BUILTIN`),
  `input.rs`, `route.rs`, `editor.rs`, `jump.rs`, `lib.rs` (exports)
- `crates/glyph-config/src/config.rs` (`jump-labels`, color keys),
  `default_keymap.toml`, `themes/catppuccin-mocha.toml`
- `crates/glyph-ui/src/pane.rs`, `theme.rs`
- `crates/glyph-bench` (label assignment on a full screen)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `config.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Targets and assignment

1. `label.rs`: `Target`, collecting targets of a pair in a view's
   visible rows (grapheme pairs, smart case, `ret` as line end, overlap
   skip).
2. `assign`: distance order, safe-label decision, groups, next and
   previous group. Unit and property tests.

## Phase B — Command, input and landing

1. `goto_label` with first, second and label phases; the `Labels` state
   on `Editor` and routing in `route.rs`; the waiting text.
2. Landing in normal and select mode, focusing another view, pushing
   the jump, auto-jump, a key after an auto-jump passed on, `ret`
   repeat, `esc`.
3. `jump-labels` config with validation and reload; safe labels from
   the keymap.

## Phase C — Drawing and docs

1. Theme keys; `EditorPane` draws the preview, live labels and pair
   highlights.
2. `g w` in `default_keymap.toml` and `keymap.md`; architecture docs.

## Tests

- `glyph-editor` unit: targets of a pair in visible rows only, virtual
  rows skipped, smart case, `ret` second character, overlapping pairs.
  `assign`: nearest gets no label, auto-jump iff the rest fit in the
  safe labels, full set otherwise, groups cover every target exactly
  once. Property test: labels within a group are unique and every
  target is reachable.
- `glyph-editor` integration: `g w a b` with one match jumps. Several
  matches auto-jump to the nearest and a label goes elsewhere. A key
  after an auto-jump runs as a command (`d` deletes at the target).
  Select mode extends and keeps other ranges. A target in a split
  focuses it. A jump is pushed and `C-o` returns. `g w ret` repeats.
  `esc` before a jump keeps the selection. `space` / `backspace` groups.
  A huge (no whole-file features) document works. User keymaps change
  the safe labels.
- `glyph-config`: `jump-labels` default, duplicates and an empty or
  one-char value rejected with the char named; new theme keys parse and
  are in the unknown-field list.
- `glyph-ui`: pane draws label quads and text one cell after the pair,
  preview in the preview color, nothing in views without targets.
- Keymap test: `keymap.md` lists `g w`.
- `glyph-bench`: assigning labels for 4,000 targets (a full 4K screen of
  one common pair) stays under 1 ms.

## Definition of done

- `g w` plus two characters plus at most one label reaches any visible
  pair in the focused window. Auto-jump works and other keys after it
  run as commands.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` with an Added entry. Roadmap row
  `done`. `editing-model.md`, `ui.md`, `config.md`, `keymap.md`
  updated.

## Open risks to watch during implementation

- Soft wrap (change 125) puts a line on several rows: targets and
  distances must use screen rows from `RowMap`, whichever of 125 and
  126 lands later.
- Horizontal scroll (change 124): targets scrolled off sideways are not
  visible and must be skipped. Labels shift with `left`.
- Safe labels computed from the keymap must also count keys that start
  a sequence (`g`, `m`, `space`) as bound.
- With very few safe labels (a dense user keymap), auto-jump rarely
  happens. That is acceptable, since it then falls back to full labels.
- IME composition (change 096): the label phases must take committed
  text only, as `f` does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| First character: printable, `ret` for a line break or `tab` | Printable or `tab`; `ret` as the first key is the repeat of scope item 4 | The two items conflicted; leap's `<enter>` repeat wins, a line break stays reachable as the second character |
| `Target { view, range }`, `assign(targets, origin, labels, safe)` | `LabelTarget { view, range, row, column }`, `LabelOrigin { view, row, column }`, `assign` as planned | `Target` is already exported by `git_log`; screen row and column ride on the target so `assign` sorts without the layout |
| Routing in `route.rs` | In `Editor::dispatch_key` (`editor.rs`), handled in `label.rs` | `route.rs` routes worker results to windows; keys are dispatched in `editor.rs` |
| Not stated | The pair at the primary cursor is no target | Jumping there does nothing and would take the auto-jump |
| "Each jump pushes a jump-list entry from where the cursor was" | The view landed in pushes its own selection before; a label after an auto-jump first puts the cursor back, so one `C-o` goes past both | Jump lists are per view; `C-o` in the view landed in then undoes the jump |
| Not stated | A click or an edit of a scanned document drops the labels; the git log view has no targets | Stale ranges would land on the wrong text; the log draws its own rows |
| Files: `glyph-editor`, `glyph-config`, `glyph-ui`, `glyph-bench` | Also `crates/glyph/src/app.rs` (theme colors, `jump-labels` applied on start and reload), `glyph-config/Cargo.toml` (`unicode-segmentation`, already a workspace dependency), `wrap.rs` (`Measure::width` crate-visible), UI snapshots of the palette (one more command), new bench target `labels` | Needed to wire the plan's items |

## Status

Done in 0.7.9 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Remote action and return (leap/flash remote) | Glyph's select-first model plus `C-o` covers it | A change when asked |
| Backdrop dimming | Cosmetic, needs a theme key | A change when asked |
| Labels on `f`/`t` hits | `f` is already one key | A change when asked |
| Empty-line targets | Rare | A change when asked |
| Labels across windows | Focus is per window | A change when asked |
