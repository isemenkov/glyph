# Change 079 Implementation Plan — Symbol outline picker

A picker for the symbols of the focused file, shown as the file's
outline tree: every symbol (modules, types, impls, functions, fields,
variants, constants, keys) on its own row, with a kind icon, a guide
line to its parent, its name, the server's detail (signature or type)
and its line. The view behind follows the selected row, so moving
through the outline shows each symbol's code. A second picker searches
the symbols of the whole workspace. The rows come from the language
server (`textDocument/documentSymbol`, `workspace/symbol`), and from
Tree-sitter queries when the file has no server that lists symbols.
The design takes from aerial.nvim, outline.nvim, snacks.nvim,
trouble.nvim and Zed's outline (survey in the session that wrote
this plan; summary under Sources of truth). Lands as an experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers)
(pickers, ranking, generations, spots and jumps, the pattern preview),
[lsp.md](../../architecture/lsp.md) (sans-io `Client`, `Features`,
position conversion, request ids and cancel),
[syntax.md](../../architecture/syntax.md) (compiled-in grammars and
queries, `Syntax` in the document),
[ui.md](../../architecture/ui.md) (picker overlay, command rows),
[config.md](../../architecture/config.md#experimental-features) and
changes [037](037-fuzzy-picker.md), [051](051-lsp-navigation.md) and
[075](075-nerd-font-icons.md) (the `Icon` table and `icons` key this
change uses for kinds).

## Scope recap

In scope:

- **Experiment `symbols`**: `[experimental] symbols = true`. Commands
  `exp_symbols` (the outline of the focused document) and
  `exp_symbols_workspace` (workspace search), normal and select mode,
  bound by no default key. The docs show binding them to `space s` /
  `space S` (Helix's keys) in `keymap.toml`; those become the default
  keys when the experiment is promoted.
- **Sources**, for `exp_symbols`:
  1. The document's language server when it lists
     `documentSymbolProvider`: `textDocument/documentSymbol`. Answers
     `DocumentSymbol[]` (hierarchical, offered with
     `hierarchicalDocumentSymbolSupport: true`) or
     `SymbolInformation[]` (flat; nested by range containment, the
     container named by `containerName` winning a tie, server order
     kept among siblings) or null (no symbols).
  2. Otherwise (no server, server not ready yet, server without the
     capability, or a server error): the document's Tree-sitter tree
     and the grammar's new `symbols.scm`.
  3. Neither: `no symbols for this file` (no server and no grammar
     with a symbols query), or `no symbols found` when the source
     answered empty.
  The status row shows the source on the right after the count: `lsp`
  or `syntax`, so the user knows which one built the tree.
- **Rows as 081's cells.** Both kinds are `Item`s with cells in fixed
  columns (`PickerKind::columns()`) drawn by 081's `row_text` and
  `picker::layout`. The outline's columns: guides (`Dim`), fold marker,
  icon, name (the one matched cell), detail (`Dim`, fill, cut right),
  line (`Dim`, right aligned). This change adds to 081's cells: a
  `Column::align` (`Left` / `Right`, for the line), `CellStyle::
  Capture(&'static str)` (the theme's `[syntax]` color of a capture,
  for icons and the kind tags), and `CellStyle::Struck` (deprecated
  names, struck as completion items are). A context row's cells are
  `Dim` and its name not matched.
- **Outline rows** (`exp_symbols`), one per symbol, in document order:
  - Guides `│ ` `├╴` `└╴` from the root to the row (snacks / trouble
    glyphs), in the status text color.
  - A fold marker before a symbol with children: `cod-chevron_down`
    open, `cod-chevron_right` folded (`▾` / `▸` with `icons = false`);
    a leaf has a blank cell.
  - The kind icon (table below), colored by the theme's `[syntax]`
    color of the kind's capture (`function`, `type`, `constant`, …),
    the foreground when the theme has none. With `icons = false` the
    kind's text tag (`fn`, `st`, …), padded to the widest tag.
  - The name, its query matches in `picker-match`.
  - The detail in the status text color: the server's `detail`
    (rust-analyzer gives `fn(&mut self, name: &str) -> Result<()>`,
    field types, constant values), or for Tree-sitter rows the
    definition's header text after the name (below). Its first line
    only, whitespace runs folded to one space, cut at the right with
    `…`; not drawn when no cell is left.
  - The one-based line of the symbol's selection range, right aligned,
    in the status text color.
  - Deprecated symbols (`tags: [1]` or `deprecated: true`) have their
    name struck through as completion items are (change 050).
- **Opening**: the picker opens at once with `…` after the count until
  the symbols land. Its selection starts on the innermost symbol whose
  range holds the primary cursor (aerial `highlight_closest`); before
  the first symbol, on the first row. The rows from the root to that
  symbol are unfolded.
- **Live follow** in place of 081's preview pane (081 left follow to
  this change): `PickerKind::Symbols` has no preview (`previews()`
  false, so the box never splits) and `A-p` does nothing there.
  While the outline is open, the focused view shows the selected row's symbol: its
  selection range selected (fitted to the mode as `go_to_spot` does)
  and the view scrolled so the symbol's first line sits a third from
  the top. Nothing is pushed on the jump list while moving. `ret`
  keeps the place and pushes one jump from where the picker was opened
  (so `C-o` returns there). `esc` / `C-c` put back the selection and
  top line the view had when the picker opened, as the pattern prompt
  does for a search preview. `C-v` / `C-s` put the focused view back,
  then open the symbol in a new split.
- **Placement**: the outline box docks at the right of the fill area
  instead of the center, so the code it previews stays visible: as
  tall as the fill area minus one cell above and below, 40 % of its
  width, at least 48 cells and at most 90, the whole width when the
  fill area is under 96 cells (then the follow still moves the view
  behind the box; `esc` puts it back). The workspace picker keeps the
  centered box.
- **Query on the outline** (snacks `keep_parents`):
  - Empty: the tree, folds applied.
  - Not empty: every symbol whose name matches (fzf atoms, smart case,
    as other pickers) plus every ancestor of a match, in document order
    with guides, folds ignored. Ancestors that do not match are drawn
    with name and icon in the status text color (context rows); the
    selection never rests on one: moving skips them. The count is
    matches / symbols. The selection goes to the best scored match.
  - **Kind filter**: a query word `@<tag>` keeps only symbols of that
    kind group; several `@` words keep any of their groups; a word
    `!@<tag>` drops a group. Groups and tags: `@fn` (function, method,
    constructor), `@type` (struct, class, interface, enum, type
    parameter), `@struct`, `@enum`, `@trait` (interface), `@field`
    (field, property), `@variant` (enum member), `@const` (constant),
    `@var` (variable), `@mod` (module, namespace, package), `@key`
    (key, object, array, string, number, boolean, null: data files).
    An unknown tag matches nothing and the status row shows `no kind
    <tag>`. A query of `@` words alone keeps the tree of the kept kinds
    with their ancestors.
- **Actions and keys** (081's table): the outline has `ret` go to and
  `C-v` / `C-s` split (`Marks::One`, so `tab` / `S-tab` move as 081
  says for kinds without marks); the workspace picker the same. The
  fold keys below are kind keys tried after the action table, listed
  in the hint row (`ret go to  C-v/C-s split  A-h/A-l fold  A-H/A-L
  all`); none of them is one of 081's picker keys (`A-a`, `A-p`,
  `A-d`, `A-w`, `S-` arrows, `C-up` / `C-down`).
- **Resume and history**: `space .` reopens the outline asking for the
  symbols again (selection and folds by name path) and the workspace
  picker with its query searched again; queries kept as `symbols` and
  `workspace-symbols` in 081's history.
- **Folding**, outline only: `A-h` folds the selected symbol (on a
  leaf: its parent, moving the selection there), `A-l` unfolds it,
  `A-H` folds every symbol with children, `A-L` unfolds all. Folded
  rows show a `cod-ellipsis` (`…`) after the name. While the query is
  not empty the keys do nothing. Folds are kept per document while it
  stays open (by name path, so a refresh keeps them), not across runs.
- **Refresh**: when the document changes while the outline is open (a
  workspace edit, formatting, reload), the symbols are asked again;
  the selection stays on the symbol with the same name path, else the
  innermost symbol holding the cursor. The follow uses the new spots.
- **Workspace symbols** (`exp_symbols_workspace`): needs a server with
  `workspaceSymbolProvider` for the focused document (`the language
  server has no workspace symbols`, `no language server for this
  file`). Every query change sends `workspace/symbol` with the query
  (the empty query too), cancelling the unanswered older one, after a
  60 ms pause in typing; answers older than the shown one are dropped.
  Rows: kind icon, name (matches in `picker-match`, ranked locally by
  nucleo on the name so ties and highlights match the other pickers),
  the container name in the status text color, then `<path>:<line>`
  right aligned (path relative to the working directory). Answers
  `SymbolInformation[]` or `WorkspaceSymbol[]`; a `WorkspaceSymbol`
  whose location has no range is opened at its file's start, and
  `workspaceSymbol/resolve` is not offered. Locations in closed files
  are read and converted on the workers as `goto_references` does.
  Instead of a follow the workspace picker shows 081's preview pane of
  the selected symbol's place (open documents from their rope, closed
  files through 081's preview job), its range marked. `ret` pushes a
  jump and goes there.
- **Kind icons**, LSP `SymbolKind` 1–26 to codicons, the mapping VS
  Code uses (glyphs from `glyphnames.json` 3.5.1, in the block change
  075 bundles), with the text tag for `icons = false`:

  | Kind | Icon | Tag | Kind | Icon | Tag |
  |---|---|---|---|---|---|
  | 1 File | `symbol_file` U+EB60 | `fi` | 14 Constant | `symbol_constant` U+EB5D | `ct` |
  | 2 Module | `symbol_namespace` U+EA8B | `md` | 15 String | `symbol_string` U+EB8D | `sr` |
  | 3 Namespace | `symbol_namespace` U+EA8B | `ns` | 16 Number | `symbol_numeric` U+EA90 | `nu` |
  | 4 Package | `package` U+EB29 | `pk` | 17 Boolean | `symbol_boolean` U+EA8F | `bo` |
  | 5 Class | `symbol_class` U+EB5B | `cl` | 18 Array | `symbol_array` U+EA8A | `ar` |
  | 6 Method | `symbol_method` U+EA8C | `mt` | 19 Object | `symbol_namespace` U+EA8B | `ob` |
  | 7 Property | `symbol_property` U+EB65 | `pr` | 20 Key | `symbol_key` U+EA93 | `ke` |
  | 8 Field | `symbol_field` U+EB5F | `fd` | 21 Null | `symbol_null` U+EA8F | `nl` |
  | 9 Constructor | `symbol_method` U+EA8C | `cn` | 22 EnumMember | `symbol_enum_member` U+EB5E | `em` |
  | 10 Enum | `symbol_enum` U+EA95 | `en` | 23 Struct | `symbol_structure` U+EA91 | `st` |
  | 11 Interface | `symbol_interface` U+EB61 | `if` | 24 Event | `symbol_event` U+EA86 | `ev` |
  | 12 Function | `symbol_method` U+EA8C | `fn` | 25 Operator | `symbol_operator` U+EB64 | `op` |
  | 13 Variable | `symbol_variable` U+EA88 | `va` | 26 TypeParameter | `symbol_parameter` U+EA92 | `tp` |

  An unknown kind number gets a blank icon and `??`. The icon colors
  use these `[syntax]` captures: `function` (method, function,
  constructor), `type` (class, struct, enum, interface, type
  parameter), `constructor` (enum member), `variable.member` (field,
  property), `constant` (constant, number, boolean, null), `variable`
  (variable, key), `string` (string), `module` (module, namespace,
  package, object, file), `operator` (operator), the foreground for
  the rest. Codepoints are checked against `glyphnames.json` in Phase
  A; a name missing there takes the nearest one listed and the table
  is corrected under Deviations.
- **Tree-sitter symbols**: `symbols.scm` per grammar, written for
  Glyph (MIT), captures `@symbol.<kind>` on the definition node
  (`<kind>` an LSP kind name in snake case: `function`, `struct`,
  `enum_member`, …) and `@name` on its name node inside it. The tree
  is the definition nodes' containment.
  - `rust`: `mod_item`, `struct_item`, `union_item`, `enum_item`,
    `enum_variant`, `field_declaration` (named fields),
    `trait_item`, `impl_item`, `function_item`,
    `function_signature_item`, `const_item`, `static_item`,
    `type_item`, `associated_type`, `macro_definition`. Functions
    inside an `impl` or `trait` are `method`. An `impl` is named by
    its header without `impl`'s generics: `impl Trait for Type`, as
    rust-analyzer names it; its kind as rust-analyzer gives it
    (checked in Phase B).
  - `json`: every `pair`, named by its key's string content, kind by
    the value: object `Object`, array `Array`, string `String`, number
    `Number`, `true` / `false` `Boolean`, `null` `Null`; children are
    the value's pairs. Array elements are not rows (VS Code's JSON
    outline lists them by index; deferred).
  - `toml`: `table` and `table_array_element` (named by their dotted
    key, `Object` / `Array`), and `pair` (named by its key, kind by the
    value as for JSON, an inline table `Object`); a table's pairs are
    its children, tables are siblings in file order.
  - Detail: the definition's text from the end of its name to the
    start of its body child (`block`, `field_declaration_list`,
    `enum_variant_list`, `declaration_list`) or its end, so a function
    shows its parameters and return type, a field its type
    (`: Mode`), a constant its type and value; for JSON and TOML the
    value's text for scalars, nothing for tables and objects. First
    line only, at most 120 chars, folded as above.
  - Runs on a worker on a clone of the document's tree and text, as a
    parse does; an edited tree not re-parsed yet is used as it is.
