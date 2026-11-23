# Change 129 Implementation Plan — Syntax node labels

`A-o` / `A-i` grow and shrink a selection one syntax node at a time,
so reaching the fifth enclosing node takes five presses and a look at
each step. This change labels every enclosing node at once, as flash's
Tree-sitter mode does, so one label selects it. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on change
[126](126-label-jump.md) (label module and drawing),
[editing-model.md](../../architecture/editing-model.md#text-objects)
(expand and shrink) and [syntax.md](../../architecture/syntax.md).

## Scope recap

In scope:

- **Command** `select_node_label` (`m n`, normal and select mode).
  1. For the primary range, Glyph collects the chain of enclosing
     syntax nodes from the smallest one that contains the range up to
     the root, with the same rules as `expand_selection`.
  2. Nodes with the same byte range as a smaller one are dropped. So
     are nodes whose start and end lie outside the visible rows (both
     ends off screen).
  3. Each node gets a label, the smallest first, from `jump-labels` in
     order. The label is drawn at the node's start. When two nodes start
     at the same place, the second one's label goes at its end, as in
     flash.
  4. A label selects that node, as `expand_selection` would after that
     many steps. `A-i` then shrinks back through the steps, because the
     expand history is filled as if expanded one by one.
  5. `esc` / `C-c` or any other key cancels; other keys are dropped.
     More nodes than labels: `space` / `backspace` show the next or
     previous group (126 rules). There is no auto-jump.
- **Other cursors**: only the primary range gets labels. The selected
  node replaces the primary range and other ranges stay, as in select
  mode motions.
- **Drawing**: the 126 label colors. The labelled node's range gets the
  `jump-target` background while its label is the next group's first
  (no highlight of every node, which would stack).
- **Without a tree** (plain text, huge files): the message is the
  existing one of `expand_selection`.
- **Docs**: `editing-model.md` (text objects: expand, shrink, node
  labels), `keymap.md` (`m n`), `CHANGELOG.md`.

Out of scope:

- Flash's Tree-sitter search (labels on the nodes around every match of
  a pattern).
- Leap's linewise mode (only nodes that span whole lines).
- Nodes in other views.

## Sources of truth

- flash.nvim `treesitter()`: parents of the node under the cursor
  labelled, labels at start and end.
- leap.nvim Tree-sitter selection: same-range nodes dropped.
- Glyph code: `crates/glyph-editor/src/object.rs` (`expand_selection`,
  `shrink_selection`, expand history), `crates/glyph-syntax/src/object.rs`
  (`expand`), `label.rs` from change 126.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Key | `m n` | `m` is the select-by-structure prefix (design rule 1); `n` for node; free |
| Label order | Smallest node first, from the start of `jump-labels` | The near nodes are the ones most often wanted and get the easiest keys |
| Shrink after | Expand history filled step by step | `A-i` keeps working as if the user had pressed `A-o` N times |
| Auto-jump | None | No node is obviously the target. Selecting the smallest one would be `A-o` |
| Depends on | Change 126 | Reuses label assignment, routing, drawing and colors |
| Version bump | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/129-syntax-node-labels.md` (this file)

Modified:

- `crates/glyph-editor/src/object.rs`, `label.rs`, `route.rs`, `lib.rs`
- `crates/glyph-syntax/src/object.rs` (ancestors iterator next to
  `expand`)
- `crates/glyph-ui/src/pane.rs` (end-placed labels, node highlight)
- `crates/glyph-config/src/default_keymap.toml`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Node chain and command

1. `glyph_syntax::object::ancestors(syntax, bytes)` with same-range
   nodes dropped; tests.
2. `select_node_label`: visible-node filter, label placement (start,
   else end), selection with the expand history, groups, cancel.

## Phase B — Drawing and docs

1. Pane draws the labels at start or end and the node highlight.
2. `m n` in the keymap, `keymap.md`, docs.

## Tests

- `glyph-syntax`: the ancestors of a Rust expression up to
  `source_file` without duplicate ranges.
- `glyph-editor` integration:
  - Labels for a cursor inside a call inside a function, smallest
    first. The third label selects the third node, and `A-i` steps back
    through the second and first.
  - Same-start nodes get an end label.
  - Nodes with both ends off screen are skipped.
  - Select mode keeps the other ranges.
  - Plain text gives the expand message.
- `glyph-ui`: labels drawn at the node starts and ends.
- Keymap test: `keymap.md` lists `m n`.

## Definition of done

- `m n` plus one label selects any visible enclosing node, and `A-i`
  shrinks from there.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` with an Added entry. Roadmap row
  `done`. Docs updated.

## Open risks to watch during implementation

- Deep trees (JSON, nested closures) can exceed one label group. Groups
  handle it, but a long chain may be hard to read. If needed, the plan
  falls back to labelling only nodes whose start or end is visible.
- Injected languages (change 121): the chain must cross from the
  injected tree into the host tree, as `expand_selection` does after
  121.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `glyph_syntax::object::ancestors` with its own test | No new syntax function: `select_node_label` steps `glyph_syntax::expand` on the primary range exactly as `expand_selection` does, snapping each step to the mode's range; the chain test is the existing `expand_walks_up_named_nodes` | `expand` already never returns an equal range, and stepping from the snapped range keeps every label equal to what `A-o` reaches |
| `route.rs` and `lib.rs` modified | Unchanged; the label keys go through the existing `label_key`, `JumpMark` was already exported | Nothing to change there |
| Label at start, else at end | A node whose start is taken or off screen and whose end is off screen or taken gets no label | No free place to draw it; such a node is the root or an outer node reachable with `A-o` |
| `JumpMark` unchanged | `JumpMark` gets `target: Option<Range>` (the highlighted chars) and `at` (the char the label covers) instead of `range` | Node labels highlight one node and draw labels at starts and ends |
| Docs: `editing-model.md`, `keymap.md` | Also `ui.md` (what a mark carries) and a node label section in `keymap.md`'s fixed keys | They describe the drawing and the keys while labels show |

## Status

Done in 0.11.20 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Tree-sitter search (flash) | Needs both 129 and 130 | A change when asked |
| Linewise node labels (leap) | Not asked | A change when asked |
