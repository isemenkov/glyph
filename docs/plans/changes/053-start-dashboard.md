# Change 053 Implementation Plan — Start dashboard

When Glyph starts without a file and has no saved workspace to
restore, it shows a start dashboard instead of the sample: the Glyph
logo, the version, a short menu of actions with their keys, and the
recent projects of change [052](052-recent-projects.md). It is drawn by
Glyph's own UI as a layer over the panes, not faked as a read-only
buffer as Neovim's dashboard plugins do, so it never shows up in the
buffer picker, the tab bar, a split or a session. It lands as an
experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (compositor, components,
hit tests), [render.md](../../architecture/render.md) (scene, quad
pass, PNG tests), [editing-model.md](../../architecture/editing-model.md)
(key dispatch, pickers, the palette's `Run`),
[files.md](../../architecture/files.md#command-line) (start-up
choice), [config.md](../../architecture/config.md#experimental-features)
and change 052 (`RecentProjects`, `project_picker`,
`Request::OpenProject`).

## Scope recap

In scope:

- **Experiment `dashboard`** (`[experimental] dashboard = true`), off
  by default. Off, Glyph starts exactly as today.
- **When it shows:** at start, with the experiment on, when Glyph got
  no file and restored no workspace (none saved, `restore-session =
  false`, or every saved file failed to open). The view under it is an
  empty scratch, not the sample. `exp_dashboard` (no default key)
  shows it at any time over the current panes.
- **What it shows**, centred in the panes' area, cut from the bottom
  when the area is short:
  - the logo (the image below), at most 12 lines high and 30 % of the
    area; left out when fewer than 24 lines fit;
  - `Glyph <version>` (`CARGO_PKG_VERSION`, the workspace version);
  - the menu, one row each: dashboard key, label, the command's own
    binding from the live keymap (empty when unbound):
    - `f` Find file (`file_picker`)
    - `o` Recent projects (`project_picker`)
    - `p` Command palette (`command_palette`)
    - `n` New file (closes the dashboard on the empty scratch)
    - `q` Quit (`:quit`)
  - "Recent projects": up to 9 rows from change 052's list (existing
    roots, the current one left out), keys `1`–`9`, `~` for `$HOME`;
    the heading is left out when there are none.
- **Keys** (after an open picker, prompt or popup, before the keymap):
  - `j` / `k` / `down` / `up` / `tab` / `S-tab` move the selection
    (wrapping), `enter` runs it, a menu letter or digit runs its row,
    `esc` closes the dashboard.
  - Any other key goes to the keymap as if the dashboard were not
    there, so `:`, `space f` and every other binding work.
  - The dashboard closes when, after a key or a request, the panes
    would look different under it: the focused view, its document or
    that document's version changed, the layout changed, or the mode
    left normal. Pickers, prompts and the palette opening over it do
    not close it; the file they open does.
- **Mouse** (change 049): hover selects a row, a left click runs it, a
  click elsewhere on the dashboard does nothing.
- **Logo image:**
  - `glyph_logo.png` (1229 × 1280 RGBA) moves to
    `assets/glyph_logo.png` as the source; a 512 px high copy
    (`magick assets/glyph_logo.png -resize x512 -strip
    crates/glyph/assets/logo.png`, run once on the host, the command
    kept in `render.md`) is compiled in with `include_bytes!`.
  - The binary decodes it with `png` on a blocking worker when the
    dashboard is first shown; until it arrives the logo's space stays
    empty, so nothing moves when it lands. A decode error is logged
    and the dashboard shows without it.
  - `glyph-render` gets images: `Image` (width, height, straight-alpha
    sRGB RGBA8), `Renderer::add_image(gpu, &Image) -> ImageId`,
    `Renderer::remove_image`, and `Layer::images` (`ImageDraw { image,
    rect }`), drawn after `under` and before `text`.
  - `ImagePass`: one texture per image, premultiplied linear
    `Rgba16Float` with a CPU-built mip chain (box filter in linear
    light) for an sRGB target, premultiplied sRGB `Rgba8Unorm` for
    another; linear filtering with linear mipmaps; drawn at the rect
    snapped to physical pixels like quads.
  - The texture is removed once the dashboard closes and is decoded
    again if `exp_dashboard` opens it later.
- **Docs:** `ui.md` (dashboard component, its hit target), `render.md`
  (images, the logo asset and its command), `editing-model.md`
  (dashboard state, key order, the closing rule),
  `files.md` (start-up choice), `config.md` (experiment row),
  `workspace.md` (`png` as a runtime dependency of `glyph`),
  `scope.md` (start dashboard under Could), `testing.md`,
  `CHANGELOG.md`.

Out of scope:

- Choosing menu items or the logo in `config.toml`; a config-file item
  (no command opens the config yet).
- Recent files on the dashboard.
- A dashboard per split or tab.
- Animated or themed logos; a light-theme variant of the logo.

## Sources of truth

- Neovim `alpha-nvim`, `dashboard-nvim`, `snacks.nvim` dashboard:
  what users expect (logo, menu with keys, recent list); their fake
  buffer is what this plan avoids. Behaviour only, no code copied.
- `wgpu` 30 texture, sampler and mip-level APIs; the existing
  `quad.rs` / `quad.wgsl` for pipeline layout and snapping.
- `png` 0.18.1 (already in `[workspace.dependencies]`, used by the PNG
  tests).
- `crates/glyph-editor/src/editor.rs` (`dispatch_key`, its before /
  after check, `open_picker`), `picker.rs` (`Run`),
  `crates/glyph-ui/src/component.rs`, `compositor.rs`, `hit.rs`,
  `picker.rs`, `crates/glyph-render/src/scene.rs`, `renderer.rs`,
  `quad.rs`, `crates/glyph/src/app.rs` (`start_editor`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | `dashboard`, off by default. Kept if, after daily use, it is the start screen the maintainer wants and the pass-through keys never surprise; then promoted with a real `startup` key | It changes what a default start shows; the process puts trial features behind a gate |
| Buffer or layer | Editor state plus a UI component drawn over the panes | A fake buffer leaks into buffers, tabs, splits, sessions and the cursor; Neovim plugins spend most of their code hiding that |
| When shown | No file, no workspace restored | `glyph` in a project resumes its session as today; the dashboard is for starts that have nothing to resume, mostly from a launcher |
| Menu | Fixed list of existing commands plus New file and Quit, keys from the live keymap | Every row is something the editor can already do; showing the real binding teaches it and follows rebinding. Config of the list waits for the experiment to settle |
| Unknown keys | Passed to the keymap; the dashboard closes when the panes would change | `:` and `space f` work from the first key; the close rule needs no list of "safe" commands and reuses `dispatch_key`'s before / after check |
| Logo | The maintainer's PNG, compiled in, 512 px high copy | Chosen by the maintainer; 512 px covers 12 lines at scale 2 on a 4K screen; a smaller file decodes in a few ms |
| Decoder | `png`, already a workspace dependency, becomes a normal dependency of `glyph` | No new crate; the binary owns the asset, `glyph-render` takes plain RGBA and stays format-free |
| Image colour | Premultiplied linear `Rgba16Float` with mips on sRGB targets | Filtering straight alpha leaves dark fringes; filtering sRGB-encoded 8-bit values is wrong in light and bands in darks. The texture is about 2.7 MiB with mips and lives only while the dashboard shows |
| Version text | `env!("CARGO_PKG_VERSION")` in `glyph-ui` | Every crate inherits the workspace version, so no plumbing |
| Version | 0.3.6, patch, untagged | Adding an experiment is a patch. If 051 or 052 land in another order, the next free patch |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.3.6 |
| `assets/glyph_logo.png` | Moved from the repository root (source art) |
| `crates/glyph/assets/logo.png` | New: 512 px high copy |
| `crates/glyph/Cargo.toml` | `png` |
| `crates/glyph-config/src/experimental.rs` | `"dashboard"` in `EXPERIMENTS` |
| `crates/glyph-editor/src/dashboard.rs` | New: `Dashboard` (rows, selection, `key` → move / run / close / pass), `Row` with `Run` or project or new file; unit tests |
| `crates/glyph-editor/src/editor.rs` | `dashboard` field, `show_dashboard`, key slot in `dispatch_key`, the closing check after keys and landed requests, `exp_dashboard` |
| `crates/glyph-editor/src/commands.rs` | `exp_dashboard` |
| `crates/glyph-editor/src/lib.rs` | `mod dashboard`, public types |
| `crates/glyph-render/src/image.rs` | New: `Image`, `ImageId`, mip chain, `f16` packing, `ImagePass`; unit tests |
| `crates/glyph-render/src/image.wgsl` | New: textured quad shader |
| `crates/glyph-render/src/scene.rs` | `ImageDraw`, `Layer::images` |
| `crates/glyph-render/src/renderer.rs` | `add_image`, `remove_image`, image draws in layer order |
| `crates/glyph-render/src/lib.rs` | Exports |
| `crates/glyph-render/tests/png.rs`, `tests/png/` | Image reference scenes |
| `crates/glyph-ui/src/dashboard.rs` | New: `DashboardBox` component (layout, rows, hover, logo draw) |
| `crates/glyph-ui/src/component.rs` | `Frame::logo: Option<ImageId>` |
| `crates/glyph-ui/src/compositor.rs` | `set_logo` |
| `crates/glyph-ui/src/hit.rs` | `Hit::Dashboard { row: Option<usize> }` |
| `crates/glyph-ui/tests/scene.rs`, `hit.rs`, `snapshots/` | Dashboard scenes and hits |
| `crates/glyph/src/logo.rs` | New: decode on a worker, upload, drop on close |
| `crates/glyph/src/app.rs` | Start-up choice, `DashboardBox` pushed after `Panes`, mouse routing, logo lifetime |
| Docs | As in the scope; `CHANGELOG.md`, `docs/roadmap.md`, this plan |

## Phase A — Images in the renderer

`Image`, mip chain, `f16` packing, `ImagePass`, `Layer::images`,
`add_image` / `remove_image`. Unit tests and PNG reference tests on
lavapipe.

## Phase B — Dashboard state

`Dashboard` rows built from the menu, the keymap's bindings and
`RecentProjects`; keys; the slot in `dispatch_key`; the closing check;
`show_dashboard`, `exp_dashboard`, the experiment entry.

## Phase C — Dashboard component

`DashboardBox` layout (logo, version, menu, projects, cut to fit),
selection colours from the theme's picker colours, hover and click hit
tests, `Frame::logo`. Insta snapshots.

## Phase D — Wiring

Asset moved and scaled, `png` dependency, `logo.rs`, start-up choice in
`start_editor`, mouse routing, the logo texture's lifetime.

## Phase E — Docs and release

Architecture files, scope, experiment row, changelog, version, roadmap
row, plan status.

## Tests

- `image` unit: mip chain sizes down to 1 × 1 for odd sizes; a fully
  transparent texel stays zero at every level; a half-covered white
  2 × 2 averages to premultiplied 0.5 in linear light; `f16` packing of
  0, 1, 0.5, the smallest normal and a subnormal against known bits.
- PNG references (lavapipe): an opaque checker image at 1:1; the same
  scaled by 0.5 (mip filtering); a transparent-edged image over a
  coloured quad (no dark fringe: edge texels within tolerance of the
  expected blend); an image between a layer's `under` quad and its
  text.
- `dashboard` unit: rows from a menu and three projects; `j` / `k` /
  `tab` wrap; a letter and a digit run their rows; `enter` runs the
  selected one; `esc` closes; another key passes; a menu row whose
  command is unbound shows an empty binding.
- Editor tests (`tests/`): the dashboard shown at a start without a
  file and workspace when the experiment is on, not shown when off or
  with a file; `:` opens the prompt with the dashboard still up;
  `space f` then a chosen file closes it; `i` (insert) closes it; `n`
  leaves the empty scratch focused; a project row gives
  `Request::OpenProject`; `exp_dashboard` over open splits and `esc`
  back with the layout unchanged; every restored file failing shows the
  dashboard instead of the sample.
- UI snapshots: a full window with logo, menu and projects; a short
  window (no logo, projects cut); no projects (no heading); a narrow
  window cutting long paths with `…`.
- Hit tests: hover on a menu row and a project row, a miss between
  rows, picker over the dashboard taking the hit.
- Binary: `logo.png` decodes to 512 px high RGBA (asset test); a
  broken asset logs and leaves `Frame::logo` empty.

## Definition of done

- Dashboard behaves as in the scope with the experiment on, Glyph
  starts as before with it off; tests above pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- Docs listed in the scope describe it; experiment row in
  `config.md`.
- Version `0.3.6` in `Cargo.toml`; `## [0.3.6] - <date> (untagged)` on
  top of `CHANGELOG.md` with an **Added** entry starting
  **Experimental:** (start dashboard with logo, version, menu and
  recent projects; `exp_dashboard`).
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- `f16` packing: use `f16` from `std` if stable on the pinned 1.99
  toolchain, else a small bit conversion with the tests above. If
  `Rgba16Float` filtering is missing on an adapter (it is a core
  filterable format in `wgpu`, so it should not be), fall back to
  `Rgba8UnormSrgb` with straight alpha and note the fringe.
- The closing rule may close on commands that only look like changes
  (a mode flash, a no-op edit bumping the version). Watch daily use;
  that is what the experiment decides.
- Pass-through keys under a hidden scratch: a motion (`w`) moves the
  hidden cursor without closing. Harmless (empty scratch), but if it
  confuses, swallow motions instead.
- The logo's colours are fixed and the theme is dark; on a light theme
  it may look wrong. Out of scope; note in `ui.md`.
- `include_bytes!` of the asset grows the binary by the PNG's size;
  keep the 512 px copy under 200 KiB (`-strip`, default compression).
- ImageMagick may not be on the host; if not, ask the maintainer
  before making the copy another way.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version 0.3.6 | 0.3.5 | The next free patch: 052 took 0.3.4 and 051 has not landed, as the version decision allows |
| `Row` in `dashboard.rs` | `DashboardRow`, `DashboardAction`, `Dashboard`; the editor's dashboard methods in `dashboard.rs` as an `impl Editor` | `glyph_editor::Row` is the picker's row; keeping the methods beside the state keeps `editor.rs` to the key slot and the field |
| Restore fallback not in the files table | `Fresh { Text(Rope), Dashboard }` for `restore_session` (`session.rs`); `restore_failed` shows the dashboard after the last answer | The editor needs to know, when every file failed, whether to show the sample or the dashboard |
| `ImageId` an opaque id | Carries the image's size (`ImageId::size`) | The UI keeps the logo's aspect without asking the renderer |
| Decode error: "the dashboard shows without it" | Without the image, its space kept empty | The space is kept while decoding so nothing moves; the asset test makes a failure all but impossible |
| Quit row's binding from the keymap | `:q`, the `:` command's shortest name | `:quit` is a `:` command with no key; its name is how it is run |
| New file "closes the dashboard on the empty scratch" | Over a file (`exp_dashboard`) it shows a new empty scratch | The label says New file; at start it is the empty scratch as planned |
| — | `glyph-ui` dev-dependency on `wgpu` (workspace version) | The logo snapshot needs a real `ImageId`, made by a renderer on lavapipe |
| — | `Compositor::logo()`; `Editor::close_dashboard`, `settle_dashboard`, `hover_dashboard`, `click_dashboard` public | The binary settles after landed results and routes the pointer |
| `assets/glyph_logo.png`, the maintainer's dark-letter art | `assets/glyph_logo_on_dark.png` (light letters, added by the maintainer) compiled in; the original kept as `assets/glyph_logo_on_light.png` | The dark letters barely showed on the dark theme; the maintainer chose to keep both and compile in the one for the current theme |
| — | Tests that took every built-in command as non-experimental (keymap coverage, palette rows, the cursor-model proptest) leave `exp_` commands out | `exp_dashboard` is the first experimental built-in |

## Status

Planned 2026-11-07. Implemented 2026-11-07 as 0.3.5 (untagged).
The logo's contrast was settled with a light-letter variant (see
Deviations). Open: Quit runs `:quit`, which over splits closes one view
(raised with the maintainer).

| Deferred | Why | Where it would go |
|---|---|---|
| Menu and logo in `config.toml` | Wait for the experiment to settle | Promotion change |
| Config-file menu item | No command opens the config yet | After such a command exists |
| Recent files on the dashboard | Not asked for; 052 keeps projects only | Follow-up |
| Light-theme logo | One theme today | With theme work (S34) |