- **Capabilities** offered: `textDocument.documentSymbol` with
  `hierarchicalDocumentSymbolSupport: true`, `symbolKind.valueSet`
  1–26, `tagSupport.valueSet: [1]`, `labelSupport: false`;
  `workspace.symbol` with `symbolKind.valueSet` 1–26,
  `tagSupport.valueSet: [1]`, no `resolveSupport`. `Features` gains
  `document_symbols` and `workspace_symbols`.
- **Bench**: outline of a 10 000-line Rust file through Tree-sitter,
  and flattening plus ranking 5 000 symbols with a query (expected
  under 10 ms and 3 ms; recorded in Status).

Out of scope:

- A persistent outline sidebar (aerial / outline.nvim / Zed panel):
  needs a side panel in the layout; change 073 builds a column panel
  first.
- Acting on symbols from the outline (rename, delete, move, yank a
  scope, as nvim-navbuddy), a breadcrumb of the current symbol in the
  status bar, outline-linked code folding (editor folds do not exist).
- `workspaceSymbol/resolve`,
  call and type hierarchy.
- Symbol queries for grammars Glyph does not have; user query files.
- JSON array elements as rows; Markdown headings (no Markdown grammar).

## Sources of truth

- LSP 3.17: `textDocument/documentSymbol` (`DocumentSymbol`,
  `SymbolInformation`, `SymbolKind` 1–26, `SymbolTag`),
  `workspace/symbol` (`WorkspaceSymbol`, `WorkspaceSymbolParams`),
  `DocumentSymbolClientCapabilities`,
  `WorkspaceSymbolClientCapabilities`.
