# Frame pacing and keyboard input on Locus

Written 2026-11-01.

## Frame pacing

### What is missing

`testing.md` plans a typing latency benchmark but no doc sets a target.
Without a number, the benchmark cannot pass or fail.

Proposal for targets (to confirm in the first rendering plan):

| Measure | Target |
|---|---|
| Key press to frame submitted (one char, 100 visible lines) | under 4 ms |
| Key press to photon at 60 Hz | under one refresh past submission (≤ 21 ms) |
| Idle CPU | zero wakeups without input or animation |

### Present modes on Wayland

`wgpu` on Vulkan offers `Fifo` (always), and `Mailbox` / `Immediate`
where the driver supports them.

- **Fifo:** frames wait for vblank. Since Mesa 24.3, Mesa's Wayland
  WSI implements FIFO with the `fifo-v1` and `commit-timing-v1`
  protocols (Phoronix, "Mesa 24.3 merges Vulkan FIFO support on
  Wayland"). Without them it waits on frame callbacks.
- **Mailbox:** no blocking; the newest frame wins. Lowest latency for
  an on-demand renderer.

Locus 0.5.22 has `wp_presentation` but not `fifo-v1` or
`commit-timing-v1` (checked in its source). smithay 0.7.0, which Locus
pins, has `wayland::fifo` and `wayland::commit_timing`.

Locus sends frame callbacks only to surfaces in the frame it drew
(`present.rs`). A Glyph window on a hidden workspace gets none. With
Fifo, a present while hidden can block until the window is shown
again. Older Mesa had exactly this stall for occluded windows (the
"frog-fifo-v1" discussion); whether current Mesa without `fifo-v1`
still stalls is not verified.

### Proposal

- Glyph: draw only on `RedrawRequested`, call
  `Window::pre_present_notify()` before presenting, so `winit` asks for
  a frame callback and does not deliver the next redraw before it
  arrives. Glyph then never presents to a hidden window and never
  blocks in `present`. Prefer `Mailbox` when the adapter offers it,
  `Fifo` otherwise.
- Locus: add `fifo-v1` and `commit-timing-v1` so every Mesa Vulkan
  client gets the conformant FIFO path, including Glyph if it uses
  `Fifo`. Planned as Locus change 038.

### To verify in a spike

- `winit` 0.30.13 (current stable; 0.31.0-beta.4 exists): does
  `request_redraw` on Wayland wait for the frame callback after
  `pre_present_notify`?
- Hide the window on another Locus workspace while it animates
  (cursor blink): no blocked UI thread, no wakeups.
- Measure key to submit with `wp_presentation` timestamps (`winit`
  does not expose them; measure from the Locus side or with
  `WAYLAND_DEBUG`).

Cursor blink is the one animation Glyph has by default. Proposal: blink
stops after a few seconds idle (like GTK), so an idle editor does not
redraw at all.

## Keyboard input

### How keys arrive

`winit` on Wayland uses `xkbcommon` with the keymap the compositor
sends. Each `KeyEvent` carries:

- `physical_key`: the scan code position (`KeyCode::KeyJ`), layout
  independent.
- `logical_key`: the key after the layout (`Key::Character("о")` on a
  Russian layout).
- `text`: what the key types, with dead keys and compose applied by
  xkb.
- `key_without_modifiers()` (platform extension): the logical key
  ignoring Shift / AltGr.

### The question for `keymap.toml`

Which of these does a binding name?

| Option | `j` on a Russian layout | Shifted symbols | Problem |
|---|---|---|---|
| Logical key | does not match (`о`) | `S-;` vs `:` ambiguity | Modal keys break when the layout switches |
| Physical key | matches | needs a US-layout table for names | `:` is a symbol on another position on non-US layouts |
| Logical, falling back to the layout's first (Latin) group | matches | natural | Needs xkb group 0 lookup; `winit` does not expose it directly |

Helix uses the terminal's text (logical). Kakoune and Vim users on
non-Latin layouts usually switch layouts or use langmap.

Proposal: bindings name logical keys (`"j"`, `":"`, `"C-w"`). In
normal and select mode, if the logical key has no binding and the
active layout is not group 0, look up the same physical key in group 0.
Insert mode uses `text` only. This needs the xkb keymap, which `winit`
does not expose, so it has to be confirmed in the plan, or physical keys
used for that fallback path through a fixed US table.

### Other points

- **Dead keys and compose without IME:** xkb applies them and `text`
  carries the result; no IME needed for `é` via compose. Check that
  `winit` delivers the composed `text` on Wayland.
- **Key repeat:** `winit` repeats from `wl_keyboard.repeat_info`. Locus
  sets that from its config.
- **Modifiers in bindings:** `C-`, `A-`, `S-` and `M-` (Super)? Locus
  binds Super globally, so Glyph should not bind it by default.
