# Change 148 Implementation Plan — `dark` theme replaces Catppuccin Mocha

The maintainer wants Glyph to look like their JetBrains editor scheme,
`Dark.icls` (PhpStorm 2026.3 export, parent `Darcula`, the New UI
"Dark" palette on `#1E1F22`). This change converts it into the built-in
theme `dark`, makes it the default and removes the built-in
`catppuccin-mocha`. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[config.md](../../architecture/config.md#themes) (themes, colors) and
change [032](032-tree-sitter-highlighting.md) (theme files). Font
styles follow in change [149](149-theme-font-styles.md), call and
definition colors in [150](150-call-highlights.md).

## Scope recap

In scope:

- **Theme file** `crates/glyph-config/themes/dark.toml`, every `[ui]`
  key set, `[syntax]` from the scheme's attributes (tables below).
  The `.icls` is converted once by hand; Glyph does not read `.icls`.
- **Built-ins**: `BUILTIN` holds only `dark`; `DEFAULT_THEME` is
  `dark`. `crates/glyph-config/themes/catppuccin-mocha.toml` is
  deleted. `:theme` completion lists `dark` and the user's
  `themes/*.toml` stems.
- **Defaults follow the theme**: `glyph_config::Colors::default()` and
  `glyph_ui::Theme::default()` take the `dark` values, so a user theme
  or `[colors]` table missing a key gets Dark's value.
- **Configs naming Mocha**: `theme = "catppuccin-mocha"` without a
  user file of that name logs `no theme named catppuccin-mocha, using
  dark` (the existing fallback) and draws Dark. A user who wants Mocha
  copies the old file into `themes/`.
- **Colors the scheme lacks**: Glyph keys JetBrains has no attribute
  for (git lanes, code block tints, jump labels, conflict sides,
  scrollbar hit, picker) get values from the scheme's own palette in
  its style: flat greys `#2b2d30`–`#43454a` for surfaces, the scheme's
  accents (keyword `#cf8e6d`, function `#56a8f5`, field `#c77dbb`,
  string `#6aab73`, number `#2aacb8`, link `#548af7`, warning
  `#f2c55c`, error `#f75464`) for marks, and tints of those accents at
  low alpha for backgrounds. No value comes from Mocha. Each is marked
  *style* below.
- **Tests and snapshots**: tests that pin the default or Mocha values
  switch to `dark`; scene, popup and graph snapshots are regenerated
  (color-only diffs) and the nested Rust scene reviewed by eye.
- **Repo**: `Dark.icls` (untracked) deleted after conversion.
- **Docs**: `config.md` (built-in, default, fallback, no Catppuccin
  credit), `CHANGELOG.md`.

Out of scope:

- An `.icls` importer or reading JetBrains schemes at run time.
- Bold and italic: change 149 (the theme gets its styles there).
- Calls in another color than definitions: change 150.
- Effects the renderer has no key for: reassigned-variable underline,
  deprecated strike, `IDENTIFIER_UNDER_CARET` and
  `MATCHED_BRACE_ATTRIBUTES` backgrounds, indent guides, whitespace.
- A light theme, the logo (its light letters already fit a dark
  background).

## Sources of truth

- `Dark.icls` in the repo root (to be deleted), its `<colors>` and
  `<attributes>`. Keys it inherits from `Darcula` are marked
  *Darcula*.
- `crates/glyph-config/src/theme.rs` (`DEFAULT_THEME`, `BUILTIN`,
  tests), `config.rs` (`Colors::default`, tests),
  `crates/glyph-ui/src/theme.rs` (`Theme::default`, built-in test),
  `crates/glyph/src/config_files.rs` and `app.rs` tests,
  `crates/glyph-editor/tests/prompt.rs`.

### `[ui]`

| Key | Value | From |
|---|---|---|
| `background` | `#1e1f22` | `TEXT` background |
| `foreground` | `#bcbec4` | `TEXT` foreground |
| `current-line` | `#26282e` | `CARET_ROW_COLOR` |
| `selection` | `#214283` | *Darcula* `SELECTION_BACKGROUND` |
| `search-hit` | `#114957` | `TEXT_SEARCH_RESULT_ATTRIBUTES` background |
| `cursor` | `#5a5d63` | *style*: the block cursor lies under text, so `CARET_COLOR` `#ced0d6` would hide it; a grey one step above `#43454a` |
| `secondary-cursor` | `#43454a` | `MATCHED_BRACE_ATTRIBUTES` background |
| `status-background` | `#2b2d30` | `LOOKUP_COLOR` / `DOCUMENTATION_COLOR` (New UI panels) |
| `status-foreground` | `#9da0a8` | `BREADCRUMBS_DEFAULT` |
| `status-inactive-foreground` | `#6f737a` | `BREADCRUMBS_INACTIVE` |
| `separator` | `#393b40` | `RIGHT_MARGIN_COLOR` |
| `error` | `#f75464` | `CONSOLE_ERROR_OUTPUT`, `WRONG_REFERENCES_ATTRIBUTES` |
| `warning` | `#f2c55c` | `WARNING_ATTRIBUTES` effect |
| `info` | `#56a8f5` | `LOG_VERBOSE_OUTPUT` |
| `hint` | `#868a91` | *style*: New UI draws hints as quiet grey (`CODE_LENS_BORDER_COLOR`) |
| `picker-background` | `#2b2d30` | `LOOKUP_COLOR` |
| `picker-match` | `#548af7` | `HYPERLINK_ATTRIBUTES` |
| `gutter-background` | `#1e1f22` | none in the scheme: the New UI gutter is the editor background |
| `line-number` | `#4b5059` | `LINE_NUMBERS_COLOR` |
| `line-number-current` | `#a1a3ab` | `LINE_NUMBER_ON_CARET_ROW_COLOR` |
| `mark` | `#b189f5` | `FOLLOWED_HYPERLINK_ATTRIBUTES` (*style*: bookmarks have only a stripe color) |
| `scrollbar` | `#ffffff26` | `ScrollBar.Mac.thumbColor` |
| `scrollbar-focused` | `#ffffff4d` | `ScrollBar.Mac.hoverThumbColor` |
| `scrollbar-hit` | `#72d6d6` | `TEXT_SEARCH_RESULT_ATTRIBUTES` stripe |
| `popup-background` | `#2b2d30` | `DOCUMENTATION_COLOR` |
| `popup-border` | `#43454a` | `METHOD_SEPARATORS_COLOR` |
| `markup-heading` | `#cf8e6d` | *Darcula* Markdown headers (keyword) |
| `markup-code` | `#d5b778` | *style*: the scheme marks code spans by a background Glyph's popups have no key for; tag yellow keeps them apart |
| `markup-link` | `#548af7` | `HYPERLINK_ATTRIBUTES` |
| `signature-active` | `#83acfc` | `INLINE_PARAMETER_HINT_CURRENT` |
| `explorer-dir` | `#dfe1e5` | `BREADCRUMBS_CURRENT` |
| `explorer-error` | `#f75464` | as `error` |
| `panel-background` | `#2b2d30` | New UI tool windows |
| `git-lane-1`…`8` | `#548af7` `#cf8e6d` `#73bd79` `#c77dbb` `#f2c55c` `#2aacb8` `#f75464` `#fa7db1` | *style*: the accents (link, keyword, added, field, warning, number, error, write-search stripe) |
| `git-head` | `#73bd79` | `FILESTATUS_ADDED` |
| `git-branch` | `#548af7` | *style*: link |
| `git-remote` | `#c77dbb` | *style*: field |
| `git-tag` | `#f2c55c` | *style*: warning |
| `diff-added` | `#549159` | `ADDED_LINES_COLOR` |
| `diff-changed` | `#375fad` | `MODIFIED_LINES_COLOR` |
| `diff-deleted` | `#f75464` | *style*, see Decisions (`DELETED_LINES_COLOR` is grey `#868a91`) |
| `diff-added-background` | `#5491592e` | `ADDED_LINES_COLOR` at 18 % |
| `diff-added-word` | `#54915966` | at 40 % |
| `diff-deleted-background` | `#f754641f` | `error` at 12 % |
| `diff-deleted-word` | `#f754644d` | at 30 % |
| `conflict` | `#de6a66` | `FILESTATUS_MERGED_WITH_CONFLICTS` |
| `conflict-ours-background` | `#548af71f` | *style*: link at 12 % |
| `conflict-theirs-background` | `#c77dbb1f` | *style*: field at 12 % |
| `conflict-base-background` | `#868a911a` | *style*: grey at 10 % |
| `code-block-1`…`4` | `#548af724` `#f2c55c14` `#c77dbb24` `#2aacb814` | *style*: cool/warm, strong/light alternating as change 146; reviewed by eye in Phase B |
| `code-block-scope` | `#6f737a` | `WHITESPACES` |
| `jump-label` | `#1e1f22` | background |
| `jump-label-background` | `#cf8e6d` | *style*: keyword |
| `jump-label-preview` | `#868a91` | *style*: grey |
| `jump-target` | `#cf8e6d33` | *style*: keyword at 20 % |

### `[syntax]`

Names the scheme leaves at the text color (`DEFAULT_IDENTIFIER`,
class references, operators, punctuation, parameters, modules) get no
key, so they take `foreground`.

| Key | Value | From |
|---|---|---|
| `attribute` | `#b3ae60` | `DEFAULT_METADATA` |
| `comment` | `#7a7e85` | `DEFAULT_LINE_COMMENT` |
| `comment.documentation` | `#5f826b` | `DEFAULT_DOC_COMMENT` |
| `constant` | `#c77dbb` | `DEFAULT_CONSTANT` |
| `constant.builtin` | `#cf8e6d` | keyword (`true`, `None`) |
| `escape` | `#cf8e6d` | `DEFAULT_VALID_STRING_ESCAPE` |
| `function` | `#56a8f5` | `DEFAULT_FUNCTION_DECLARATION` (calls too until change 150) |
| `keyword` | `#cf8e6d` | `DEFAULT_KEYWORD` |
| `label` | `#32b8af` | `KOTLIN_LABEL` |
| `number` | `#2aacb8` | `DEFAULT_NUMBER` |
| `property` | `#c77dbb` | `DEFAULT_INSTANCE_FIELD` |
| `string` | `#6aab73` | `DEFAULT_STRING` |
| `string.special` | `#42c3d4` | `JS.REGEXP` |
| `string.special.key` | `#cf8e6d` | `PROPERTIES.KEY` |
| `tag` | `#d5b778` | `HTML_TAG_NAME` |
| `type.builtin` | `#cf8e6d` | keyword (primitive types are keywords in JetBrains) |
| `type.parameter` | `#16baac` | `TYPE_PARAMETER_NAME_ATTRIBUTES` |
| `variable.builtin` | `#cf8e6d` | keyword (`self`, `this`) |

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | A built-in theme and default, no new behaviour to try |
| Shape | `dark` the only built-in theme and the default; `catppuccin-mocha` removed | Maintainer's choice |
| Name | `dark` | The scheme's own name; a user `themes/dark.toml` still wins as for any built-in |
| Colors the scheme lacks | Drawn from the scheme's palette in its style, never from Mocha | Maintainer's choice; one palette throughout |
| Defaults for missing keys | `Colors::default()` / `glyph_ui::Theme::default()` become Dark | The documented rule is "a missing key takes the default theme's" |
| `diff-deleted` | Red `#f75464`, not the scheme's grey `#868a91` | Glyph also colors deleted and conflicted files and deleted word spans with it; grey reads as "unchanged" there |
| `gutter-background` | Editor background, no tint | What the scheme and New UI do |
| Opaque `selection` and `search-hit` | As the scheme | Both are drawn under text; opaque is what the scheme shows |
| Snapshots | Regenerated with Dark | No Mocha left to pin them to; the diffs are color-only and the nested Rust scene is reviewed by eye |
| `.icls` | Deleted after conversion, not committed | Maintainer's choice; the TOML is the source |
| Version bump | Next minor, untagged; changelog **Breaking:** under Changed and Removed | Changes the default theme and fallback colors and removes a built-in theme name configs use |

## Files created / modified

Created:

- `docs/plans/changes/148-dark-theme.md` (this file)
- `crates/glyph-config/themes/dark.toml`

Deleted:

- `crates/glyph-config/themes/catppuccin-mocha.toml`
- `Dark.icls` (untracked)

Modified:

- `crates/glyph-config/src/theme.rs` (`DEFAULT_THEME`, `BUILTIN`,
  doc comments, tests), `config.rs` (`Colors::default`, its doc
  comment and tests)
- `crates/glyph-ui/src/theme.rs` (`Theme::default`, doc comment, test)
- `crates/glyph-ui/src/picker.rs`, `dock_pane.rs` unit tests if they
  pin colors; `crates/glyph-ui/tests/*.rs` and `tests/snapshots/`
- `crates/glyph/src/config_files.rs`, `app.rs` tests
- `crates/glyph-editor/tests/prompt.rs` (`:theme` completion)
- `crates/glyph-bench/benches/*` only if they pin Mocha values
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/config.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Theme and defaults

1. `dark.toml` from the tables above; `BUILTIN`, `DEFAULT_THEME`;
   delete the Mocha file.
2. `Colors::default()` and `glyph_ui::Theme::default()` to Dark.
3. Tests in `glyph-config`, `glyph-ui`, `glyph`, `glyph-editor`.

## Phase B — Look

1. Regenerate snapshots; render the nested Rust scene to PNG with a
   throwaway test (not kept, as in change 146) and review by eye:
   code block tints, selection over current line, diff and conflict
   backgrounds, popups, picker. Adjust *style* values; record changes
   in Deviations.

## Phase C — Finish

1. Docs, changelog, version; delete `Dark.icls`; `make ci`.

## Tests

- `glyph-config`: the built-in parses and sets every `[ui]` key;
  `dark` resolves to `Colors::default()` and `Theme::default()`;
  `builtin_names` is `["dark"]`; `dark`'s `keyword` is `#cf8e6d`;
  `builtin("catppuccin-mocha")` is `None`.
- `glyph-ui`: `Theme::default()` equals the theme built from
  `Colors::default()` (existing test, new values); snapshots.
- `glyph`: default settings are Dark with its syntax colors; unknown,
  non-file-name and `catppuccin-mocha` themes log `…, using dark`.
- `glyph-editor`: `:theme` completion offers `dark` and user stems.

## Definition of done

- `dark` the only built-in and the default; `make ci` passes.
- `Dark.icls` and the Mocha file gone.
- `Cargo.toml` version one minor up; `CHANGELOG.md`: Changed
  **Breaking:** new default theme and fallback colors; Removed
  **Breaking:** built-in `catppuccin-mocha` (configs naming it get
  Dark; a copy in `themes/` brings it back). Roadmap row `done`;
  `config.md` updated.

## Open risks to watch during implementation

- Opaque selection hides the code block tint under it; translucent
  `#2142838c` is the fallback if it looks wrong over tints.
- `#5a5d63` block cursor on `#214283` selection may be hard to see;
  check in Phase B.
- Without a gutter tint the gutter's edge is only the spacing of
  change 145.
- Some captures (`comment.documentation`, `type.parameter`) may not
  be emitted by every grammar; then they fall back and nothing breaks.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Plain captures take `foreground` with no key | `glyph-ui`'s bundled-theme test lists them as plain: `constructor`, `module`, `module.builtin`, `operator`, `punctuation.*`, `type`, `variable.parameter` (beside `embedded`, `variable`) | The test required every capture colored; explicit keys equal to the text color would ignore a user's `[colors] foreground`. Maintainer's choice |
| `:theme` completion test offers `dark` and user stems | Test names changed to `solar-dark`, `solar-light`, `tokyo`; `dark` checked in the `:theme` message test | The completion test only needs names with a common prefix; the binary's `theme_names` test covers `dark` |
| Docs: `config.md` | Also `ui.md` (`Theme::default()`) and `testing.md` (default color test) | They named Mocha as the default |
| Phase B adjustments | None; scenes rendered at scale 2 (nested blocks, selection over tints, search hit, conflict, diff3, inline changes, picker) all legible | |

## Status

Done in 0.9.0 (untagged). `cargo deny` first failed on advisory
RUSTSEC-2026-0543 (`chrono` unmaintained, through `trash`), which was
not from this change; change [151](151-trash-jiff.md) resolved it and
`make ci` then passed in full.

| Deferred | Why | Where it would go |
|---|---|---|
| Italic constants, static members, doc comments | Styles unread (change 032) | Change [149](149-theme-font-styles.md) |
| Call vs declaration function colors | Captures do not tell them apart | Change [150](150-call-highlights.md) |
| Identifier-under-caret and matched-brace backgrounds | No such feature or key | Their own changes |
