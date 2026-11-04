# Change 020 Implementation Plan — Catppuccin Mocha colors in config

The maintainer asked for the default colors to become Catppuccin's dark
scheme and for the colors to be settable in the config. Today
`glyph_ui::Theme::default()` holds eight hard-coded blue-grey colors and
`config.toml` has no color key. This change makes Catppuccin Mocha the
built-in colors and adds a `[colors]` table to `config.toml` that sets
any of the eight over them.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md) (`config.toml`,
error reporting), [ui.md](../../architecture/ui.md#theme) (`Theme`) and
[testing.md](../../architecture/testing.md#scene-snapshots) (scene
snapshots).

## Scope recap

In scope:

- `glyph-config`: a `Color` value type parsed from `"#rrggbb"` or
  `"#rrggbbaa"`; a `Colors` struct with the eight UI colors in `Config`,
  defaulting to Catppuccin Mocha; a `[colors]` table in `UserConfig`
  whose keys each override one color.
- `glyph` binary: build the `Theme` from `config.colors` instead of
  `Theme::default()`.
- `glyph-ui`: `Theme::default()` takes the same Mocha values, so tests
  and the bench keep one default; scene snapshots re-recorded.
- Docs: `config.md` key table and the theme-file relation, `ui.md`
  theme paragraph, `testing.md` if a case is added, changelog.

Out of scope:

- Theme files (`themes/<name>.toml`), a `theme` key, other Catppuccin
  flavors as named choices: S20. The `[colors]` table stays then as
  per-color overrides over the chosen theme.
- Syntax highlight colors: no highlighting yet (S20 with Tree-sitter).
- Text drawn in a contrasting color over the block cursor (needs a
  renderer change); the cursor colors are chosen so `text` stays
  readable over them instead.
- Reload while running (S34); colors are read at start like the font
  keys.
- Named colors (`"red"`), `rgb()` syntax, 3-digit hex.

## Sources of truth

- Catppuccin palette, Mocha flavor (catppuccin/palette, `palette.json`):
  base `#1e1e2e`, mantle `#181825`, surface0 `#313244`, surface1
  `#45475a`, surface2 `#585b70`, overlay2 `#9399b2`, subtext1
  `#bac2de`, text `#cdd6f4`.
- Catppuccin style guide: background base, body text text, secondary
  panes mantle, selection overlay2 at 20–30 % opacity, cursor line
  surface0.
- `crates/glyph-config/src/config.rs`: the `FontSize` `try_from`
  pattern and `key_at` error key path, which already walks nested
  tables.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Flavor | Mocha | Maintainer's choice; the darkest and most used dark flavor. |
| Where colors live | `[colors]` table in `config.toml` | Maintainer's choice over pulling theme files forward. config.md planned colors only in theme files; it is updated to say `[colors]` is the per-color override layer that theme files (S20) will sit under. |
| Key names | `background`, `foreground`, `current-line`, `selection`, `cursor`, `secondary-cursor`, `status-background`, `status-foreground` | One key per `Theme` field, kebab-case like the other keys. |
| Value syntax | `"#rrggbb"` or `"#rrggbbaa"`, hex digits in either case | Covers every color plus alpha, which selection needs; one spelling per color is not needed for hex input. Anything else: `colors.cursor: "#12345" is not a color, use #rrggbb or #rrggbbaa`. |
| Mapping | background base `#1e1e2e`; foreground text `#cdd6f4`; current-line surface0 `#313244`; selection overlay2 at 25 % `#9399b240`; cursor surface2 `#585b70`; secondary-cursor surface1 `#45475a`; status-background mantle `#181825`; status-foreground subtext1 `#bac2de` | Follows the style guide. The normal-mode block is drawn under the text in `foreground`, so an accent like rosewater would make the character under it unreadable; surface2 / surface1 keep `text` readable and stay apart from current line and selection. |
| Type placement | `Color([u8; 4])` in `glyph-config`; the binary converts to `glyph_render::Rgba` | `glyph-config` stays free of render; `glyph-ui` stays free of config (it has it only as a dev dependency). |
| One default | `Colors::default()` in `glyph-config` is the source; `Theme::default()` repeats the eight values and a binary test asserts the conversion of `Colors::default()` equals `Theme::default()` | `glyph-ui` cannot see `glyph-config` outside tests; the test keeps the two from drifting. |
| Partial table | Unset keys in `[colors]` keep the default; unknown keys are errors | Same rule as top-level keys (`deny_unknown_fields`). |
| Version bump | patch, `0.1.17`, untagged | New backwards-compatible config table. The default look changes, but colors are not a config key, command, keybinding or behaviour a user relies on, and nothing set before stops working. |
| Changelog sections | `Added` (`[colors]`), `Changed` (default colors) | Two user-visible facts. |

## Files created / modified

- Created: `crates/glyph-config/src/color.rs` (`Color`, parsing, tests).
- Modified: `crates/glyph-config/src/config.rs` (`Colors`,
  `UserColors`, `Config.colors`, `UserConfig.colors`, `apply`, tests),
  `crates/glyph-config/src/lib.rs` (exports),
  `crates/glyph-ui/src/theme.rs` (Mocha values),
  `crates/glyph/src/app.rs` (theme from config, drift test),
  `crates/glyph-ui/tests/snapshots/*.snap` (re-recorded colors),
  `Cargo.toml` / `Cargo.lock` (version), `CHANGELOG.md`,
  `docs/architecture/config.md`, `docs/architecture/ui.md`,
  `docs/roadmap.md`.

## Phase A — `Color` and `[colors]` in `glyph-config`

1. `color.rs`: `pub struct Color(pub [u8; 4])` with `serde(try_from =
   "String")`; `TryFrom<String>` accepts `#` plus 6 or 8 hex digits
   (alpha `ff` when 6), rejects everything else with the message in
   Decisions. `Display` prints `#rrggbbaa` lower case.
2. `config.rs`: `pub struct Colors { background, foreground,
   current_line, selection, cursor, secondary_cursor,
   status_background, status_foreground: Color }` with `Default` =
   Mocha mapping; `Config.colors: Colors`.
3. `UserColors` with the same fields as `Option<Color>`,
   `deny_unknown_fields`, kebab-case; `UserConfig.colors:
   Option<UserColors>`; `apply` lays each set color over `below`.
4. Export `Color`, `Colors` from `lib.rs`.

## Phase B — Theme from config

1. `theme.rs`: `Theme::default()` takes the Mocha values; doc comment
   says it is the built-in Catppuccin Mocha.
2. `app.rs`: `fn theme(colors: &Colors) -> Theme` converting each
   `Color` to `Rgba::new`; `sample_editor` takes the `Theme` built
   from `config.colors`.
3. `cargo insta` review: snapshots change only in their hex colors.

## Phase C — Docs and version

1. `config.md`: `[colors]` rows in the key table (key, value syntax,
   default), the relation to theme files, and the error example.
2. `ui.md`: theme paragraph names Catppuccin Mocha and `[colors]`.
3. `Cargo.toml` `0.1.17`, `cargo update --workspace --offline`,
   `CHANGELOG.md` section, roadmap row.

## Tests

- `color.rs`: `#rrggbb` and `#rrggbbaa`, upper and lower case, alpha
  defaults to `ff`; errors for missing `#`, 3, 5, 7, 9 digits, non-hex
  digit, empty string, non-ASCII; `Display` round trip (property test:
  any `[u8; 4]` printed then parsed gives itself).
- `config.rs`: defaults hold the Mocha values; a partial `[colors]`
  table overrides only its keys; a bad color reports
  `<file>:<line>: colors.<key>: …`; an unknown key in `[colors]` is an
  error naming the eight keys; `colors = 3` is a type error; the
  existing unknown-key test's expected key list gains `colors`; an
  empty file still applies to the defaults.
- `app.rs`: `theme(&Colors::default()) == Theme::default()`; a config
  with `cursor` set gives a theme with only that field changed.
- Scene snapshots re-recorded; no layout change expected.
- Mutation testing: diff run of this change over `glyph-config` (new
  module in a pure crate), missed mutants get a test here.
- Check: `make ci` (Rust code).

## Definition of done

- Without a `config.toml`, the window shows Catppuccin Mocha colors.
- Each of the eight `[colors]` keys changes its color; bad values and
  keys are logged with file, line and key, and the file is rejected as
  any bad `config.toml`.
- `make ci` passes; diff mutation run reports no missed mutants in the
  changed code (or they are covered / excluded with a reason).
- `Cargo.toml` at `0.1.17`; `CHANGELOG.md` has
  `## [0.1.17] - YYYY-MM-DD (untagged)` with the Added and Changed
  lines; roadmap row and architecture docs updated.

## Open risks to watch during implementation

- serde's unknown-field message inside `[colors]`: `key_at` should give
  `colors.<key>`, but the existing "message already names the key"
  check may drop the prefix; pin the actual text in a test and record
  it.
- Readability of the secondary cursor over a selection (surface1 over
  overlay2 at 25 % on base is low contrast); check on Locus, adjust
  within the Mocha palette and record it in Deviations.
- Text colors go through `glyphon` with `ColorMode::Accurate` and quads
  through the sRGB path; the hex values should show unchanged on
  screen, check one by eye on Locus.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `key_at` reused as is | `find_key` searches a table's keys before its span; `key_at` returns the path, and when serde's message already names the leaf, only the table path is put before it (`colors: unknown field `caret`, expected one of …`) | The open risk held: a `[colors]` header's value span ends at the header, so keys in the table body got no path; with the path, the unknown-field message would have read `colors.caret: unknown field `caret``. |
| `app.rs` test: config with `cursor` set changes only that field | Test maps eight distinct colors to their eight `Theme` fields | Catches any swapped field, which the one-field test would not. |
| Diff mutation run over `glyph-config` | Not run | Maintainer skipped mutation testing for this session. |
| Eye checks on Locus (secondary cursor over a selection, hex values on screen) | Not done yet | Needs the maintainer at the screen; recorded when checked. |

## Status

Landed in 0.1.17 (untagged). `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over `glyph-config` | Skipped this session at the maintainer's request | Next mutation run |
| Locus eye check of the Mocha colors and secondary cursor contrast | Needs the maintainer at the screen | A check record like the earlier Locus ones |
| Theme files and a `theme` key (other flavors by name) | S20 scope | S20 |
| Contrasting text over the block cursor | Renderer change | A later UI change |
