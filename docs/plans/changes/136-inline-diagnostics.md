# Change 136 Implementation Plan — Inline diagnostics

Show language server diagnostics inside the text, as lsp_lines,
Neovim 0.11's `virtual_lines` / `virtual_text` and Helix's
`inline-diagnostics` do. Two placements, each with its own severity
threshold:

- **Rows under the line.** The primary cursor's line gets its
  diagnostics on read-only rows below it. Each row has a connector
  (`└─`, `├─`, `│`) that points at the diagnostic's column. Messages
  are wrapped to the view's width. Optionally every line gets them.
- **After the line.** Other lines get the most severe message after
  their text, on one row, cut at the pane's edge.

One `[diagnostics]` table in `config.toml` sets both. One command,
`toggle_inline_diagnostics` on `space t d`, flips them for the run.
Underlines, gutter signs, scrollbar ticks, the minibuffer line, the
hover popup and the Problems panel stay as they are.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [034](034-lsp-foundation.md) (diagnostics),
[064](064-virtual-rows.md) (virtual rows),
[ui.md](../../architecture/ui.md),
[editing-model.md](../../architecture/editing-model.md),
[config.md](../../architecture/config.md),
[lsp.md](../../architecture/lsp.md).

## Scope recap

In scope:

- **Config** `[diagnostics]` table in `config.toml`, applied on
  [reload](../../architecture/config.md#reload):
  - `cursor-line`: lowest severity shown on rows under the primary
    cursor's line, or `off`. Default `warning`.
  - `other-lines`: the same for every other line, or `off`.
    Default `off`.
  - `end-of-line`: lowest severity shown after a line's text, or
    `off`. Default `warning`.
  - Values: `error`, `warning`, `info`, `hint`, `off`. Any other word
    names the list: `diagnostics.cursor-line: "warn" is not a
    severity, use error, warning, info, hint or off`.
- **Rows under the line** (`glyph-editor`, block provider):
  - A new `BlockSource::Diagnostics`, ordered before `GitDiff` so the
    rows sit right under their line, above the old lines of a hunk
    that starts on the next line.
  - For line `L`, the block is above `L + 1`. For the last line it is
    the past-the-end block of 064.
  - The diagnostics of `L` are the ones that start on `L` and pass the
    threshold for that line (`cursor-line` for the primary cursor's
    line of the view, `other-lines` for the rest).
  - Layout (lsp_lines' shape). Each diagnostic gets a start column `c`
    in cells. Tabs are expanded to the renderer's tab width (the
    `TAB_WIDTH` the binary hands to `glyph-render`, passed to the
    editor). Other graphemes count by `unicode-width`. Diagnostics are
    laid out rightmost first:
    ```text
    let total = parse(input) + offset;
                │              └─ cannot add `&str` to `u32` rustc E0369
                └─ unused variable: `input` rustc unused_variables
    ```
    - First row of a diagnostic: `│` at the column of each diagnostic
      still to come (left of it), then `└─ ` at its own column.
    - Two diagnostics at the same column: the upper one gets `├─ `.
      The `│` then continues down to the last one.
    - The message follows the connector. Then, in the dim role, its
      source and code as in `Diagnostic::summary`.
    - Message lines past the first, and wrapped parts, go on more rows.
      Each one keeps the `│` of the diagnostics still to come, and is
      indented to the text after the connector.
    - Wrapping is at word boundaries, to the view's width in cells,
      with at least 24 cells for the text. When the column leaves less
      than that, the connector moves left to `width - 27` (the
      underline still marks the exact place).
    - At most 8 rows per diagnostic. The 8th ends with `…`.
  - Colors: connectors and message in `Role::Severity(severity)`,
    source and code in `Role::Dim`. No row background.
  - Rebuilt when any of these changes: the document's diagnostics
    stamp, its version, the primary cursor's line, the view's width,
    the config, the toggle. The key is kept per view, as
    `changes_key` is for 065.
  - **Insert mode freezes them.** While the focused view is in insert
    mode its diagnostics blocks are not rebuilt. They keep their lines
    through edits, as 064 blocks do. The view is rebuilt when insert
    mode ends. Diagnostics that arrive while typing therefore never
    move the text under the cursor. Unfocused views keep updating.
  - Each view showing a document gets its own blocks, from its own
    primary cursor.
- **After the line** (`glyph-ui`, pane):
  - For each visible line row: the diagnostics starting on it that pass
    `end-of-line`. The most severe is shown (the first by start among
    equals).
  - The text is the severity's icon (`cod-error`, `cod-warning`,
    `cod-info`, `cod-lightbulb`; `●` with `icons = false`), a space,
    and the message's first line. ` (+N)` follows when N more on the
    line pass the threshold.
  - Placed two cells after the line's last char, in the severity color
    at 70 % alpha. Cut with `…` at the text area's right edge. Not
    drawn when fewer than 8 cells are left.
  - Not drawn on a line whose diagnostics show on rows under it, so
    one message is never shown twice. Not drawn on the primary cursor's
    line in insert mode, where it is stale and in the way of typing.
  - Shaped and cached like other lines (`Lines`), one `TextRun` each.
    Unfocused panes draw them too.
