# Change 132 Implementation Plan — Code blocks

Nested code is hard to follow when its levels are told apart only by a
few spaces of indentation. This change tints every multi-line block of
a document view (a function body, an `impl`, a `match`, a multi-line
argument list) with a background color by its nesting depth, so each
level reads as a box inside its parent, and marks the block holding
the primary cursor with a thin rule down its left edge. Blocks come
from a per-language `blocks.scm` query, with an indentation scan for
buffers without one. The idea comes from block.nvim (depth-colored
boxes) and mini.indentscope (the cursor's scope), redone for a GPU
renderer. On by default, `code-blocks` in `config.toml`, toggled with
`toggle_code_blocks` (`space i`). Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md) (queries, text objects and
indentation), [ui.md](../../architecture/ui.md) (panes, theme) and
[render.md](../../architecture/render.md) (layers, quads, fill cost).

## Scope recap

In scope:

- **Block source, with a grammar** (`glyph-syntax`): a new
  `blocks.scm` query per grammar with one capture, `@block`.
  `code_blocks(syntax, bytes) -> Vec<Range<usize>>` runs it with
  `QueryCursor::set_byte_range(bytes)`, which also matches the nodes
  enclosing the range, so the depth of a block on screen is known
  without walking the file. Captures for Rust, JSON and TOML. Every
  grammar that lands later ships its own `blocks.scm`: changes 120 to
  123 each add theirs if this change lands first, and this change adds
  them for any that landed before it.
- **Block source, without a grammar** (`glyph-editor`): an indentation
  scan for buffers with no grammar, or whose grammar has no
  `blocks.scm`. A block is a header line, the lines after it indented
  deeper (blank lines inside count), and the next line when it has the
  header's indent and starts with a closing bracket or the word `end`.
  These are the rules of the indentation text object in change
  [128](128-more-text-objects.md). Whichever of the two lands first
  writes the scan, and the other reuses it.
- **Blocks for a view** (`glyph-editor`): `Editor::code_blocks(view)
  -> &[CodeBlock]`, where `CodeBlock { lines: RangeInclusive<usize>,
  depth: usize, indent: usize }`. `indent` is the visual width of the
  first line's leading whitespace in cells, with tabs expanded by
  `tab-width`. The rules:
  - Only blocks spanning two or more lines count.
  - Blocks with the same line range are one level: `foo(|x| { … })`
    gives one box, not two.
  - Depth 1 is the outermost block; top-level code has no box.
  - The list is kept per view and rebuilt only when the tree, the text
    revision or the visible lines change.
- **Cursor block**: the innermost block whose lines contain the primary
  cursor's line. On a header line (`fn f() {`) that is the block the
  line opens.
- **Drawing** (`glyph-ui`, pane): the boxes are drawn as `under` quads
  of the pane's layer, in this order:
  1. virtual-row backgrounds;
  2. the current line;
  3. **code blocks**;
  4. git changes and conflicts;
  5. search hits;
  6. selections;
  7. diagnostics;
  8. text and cursors.

  So the current line, selections and hits stay visible, and a tint
  never covers them.
  - **Geometry**: block `d` spans from the top of its first line to the
    bottom of its last, virtual rows between them included. Its left
    edge is `indent × cell − ½ cell`, clamped to the text area's left
    edge. It must also lie at least ¼ cell right of the enclosing
    block's left edge, so a child that opens on its parent's line
    still shows a step. Its right edge is the text area's right edge
    minus `(d − 1) × ½ cell`, so nested boxes read as frames on both
    sides. Edges follow the horizontal scroll of change
    [124](124-horizontal-scroll.md) when it has landed.
  - **Flattened fill**: each row is cut into disjoint spans, one color
    each, so every pixel is filled once whatever the depth. Rows with
    the same span set merge into one quad per span. Quads snap to
    physical pixels like every quad, so there are no seams.
  - **Colors**: four theme keys, `code-block-1` to `code-block-4`, cycle
    by depth (depth 5 uses `code-block-1`). Mocha defaults are low-alpha
    tints of blue, mauve, teal and peach. Green and red are left to the
    diff backgrounds.
  - **Cursor rule**: a 1 px rule in `code-block-scope` runs down the left
    edge of the cursor block, only in the focused view, from its first
    row to its last.
