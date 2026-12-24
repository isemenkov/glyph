# Change 016 Implementation Plan — Keyboard input

Step S11 of the [implementation plan](../../implementation-plan.md#window-rendering-input):
key events drive the editor through the keymap. The binary turns each
`winit` key event into a `glyph_config::Key` (plus a US-layout fallback
key for non-Latin layouts and the typed text); `glyph-editor` takes it,
collects a count prefix and pending key sequences, looks them up in the
`Keymap` that change 010 resolves and runs the bound command, or sends
unbound text to `insert_text` in insert mode. The status bar shows the
pending count and keys. The binary uses the keymap `main` already loads
instead of change 015's stand-in keys, and wires the `winit` IME events
(allowed in insert mode, commit typed, cursor area every frame).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#keymap),
[config.md](../../architecture/config.md#key-notation),
[ui.md](../../architecture/ui.md),
[render.md](../../architecture/render.md#locus-protocols),
[testing.md](../../architecture/testing.md), and changes
[008](008-phase-1-commands.md) (commands, typing),
[010](010-config-and-keymap.md) (keymap, key notation) and
[015](015-compositor-pane-status-bar.md) (status bar, stand-in keys).

## Scope recap

In scope:

- `glyph-editor`: new `input` module. `KeyPress { key, fallback, text }`;
  `Editor` holds the `Keymap` (`Editor::set_keymap`) and the pending
  input (count and keys); `Editor::key(&KeyPress, now)` runs the
  dispatch below; `Editor::pending()` for the status bar.
- Dispatch rules:
  - Normal mode, no keys pending: an unmodified digit starts or extends
    the count (`0` only extends it); the count saturates at 100 000.
  - Otherwise the key joins the pending keys and is looked up:
    `Command` runs it with the count and clears the pending input;
    `Prefix` waits for the next key; `None` retries with the fallback
    key (when there is one and the key is not typed as text, below),
    and if that is `None` too, drops the key and clears the pending
    input.
  - Insert mode, no keys pending, the key unbound, no `C-` / `A-`: the
    text goes to `insert_text` (printable text only, as change 015's
    `typed`).
  - A mode change, a focus change or `set_keymap` clears the pending
    input.
- `Keymap::resolve` rejects a normal-mode binding whose first key is an
  unmodified digit (`keymap.toml:3: 5 is the count prefix in normal
  mode`); digits later in a sequence stay bindable.
- Default keymap: arrows in normal and insert mode
  (`move_char_left` / `move_char_right` / `move_line_up` /
  `move_line_down`), `home` / `end` in insert mode.
- `glyph` binary, new `keys` module: `winit` key event parts
  (`logical_key`, `physical_key`, `text`, modifier state) →
  `KeyPress`. Characters by the logical key with Shift folded into the
  character, named keys with `S-` kept, `space` as `Char(' ')`; Super
  held → the event is ignored; dead keys and unmapped named keys →
  nothing; the fallback is the US-QWERTY character of the physical key
  when the logical character is not ASCII.
- `glyph` binary: `main` passes its editor and keymap to `app::run`
  (today the app builds a second editor and the loaded keymap is only
  logged); `ModifiersChanged` tracked; key presses and repeats go
  through `Editor::key`; command errors logged at `warn` as now.
  `stand_in_command` and `typed` go.
- IME: `set_ime_allowed` true in insert mode only; `Ime::Commit` →
  `insert_text`; `set_ime_cursor_area` from the primary cursor's
  rectangle after each frame. Preedit is ignored.
- `glyph-ui`: `Component::caret` (default `None`; `EditorPane` gives
  its primary cursor's rectangle), `Compositor::caret()` after
  `frame`; `StatusBar` shows the pending count and keys
  (`2`, `g`, `3 g`) left of the position.

Out of scope:

- `Component::handle_event` and focus routing (see Decisions; S14).
- A pending-sequence timeout (see Decisions).
- IME preedit drawing (later step, with Locus `input.input_method`).
- Status bar messages, config problems in the status bar (S14).
- Mouse input (S31), clipboard (S15), select mode (S17).
- xkb group 0 lookup for the fallback (see Decisions).
- Super, Hyper, Meta in key notation.

## Sources of truth

- [editing-model.md](../../architecture/editing-model.md#keymap)
  (`Keymap::lookup`, what S11 adds), [config.md](../../architecture/config.md#key-notation)
  (logical keys, Shift folding, `S-` with named keys only),
  [render.md](../../architecture/render.md) (IME row, frame pacing).
- [research: frame pacing and keyboard input](../../research/Frame%20pacing%20and%20keyboard%20input%20on%20Locus.md#keyboard-input)
  (logical vs physical options, Super, dead keys) — unverified input.
- `winit` 0.30.13 source: `event::KeyEvent`, `keyboard::{Key,
  NamedKey, KeyCode, ModifiersState}`, `WindowEvent::{ModifiersChanged,
  Ime}`, `Window::{set_ime_allowed, set_ime_cursor_area}`, Wayland
  `seat/keyboard` (what `logical_key` and `text` carry with Ctrl).
- Existing code: `glyph_editor::keymap`, `editor` (`run`,
  `insert_text`, seal rules), `glyph_config::key`, the binary's `app.rs`
  stand-ins, `main.rs` (`config_files::load`).
- Helix `helix-term/src/ui/editor.rs` (count, pending keys, dropped
  unknown key), read for comparison only.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where dispatch lives | `glyph_editor::input`, state in `Editor` next to the `Keymap` | Pure and testable without a window (text + keys → text + selections); the status bar reads the pending input from the `Editor` as it reads everything else; `glyph-editor` already owns `Keymap` and `run` |
| `Component::handle_event` | Not added; the binary sends keys to `Editor::key` | ui.md says it comes with S11, but the pane is the only component and has no input of its own, so the trait method would only forward. The minibuffer (S14) is the first component with its own input and decides the shape. ui.md is updated |
| Pending-sequence timeout | None; pending keys wait for the next key, shown in the status bar; an unbound key cancels | editing-model.md says S11 adds one, but the keymap forbids a binding that is a prefix of another (change 010), so a timeout disambiguates nothing; Helix has none. A key that ends a sequence without a binding is dropped, as in Helix (`g` `esc` cancels). editing-model.md is updated |
| Count | Unmodified digits in normal mode with no keys pending; `0` only after another digit; saturates at 100 000; digits as the first key of a normal-mode binding rejected by `resolve` | editing-model.md already reserves `0` for the count; commands loop `count` times, so an unbounded count could stall the UI thread; rejecting the binding says why instead of a silently dead key |
| Non-Latin layouts | Fixed US-QWERTY table on `physical_key` (letters, digits, punctuation, Shift variants), used only when the logical character is not ASCII, the lookup found nothing and the key is not typed as text (normal mode, or `C-` / `A-` in insert mode) | `winit` does not expose the xkb keymap, so group 0 lookup needs `xkbcommon` directly (an `unsafe` `dlopen` API or a new crate). The table needs neither; Latin layouts (Dvorak, French) never reach it because their characters are bound or ASCII. Russian `о` finds `j`, `C-ч` finds `C-x` |
| Shift | Folded into characters (`A`, `:`), kept as `S-` on named keys | config.md notation: one key, one spelling |
| Super | Events with Super held are ignored | Locus binds Super globally (research); the notation has no Super |
| Text in insert mode | `KeyEvent::text` when the key is unbound and has no `C-` / `A-`, printable only; dead keys type nothing until xkb composes | As change 015's `typed`; compose results come in `text` (research) |
| Key repeat | Repeats handled like presses | Locus sets the rate; holding `j` must move |
| IME | Allowed in insert mode only; commit → `insert_text`; cursor area each frame from `Compositor::caret()`; preedit ignored | render.md: S11 wires the `winit` IME events; allowing it in normal mode would route command keys through the input method |
| Caret rectangle | `Component::caret` with default `None`; `Compositor` keeps the last frame's | `render` takes `&self` and cursor x exists only after shaping; one optional method keeps `glyph-ui` read-only |
| Config problems in the status bar | Deferred to S14 | config.md says "from S10 / S11", but showing them needs a message area that the minibuffer brings; until then they stay in the log. config.md is updated |
| Arrows | Bound in normal and insert mode, `home` / `end` in insert | editing-model.md: insert-mode arrows come with S11. A cursor move between insert edits splits the undo step already (core.md grouping) |
| One editor | `main` builds the editor and keymap once and hands both to `app::run` | Today the app builds a second `Editor` and the loaded keymap is unused |
| Dependencies | None new | Everything is std, `winit` and existing crates |
| Mutation testing | Diff run of this change (`git diff master > mutants.diff`), after approval | New module in a pure crate (`glyph-editor::input`) |
| Version | Patch, 0.1.13 → 0.1.14, untagged | New backwards-compatible feature before 1.0; the default keymap only gains bindings; stand-in keys were not user config |

## Files created / modified

Created:

- `crates/glyph-editor/src/input.rs`, `crates/glyph-editor/tests/keys.rs`
- `crates/glyph/src/keys.rs`
- `crates/glyph-ui/tests/snapshots/*.snap` (pending keys)
- `docs/plans/changes/016-keyboard-input.md` (this file)

Modified:

- `Cargo.toml` (version 0.1.14)
- `crates/glyph-editor/src/editor.rs`, `keymap.rs`, `lib.rs`
- `crates/glyph-config/src/default_keymap.toml`
- `crates/glyph-ui/src/component.rs`, `compositor.rs`, `pane.rs`,
  `status_bar.rs`, `crates/glyph-ui/tests/scene.rs`
- `crates/glyph/src/app.rs`, `main.rs`
- `docs/architecture/editing-model.md`, `config.md`, `ui.md`,
  `render.md`, `testing.md`; `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Dispatch in `glyph-editor`

1. `KeyPress { key: Key, fallback: Option<Key>, text: Option<String> }`,
   `Pending { count: Option<NonZeroUsize>, keys: Vec<Key> }`.
2. `Editor::set_keymap`, `Editor::keymap`, `Editor::pending`,
   `Editor::key(&KeyPress, now) -> Result<(), EditorError>`; pending
   cleared in `set_mode` (on change), `focus`, `close_view` of the
   focused view and `set_keymap`.
3. `Keymap::resolve` digit check.
4. Tests (`tests/keys.rs`, text + selections + keys → text +
   selections, keys written in key notation): `j`, `3j`, `10j`
   (`0` extends), `0` alone dropped, count saturation, `g h`, `g x`
   dropped with the pending input cleared, `g esc` cancels without a
   mode change, `i` + typed text + `esc` one undo step, `C-x` in insert
   not typed, unbound text in normal mode ignored, fallback `о` → `j`
   in normal mode, fallback not used in insert mode for plain text but
   used for `C-ч`, mode change clears pending, digit binding rejected,
   arrows in insert mode split the undo step. `proptest`: random key
   sequences from a small alphabet never panic, the pending keys are
   always a bound prefix, and the count stays ≤ 100 000.

## Phase B — Default keymap

1. Arrows in `[normal]` and `[insert]`, `home` / `end` in `[insert]`.
2. Existing test (defaults resolve, every command bound) passes.

## Phase C — `glyph-ui`

1. `Component::caret`, `EditorPane::caret` (primary cursor rectangle,
   `None` while not visible in the pane), `Compositor::caret()`.
2. `StatusBar` pending segment.
3. Snapshots: count `2`, keys `g`, both `3 g`; caret rectangle unit
   tests (block, bar, end cursor, cursor off the pane).

## Phase D — Binary

1. `keys::press(logical, physical, text, mods) -> Option<KeyPress>`
   and the US table; unit tests: letters, Shift folding (`A`, `:`),
   `S-tab`, `space`, `C-a` with control text, Super ignored, dead key,
   Russian `о` with physical `KeyJ`, `ж` → `;`, Shift + `ж` → `:`,
   unmapped named key.
2. `main` → `app::run(started, forced, &config, editor, keymap)`;
   `sample_editor` takes the editor.
3. `ModifiersChanged`, `KeyboardInput` → `Editor::key`; IME allowed on
   mode change, `Ime::Commit`, cursor area after `frame`.
4. Check by hand with `make run` on Locus (maintainer's approval):
   default bindings, `3j`, `g h`, typing, `C-` keys not typed, arrows
   in insert mode, a user `keymap.toml` binding, a Russian layout in
   normal mode, key repeat, status bar pending segment. IME commit only
   if the maintainer turns on Locus `input.input_method` with an input
   method running; otherwise recorded as not checked.

## Phase E — Docs, version

1. editing-model.md (dispatch rules, count, no timeout, arrows),
   config.md (non-Latin fallback, Super, status bar messages to S14),
   ui.md (no `handle_event` yet, `caret`, status bar pending segment),
   render.md (IME wired, stand-in keys gone), testing.md (rows for
   `glyph-editor` key tests, `glyph` key mapping).
2. Version 0.1.14, `CHANGELOG.md`, roadmap row, plan status.

## Tests

- `glyph-editor`: Phase A cases and property test; `resolve` digit
  rejection.
- `glyph-config`: default keymap still parses (existing).
- `glyph-ui`: pending-segment snapshots, caret unit tests.
- `glyph`: key mapping unit tests; event wiring by hand (Phase D.4).
- `make ci` green. `df -h /` showed 11 GiB free when this plan was
  written: under ~10 GiB at run time, clear the incremental cache
  first.
- Diff mutation run of this change after approval; missed mutants get
  a test in this change.

## Definition of done

- Keys from the window run commands through the keymap with counts and
  sequences; unbound text types in insert mode; a user `keymap.toml`
  takes effect.
- Non-Latin layouts reach normal-mode bindings through the US table.
- IME events wired (commit typed, cursor area set), insert mode only.
- Status bar shows the pending count and keys.
- editing-model.md, config.md, ui.md, render.md, testing.md updated.
- Workspace version 0.1.14; `CHANGELOG.md` has `## [0.1.14] -
  YYYY-MM-DD (untagged)` with Added (keyboard input through the
  keymap, count prefix, key sequences, pending keys in the status bar,
  arrows in insert mode, non-Latin layout fallback, IME commit) and
  Changed (a normal-mode binding starting with a digit is rejected).
- Roadmap row and this plan's status filled; incremental cache cleared.

## Open risks to watch during implementation

- What `winit` 0.30.13 on Wayland puts in `logical_key` with Ctrl held
  (expected the unmodified keysym, `a`) and in `text` (expected a
  control character or `None`); the key mapping depends on it. Check in
  the source before Phase D, confirm on Locus.
- `ISO_Left_Tab` for `S-tab`: may arrive as a different logical key;
  map it if so.
- IME on Wayland: with an input method active, key events may not
  arrive at all while IME is allowed; allowing it in insert mode only
  keeps normal mode safe, but insert-mode `esc` must still reach us.
  Not testable without Locus `input.input_method` on.
- A count of 100 000 on `move_char_right` loops per grapheme on the UI
  thread; measure in the binary once, cap lower if it misses a frame.
- Proptest over key sequences needs a keymap with prefixes; build it
  from the default keymap to stay realistic.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files list: no manifest change in `glyph-ui` | `glyph-config` added to `glyph-ui` `[dev-dependencies]` (existing workspace dependency) | The scene tests write keys in key notation, which `glyph-config` parses |
| Caret rectangle unit tests | In `crates/glyph-ui/tests/scene.rs` through `Case::caret`, rectangles compared as the dump prints them | The cases need the shaped frame `Case` already builds; printing at 0.01 px avoids float equality |
| `Rows::block` / `bar` push quads | They return the rectangle; `component::clipped` cuts it, `push_clipped` uses it | `render` and `caret` share the rectangle |
| Cursor area each frame | Set after a frame only when the rectangle moved, reset when the IME is turned on | Avoids one Wayland request per frame for the same place |
| Files list | Also `crates/glyph/src/sample.rs` (test looks for `fn sample_editor(`), `crates/glyph-editor/tests/keymap.rs` (binding count 19 → 29, digit test) | `sample_editor` takes the editor now; the default keymap gained 10 bindings |
| Diff mutation run after approval | Not run in this session | The maintainer asked to skip mutation testing in this session |

## Status

Planned 2026-11-03. Implemented 2026-11-03, `make ci` green (407
tests). Phase D.4, the check by hand with `make run` on Locus, passed
2026-11-03; the input method commit and the time of a 100 000 count
on `move_char_right` were not reported separately. Pending: the diff
mutation run.

| Deferred | Why | Where it would go |
|---|---|---|
| `Component::handle_event`, focus routing | No component has its own input yet | S14 |
| Pending-sequence timeout | No prefix conflicts exist to disambiguate | When a binding needs one |
| IME preedit | Needs drawing inline text and Locus `input.input_method` on | Later step |
| Config problems in the status bar | Needs a message area | S14 |
| xkb group 0 fallback | `winit` does not expose the keymap | If the US table proves wrong for a layout |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