- rust-analyzer's answers for `crates/glyph-editor/src/editor.rs`
  (kinds of impls, details), recorded as a test fixture.
- Nerd Fonts `glyphnames.json` 3.5.1 (codepoints); VS Code's
  `SymbolKind` to codicon mapping (`symbolIcons.ts`).
- Tree-sitter grammar node types: `tree-sitter-rust` 0.24.2,
  `tree-sitter-json` 0.24.8, `tree-sitter-toml-ng` 0.7.0
  (`node-types.json` of each crate).
- Survey of outline UIs (READMEs read 2026-11-07): aerial.nvim (tree,
  `highlight_closest`, folds, Tree-sitter source with LSP option),
  outline.nvim (`show_symbol_details`, guides, `highlight_hovered_item`,
  fold keys), nvim-navbuddy (column navigation, in-place actions),
  snacks.nvim `lsp_symbols` (`tree = true`, `keep_parents`, per-language
  kind filters, `├╴ └╴ │` glyphs), trouble.nvim symbols (`preview.type =
  "main"`, `follow`), Zed outline (modal and panel, kind words),
  fzf-lua (`@` / `#` symbol prefixes).
- Existing code copied from: `navigate.rs` (`Location`, `location_spot`,
  stale checks), `crates/glyph/src/lsp.rs` (`locate`,
  `read_locations`), `picker::rank`, the pattern prompt's preview.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | `symbols`, commands `exp_symbols` and `exp_symbols_workspace`; kept if the maintainer uses the outline daily for a few weeks and the follow, the right-docked box and the fold keys feel right on real Rust files | A new picker shape (tree, follow, folds) whose feel needs daily use to judge |