- **Toggle** `toggle_inline_diagnostics`:
  - Flips both placements in every view for the rest of the run.
  - Message `inline diagnostics shown` / `inline diagnostics hidden`.
  - Bound to `space t d`, under the toggle prefix `space t`.
  - Not kept in sessions; a config reload does not reset it.
- **Docs**: `ui.md` (pane), `editing-model.md` (virtual rows source,
  command), `config.md` (`[diagnostics]`), `lsp.md` (pointer),
  `workspace.md` (`unicode-width`), `CHANGELOG.md`.

Out of scope:

- Inlay hints and other virtual text inside a line.
- Row backgrounds tinted by severity (Error Lens style); can follow
  with theme keys.
- Related information (`relatedInformation`) as extra rows.
- Rule docs links and copying a diagnostic: change
  [137](137-diagnostic-docs.md).
- Ignore-rule comments (nvim-rulebook): servers offer them as code
  actions (`space a`).
- A list panel like trouble.nvim: the Problems panel of change 080.

## Sources of truth

- lsp_lines.nvim (`render.lua`): connector shapes, rightmost first,
  same-column stacking.
- Neovim 0.11 `vim.diagnostic.config({ virtual_lines = { current_line
  = true }, virtual_text = … })`: the split between rows under the
  cursor line and text after other lines.
- Helix 25.01 `[editor.inline-diagnostics]` (`cursor-line`,
  `other-lines`) and `end-of-line-diagnostics`: per-placement severity
  thresholds.
- Changes 034, 064, 065 (block provider shape: `sync_change_blocks`,
  per-view key).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's choice |
| Placements | Both: rows under the cursor line, text after other lines | Rows show whole messages where you look; text after lines shows the rest of the file without moving rows. Neovim and Helix converged on this split |
| One change or two | One plan, two phases (rows, then text after lines) | One config table and one toggle; each phase reviews alone |
| Rows above `L + 1`, not a new "below" kind | Reuse 064 blocks | Same rows, scroll and cursor rules; no new row kind |
| Source order | `Diagnostics` before `GitDiff` in `BlockSource` | `RowMap`'s `BTreeMap` merges by source order; the message must touch its line |
| Insert mode | Freeze the rows; text after lines updates, hidden on the cursor line | Rows appearing while typing move the text under the cursor, the main complaint about lsp_lines |
| Cursor line of which cursor | Primary only | One block, few row shifts with many cursors |
| Column counting | Cells: tabs to the renderer's tab width, graphemes by `unicode-width` | Matches the monospace grid. A fallback font for wide chars may differ by a fraction; exact x positions would need a new row kind for little gain |
| Dependency `unicode-width` | Add to `[workspace.dependencies]` at the version already in `Cargo.lock` (0.2.x, pulled in today by other crates) | No new crate is built. Std has no display width; hand-rolled east-asian tables go stale |
| Defaults | `cursor-line = "warning"`, `other-lines = "off"`, `end-of-line = "warning"` | Errors and warnings show without being asked; hints and infos stay in the popup and panel, so the file does not fill up |
| Text after lines color | Severity color at 70 % alpha, no new theme keys | Reads as an annotation, not code; themes already set the severity colors |
| Key | `space t d` | The toggle prefix `space t` of change [143](143-keymap-after-119.md); `d` for diagnostics |
| Version bump | Next patch, untagged | New feature, backwards compatible (before 1.0) |

## Files created / modified

Created:

- `docs/plans/changes/136-inline-diagnostics.md` (this file)
- `crates/glyph-editor/src/inline_diagnostics.rs` (layout, provider,
  toggle command)

Modified:

- `crates/glyph-config/src/config.rs` (`[diagnostics]`, `Threshold`),
  default `config.toml` comments if it lists keys
- `crates/glyph-config/src/default_keymap.toml` (`space t d`)
- `crates/glyph-editor/src/rows.rs` (`BlockSource::Diagnostics`),
  `editor.rs` (sync from `take_requests`, settings, tab width),
  `view.rs` (key), `lib.rs`, `commands.rs` (command table)
- `crates/glyph-ui/src/pane.rs` (text after lines), `lines.rs` if a
  push needs an origin
