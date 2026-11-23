# Change 139 Implementation Plan — Color preview

Show a small swatch in the color before each color written in a file,
the way nvim-colorizer.lua (`virtualtext` mode, `virtualtext_inline =
"before"`), VS Code's color decorators and Zed show them. Glyph finds
colors in two ways:

- **Its own scanner**: hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`),
  CSS color functions (`rgb()` / `rgba()`, `hsl()` / `hsla()`,
  `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `color()`, in
  comma and space syntax), and CSS named colors.
- **The language server's `textDocument/documentColor`**, so servers
  such as the CSS and Tailwind servers add colors the scanner cannot
  find (`bg-blue-500`).

The swatches use the inline virtual text of change
[138](138-inline-virtual-text.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [138](138-inline-virtual-text.md),
[034](034-lsp-foundation.md) and [050](050-lsp-popups.md) (requests
mapped through edits),
[config.md](../../architecture/config.md),
[lsp.md](../../architecture/lsp.md),
[ui.md](../../architecture/ui.md#panes).

## Scope recap

In scope:

- **Config**:
  - `color-preview` in `config.toml`: `true` / `false`, default
    `true`. Applied on [reload](../../architecture/config.md#reload).
  - `color-formats` per language in `languages.toml`: a list from
    `hex`, `hex-short`, `functions`, `names`. Any other word names the
    list: `language.color-formats: "rgb" is not a color format, use
    hex, hex-short, functions or names`. Default for every language,
    and for files with no language: `["hex", "functions"]`. An empty
    list turns the scanner off for that language. Server colors still
    show unless `color-preview` is off.
- **Scanner** (`glyph-editor`, new `colors` module, pure):
  - It runs on the visible lines plus 64 lines of margin, as
    highlights do. Lines over `HIGHLIGHT_LINE_LIMIT` bytes are
    skipped.
  - `hex`: `#` followed by 6 or 8 hex digits. `hex-short`: 3 or 4
    digits. In both, the char before `#` must not be a word char or
    `&`, and the char after the digits must not be a word char. So
    `&#123;`, `a#fff` and `#fffg` are not colors.
  - `functions`: a function name (any case) right before `(` with no
    word char before it, up to the matching `)` on the same line, at
    most 128 bytes long. The parsing crate checks the inside.
  - `names`: the 148 CSS named colors and `transparent`, as whole
    words (no `-` or word char on either side), any case.
    `currentcolor` and system colors are not colors here.
  - Every candidate is parsed by `csscolorparser`. If parsing fails,
    there is no swatch. The result is clamped to sRGB as 8-bit RGBA.
  - `names` matches anywhere in the line, comments and strings
    included. It is opt-in per language, so it is only on where the
    language asks for it.
- **Language server colors** (`glyph-lsp`, binary `lsp`):
  - It reads `colorProvider` from the server capabilities and declares
    `textDocument.colorProvider` in the client capabilities.
  - It sends `textDocument/documentColor` after `didOpen` and after
    edits once 300 ms pass without a change, one request in flight per
    document. A newer version cancels the older request
    (`$/cancelRequest`).
  - It reads `ColorInformation { range, color: { red, green, blue,
    alpha } }` (floats 0 to 1) as UTF-16 ranges, converted like
    diagnostics. An answer for an older version is mapped through the
    edits since, as completion answers are (050).
- **Merge into inlays** (`InlaySource::Colors`):
  - A `Swatch` inlay at the start of each color, with `After`
    affinity, so typing in front of `#` pushes the swatch along with
    the color.
  - If a server color and a scanned color start at the same char, the
    server's wins. Server colors are kept per document until the next
    answer. Scanned colors are rebuilt when the version or the visible
    lines change.
  - **In insert mode, the line being edited is frozen.** Its swatches
    keep their places through edits, as 138 maps them. They are
    rescanned when insert mode ends or the cursor leaves the line. So
    typing `#1e6` never makes a swatch blink in at `#1e6`, and then
    again at `#1e66f5`.
- **Toggle** `toggle_color_preview`: flips swatches in every view for
  the run, with the message `color preview shown` / `color preview
  hidden`. Not in sessions; a reload does not reset it. Bound to
  `space t c`, under the toggle prefix `space t`.
- **Docs**: `config.md` (`color-preview`, `color-formats`), `lsp.md`
  (document color), `ui.md` (pointer to swatches),
  `editing-model.md` (command), `workspace.md` (`csscolorparser`),
  `CHANGELOG.md`.

Out of scope:

- `textDocument/colorPresentation` and a color picker to edit a color
  under the cursor (cycling `#hex` ↔ `rgb()` ↔ `hsl()`).
- Other display modes (text background, text foreground). The swatch
  was the maintainer's choice; others can follow as a
  `color-preview = "background"` value.
- `0xRRGGBB` / `0xAARRGGBB` literals, Tailwind class names without a
  server, Sass and Less variables, `var(--x)`, relative colors
  (`rgb(from …)`) and `color-mix()`. These need a base color or
  context the scanner does not have.
- New CSS, SCSS, HTML or Vue languages. There are none in
  `default_languages.toml` yet, so `names` only takes effect for
  languages that a user adds or a language change adds, with
  `color-formats` set (see the open risks).

## Sources of truth

- nvim-colorizer.lua (catgoose fork) `lua/colorizer/parser/*.lua` and
  `matcher.lua`: the hex boundary rules, the name list, function
  matching, `virtualtext_inline`.
- CSS Color Module Level 4 (named colors §6.1, `rgb()`, `hsl()`,
  `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `color()`
  grammars).
- LSP 3.17 `textDocument/documentColor`, `ColorInformation`,
  `DocumentColorClientCapabilities`.
- VS Code `colorDetector.ts`: the swatch goes before the color, and
  results are debounced after edits.
- `csscolorparser` 0.9.1 documentation (`parse`, features).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's choice |
| Display | Inline swatch before the color (138) | Maintainer's choice. It reads the same on any theme, and the text keeps its syntax color |
| Formats | Hex, CSS functions, CSS names, LSP `documentColor` | Maintainer's choice ("all parsed colors") |
| Parser | `csscolorparser` 0.9.1 (MIT OR Apache-2.0), default features (`named-colors`: `phf`, `uncased`) | It covers every CSS Color 4 form with lab/lch/oklab/oklch conversion and allocates nothing. Writing the conversions and the 148 names by hand would be about 600 lines that must track the spec. The scanner only finds candidates. `phf` and `uncased` are new to the tree (two small crates), a cost named here |
| Short hex | Separate `hex-short` format, off by default | `#123` is an issue number in Markdown, commit messages and comments. nvim-colorizer has `RRGGBB` and `RGB` as separate switches for the same reason |
| Names | Opt-in per language (`names` in `color-formats`) | `red` or `tan` in prose and code would show swatches everywhere. Colorizer also turns names on per filetype |
| Default formats | `["hex", "functions"]` for every language and for no language | `#rrggbb` and `rgb(…)` are colors nearly anywhere (Rust themes, TOML configs, JSON) |
| Swatch place | Before the color, `After` affinity | It matches the maintainer's preview and VS Code. Typing in front of the color pushes the swatch with it |
| Server vs scanner | Both, the server wins at the same start | The server knows things the scanner does not (Tailwind). The scanner covers files with no server |
| Request timing | 300 ms after the last edit, one in flight per document, older cancelled | VS Code debounces too. A request per key floods slow servers |
| Insert mode | Freeze the edited line's swatches until insert ends or the cursor leaves the line | Swatches that appear and move while typing pull the eye. The line moving right under the cursor is the worst of it |
| Toggle key | `space t c` | Every command has a key (keymap design rule 4); the toggle prefix `space t` of change [143](143-keymap-after-119.md) costs no top-level `space` key; `c` for colors |
| Version bump | Next patch, untagged | New feature, backwards compatible (before 1.0) |

## Files created / modified

Created:

- `docs/plans/changes/139-color-preview.md` (this file)
- `crates/glyph-editor/src/colors.rs` (scanner, merge, toggle)

Modified:

- `crates/glyph-config/src/config.rs` (`color-preview`),
  `languages.rs` (`color-formats`, `ColorFormat`)
- `crates/glyph-lsp/src/protocol.rs` (`ColorInformation`, capability),
  `client.rs` (`offered`, request, cancel)
- `crates/glyph/src/lsp.rs` and `lsp/` (debounce, version mapping,
  hand the colors to the editor), `app.rs` (setting)
- `crates/glyph-editor/src/inlays.rs` (`InlaySource::Colors`),
  `editor.rs` (sync, server colors per document, insert freeze),
  `commands.rs` (command table), `lib.rs`
- `crates/glyph-config/src/default_keymap.toml` (`space t c`)
- `crates/glyph-bench/benches/virtual_rows.rs` (scanner case)
- `Cargo.toml` (`csscolorparser`, version), `Cargo.lock`, `deny.toml`
  if `phf` or `uncased` need an entry
- `docs/architecture/config.md`, `lsp.md`, `ui.md`,
  `editing-model.md`, `workspace.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Scanner and config

1. `color-preview`, `color-formats` with their errors and reload.
2. Candidate scanner per format with boundary rules; parsing through
   `csscolorparser`; RGBA out (pure, unit tested).
3. `InlaySource::Colors` from scanned colors over the visible lines
   and margin, `toggle_color_preview` on `space t c`.

## Phase B — Language server colors

1. Protocol types, client capability, `colorProvider`.
2. Debounced request, cancel, UTF-16 conversion, version mapping.
3. Merge with the scanner (the server wins at the same start), the
   insert-mode freeze.

## Phase C — Wrap up

1. Bench case, scene snapshot, docs, changelog, version, roadmap,
   plan status.

## Tests

- Config: `color-preview` values; each format word; a wrong word's
  message; the default list; an empty list; reload applies.
- Scanner:
  - Hex 6 and 8 digits. `hex-short` 3 and 4 only when on. Boundaries:
    `&#123;`, `a#fff`, `#fffg`, `#1e66f5;`, `"#1e66f5"`, `url(#id)`.
  - Every function in comma and space syntax, with `/ alpha`,
    percents, `deg` / `turn`, `none`, and nested parens
    (`rgb(calc(…))` fails to parse, so no swatch). An unclosed paren
    gives none. The 128-byte cap.
  - Names: whole words, any case, `-` boundaries (`red-500` is not a
    color), `transparent`, `currentcolor` is not.
  - Lines over the limit are skipped. Non-ASCII before a color keeps
    the char offsets right.
- Merge: a server color at the same start as a scanned one gives one
  swatch with the server's color; a server-only color (a Tailwind
  class); the toggle clears and restores; `color-preview = false`
  shows nothing, server colors included.
- Insert freeze: typing `#1e66f5` char by char shows no swatch until
  `Esc`; editing a color on a frozen line keeps the old swatch where
  138 maps it; leaving the line rescans it.
- LSP (sh script servers): capability offered and declared; a request
  after `didOpen`; edits inside 300 ms send one request; a stale
  answer is mapped; an older request is cancelled on the wire; UTF-16
  ranges after an emoji land on the right chars; a server without
  `colorProvider` gets no request.
- Scene snapshot: hex, `oklch()`, a name and a server color on one
  line.
- Bench: scanning 200 visible lines of a 100 000-line CSS file with a
  color on every line. Target under 200 µs per frame, which the bench
  records.
- `make ci`.

## Definition of done

- Colors in a file show a swatch before them, from the scanner by the
  language's `color-formats` and from the language server; set by
  `color-preview`, flipped by `toggle_color_preview`.
- Version is the next patch; `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "Colors in a file show a swatch before
  them: hex, CSS color functions and, per language, CSS color names,
  and colors from the language server. `color-preview` in
  `config.toml` and `color-formats` in `languages.toml` set them,
  `toggle_color_preview` flips them."
- `csscolorparser` recorded in `workspace.md` with why; `cargo deny`
  passes.
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- No CSS-like language exists in `default_languages.toml`, so `names`
  has no default user until CSS, SCSS, HTML or Vue land (122 adds
  Vue). That change sets `color-formats` for them. Until then, users
  set it in their own `languages.toml`.
- `csscolorparser` accepts some forms browsers reject, or the other
  way round, at the edges (`rgb(1,2 3)`). Tests pin what the crate
  does; differences are recorded, not patched.
- Swatches shift text right, so columns after a color differ from what
  the gutter's column count and LSP columns suggest visually. This is
  the same in VS Code. Status bar columns stay buffer columns.
- Rust format strings (`"#{red:02x}…"`) and doc anchors (`#section`)
  have no 6 or 8 hex digits and are no hit. A word such as `#decade`
  or `#facade` in prose is a hit. This is accepted (colorizer does the
  same); `color-formats = []` turns it off per language.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Debounce and stale-answer mapping in the binary's LSP manager (`crates/glyph/src/lsp.rs`) | The editor debounces (`Editor::deadline` / `tick`, as git diffs and word indexes do) and maps an answer through a `since` change set composed on every edit, as completion (050) does; the binary's task keeps one request per document, cancels the older one and converts UTF-16 ranges to chars of the request's rope | The binary only sees LSP text changes and cannot map char positions; the editor already had the mapping. Maintainer: "research, make the best" |
| No CSS-like built-in language, so `names` has no default user (scope, open risks, deferral table) | `css` and `scss` take `["hex", "hex-short", "functions", "names"]`, `html` `["hex", "hex-short", "functions"]` in `default_languages.toml` | Those languages exist since 367867a; the plan predates them. HTML leaves names out so prose words such as `red` get no swatch. Maintainer: "make the best" |
| `csscolorparser` 0.9.1, `phf` and `uncased` as two new crates | 0.9.2; six new packages (`phf`, `phf_macros`, `phf_generator`, `phf_shared`, `siphasher`, `uncased`) | 0.9.2 is the newest patch, which the lock picks anyway. `named-colors` pulls `phf` with its macro crates |
| Relative colors (`rgb(from …)`) out of scope | A relative color with a literal base (`rgb(from red r g b)`) gets a swatch; one with `var()` or other context does not | The parser takes the literal form; the scanner hands it every function candidate, as planned |
| Scanned colors rebuilt when the version or lines change | Each line's scan is kept while the formats stay: a scroll scans only the lines it brings in, an edit drops the lines it touches and renumbers the rest | The bench measured 650 µs per wheel notch with a full rescan, over the 200 µs target; now 88 µs per notch and 111 µs per typed char; `color_swatches_edit` and a test of edits moving cached lines were added for it |

## Status

Done in 0.11.18 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| `colorPresentation`, color picker | Editing colors is a feature of its own | Follow-up change |
| Background and foreground modes | Swatch chosen | Follow-up: a value of `color-preview` |
| `0x` literals, Sass/Less variables, `var()`, relative colors | Need context or a base color | Follow-up change if asked |
| `color-formats` for Vue | No Vue language yet | Change 122, which adds it |