| Source | LSP first, Tree-sitter fallback; the status row names the source | Servers know macros, impl blocks and details the grammar cannot; the fallback gives an outline with no server, while one starts, and for files no server covers (aerial does both) |
| Outline shape | A tree in the picker, kept a tree while typing with ancestors as context | Answers "see each symbol and where it lives"; a flat list (Helix, fzf-lua) loses nesting, and dropping ancestors (Telescope) loses which `impl` a `new` is in |
| Row content | Guides, fold marker, colored kind icon, name, detail, line | outline.nvim's details and line numbers show what a symbol is without opening it; icons are the request; syntax colors tell kinds apart at a glance without new theme keys |
| Icons | Codicons from change 075's bundled block and `icons` key; text tags when off | Same icon set and opt-out as the rest of the UI, one cell wide; VS Code's mapping is the one users know |
| Dependency on 075 | This change is implemented after 075 lands | The icon font, `Icon` table and `icons` key come from 075; drawing text tags first and icons later would be two UI passes |
| Follow | The view behind shows the selected symbol; `esc` restores, `ret` keeps and pushes one jump | Browsing the outline shows each symbol's code (trouble, snacks follow); restoring on `esc` matches the search preview users know |
| Placement | Right-docked box for the outline, centered for workspace | A centered box would hide the code the follow shows; the right side matches where outline sidebars sit (aerial `prefer_right`, trouble `position = "right"`) |
| Fold keys | `A-h` / `A-l`, `A-H` / `A-L` | `tab`, arrows and `C-` keys already move or edit in pickers; `A-h` / `A-l` read as left / right like outline.nvim's `h` / `l`, and are free in pickers |
| Kind filter | `@tag` words in the query, groups as above | Typing stays in the query (fzf-lua's `@` prefix idea); groups like `@fn` cover method and function, which users treat as one |
| Flat `SymbolInformation` | Nested by range containment | Older servers answer flat lists; containment gives the same tree a hierarchical answer would, `containerName` alone is ambiguous |
| Workspace query | Re-ask the server per query (60 ms pause), rank locally | Servers cap and filter workspace results by query (rust-analyzer returns 128); local ranking keeps highlights consistent |
| Refresh while open | Re-ask on a document change, keep the selection by name path | Edits from formatting or a server can land while the picker is open; keeping the place beats closing the picker |
| Version bump | Patch, untagged; the next patch at landing | New feature, off by default |

## Files created / modified

Created:

- `crates/glyph-syntax/src/symbol.rs` (`symbols(syntax, text) ->
  Vec<SyntaxSymbol>`), `crates/glyph-syntax/queries/{rust,json,toml}/symbols.scm`.
- `crates/glyph-editor/src/symbols.rs`: `SymbolKind` (26 kinds, tag,
  group, capture), `Symbol` tree in chars, `Outline` (flattened rows,
  depth, guides, parents, folds, kind filter, ranking with context
  rows), the two commands, the follow.
- `crates/glyph-editor/tests/symbols.rs`.
- `crates/glyph-lsp/tests/fixtures/rust-analyzer-symbols.json` (the
  recorded answer).

Modified:

- `crates/glyph-config/src/experimental.rs` (`symbols` in
  `EXPERIMENTS`).
- `crates/glyph-lsp/src/protocol.rs` (symbol types, capabilities),
  `client.rs` (`document_symbols`, `workspace_symbols`, events,
  `Features`, flat-to-tree), `client/tests.rs`.
- `crates/glyph-syntax/src/lib.rs`, `grammar.rs` (`QueryKind::Symbols`).
- `crates/glyph-editor/src/picker/` (`mod.rs` `PickerKind::Symbols`,
  `PickerKind::WorkspaceSymbols`, their columns, context rows, fold and
  skip keys; `item.rs` `Column::align`, `CellStyle::{Capture, Struck}`;
  `action.rs` their tables), `pickers.rs` (rows, resume),
  `request.rs` (`DocumentSymbols`, `SyntaxSymbols`, `WorkspaceSymbols`),
  `editor.rs` (answers, follow restore, refresh), `lib.rs`, the
  pattern preview's saved place (shared with the follow).
- `crates/glyph-ui/src/picker.rs` (right-aligned columns, capture and
  struck cells, right dock), `icons.rs` (symbol kinds, chevrons).
- `crates/glyph/src/lsp.rs` (requests, conversion of ranges,
  workspace locations), `main` worker dispatch for `SyntaxSymbols`.
- `crates/glyph-bench` (the two benches).
- Docs: `docs/architecture/editing-model.md` (pickers, experimental
  commands), `lsp.md` (features, capabilities), `syntax.md` (symbols
  query), `ui.md` (symbol rows, placement), `config.md` (experiment
  row), `docs/roadmap.md`, `CHANGELOG.md`, root `Cargo.toml` version.

## Phase A — Kinds and protocol

1. `SymbolKind` with tags, groups, captures and icons; the codepoints
   checked against `glyphnames.json` 3.5.1.
2. Protocol types and capabilities; `Client::document_symbols(uri)`,
   `Client::workspace_symbols(query)`, `Event::DocumentSymbols` and
   `Event::WorkspaceSymbols`; flat `SymbolInformation` nested by
   containment. Client tests with the recorded rust-analyzer answer.

## Phase B — Tree-sitter symbols

1. `symbols.scm` for rust, json, toml; `symbol::symbols` with names,
   kinds, details and nesting; the query test that every capture name
   is a known kind.
2. Compare the Rust outline of `editor.rs` with rust-analyzer's
   (kinds and names of impls, methods, fields); note differences in
   Status.

## Phase C — Outline model and picker

1. `Outline`: flatten with guides, folds by name path, the cursor's
   innermost symbol, query ranking with context rows, `@` filters.
2. `PickerKind::Symbols`, commands behind the experiment, requests and
   answers (LSP first, Tree-sitter fallback, stale and closed pickers
   dropped), refresh on change.
3. Follow: saved place, view moved per selection, `esc` restore, `ret`
   jump, `C-v` / `C-s`.

## Phase D — Workspace picker

1. `PickerKind::WorkspaceSymbols`, debounced re-ask with cancel,
   local ranking, closed-file conversion on the workers.

## Phase E — Drawing and docs

1. Symbol rows (guides, chevrons, colored icons, name, detail, line,
   context rows dimmed, struck deprecated names), workspace rows, the
   right dock, the source tag.
2. Benches; docs; changelog; version.

## Tests

- `glyph-lsp`: capabilities offered; features read; both answer shapes
  and null; flat lists nested by containment (equal ranges, a symbol
  outside every other, `containerName` breaking a tie); deprecated tag;
  unknown kinds kept; the recorded rust-analyzer answer parsed.
- `glyph-syntax`: each grammar's outline on fixed files (nested mods,
  impls and trait impls named as rust-analyzer does, trait method
  signatures, tuple and unit structs, enum variants with fields, macro
  definitions; JSON nested objects and scalars; TOML tables, arrays of
  tables, dotted keys, inline tables); details for functions, fields,
  constants; a file with syntax errors still giving the symbols that
  parsed; every capture a known kind.
