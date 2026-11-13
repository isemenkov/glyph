# Change 075 Implementation Plan — Nerd Font icons

The UI marks drawn today with plain font glyphs and text tags (the
gutter's `●` for every diagnostic, `[+]` and `[RO]` in the tab bar and
status bar, the two-letter completion kinds `fn`, `va`, …) become Nerd
Font icons. The codicon block of Symbols Nerd Font Mono is bundled, so
the icons show with any `font-family`; `icons = false` in
`config.toml` brings back today's text marks.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#fonts) (bundled
font, fallback), [ui.md](../../architecture/ui.md) (gutter, tab bar,
status bar, popups, dashboard),
[config.md](../../architecture/config.md#configtoml).

## Scope recap

In scope:

- **Bundled icon font**: the codicon block, U+EA60–U+EC84 (`cod-add`
  to `cod-new_session` in `glyphnames.json` 3.5.1), of
  `SymbolsNerdFontMono-Regular.ttf` from the Nerd Fonts v3.5.1
  release, cut with `pyftsubset` by `docker/icons-subset.sh`, compiled
  in with `include_bytes!` beside JetBrains Mono, with its license
  files. The whole block, not only the icons used now, so later
  changes (git, explorer) pick icons without a new cut.
- **Fallback**: `IconFallback`, a `cosmic-text` `Fallback` that
  returns the platform lists with `Symbols Nerd Font Mono` put first
  in `common_fallback`. `cosmic-text` 0.19.0 tries the `font-family`
  face first, then script fallbacks (none for private-use chars), then
  the common list, and only then every loaded font in database order.
  So a user's own Nerd Font draws its icons, and any other font falls
  back to the bundled face, never to whichever system font happens to
  cover the codepoint.
- **Icon table** `crates/glyph-ui/src/icons.rs`: `Icon` enum with
  `glyph()` (the Nerd Font char) and `text()` (today's mark), and
  `Icon::show(self, icons: bool) -> &'static str`.
- **Where icons replace text** (codepoints from `glyphnames.json`
  3.5.1):

  | Place | Today | Icon |
  |---|---|---|
  | Gutter, error | `●` | `cod-error` U+EA87 |
  | Gutter, warning | `●` | `cod-warning` U+EA6C |
  | Gutter, info | `●` | `cod-info` U+EA74 |
  | Gutter, hint | `●` | `cod-lightbulb` U+EA61 |
  | Tab bar, status bar: modified | `[+]` | `cod-circle_filled` U+EA71 |
  | Tab bar, status bar: read-only | `[RO]` | `cod-lock` U+EA75 |
  | Dashboard, before each recent project | nothing | `cod-folder` U+EA83 |

  Gutter icons keep the severity's color, bar icons the bar's text
  color. Mark letters in the gutter stay letters. The mark sits where
  the text mark sits today, separated by one space.
- **Completion kinds**: LSP `CompletionItemKind` to codicons, the
  mapping VS Code uses (the codicon aliases resolved to their glyph):

  | Kind | Icon | Kind | Icon |
  |---|---|---|---|
  | 1 Text | `symbol_key` U+EA93 | 14 Keyword | `symbol_keyword` U+EB62 |
  | 2 Method | `symbol_method` U+EA8C | 15 Snippet | `symbol_snippet` U+EB66 |
  | 3 Function | `symbol_method` U+EA8C | 16 Color | `symbol_color` U+EB5C |
  | 4 Constructor | `symbol_method` U+EA8C | 17 File | `symbol_file` U+EB60 |
  | 5 Field | `symbol_field` U+EB5F | 18 Reference | `references` U+EB36 |
  | 6 Variable | `symbol_variable` U+EA88 | 19 Folder | `folder` U+EA83 |
  | 7 Class | `symbol_class` U+EB5B | 20 EnumMember | `symbol_enum_member` U+EB5E |
  | 8 Interface | `symbol_interface` U+EB61 | 21 Constant | `symbol_constant` U+EB5D |
  | 9 Module | `symbol_namespace` U+EA8B | 22 Struct | `symbol_structure` U+EA91 |
  | 10 Property | `symbol_property` U+EB65 | 23 Event | `symbol_event` U+EA86 |
  | 11 Unit | `symbol_ruler` U+EA96 | 24 Operator | `symbol_operator` U+EB64 |
  | 12 Value | `symbol_enum` U+EA95 | 25 TypeParameter | `symbol_parameter` U+EA92 |
  | 13 Enum | `symbol_enum` U+EA95 | other, none | blank cell |

  With icons the kind column is one cell plus one space (today two
  cells plus one); labels, matches and details shift with it.
  `kind_tag` in `glyph-editor` stays as the text form.
- **Config** `icons` (`true`, `false`; default `true`), applied on
  live reload like the other keys; a wrong type is the usual config
  error naming the key.
- **Docs**: `render.md` (fonts, fallback, hashes, licenses), `ui.md`
  (each mark), `config.md` (`icons` row), `CHANGELOG.md`.

Out of scope:

- File-type icons by extension or name (Seti, Devicons, Material
  Design): picker rows, tabs, the explorer of change 073.
- Icons for the git marks of changes 061, 067, 070 and the explorer's
  `▸`/`●` of 073: those plans are not landed; each picks from `Icon`
  (the bundled block already holds `cod-diff_*`, `cod-git_*`,
  `cod-chevron_*`, `cod-folder_opened`) when implemented.
- Typographic marks: `…`, markup bullets `•`, quote bar `│`, rule `─`.
- Other Nerd Font sets (Font Awesome, Material Design, Octicons).
- Per-kind colors in the completion menu, per-icon overrides in
  config or themes, new theme color keys.

## Sources of truth

- Nerd Fonts release v3.5.1 (2026-08-21),
  `NerdFontsSymbolsOnly.tar.xz` (SHA-256
  `01172f37db8543edb102e5cb5c64101c9f4686630804d49b419aa07b23a69996`):
  `SymbolsNerdFontMono-Regular.ttf` and the license file inside it.
- `glyphnames.json` at v3.5.1 for every codepoint above; Nerd Fonts
  `license-audit.md` (codicons CC BY 4.0).
- `@vscode/codicons` `LICENSE` (CC BY 4.0) for attribution wording;
  VS Code's completion kind to codicon mapping.
- LSP 3.17 `CompletionItemKind` (1–25).
- `cosmic-text` 0.19.0: `Fallback`, `PlatformFallback`,
  `FontSystem::new_with_locale_and_db_and_fallback`,
  `FontFallbackIter::next_item` (order: default family, script,
  common, all others).
- `fonttools` `pyftsubset`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Icon source | Bundle a subset of Symbols Nerd Font Mono | Shows on any system and any `font-family`; relying on an installed Nerd Font shows tofu for most users and differs per machine |
| Subset vs. whole font | The whole codicon block U+EA60–U+EC84 | Whole font is 2.25 MB compressed and mixes a dozen licenses (Font Awesome, MDI Apache 2.0, Font Logos unlicensed); codicons cover diagnostics, LSP kinds, git and files under one artwork license; one block, so later changes need no new cut |
| Mono vs. Propo variant | Mono | One icon is one cell, so the gutter sign cell and the char-counting `cells` helpers stay correct |
| Choosing the icon face | `IconFallback` with the bundled family first in the common list | Verified in `cosmic-text` source: common list comes before the any-font scan, after the primary family; no per-span family attrs, line-cache key unchanged; a user Nerd Font still wins |
| Subset reproducibility | `docker/icons-subset.sh` downloads the pinned archive, checks its SHA-256, runs `pyftsubset --unicodes=U+EA60-EC84` in a throwaway `python` container; input and output hashes and size go in `render.md` | Regenerable by anyone, no Python in the dev image, no unverified download |
| Licenses shipped | The archive's license file as-is plus `Codicons-LICENSE` (CC BY 4.0) with the attribution line in `render.md` | The Nerd Fonts `LICENSE` says patched fonts are OFL 1.1 while the audit lists Symbols Only as MIT; shipping the file from the archive itself settles which applies, CC BY needs attribution |
| Completion mapping | VS Code's kind to codicon mapping | Users know it; every LSP kind gets an icon; Method, Function and Constructor share one as in VS Code |
| Opt-out | `icons = false` restores today's marks exactly | Screen readers, unusual scaling, preference for text; keeps text output testable |
| Default | `icons = true` | The request is to use icons instead of glyphs |
| Experiment or core | Core, no `[experimental]` | Replaces existing marks rather than trying a new feature, and the opt-out covers users who dislike it |
| Colors | Existing ones (severity colors, bar and popup colors) | No new theme keys needed |
| Version bump | Next patch (untagged) | New backwards-compatible feature; marks change look, no config key, command, keybinding or behaviour changes |

## Files created / modified

Created:

- `crates/glyph-render/fonts/SymbolsNerdFontMono-Codicons.ttf`,
  the archive's license file (kept under its own name),
  `crates/glyph-render/fonts/Codicons-LICENSE`.
- `docker/icons-subset.sh`.
- `crates/glyph-ui/src/icons.rs`.

Modified:

- `crates/glyph-render/src/text.rs`: load the icon face in `new` and
  `bundled_only`; `IconFallback`; tests.
- `crates/glyph-config/src/config.rs`: `icons` key, `KEYS` list in
  tests.
- `crates/glyph-ui/src/component.rs` (options carry `icons`),
  `gutter.rs`, `tab_bar.rs`, `status_bar.rs`, `popup.rs`,
  `dashboard.rs`, `lib.rs`.
- `crates/glyph/src/app.rs`: pass `icons` into the UI options.
- `Cargo.toml` (version), `CHANGELOG.md`, `docs/roadmap.md`,
  `docs/architecture/render.md`, `ui.md`, `config.md`.

## Phase A — Font and fallback

Write and run `docker/icons-subset.sh`, commit the subset and license
files, record hashes and size. `TextSystem` loads the face after
JetBrains Mono (both constructors) and builds its `FontSystem` with
`IconFallback`. Measure system-font load and first frame before and
after.

## Phase B — Icon table and config

`Icon` enum with `glyph()`, `text()`, `show()`, and the kind mapping
`Icon::for_kind(u32)`. `icons` key with validation and default; UI
options gain `icons`.

## Phase C — UI marks

Gutter severity signs, tab bar and status bar marks, completion kind
column, dashboard folders, each through `Icon::show`.

## Phase D — Docs

`render.md` (icon face, `IconFallback`, hashes, licenses and
attribution), `ui.md` (what each mark shows in both modes),
`config.md` (`icons` row), changelog, roadmap row, plan status.

## Tests

- `text.rs`, `bundled_only`: every `Icon` glyph shapes to a non-zero
  glyph id from the `Symbols Nerd Font Mono` face, at the cell width
  of `0` (one cell); the first and last codepoint of the block are in
  the face (catches a short cut).
- `text.rs`: `IconFallback::common_fallback` starts with the icon
  family and then holds the platform list unchanged; with
  `font-family` set to a missing family (monospace path) icons still
  come from the icon face.
- `icons.rs`: every glyph is one char in U+EA60–U+EC84; every `text()`
  equals today's mark (`●`, `[+]`, `[RO]`, `kind_tag`); all 25 kinds
  map, others blank.
- `gutter.rs`, `tab_bar.rs`, `status_bar.rs`, `popup.rs`,
  `dashboard.rs`: existing tests run with `icons = false` and stay
  unchanged; new ones with `icons = true` check the chars and that
  widths, alignment and cuts (`…`) still hold (tab names cut at the
  left keep the mark; menu rows keep the detail column).
- `config.rs`: `icons` parses, wrong type gives the usual message,
  missing means `true`, reload switches it.
- By hand in `make run`: gutter, tabs, status bar, completion menu,
  dashboard at `font-size` 14 and 24, with JetBrains Mono and with a
  system Nerd Font family.

## Definition of done

- Icons show in the gutter, tab bar, status bar, completion menu and
  dashboard with the default config, with a non-Nerd font and with a
  missing family; `icons = false` shows today's marks.
- Version raised one patch in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` under **Added**: "Nerd Font
  icons for diagnostics, modified and read-only marks, completion
  kinds and recent projects, from a bundled icon font; `icons = false`
  keeps the text marks."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- The monospace fallback path (missing `font-family`) picks the
  monospace face covering most chars of each word; the subset must
  keep the source's `post.isFixedPitch` and widths so `fontdb` sees it
  as monospaced. Checked by the missing-family test.
- Words mixing text and an icon with no space are shaped from one
  face per run; every mark is placed after a space, so this does not
  arise in the UI, but check the tab bar cut path.
- Mono glyphs are drawn inside one cell and may read small at 14 px;
  judge in the hand check. A Propo face would break one-cell columns,
  so it is not a fallback for this change.
- Licenses: read the license file in the archive before committing;
  if it differs from both OFL 1.1 and MIT, stop and ask. `cargo deny`
  does not see font files.
- Startup: the extra face must not move first-frame time; compare with
  the `render.md` measurements.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A Symbols Nerd Font Mono icon is one cell wide | The cut face's glyphs are 1 em square (2048 of 2048 units, 1.67 JetBrains Mono cells); `TextSystem` measures `cod-error` against `cell_width` and, when they differ, shapes chars of U+EA60–U+EC84 in an `Attrs::metrics` span at `font-size × cell / advance`, so each icon is one cell in any family; a family whose icons already are one cell is left alone | Symbols Only has no base font, so its Mono variant is square; scaling per span fits every family, unlike rescaling the subset to JetBrains Mono's 0.6 em or giving icons two cells. Asked; the maintainer said to take the best option |
| No new dependency | `unicode-script` 0.5.9 in `[workspace.dependencies]`, used by `glyph-render` | `Fallback::script_fallback` takes `unicode_script::Script`, which `cosmic-text` does not re-export; already in the tree at that version, so no new package |
| The archive's license file kept under its own name | `NerdFonts-LICENSE` (the archive's `LICENSE`, MIT) and `Codicons-LICENSE`, which `docker/icons-subset.sh` downloads from `microsoft/vscode-codicons` v0.0.45 and checks by SHA-256 | A bare `LICENSE` beside JetBrains Mono and its `OFL.txt` would read as the license of the whole folder; the script regenerates both |
| `text.rs` checks every `Icon` glyph | `text.rs` checks the first, last and `cod-error` codepoints (face, glyph id, one cell, at 14 and 24 px, with a missing family) and a color span over an icon; the every-`Icon` check is in `icons.rs` | `glyph-render` cannot see `Icon` in `glyph-ui` |
| UI options carry `icons` | Also `TabBar::labels(editor, tabs, icons)` and `StatusBar::texts(editor, view, icons)` take it; `Icon::Kind(u32)` holds a completion kind, a blank cell outside 1–25 | Both are public and called by tests without a frame |
| `icons` applied on live reload | Applied at start like every other key | Reload while running is S34, not landed; `apply` over a config is tested |
| Existing UI tests run with `icons = false` | The scene harness starts from `TEXT_MARKS` (the default options with text marks); new tests turn icons on with `Case::icons` | Keeps every existing snapshot byte for byte |
| Hand check in `make run` | Not done in this change's session | No display in the session; left for the maintainer |

## Status

Planned 2026-11-07. Landed 2026-11-13 as 0.4.4 (untagged): bundled
codicon face (154 752 bytes) with `IconFallback` and one-cell scaling,
`Icon` table, `icons` key, icons in the gutter, tab bar, status bar,
completion menu and dashboard. `TextSystem::new` 20–23 ms against
45–62 ms before (release, dev image). Hand check in `make run` still
to do.

| Deferred | Why | Where it would go |
|---|---|---|
| File-type icons in pickers and tabs | New feature, needs Seti/Devicons sets and their licenses | Later change, with the file explorer (073) |
| Icons in git and explorer plans (061, 067, 070, 073) | Those plans are not landed | Each picks from `Icon` when implemented |
| Per-kind colors in the completion menu | Needs new theme keys | Later change if asked |
| Per-icon overrides in config or themes | Not asked for | Later change if asked |