- **Which views**: document views only. The git log view, the
  dashboard, pickers, previews and panels draw no blocks. Diff-inline
  views draw both: the diff tint lies over the block tint.
- **Config**:
  - `code-blocks = true` (bool) in `config.toml`, applied on reload
    (change 117).
  - `toggle_code_blocks` flips it for every view for the rest of the
    run, shows `code blocks on` / `code blocks off` in the status bar,
    and is bound to `space i`.
  - `code-block-1` to `code-block-4` and `code-block-scope` go in the
    theme's `[ui]` and in `[colors]`.
- **Docs**: `syntax.md` (blocks query), `ui.md` (pane drawing order,
  theme keys), `config.md` (key and colors), `editing-model.md` (cursor
  block), `docs/keymap.md`, `CHANGELOG.md`.

Out of scope:

- Textobjects `ii`/`ai` (change 128 owns the indentation object).
- `[i`/`]i` motions to a block's edges (a later change, see deferrals).
- Animation of the cursor rule (mini.indentscope draws it step by step;
  it adds frames and a timer for no reading gain).
- Rounded corners (see Decisions and deferrals).
- Blocks inside injected languages (change 121): the plan for whichever
  lands second runs `blocks.scm` per layer.
- Per-language on/off, a configurable number of levels.

## Sources of truth

- block.nvim (github.com/HampusHauffman/block.nvim,
  `lua/block/block.lua`): every multi-line tree-sitter node becomes a
  box, the right edge is the widest line plus padding growing by
  level, colors step by `percent` from `Normal` with `depth` levels,
  and the whole tree is redrawn on every parse. What it gets wrong
  here: noisy boxes (strings, chains, comments), work that grows with
  the file and with nesting, and terminal fill hacks past end of line.
- mini.indentscope (github.com/nvim-mini/mini.indentscope): the scope
  is the lines indented at least as deep as the cursor, with a border
  line before and after. `try_as_border` gives the body of the header
  under the cursor, and one vertical line is drawn for the cursor's
  scope only.
- Glyph code: `crates/glyph-syntax/src/indent.rs` and
  `queries/*/indents.scm` (the `@indent` list is the starting set for
  `@block`), `object.rs` (query compile once per grammar and kind);
  `crates/glyph-editor/src/indent.rs` (`IndentStyle`, leading
  whitespace), `rows.rs` (virtual rows);
  `crates/glyph-ui/src/pane.rs` (`EditorPane::render`, `Rows`,
  `push_clipped`), `theme.rs`; `crates/glyph-config/src/theme.rs`,
  `config.rs`, `themes/catppuccin-mocha.toml`, `default_keymap.toml`.
- `render.md` measurements: blended fill dominates frame time on Oland
  (200 full-width blended quads were 0.6–1.0 ms over target at 4K).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Block source | A `blocks.scm` query with `@block` captures; the indentation scan without one | Not every multi-line node, which boxes strings and comments as block.nvim does. Not `indents.scm` either: Python's `block` node starts after the header and its indent query needs delimiters, so the two features would pull one query apart. Indentation alone (mini.indentscope) misreads `} else {` and wrapped arguments |