- `glyph-editor` unit: flattening and guides (last child, deep
  nesting), folds by name path across a refresh, innermost symbol at
  the cursor (between symbols, before the first, at a range edge), the
  query with context rows in document order and selection on the best
  match, selection skipping context rows both ways with wrapping, `@`
  groups, `!@`, unknown tags; `proptest`: random trees and queries keep
  every match's ancestors shown, rows in document order, no context row
  selected.
- `tests/symbols.rs` through the built-in keymap (bound in the test
  keymap): the experiment off refusing both commands; no server and no
  grammar; server answer and Tree-sitter fallback (server not ready,
  without the capability, failing); `…` until the answer; an answer for
  a closed picker or older version dropped; the follow moving the view
  without pushing jumps, `esc` restoring selection and top line, `ret`
  pushing one jump and `C-o` going back, `C-v`; folding keys on a
  leaf, a parent, all, and doing nothing with a query; a refresh
  keeping the selection; select mode fitted; insert mode doing nothing;
  workspace: re-ask per query after the pause, older answers dropped,
  cancel sent, closed-file rows, `ret` opening a closed file.
- `glyph-ui`: the right dock sizes and the narrow fallback; row layout
  with and without icons, cut details, context and deprecated rows.
- Cursor-model property test: opens the outline with random keys,
  folds, moves and cancels; the selection is the one before.