- `crates/glyph/src/app.rs` (settings and tab width into the editor)
- `crates/glyph-bench/benches/virtual_rows.rs` (diagnostics case)
- `Cargo.toml` (`unicode-width`, version), `Cargo.lock`
- `docs/architecture/ui.md`, `editing-model.md`, `config.md`,
  `lsp.md`, `workspace.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Rows under the line

1. `[diagnostics]` config with parse errors and reload.
2. Layout function: diagnostics of a line → `Vec<VirtualRow>` (pure,
   unit tested).
3. Provider: `BlockSource::Diagnostics`, per-view key, insert-mode
   freeze, cursor-line and other-lines thresholds.
4. `toggle_inline_diagnostics`, `space t d`.

## Phase B — After the line

1. Per visible line: the shown diagnostic and its count, skipping lines
   with rows and the insert-mode cursor line.
2. Shaping, placement, cut with `…`, color.
3. Docs, changelog, version, roadmap, plan status.

## Tests

- Config: each value, `off`, a wrong word's message, defaults, reload
  applies.
- Layout: one diagnostic; two columns (rightmost first, `│` kept);
  same column (`├─`); tab before the column; a wide char before it;
  a multi-line message; wrapping; the 8-row cap with `…`; a column
  near the right edge moving left; an empty diagnostic at line end;
  source and code spans.
- Provider: block above `L + 1`; last line gives the past-the-end
  block; threshold filtering per placement; the cursor moving to
  another line moves the block; `other-lines` gives blocks for every
  line; rows sit above a git diff block on the same line; two views
  of one document get their own blocks; toggle off clears them.
- Insert freeze: diagnostics arriving in insert mode leave the blocks
  alone; leaving insert mode rebuilds them; the top row stays put.
- Scene snapshots: cursor-line rows; text after lines (one, `(+N)`,
  cut, too little room); none on the rows' line; none on the cursor
  line in insert mode; `icons = false`.
- Bench: `virtual_rows` gains rebuilding 10 000 diagnostics with
  `other-lines` on.
- `make ci`.

## Definition of done

- Rows under the cursor line and text after other lines show as above,
  set by `[diagnostics]`, flipped by `toggle_inline_diagnostics`.
- Version is the next patch; `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "Diagnostics show inline: the cursor
  line's on rows under it pointing at their column, other lines' after
  their text; `[diagnostics]` in `config.toml` sets each placement's
  lowest severity, `toggle_inline_diagnostics` (`space t d`) flips them."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Moving the cursor with `j` / `k` over lines with diagnostics adds and
  removes rows under the cursor line, so lines below move. This is the
  same in Helix and Neovim. If it reads badly in practice, the
  fallback is to show rows only after the cursor rests (a short delay).
  Ask before switching.
- Horizontal scroll (change 124) shifts virtual rows with the text, so
  connectors stay aligned. Text after lines must use the same offset.
  Whichever of 124 and 136 lands second wires it.
- Soft wrap (change 125) must place the rows after a wrapped line's
  last row and take columns per wrapped row. 125 lands after this one
  or takes it into account.
- `other-lines` in a file with thousands of diagnostics builds one
  block per line on every change outside insert mode; the bench case
  watches it.
- Grapheme width from `unicode-width` and the font's advance can
  disagree for emoji and fallback glyphs: connectors may be off by a
  cell on such lines.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The binary passes `TAB_WIDTH` to the editor | Already done: `Editor::tab_width`, set from `TAB_WIDTH` since before this change | Nothing to add |
| Rebuilt from `take_requests` | Also from `set_diagnostics`, a view resize and a rewrap | The binary does not take requests after a server's diagnostics or a resize, so rows would wait for the next key |
| Rebuilt when the cursor line changes | Only when `cursor-line` and `other-lines` differ | The cursor line then changes nothing; `j` / `k` with both set stay cheap |
| Soft wrap (125) takes columns per wrapped row | Done here: a wrapped line's column counts from the start of the row holding the diagnostic | 125 landed first |
| Source and code after the message | After the message's first line, as `Diagnostic::summary` puts them | Rows of a multi-line message read like the minibuffer line |
| Scene snapshots of the older diagnostics tests | Those tests hide inline diagnostics (`set_inline_diagnostics_shown(false)`); new tests cover them | Keeps the gutter, underline, hover and Problems snapshots about what they test |

## Status

Done in 0.11.15 (untagged). `virtual_rows` bench: setting 10 000
diagnostics on a 100 000-line file with `other-lines` on rebuilds the
rows in about 87 ms (median, dev container).

| Deferred | Why | Where it would go |
|---|---|---|
| Severity-tinted row backgrounds | Needs theme keys and a look decided | Follow-up change |
| `relatedInformation` rows | Few servers send it, popup covers it | Follow-up change |
