# Change 149 Implementation Plan — Bold and italic from the theme

Themes give highlight names a color only; bold and italic were
deferred in change [032](032-tree-sitter-highlighting.md) because the
bundled font has one face and styles split shaping runs. The `dark`
theme of change [148](148-dark-theme.md) comes from a JetBrains scheme
that sets italic on constants and doc comments. This change lets a
`[syntax]` entry set `bold` and `italic`, bundles JetBrains Mono's
Bold, Italic and Bold Italic faces, and draws styled spans in them.
Roadmap row: [docs/roadmap.md](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#themes) (theme
files), [render.md](../../architecture/render.md#text) (line cache,
fonts) and [syntax.md](../../architecture/syntax.md#highlighting)
(highlight names). Lands after change 148.

## Scope recap

In scope:

- **Theme syntax** (`glyph-config`): a `[syntax]` value is a color
  string as today, or an inline table with optional `color`, `bold`,
  `italic`:

  ```toml
  [syntax]
  comment = "#7a7e85"
  constant = { color = "#c77dbb", italic = true }
  "markup.strong" = { bold = true }
  ```

  Unknown table keys and non-boolean styles are errors with file and
  line, as other theme errors.
- **Lookup**: unchanged rule, the entry of the longest dotted prefix
  wins whole. A string is a color with no styles; a table without
  `color` draws in the text color. So `"constant.builtin" = "#cf8e6d"`
  under an italic `constant` is upright, as in Helix.
- **UI** (`glyph-ui`): `Theme::syntax` maps names to
  `SyntaxStyle { color: Option<Rgba>, bold, italic }`;
  `syntax_color` becomes `syntax_style`. Every user of syntax colors
  passes the styles on: editor panes, picker previews
  (`picker.rs`), popup code (`popup::role_color` for
  `Role::Syntax`).
- **Render** (`glyph-render`): `ColorSpan` gets `face: Face`
  (`Regular`, `Bold`, `Italic`, `BoldItalic`, default `Regular`).
  `shape_line` sets `Attrs::weight(Weight::BOLD)` and
  `Attrs::style(Style::Italic)` on those spans. The span, face
  included, is already part of the line-cache key and compare.
- **Fonts**: `JetBrainsMono-Bold.ttf`, `-Italic.ttf`,
  `-BoldItalic.ttf` from the same upstream release as Regular (2.304,
  `fonts/ttf/`), SHA-256 recorded in `render.md`, compiled in with
  `include_bytes!` and loaded with Regular; the same `OFL.txt` covers
  them. About +830 KB of binary.
- **Other families**: a `font-family` whose bold or italic face is
  installed uses it through `fontdb` matching; one without the face
  draws the span in its regular face (Phase A checks what
  `cosmic-text` 0.19.0 does, synthesis or none, and `render.md`
  records it).
- **Dark theme**: `constant` and `comment.documentation` italic, as
  the scheme's `DEFAULT_CONSTANT` and `DEFAULT_DOC_COMMENT`
  (`FONT_TYPE` 2).
- **Docs**: `config.md` (syntax values, lookup), `render.md` (faces,
  runs, cache), `syntax.md` if it states styles are unread,
  `CHANGELOG.md`.

Out of scope:

- Styles for UI keys (`markup-heading` bold, status bar): UI colors
  stay plain colors.
- Underline, strikethrough, background per highlight name.
- Weights other than regular and bold; oblique synthesis of our own.
- LSP semantic token modifiers (no semantic tokens yet).

## Sources of truth

- `crates/glyph-config/src/theme.rs` (`ThemeFile`, `Theme`),
  `crates/glyph-ui/src/theme.rs` (`syntax_color`),
  `crates/glyph-ui/src/picker.rs`, `popup.rs`, `pane.rs` (where
  spans become `ColorSpan`).
- `crates/glyph-render/src/text.rs` (`ColorSpan`, `shape_line`,
  `line_key`, `load_bundled`), `text_draw.rs`.
- `cosmic-text` 0.19.0 `Attrs::compatible` (family, stretch, style,
  weight split runs) and its font matching.
- JetBrains Mono 2.304 release archive (OFL 1.1); all four faces
  have the same advance (600 units), so cells line up across styles.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer; deferred core feature of 032 |
| Value syntax | String or inline table `{ color, bold, italic }` | Strings keep every existing theme valid; tables read like Helix's and Zed's theme entries |
| Lookup | Longest prefix entry wins whole | Predictable: one entry decides a name's look; per-field inheritance would make a plain color under an italic parent italic |
| Faces | Static Bold, Italic, Bold Italic TTFs | Maintainer left it to the best option. Static faces match by weight and style in `fontdb` with no variation axes to drive; `cosmic-text` 0.19.0 picks a face by attributes and does not set `wght` on a variable face, so a variable font would draw every weight as its default instance. Same release and metrics as the Regular already bundled |
| Style boundaries | Split shaping runs | Needed to change face; a ligature across a style change splits, which is what JetBrains does too |
| Version bump | Next patch, untagged | New feature; string values keep their meaning |

## Files created / modified

Created:

- `docs/plans/changes/149-theme-font-styles.md` (this file)
- `crates/glyph-render/fonts/JetBrainsMono-Bold.ttf`,
  `JetBrainsMono-Italic.ttf`, `JetBrainsMono-BoldItalic.ttf`

Modified:

- `crates/glyph-config/src/theme.rs` (syntax value type, parse,
  tests), `lib.rs` exports
- `crates/glyph-config/themes/dark.toml` (italic entries)
- `crates/glyph-ui/src/theme.rs` (`SyntaxStyle`, `syntax_style`),
  `pane.rs`, `picker.rs`, `popup.rs`, tests and snapshots
- `crates/glyph/src/app.rs` (theme conversion)
- `crates/glyph-render/src/text.rs` (`Face`, attrs, bundled faces,
  tests), `lib.rs` exports, `tests/offscreen.rs`
- `crates/glyph-bench/benches/text.rs` (styled line shaping)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `render.md`, `syntax.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Faces

1. Fetch the 2.304 archive, check its hash, copy the three faces,
   record hashes and sizes.
2. `Face` on `ColorSpan`; `shape_line` sets weight and style.
3. Render tests; check a family without bold or italic and record
   what `cosmic-text` does.

## Phase B — Theme

1. Syntax value type and parse; `Theme` conversion into
   `glyph_ui::SyntaxStyle`; `syntax_style` at every call site.
2. Dark's italic entries; snapshots.

## Phase C — Finish

1. Bench a fully styled line against a colored one; docs, changelog,
   version; `make ci`.

## Tests

- `glyph-config`: string and table values parse; table without color;
  unknown key in a table and `italic = "yes"` rejected with line;
  existing themes unchanged.
- `glyph-ui`: lookup returns the longest prefix entry whole (a string
  child of an italic parent is upright; a table without color has no
  color); snapshots show faces per span.
- `glyph-render`: a bold span's glyphs come from the Bold face, an
  italic span's from Italic, both from Bold Italic (font ids from the
  shaped line); the advance of a styled line equals the plain one in
  JetBrains Mono; two lines differing only by face are two cache
  entries; offscreen render of a styled line differs from the plain
  one.
- Bundled font count is six faces (`bundled_font_has_the_default_family`).

## Definition of done

- Theme entries set bold and italic; Dark draws constants and doc
  comments in italic; `make ci` passes.
- Faces, hashes, sizes and the bench numbers in `render.md`.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Added; roadmap row `done`; `config.md`, `render.md` updated.

## Open risks to watch during implementation

- A system `font-family` whose bold face is wider than regular would
  break the cell grid; JetBrains Mono and common coding fonts keep
  one advance, but this is checked and noted, not enforced.
- More shaping runs per styled line cost shaping time on a cache
  miss; the bench decides whether it needs attention.
- Glyph atlas holds more glyphs (four faces); watch atlas trims in
  the frame bench.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A check of families without a face | `cosmic-text` 0.19.0 slants a face without italic (`FAKE_ITALIC`, 14° skew) and draws bold in the regular weight; `render.md` records it and a test pins it | What Phase A found |
| Bundled font count six | Five: four JetBrains Mono faces and the icon face | The plan counted one face too many |
| Offscreen render test in `tests/offscreen.rs` | `tests/png.rs` `text_in_bold_and_italic`, with reference `text_styled.png`, checks the styled frame differs from the regular one | Text drawing tests and references live in `png.rs` |
| Call sites build spans themselves | `Theme::syntax_span(name, bytes, text)` and `popup::role_span` build the `ColorSpan` with the face and the text color for a style without color; marker lines and symbol kinds take only the color | One place for the color fallback; marker dimming and kind colors are not highlighted text |
| Files: `pane.rs`, `picker.rs`, `popup.rs` | Also `dock_pane.rs`, `dashboard.rs`, `lines.rs` (every `ColorSpan` literal gets `face`), `crates/glyph/src/config_files.rs` (settings hold `SyntaxStyle`), `crates/glyph-ui/tests/common/mod.rs` (snapshots print a non-regular face after the color) | Needed by the type change and the planned "snapshots show faces" test |
| Error for an unquoted dotted name | `syntax.function: unknown field `method`, expected one of `color`, `bold`, `italic`` instead of `invalid type: map, expected a string` | A table is a valid value now; `config.md` shows the new message |

## Status

Done. Next patch (0.9.2, untagged). `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Styles on UI keys (headings, status) | UI keys are colors | A UI styles change |
| Underline, strikethrough per highlight | Not font styles; need line quads | Its own change |
| Static members italic (as the scheme) | Captures cannot tell static from instance | Semantic tokens change |