## Definition of done

- Every scope item works; `make ci` passes.
- Docs updated: editing-model, lsp, syntax, ui, config (experiment
  row), roadmap row with status.
- `CHANGELOG.md`: a `## [x.y.z] - YYYY-MM-DD (untagged)` section with
  `**Experimental:**` entries for the outline and workspace pickers;
  the root `Cargo.toml` version raised one patch.
- Bench numbers and the rust-analyzer comparison in Status.
- Incremental cache cleared after the last build.

## Open risks to watch during implementation

- Change 075 not landed when this starts: stop and ask whether to
  wait or land text tags first.
- Codicon names in the table (`symbol_null`, `symbol_numeric`,
  `package`) not in `glyphnames.json` 3.5.1 or outside the bundled
  block: take the nearest listed glyph, note it in Deviations.
- rust-analyzer's `documentSymbol` on very large files can take
  hundreds of ms: the picker shows `…` meanwhile; if it is often slow,
  showing the Tree-sitter outline first and swapping in the server's
  is a follow-up, not this change.
- The follow scrolling the view on every row move may cost frames on
  huge files; measure with the profiler once, throttle to one move per
  frame if needed.
- The pattern preview's saved place may not generalize cleanly; if it
  needs a refactor larger than moving a struct, note it in Deviations.
