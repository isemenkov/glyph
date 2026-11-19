# Change 160 Implementation Plan — File type icons

The explorer marks a directory with a text `▸` and a file with nothing,
even with `icons = true`, and the pickers whose rows are files show the
path alone. The maintainer asked for better explorer icons from the Nerd
Font, and for the same icons in the pickers that list files: an icon per
file type (Rust, TOML, Markdown, git, Docker, …) in its language's color,
and a folder icon for directories.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#icons) (icons),
[ui.md](../../architecture/ui.md#picker) (picker and explorer rows),
[render.md](../../architecture/render.md#fonts) (the bundled icon face),
[config.md](../../architecture/config.md) (`icons`, theme keys),
[editing-model.md](../../architecture/editing-model.md#explorer).

## Scope recap

In scope:

- A bundled icon face that also holds the Seti-UI block (U+E5FA–U+E6B7)
  and the Devicons block (U+E700–U+E8EF) of Symbols Nerd Font Mono
  3.5.1, next to the codicon block it holds today.
- `FileIcon`: one icon per file type, picked from a file's exact name
  first (`Cargo.toml`, `Makefile`, `Dockerfile`, `.gitignore`,
  `LICENSE`, …), then its extension, else a generic file icon; a
  directory takes the folder icon.
- Explorer rows: the first cell is the entry's icon in its color with
  `icons = true`; with `icons = false` it stays `▸` for a directory and
  blank for a file, as today. The deep search's rows get the same cell.
- A one-cell icon column before the path in the pickers whose rows are
  files: Files, Buffers, Grep, Refs and Locations, Git status, Jumps,
  Marks. With `icons = false` they look as today (no column shown).
- Theme keys for the icon colors, one per color group (table below),
  with defaults in every bundled theme.

Out of scope:

- Icons in the tab bar, the status bar, the dashboard's recent files and
  the dock panels (references, diagnostics): a later change can use
  `FileIcon` there.
- An open-folder icon: the explorer lists one directory at a time, so a
  directory row is never open.
- Special folder icons (`.git`, `src`, `node_modules`).
- A user-defined name or extension to icon table in `config.toml`.
- Icons in the Symbols, Commands, Code actions, Remotes, Line and
  Prefixes pickers (their rows are not files; Symbols already show kind
  icons).

## Sources of truth

- `docker/icons-subset.sh`, `crates/glyph-render/fonts/` and
  [render.md](../../architecture/render.md#fonts): the pinned archive,
  hashes and the cut.
- Nerd Fonts 3.5.1 `glyphnames.json`: every codepoint of the icon table,
  checked in Phase A by name (`seti-*`, `dev-*`, `cod-*`).
- `nvim-web-devicons` (MIT) as a reference for which file names and
  extensions map to which icon and color; Glyph's table is its own,
  smaller one.
- Seti-UI (`jesseweed/seti-ui`, MIT) and Devicons
  (`vorillaz/devicons`, MIT) license files, pinned by commit and
  SHA-256 in the script like `Codicons-LICENSE`.
- `crates/glyph-ui/src/icons.rs` (`Icon`, `show`, `glyph`),
  `cell_text` in `crates/glyph-ui/src/picker.rs`, `CellStyle` in
  `crates/glyph-editor/src/picker/item.rs`: how a cell turns into an
  icon.
- `crates/glyph-editor/src/explorer.rs` (`EXPLORER_COLUMNS`,
  `entry_items`, `explorer_files`), `pickers.rs` (Files, Buffers, Jumps,
  Marks), `grep.rs`, `navigate.rs`, `git_status.rs`: the rows that gain
  the icon.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, under the existing `icons` key | Maintainer's choice; every other UI mark already follows `icons` |
| Icon set | Seti-UI and Devicons blocks added to the bundled face; folder and generic file from codicons (`cod-folder`, `cod-file`) | Maintainer's choice; Seti and Devicons are the file-type sets nvim-tree, yazi and lf use, codicons have only a handful of generic file kinds |
| Font file | One face, `SymbolsNerdFontMono-Icons.ttf` (renamed from `-Codicons`), cut to the three blocks | One family and one `IconFallback` entry as today; the name says what it holds now |
| Size | About 100–150 KB more in the binary (measured in Phase A, recorded in render.md) | Whole blocks, so later changes pick icons without a new cut, as the codicon cut does |
| Icon scaling | The `ICONS` block range in `TextSystem` widens to the three blocks, so each new icon is scaled to one cell like the codicons | The face's glyphs are 1 em; without it a Seti icon would be 1.67 cells |
| Where the type is decided | `FileIcon` in `glyph-editor` (`FileIcon::for_name(name, is_dir)`), with `CellStyle::File(FileIcon)`; `glyph-ui` maps it to a char and a theme color | Same split as `GitMark`: the editor builds cells, the UI draws them; the explorer and every picker share one table |
| Lookup order | Exact name (case-sensitive, `LICENSE*` and `README*` by prefix), then the last extension (lower-cased), then `cod-file` | Names like `Cargo.toml` and `Dockerfile` say more than their extension; one table, no language config needed |
| Not from `languages.toml` | The table is its own, not the language detection | Icons cover files with no grammar (images, archives, lock files, licenses) |
| Colors | One theme key per color group (table below), each defaulting to that language's usual brand color toned to the theme | Maintainer's choice (per-language colors, themeable); groups keep the key count small |
| `icons = false` | Explorer: `▸` / blank as today; pickers: no icon column | No change for users without icons |
| Version | Next patch, untagged | New backwards-compatible feature before 1.0 |

Icon table (names from `glyphnames.json` 3.5.1, codepoints checked in
Phase A; the list may grow by close variants during Phase B, recorded
in Deviations):

| Files | Icon | Color key |
|---|---|---|
| directory | `cod-folder` | `explorer-dir` |
| `.rs` | `seti-rust` | `file-icon-rust` |
| `Cargo.toml`, `Cargo.lock` | `dev-rust` | `file-icon-rust` |
| `.toml`, `.ini`, `.conf`, `.cfg`, `.env` | `seti-config` | `file-icon-config` |
| `.yaml`, `.yml` | `seti-yml` | `file-icon-config` |
| `.json`, `.jsonc`, `.json5` | `seti-json` | `file-icon-json` |
| `.md`, `.markdown` | `seti-markdown` | `file-icon-markdown` |
| `README*` | `seti-info` | `file-icon-markdown` |
| `.sh`, `.bash`, `.zsh`, `.fish` | `seti-shell` | `file-icon-shell` |
| `.py` | `seti-python` | `file-icon-python` |
| `.js`, `.mjs`, `.cjs` | `seti-javascript` | `file-icon-javascript` |
| `.ts`, `.mts`, `.tsx`, `.jsx` | `seti-typescript`, `seti-react` | `file-icon-typescript` |
| `.vue` | `seti-vue` | `file-icon-vue` |
| `.html`, `.htm` | `seti-html` | `file-icon-html` |
| `.css`, `.scss`, `.sass` | `seti-css`, `seti-sass` | `file-icon-css` |
| `.c`, `.h`, `.cpp`, `.hpp`, `.cc` | `seti-c`, `seti-cpp` | `file-icon-c` |
| `.go`, `go.mod`, `go.sum` | `seti-go` | `file-icon-go` |
| `.lua` | `seti-lua` | `file-icon-lua` |
| `.php` | `seti-php` | `file-icon-php` |
| `.git`, `.gitignore`, `.gitattributes`, `.gitmodules` | `seti-git` | `file-icon-git` |
| `Dockerfile`, `*.dockerfile`, `compose.yaml`, `docker-compose.yml` | `seti-docker` | `file-icon-docker` |
| `Makefile`, `*.mk` | `seti-makefile` | `file-icon-make` |
| `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`, `.ico` | `seti-image`, `seti-svg` | `file-icon-image` |
| `.zip`, `.tar`, `.gz`, `.xz`, `.zst`, `.7z` | `seti-zip` | `file-icon-archive` |
| `.lock`, `*.lock` other than `Cargo.lock` | `seti-lock` | `file-icon-lock` |
| `LICENSE*`, `COPYING*` | `seti-license` | `file-icon-license` |
| `.txt`, `.log` | `cod-file` | `file-icon` |
| anything else | `cod-file` | `file-icon` |

Theme keys (dark defaults; light themes get darker tones of the same
hues, chosen in Phase C against their background):

| Key | Dark default |
|---|---|
| `file-icon` | `#9da0a8` |
| `file-icon-rust` | `#dea584` |
| `file-icon-config` | `#8c9bb0` |
| `file-icon-json` | `#cbcb41` |
| `file-icon-markdown` | `#519aba` |
| `file-icon-shell` | `#89e051` |
| `file-icon-python` | `#ffbc03` |
| `file-icon-javascript` | `#cbcb41` |
| `file-icon-typescript` | `#519aba` |
| `file-icon-vue` | `#8dc149` |
| `file-icon-html` | `#e44d26` |
| `file-icon-css` | `#42a5f5` |
| `file-icon-c` | `#599eff` |
| `file-icon-go` | `#00add8` |
| `file-icon-lua` | `#51a0cf` |
| `file-icon-php` | `#a074c4` |
| `file-icon-git` | `#f14c28` |
| `file-icon-docker` | `#458ee6` |
| `file-icon-make` | `#6d8086` |
| `file-icon-image` | `#a074c4` |
| `file-icon-archive` | `#eca517` |
| `file-icon-lock` | `#bbbbbb` |
| `file-icon-license` | `#d0bf41` |

## Files created / modified

| File | Change |
|---|---|
| `docker/icons-subset.sh` | Three ranges, new output name, Seti-UI and Devicons license downloads with pinned hashes |
| `crates/glyph-render/fonts/SymbolsNerdFontMono-Icons.ttf` (renamed) | The new cut |
| `crates/glyph-render/fonts/SetiUI-LICENSE`, `Devicons-LICENSE` (new) | Licenses of the added blocks |
| `crates/glyph-render/src/` (text system) | `include_bytes!` of the new name; `ICONS` covers the three blocks |
| `crates/glyph-editor/src/file_icon.rs` (new) | `FileIcon`, `FileIcon::for_name`, the name and extension tables |
| `crates/glyph-editor/src/picker/item.rs` | `CellStyle::File(FileIcon)`; a helper column for the icon |
| `crates/glyph-editor/src/explorer.rs` | First cell is `CellStyle::File` in `entry_items` and `explorer_files` |
| `crates/glyph-editor/src/pickers.rs`, `grep.rs`, `navigate.rs`, `git_status.rs` | Icon cell before the path in Files, Buffers, Jumps, Marks, Grep, Refs / Locations, Git status |
| `crates/glyph-editor/src/lib.rs` | Module, `FileIcon` export |
| `crates/glyph-ui/src/icons.rs` | `Icon::File(FileIcon)`: char and text mark |
| `crates/glyph-ui/src/picker.rs` | Color and `cell_text` swap for `CellStyle::File`; an empty icon column takes no room |
| `crates/glyph-ui/src/theme.rs`, bundled theme files | The `file-icon*` keys |
| `docs/architecture/render.md` | Icon face: blocks, sizes, hashes, licenses, attribution |
| `docs/architecture/ui.md` | Explorer and picker rows, icons table rows |
| `docs/architecture/config.md` | `icons` description, theme keys |
| `docs/architecture/editing-model.md` | `CellStyle::File` in the cells list, explorer cells |
| `Cargo.toml`, `Cargo.lock` | Next patch |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Entry, row, status |

## Phase A — Icon face

Rerun the extended `docker/icons-subset.sh`: three ranges, new name,
the two licenses pinned. Check every icon name of the table against
`glyphnames.json` 3.5.1 and write down the codepoints. Widen `ICONS`,
load the new file. Record size, hashes and startup time (six runs, as
change 075) in render.md.

## Phase B — `FileIcon`

`file_icon.rs`: the enum, name table, extension table, fallback.
Unit tests only.

## Phase C — Draw

`CellStyle::File`, `Icon::File`, the theme keys and defaults in every
bundled theme, `cell_text` and color in `picker.rs`; the explorer's
first cell.

## Phase D — Pickers

The icon column in Files, Buffers, Jumps, Marks, Grep, Refs /
Locations and Git status; matching, cuts and widths unchanged for the
path cell.

## Phase E — Docs and version

Architecture docs, changelog, version, roadmap, this plan's status.

## Tests

- `file_icon`: exact names win over extensions (`Cargo.toml` →
  Rust, not config; `Cargo.lock` → Rust, `yarn.lock` → lock);
  `LICENSE`, `LICENSE-MIT`, `README.md` by prefix; extension case
  (`IMG.PNG`); no extension, a dotfile (`.env`, `.gitignore`), two
  extensions (`a.tar.gz` → archive); a directory → folder; unknown →
  file.
- `icons`: every `FileIcon` has a char inside the three bundled blocks
  and a text mark (`▸` for a directory, empty for a file).
- Render: a Seti and a Devicons char draw from the bundled face and are
  one cell wide at two font sizes and in a second family (as the
  codicon tests do).
- UI: an explorer row draws the folder icon in `explorer-dir` and a
  `.rs` file's icon in `file-icon-rust` with `icons = true`, `▸` and
  blank with `icons = false`; a Files picker row gets the icon column
  with icons and the same text as today without; the match highlight
  stays on the path's chars.
- Theme: a theme without the new keys takes the dark defaults; a user
  override of `file-icon-rust` changes the color.
- Existing explorer, picker and icon snapshot tests pass, updated only
  for the icon cell.

## Definition of done

- With `icons = true`, the explorer and the Files, Buffers, Grep,
  Refs / Locations, Git status, Jumps and Marks pickers show each
  file's type icon in its color and a folder icon for directories;
  with `icons = false` they look as before.
- `make ci` passes; incremental cache cleared.
- Next patch version in `Cargo.toml`; `## [x.y.z] - <date> (untagged)`
  on top of `CHANGELOG.md` with an **Added** entry.
- Architecture docs, roadmap row and this plan's status updated.

## Open risks to watch during implementation

- Some Seti or Devicons glyphs may sit off-center or overflow the cell
  after scaling (they are drawn for a 1 em box, not a codicon grid):
  check them at 12, 14 and 18 px; a bad one takes a codicon instead.
- An empty icon column with `icons = false` must take no width and no
  gap; check `layout` and `widen` with an all-empty column.
- The binary grows; check it stays within the size render.md recorded
  plus the measured cut.
- Grep and Refs rows can number in the tens of thousands: `for_name`
  runs per row, so keep it allocation-free (match on `&str`, lower-case
  the extension only when it has upper-case chars).
- Light theme contrast of the brand colors (yellow JSON / JavaScript on
  a light background).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Seti-UI U+E5FA–U+E6B7, Devicons U+E700–U+E8EF | Seti-UI and custom U+E5FA–U+E6BB, Devicons U+E700–U+E958 | The real extents in `glyphnames.json` 3.5.1; the plan's ranges were older ones. Whole blocks, as decided |
| About 100–150 KB more | 550 648 bytes, 396 KB more (Seti +63 KB, Devicons +330 KB) | Measured in Phase A; asked, the maintainer chose the best option over size, so all three whole blocks |
| `ICONS` widened to cover the blocks | `ICONS: [RangeInclusive<char>; 3]` and `is_icon(c)` | One range E5FA–EC84 would also rescale the gap codepoints of a user's own font |
| Icon table as listed | Close variants added: `Containerfile`, `.dockerignore`, `compose.yml`, `docker-compose.yaml`, `makefile`, `GNUmakefile`, `.editorconfig`, `LICENCE*`, `.cts`, `.cxx`, `.hh`, `.bmp`, `.bz2`, `.tgz`; a dotfile's name after the dot counts as its extension | Allowed by the plan's note on close variants; `.env` and `.zsh` needed the dotfile rule |
| Light themes get darker tones | Only `dark` exists; it holds the planned defaults | No light theme is bundled |
| Theme keys in `glyph-ui` theme and theme files | Also `glyph-config` (`Colors`, `UserColors`, key lists, tests) and `glyph/src/app.rs` (conversion); `Theme::file_icons: [Rgba; 23]` by `FileColor` (public, `file_icon.rs`) with `Theme::file_icon(color)` | Every theme key passes through config and the binary; an array keeps the UI theme small |
| Icon column helper | `Column { icon }`, `Column::icon()`, `picker::layout(columns, widths, room, icons)`; `Cell::file_icon(name)`, `Cell::icon(icon)` | Column widths come from cell texts, which are the icons-off marks; the layout needs `icons` to give the column one cell |
| Files columns | Projects gets its own one-column set | It shared `FILES`; its rows are not in scope |
| "Refs" picker | The Locations picker (references, definitions, …) | `PickerKind::Refs` lists branches and tags, not files |
| Explorer first cell | The edit row draws the entry's icon in its color too | It drew the first cell's text in `explorer-dir` |
| — | `#[allow(clippy::too_many_lines)]` on `UserColors::apply` and `theme` in the binary | Flat field-by-field mappings, 23 lines longer; as other such functions |
| Glyph check at 12, 14, 18 px | `icons.rs` shapes every icon at 12, 14 and 18 px (one cell, icon face); an offscreen PNG of all file icons at the three sizes, viewed and then removed, showed each centred inside its cell | No display in the session for `make run` |

## Status

Done 2026-11-19 as 0.11.1 (untagged). Icon face with the Seti-UI,
Devicons and codicon blocks (550 648 bytes), `FileIcon` table, icon
column in the explorer and the Files, Buffers, Grep, Locations, Git
status, Jumps and Marks pickers, 23 `file-icon*` theme keys.
`TextSystem::new` 13.5–22.5 ms against 13.3–17.6 ms with the codicon
face alone (release, dev image, six runs each). Hand check in
`make run` left to the maintainer.

| Deferred | Why | Where |
|---|---|---|
| Icons in the tab bar, status bar, dashboard recent files and dock panels | Not asked; the pickers and the explorer first | A later UI change using `FileIcon` |
| Special folder icons and an open-folder icon | The explorer lists one directory; no open folder rows | A later explorer change |
| User-defined name / extension to icon table | Needs a config schema | A later config change |
| Seti-UI, Devicons, Codicons and Nerd Fonts licenses in `make install-files`, the PKGBUILD `license` and the README | Found during this change: since 075 only `LICENSE` and `OFL.txt` are installed; not in this plan's scope | A packaging change |