| Depth | Distinct line ranges; same range is one level | A closure in an argument list or a `token_tree` in `{ }` would otherwise add a level with no visible step |
| Right edge | Text area edge minus ½ cell per depth | Stable while typing (block.nvim's widest-line edge jumps when one line grows) and needs no width of lines off screen. Still reads as nested boxes on both sides |
| Fill | Disjoint spans per row as `under` quads | Each pixel once: nested boxes drawn whole cost depth × area of blended fill, which Oland cannot afford at 4K. Quads keep the order under selection and search hits; shapes are drawn after all `under` quads and would cover them |
| Corners | Square | Rounded corners need shapes interleaved with `under` quads and overdraw on rows where blocks start. Square tints read the same at low alpha |
| Colors | Four hue tints at low alpha, cycling | The maintainer likes colors; hues tell levels apart better than lightness steps. Translucent, so the current line shows through. Four levels, like block.nvim's default, before repeating |
| Cursor block | 1 px rule on its left edge, focused view only | mini.indentscope's main gain (where am I) without animation; a fill change would fight the depth color |
| Default | `code-blocks = true` | A core feature the maintainer wants seen; the tints are faint. `false` and `space i` turn it off |
| Key | `space i`, `toggle_code_blocks` | Every command needs a key (`keymap.md` rule 4); `space i` is free and no planned change claims it |
| Version bump | Next patch, untagged | New feature, backwards compatible; nothing a user relies on changes |

## Files created / modified

Created:

- `crates/glyph-syntax/src/block.rs`
- `crates/glyph-syntax/queries/{rust,json,toml}/blocks.scm`
- `crates/glyph-editor/src/code_block.rs`
- `crates/glyph-ui/src/code_block.rs`
- `docs/plans/changes/132-code-blocks.md` (this file)

Modified:

- `crates/glyph-syntax/src/lib.rs`, `grammar.rs` (query registry)
- `crates/glyph-editor/src/editor.rs`, `view.rs`, `commands.rs`,
  `command.rs`, `lib.rs`; `object.rs` if the indentation scan of
  change 128 exists to share
- `crates/glyph-ui/src/pane.rs`, `theme.rs`, `lib.rs`
- `crates/glyph-config/src/config.rs`, `theme.rs`,
  `themes/catppuccin-mocha.toml`, `default_keymap.toml`
- `crates/glyph/src/app.rs` (theme conversion, config apply)
- `crates/glyph-bench` (frame with blocks)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/syntax.md`, `ui.md`, `config.md`,
  `editing-model.md`, `docs/keymap.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Blocks from syntax and indentation

1. `blocks.scm` for Rust (starting from the `@indent` list: blocks,
   declaration and field lists, enum variants, match blocks, arguments,
   parameters, arrays, tuples, `use` lists, token trees), JSON (objects,
   arrays) and TOML (tables as header to last key, arrays, inline
   tables). The query is compiled once per grammar.
2. `code_blocks(syntax, bytes)`: the byte ranges of `@block` captures
   overlapping `bytes`, enclosing ones included; a test checks no other
   capture name is used.
3. The indentation scan, or reuse of change 128's.
4. `CodeBlock` list per view: lines, depth by distinct ranges, indent
   in cells, and the per-view cache keyed by tree generation, text
   revision and visible lines.

## Phase B — Drawing

1. Theme keys and Mocha defaults; `glyph_ui::Theme` fields;
   `Theme::default()` matches the Mocha values (the binary's equality
   test covers them).
2. Geometry and flattening into disjoint row spans; merge equal rows;
   clip to the text area.
3. `EditorPane::render` draws them after the current line; the cursor
   rule in the focused view.

## Phase C — Config, toggle, docs

1. `code-blocks` key, reload; `toggle_code_blocks`, `space i`, status
   message.
2. Docs and changelog.

## Tests

- `glyph-syntax`: Rust `fn` with nested `if` / `match` gives nested
  ranges; a single-line block gives none; a closure in a call gives two
  ranges with the same lines; `} else {` gives two sibling ranges
  meeting on one line; a range in the middle of a long function returns
  the function too; JSON and TOML cases.
- `glyph-editor`: depth by distinct ranges; indentation scan for brace,
  Lua `end` and Python-style text, tabs at `tab-width` 4 and 8, blank
  lines inside; cursor block on a header line, inside, on a closing
  line; cache rebuilt after an edit and a scroll, kept otherwise.
- `glyph-ui`: scene snapshot of a nested Rust snippet; each pixel row
  covered by at most one block quad (no overlap); spans clipped to the
  text area; child opening on its parent's line still steps ¼ cell;
  current line under, selection and search hit over the tints; no
  rule in an unfocused view; nothing drawn with `code-blocks = false`,
  in the git log view or on the dashboard.
- `glyph-config`: keys parse, `[colors]` overrides, reload applies.
- `glyph-bench`: 4K frame of a depth-6 Rust file with blocks on
  against off; key-to-frame on a 100 000-line file scrolled to its
  middle.

## Definition of done

- In a Rust file, every multi-line block shows a tint by depth that
  cycles after four levels, the cursor's block shows a left rule, and
  `space i` turns both off and on; a file without a grammar gets
  blocks by indentation.
- The 4K bench frame with blocks stays under its target on RADV, and
  on Oland the cost of the block quads is under 0.3 ms.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under Added;
  roadmap row `done`; syntax, ui, config, editing-model and keymap
  docs updated.

## Open risks to watch during implementation

- Block colors vs the diff backgrounds and conflict tints (blue and
  mauve are also used for `conflict-ours` and `conflict-theirs`).
  Check a conflict file and a diff view by eye, and lower the alphas if
  they read as one.
- Light themes: low-alpha tints on a light background may need
  different alphas; the keys are per theme, so this is a theme value,
  not code.
- `set_byte_range` on a large tree: enclosing nodes are found by the
  cursor walk, but a 20 000-line function makes every frame re-match
  it. The per-view cache must hold while only the cursor moves.
- Soft wrap (change 125): a wrapped line's rows all belong to its
  blocks; the indent comes from the first row. Whichever lands second
  checks it.
- Virtual rows (conflict markers, log badges) inside a block: covered
  by the block's span, with their own background over the tint.
- Text without a grammar but with mixed tabs and spaces: the scan
  compares visual widths, as change 128 does.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `indent` expands tabs by `tab-width` | `Editor::set_tab_width`, default 4; the binary passes its `TAB_WIDTH`, the one the text layout uses | There is no `tab-width` key; maintainer: "make the best" |
| `code_blocks` runs `blocks.scm` with `QueryCursor::set_byte_range` | `blocks.scm` stays per grammar but is read as a list of node kinds; a `TreeCursor` walk visits only multi-line nodes over the range. A test checks the walk equals the query on every sampled range | The query cursor cost ~3.4 µs per line (0.37 ms per 4K screen per edit or scroll); the walk costs 25 µs per 4K screen. Maintainer: "make the best" |
| `Editor::code_blocks(view) -> &[CodeBlock]` | `Editor::code_blocks(view, lines) -> CodeBlocks { blocks: Arc<[CodeBlock]>, cursor }` | A `RefCell` cache cannot lend a slice; the drawn lines come from the pane, as for highlights. A cursor off the lines looks up its own line's block |
| Scene snapshots show blocks | The UI test harness turns code blocks off; new tests turn them on with `Case::code_blocks()` | Keeps the existing scenes as drawn before this change |

## Status

Done in 0.7.6 (untagged), 2026-11-15. Phases A, B and C landed as
planned with the deviations above: `blocks.scm` for Rust, JSON and
TOML, the indentation scan (change 128 has not landed, so this change
wrote it), the per-view cache, the drawing, theme keys and Mocha
values, `code-blocks`, `toggle_code_blocks` on `space i`, docs and
changelog. Soft wrap (125) and horizontal scroll (124) landed first:
every row of a wrapped line belongs to its line's blocks and the
edges follow the sideways scroll, both tested. `make ci` passes.

Bench (CPU frame, 4K, medians): a screen 580 µs off, 617 µs on; a
key in 100 000 nested lines 692 µs off, 801 µs on (the lookup on a
cache miss 41 µs, of it the walk 25 µs). The remaining UI cost of
the key bench was not cut further.

Not checked by this session, left to the maintainer: the GPU cost on
Oland (definition of done: under 0.3 ms) and the 4K frame on RADV,
and the eye check of the tints against the diff and conflict
backgrounds (open risks).

Measured later (2026-11-15, RADV Oland, 4K nested Rust): blocks added
about 1.55 ms to the GPU frame, over the 0.3 ms target, as the boxes
filled the text area's width. Change
[142](142-code-block-width.md) ends them past the code instead.

| Deferred | Why | Where it would go |
|---|---|---|
| Rounded corners | Needs shapes ordered among `under` quads and overdraw on rows where blocks open or close | A renderer change adding a shape group before `under` quads, with per-corner radii |
| `[i` / `]i` to the cursor block's first and last line | A motion, not drawing; this change stays visual | A motion change using `CodeBlock` |
| Blocks in injected layers | Needs change 121's layers | Change 121's plan, or a follow-up if 121 lands first |
| Configurable number of levels | Four theme keys cover the common depths; more keys can follow if asked | A theme change adding `code-block-5`… |