- `A-h` / `A-l` may be taken by the compositor or an input method on
  some setups; the maintainer's Locus check decides.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Deprecated names struck "as completion items are" | `CellStyle::Struck` draws a 1 px line through the name's chars; completion stays as it is | Completion dims deprecated labels (change 050) and the renderer had no strike-through; a dimmed name would look like a context row. Asked and approved: strike line |
| `CellStyle::Capture(&'static str)` for icon and tag colors | `CellStyle::Kind { kind, dim }`, `Fold { open }`, `Folded` | The UI picks the icon or the tag by `icons` and must know the kind; the capture comes from `symbols::kind_capture`, `dim` covers context rows |
| Guides, fold marker and icon in fixed columns | `Column::inline`: a cell drawn before the next column's cell, cut and padded with it in its width | Fixed columns pad every name to the deepest row's guides, so the tree would not indent |
| Rust functions inside an `impl` or `trait` are `method` | `method` when they take `self`, else `function`; statics `constant`, unions `struct`, type aliases and associated types `type_parameter`, `macro_rules!` `function`; tuple struct fields are not rows | As rust-analyzer answers (probe and recorded fixture), so both sources give the same outline |
| Detail: text from the name to the body or the end | Same, minus a trailing `;` / `,`; none for impls, macros (their rules) and TOML tables (`]`) | Those texts are noise |
| `symbols(syntax, text)` | `symbols(grammar, tree, text)`; `Request::SyntaxSymbols { document, seq, grammar, tree, text }` | `Request` is `PartialEq`, `Syntax` is not |
| Requests keyed by picker | `Request::DocumentSymbols { document, seq }` and `WorkspaceSymbols { document, seq, query }` with `Asks` seqs | As the other server asks; the editor keeps which picker and version a seq is for |
| Opening selection: innermost symbol at the cursor, else the first row | Between symbols the last one starting before the cursor | aerial's `highlight_closest`, which the plan cites; before the first symbol still the first row |
| — | `Component::picker_rows` takes the editor; profile job kind `outline` | The docked box's rows depend on the open kind; the worker job is timed like the others |
| `symbol_null` U+EA8F per the table | `symbol_boolean` U+EA8F | `cod-symbol_null` is not in `glyphnames.json` 3.5.1; same codepoint |
| `glyph-ui` tests of the right dock and row layout through scenes | Unit tests of `frame_box` and `row_text` | They pin sizes and text exactly without new PNG goldens |

