# Clipboard on Locus without unsafe code

Written 2026-11-01. Question: how does Glyph read and write the
clipboard and the primary selection under Locus while the workspace
keeps `unsafe_code = "deny"`?

## The conflict

`render.md` names `smithay-clipboard` as the candidate. Its constructor
is `pub unsafe fn new(display: *mut c_void) -> Clipboard` (0.7.3): the
caller promises the pointer is a live `wl_display` for the clipboard's
whole lifetime. The pointer comes from `winit`'s `raw-window-handle`
display handle. Getting the handle is safe; passing it on is not.
`unsafe_code = "deny"` in `[workspace.lints.rust]` rejects that call.
The crate also runs its own thread with its own event queue.

## What Locus offers

Checked in `locus-compositor` 0.5.22 source
(`handlers/selection.rs`, `state.rs`):

| Protocol | In Locus | Notes |
|---|---|---|
| `wl_data_device` | yes | Clipboard for focused clients; needs an input serial from the same connection |
| `zwp_primary_selection_v1` | yes | Same rule |
| `ext_data_control_v1` | yes | Open to every client, no security context |
| `zwlr_data_control_v1` | yes | Same; v2 has primary selection |

`compositor.md` in Locus says the data-control globals are open to
every client.

## Options

| Option | Safe | Works on Locus | Cost |
|---|---|---|---|
| A. `smithay-clipboard` with a local `#[allow(unsafe_code)]` | no, one call | yes | One audited `unsafe` block in the binary; a second Wayland event queue on its own thread |
| B. `wl-clipboard-rs` over `ext-data-control` | yes (100% safe code in the crate itself) | yes | Own Wayland connection; meant for tools without windows; last crates.io release 0.8.1 (March 2024), a fork (`hyprshell-wl-clipboard-rs`) is newer |
| C. Own client on `smithay-client-toolkit` with its own connection and `wl_data_device` | yes | **no** | A second connection has no surface and no keyboard focus, so it never gets the serial `set_selection` needs |
| D. Own small client on `wayland-client` + `wayland-protocols` (`ext-data-control`) | yes | yes | A few hundred lines owned by Glyph; same protocol as B without the extra crate |

Option C rules out "safe and through the window's own connection":
`winit` does not hand out its `wayland-client` `Connection` as a safe
object, so only data-control on a separate connection is both safe and
possible.

## Trade-offs of data-control

- It is meant for clipboard managers: it sets and reads the selection
  without focus. For an editor that only copies on a keypress the
  difference is not visible to the user.
- Not portable to compositors that gate data-control (some restrict it
  to privileged clients). Glyph targets Locus only, so this is
  accepted, but it breaks the risk row "reproduce under a second
  compositor": `weston` has no data-control, so the clipboard cannot be
  compared there.
- If Locus later adds a security context and limits data-control, Glyph
  needs Locus to allow it. Worth a line in Locus `compositor.md` when
  that change comes.

## Proposal

Option D, or B if its maintenance looks acceptable when the plan is
written. Keep `unsafe_code = "deny"` without exceptions. Paste runs on
a worker (reading the pipe can block on a slow source client), the
result comes back as a message.

If option A is chosen instead, the rule needs an explicit exception:
`#[expect(unsafe_code, reason = ...)]` on one function in `glyph`,
recorded in `workspace.md`.

## To verify in the plan

- `wayland-protocols` exposes `ext-data-control-v1` in the version the
  workspace would pin.
- Copy of large selections (MBs): the source side must serve the pipe
  from a worker, not the UI thread.
- MIME types: offer `text/plain;charset=utf-8`, `UTF8_STRING`,
  `text/plain`; accept the same on paste.
