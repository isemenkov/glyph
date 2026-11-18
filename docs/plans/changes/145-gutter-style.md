# Change 145 Implementation Plan — Roomier, tinted gutter

The gutter (change [046](046-gutter-scrollbar-tab-bar.md), diff column
since [061](061-diff-signs.md)) packs 4 px, the sign cell, the numbers,
a 4 px diff column and one cell of gap edge to edge: signs touch the
numbers, the diff bar touches them on the other side, and the numbers
in surface1 `#45475a` barely stand out from the base background. This
change gives each part room, tints the gutter so it reads as its own
column, and makes the numbers readable. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[ui.md](../../architecture/ui.md#gutter) and
[config.md](../../architecture/config.md#colors).

## Scope recap

In scope:

- **Layout** (`glyph-ui`, `gutter.rs`): from the left, 8 px, the sign
  cell, one cell of gap, the number column, one cell of gap, the 4 px
  diff column, one cell of gap to the text. With `line-numbers = "off"`
  the number column and its gap go: 8 px, sign cell, one cell, diff
  column, one cell. Width: `8 + cell × (number cells + 4) + 4`, or
  `8 + cell × 3 + 4` with numbers off (was `4 + cell × (cells + 2) + 4`).
  Signs, numbers, `-` dashes, diff and conflict bars move with it.
- **Gutter background**: a new theme key `gutter-background`
  (`Theme::gutter_background`), Mocha mantle `#181825`, filled over the
  whole gutter of every view (focused or not, the git log's graph
  included) under the current-line highlight, which still spans gutter
  and text.
- **Number color**: the default `line-number` goes from surface1
  `#45475a` to overlay0 `#6c7086`; `line-number-current` stays lavender
  `#b4befe`.
- **Config**: `gutter-background` in `glyph_config::Colors`, the
  bundled Mocha theme, `.dev/config/themes/example.toml`, the key lists
  in error messages; `Theme::default()` repeats the new values.
- **Docs**: `ui.md` (gutter, git log, theme), `config.md` (color
  table), `CHANGELOG.md`.

Out of scope:

- A border or rule around or beside the number column: a tinted column
  separates gutter and text with less noise (discussed with the
  maintainer).
- Bold current line number: the renderer has no font weights.
- Other UI surfaces (status bar, tabs, panels): later changes.
- Configurable gutter spacing.

## Sources of truth

- `crates/glyph-ui/src/gutter.rs` (`PADDING`, `Gutter::width`,
  `render`), `crates/glyph-ui/src/panes.rs` (gutter area),
  `crates/glyph-ui/src/graph.rs` (log gutter width).
- Catppuccin Mocha palette: mantle `#181825`, overlay0 `#6c7086`.
- Zed, VS Code: no rule between gutter and text; JetBrains: a tinted
  gutter.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core (maintainer's answer) | Default look of every view |
| Spacing | 8 px, sign, 1 cell, numbers, 1 cell, diff, 1 cell | Maintainer picked "roomy"; each part has room, text starts clearly apart from the diff bar |
| Separation | Tinted gutter, no rule | Maintainer's pick; one fill per view, no extra lines per row |
| Number color | overlay0 `#6c7086` | Maintainer asked for the best; overlay0 is Catppuccin's guidance for subtle text, readable on base and mantle without competing with code |
| New key, not reusing `status-background` | `gutter-background` | Themes can tint the gutter apart from the status bar |
| Version bump | Next patch, untagged | New optional color key and a look change; no key, command or binding users rely on changes, unset keys keep the default |

## Files created / modified

Created:

- `docs/plans/changes/145-gutter-style.md` (this file)

Modified:

- `crates/glyph-ui/src/gutter.rs` (layout constants, width, x of each
  part, background fill; unit tests)
- `crates/glyph-ui/src/theme.rs` (`gutter_background`, new
  `line_number` default)
- `crates/glyph-config/src/config.rs`, `theme.rs` (key, lists, tests)
- `crates/glyph-config/themes/catppuccin-mocha.toml`,
  `.dev/config/themes/example.toml`
- `crates/glyph/src/` theme conversion (and its equality test)
- `crates/glyph-ui/tests/scene.rs`, `hit.rs`, `graph.rs` and their
  snapshots; `crates/glyph-editor` / `crates/glyph` mouse tests where
  they hard-code gutter widths
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phases

1. Theme key through config, bundled theme, `Theme`, conversion.
2. Gutter layout and background; git log gutter background.
3. Tests and snapshots updated, reviewed by eye at scale 2; docs,
   changelog, version; `make ci`.

## Tests

- `gutter.rs` unit: `width` for 3, 4 digits and numbers off; x of the
  sign cell, numbers and diff column.
- Scene: snapshots show the tinted gutter, the spacing and the new
  number color; numbers off keeps one gap between sign and diff column;
  an unfocused pane is tinted too; the git log gutter is tinted.
- Hit: a click in each part of the wider gutter is `Hit::Gutter`; the
  first text cell starts where the gutter ends.
- Config: `gutter-background` parses, unset keeps the default; the
  binary's default-equality test holds.

## Definition of done

- Gutter drawn as above in the snapshots; `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under Added
  (key) and Changed (look); roadmap row `done`; `ui.md` and
  `config.md` updated.

## Open risks to watch during implementation

- The gutter grows by about two cells plus 4 px; narrow splits lose
  text columns. Accepted for readability; watch the narrow-split scene.
- User themes that set `background` but not `gutter-background` get
  the Mocha mantle on a different base. Accepted: unset keys keep the
  default everywhere; the changelog names the key.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Git log gutter tinted by the fill alone | The graph's merge ring and `HEAD` dot also sit on a `gutter-background` disc instead of a `background` one (`graph.rs`) | A `background` disc showed as a dark spot on the tinted column |
| Scene snapshots reviewed by eye at scale 2 | The graph reference PNG and a throwaway scale-2 render of a numbered gutter with diff marks (not kept) reviewed | Only the graph has a stored PNG reference |

## Status

Done in 0.8.2 (untagged). Gutter layout, fill and number color as
planned. `make ci`: fmt, clippy, tests and doc tests pass; `cargo
deny` fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`trash`), published after the last dependency check and unrelated to
this change. One earlier run also hit a picker ranking proptest
failure (`narrowing_and_threads_rank_as_from_scratch`, query `^A.`),
also unrelated.

| Deferred | Why | Where it would go |
|---|---|---|