## Status

Planned 2026-11-07. Amended 2026-11-13 for change 081: rows as cells
(adding right-aligned columns, capture and struck styles), the follow
kept for the outline and 081's preview pane for the workspace picker,
action tables, fold keys in the hint row, resume and history.
Implemented 2026-11-15, 0.5.28 (untagged); `make ci` passes (2360
tests). The experiment stays off until the maintainer's daily use
decides.

Codepoints checked against `glyphnames.json` 3.5.1: every one in the
table matches but `symbol_null` (absent, see Deviations).

rust-analyzer 1.100.0 on `crates/glyph-editor/src/editor.rs` (recorded
as `crates/glyph-lsp/tests/fixtures/rust-analyzer-symbols.json`)
against the Tree-sitter outline of the same text: 388 symbols, the
same names, kinds and nesting. Impls are `Object` named `impl Trait
for Type` and selected by their type, functions taking `self` are
`Method`. Differences are in details and ranges only: rust-analyzer's
details are `fn(&self) -> T` and a constant's type alone, Tree-sitter's
`(&self) -> T` and `: T = value`; rust-analyzer's ranges start at a
symbol's attributes and doc comments.

Benches (`make bench ARGS="--bench symbols"`, release build in the dev
container, medians):

| Bench | Expected | Measured |
|---|---|---|
| Tree-sitter outline, 10 000 lines of Rust (about 900 symbols), tree parsed before | under 10 ms | 57 ms |
| 5 000 symbols flattened and drawn as rows (once per answer) | under 3 ms with a query | 7.6 ms |
| One query over 5 000 symbols, rows drawn: `@fn 42` / `task_7` / `r` (every symbol matching) | under 3 ms | 0.43 / 1.47 / 2.93 ms |

The Tree-sitter outline misses its guess fivefold; nearly all of it is
the query cursor walking the whole tree (capping its start depth saved
nothing). It runs on a worker while the box shows `…`, so a 10 000-line
file waits about 60 ms; a hand-written walk instead of `symbols.scm`
would be the follow-up if that shows in daily use. Flattening runs once
per answer; per keystroke the query stays within 3 ms.

| Deferred | Why | Where it would go |
|---|---|---|
| Outline sidebar panel | Needs a side panel layout | A panel on change [080](080-panels.md)'s right dock, if the experiment stays |
| Actions on symbols (rename, delete, move, yank scope) | Not asked for | Later change if the experiment stays |
| Current symbol breadcrumb in the status bar | Not asked for | Later change |
| `workspaceSymbol/resolve` | rust-analyzer gives full locations | When a server needs it |
| Tree-sitter outline first, server swapped in | Only if the server is slow in daily use | Follow-up of this experiment |
| JSON array elements, Markdown headings | No use yet; no Markdown grammar | With a Markdown grammar |
| Default keys `space s` / `space S` | Experiments bind no default key | Promotion |
