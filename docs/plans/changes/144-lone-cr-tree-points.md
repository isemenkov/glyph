# Change 144 Implementation Plan — Tree-sitter points after a lone `\r`

After an edit in a document with a lone `\r` line break, the edited
tree can lose highlights until the next parse lands, on lines the
edit never touched. `input_edits` gives Tree-sitter rows that count
the rope's line breaks (`\n`, `\r\n`, a lone `\r`), while Tree-sitter
counts `\n` only. The edit then mixes two row systems: in the
reproduction (`"\r*/\"fn fn */\n\" "`, first two chars deleted) the
edited `ERROR` node spans bytes `0..12` but ends at point `(0,0)`.
Tree-sitter's query cursor skips a node whose end point is at or
before its range's start point (`src/query.c`,
`point_lte(ts_node_end_point(node), included_range.start_point)`), so
the whole subtree is skipped and the string inside it loses its color.
Found by the proptest
`line_spans::tests::kept_lines_equal_a_fresh_query_with_the_edited_tree`,
which fails on master and on 0.8.1 with that input.

The wrong points live in the edited tree only: in three probes
(deleting over a lone `\r`, an edit after one, a `\r` replaced by
`\n`) the tree reparsed from it had every node's points equal to a
fresh parse's. So the damage lasts until the parse lands (a frame on
small files, about 100 ms at 100 MB), but every query the UI thread
runs on the edited tree in that window reads it: highlights, text
objects and indentation (their query cursors prune by point too), and
the outline when it is asked before the parse. Byte-only readers
(`expand`, `shrink`, code blocks) are not affected.

This change gives Tree-sitter the points its own lexer would give. A
fix, core behaviour, not an experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md#parsing) (edits,
`input_edits`) and [core.md](../../architecture/core.md) (line
breaks).

## Scope recap

In scope:

- `InputEdit` points in Tree-sitter's row system: a row counts `\n`
  bytes before the position, a column counts bytes since the last
  `\n`. Rope rows stay as they are everywhere else.
- Every tree an edit moves: the document's tree and its injected
  layers (change 121), which share the document's points.
- Tests that edited trees, and trees reparsed from them, have the
  points a fresh parse has, with lone `\r`, `\r\n` and `\n`, and
  that queries on an edited tree answer as on a fresh one.
- Docs: the "only byte ranges are read from the tree" statements in
  `syntax.md`, `core.md` and `edit.rs` go; changelog, version.

Out of scope:

- How the rope counts lines (`cr_lines`): unchanged.
- LSP positions: they use their own conversion (`lsp.md`), not
  `InputEdit`.

## Sources of truth

- Tree-sitter 0.27.2 `src/query.c` (point pruning in
  `ts_query_cursor__advance`), `src/subtree.c` (`ts_subtree_edit`,
  which combines the edit's points with the nodes' own), `src/lexer.c`
  (rows advance on `\n` only).
- `crates/glyph-syntax/src/edit.rs` (`input_edits`, `Run::edit`,
  `point_at`, `advance`), `parse.rs` (`Syntax::edit`, `Tree::edit`),
  `crates/glyph-editor/src/document.rs` (`Document::edited`).
- The failing case: `cc 51b64dd3…` of `line_spans.rs`, shrinking to
  text `"\r*/\"fn fn */\n\" "`, edits `[(112, 2, None)]`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the points come from | The tree itself. `Syntax::edit(changes, before)` computes each edit's start and old end point from the leaf token at or just before the byte in the tree as edited so far (its end or start point, plus the `\n`s and bytes between it and the byte). The new end point is the start point advanced over the inserted text by `\n` only | Exact in Tree-sitter's terms with no new document state. The gap to a token is whitespace or a comment, so the cost is the tree depth plus a few bytes. Edits come last first, so each lookup reads nodes earlier edits left alone |
| Alternatives | Rejected: counting lone `\r`s in the prefix on every edit (O(n), 10 ms at 100 MB on the UI thread); a per-document index of lone `\r` positions kept through edits (new state to keep right for a rare file kind); a rope that counts `\n` only (breaks the LSP line model of `core.md`); setting an explicit point range on every query cursor (does not fix the nodes' points, which `ts_subtree_edit` also combines on later edits) | The tree already holds consistent points |
| Edge cases | A byte before the first token counts from `(0, 0)`; a byte inside a token counts from that token's start; an edit's old end is anchored before the edit is applied, its start after the later edits, which never reach it | All positions read nodes the earlier edits left alone |
| API | `input_edits(changes, before, tree: Option<&Tree>)`: without a tree (no parse yet) the rope rows as today, which nothing reads; `Syntax::edit` keeps taking `&[InputEdit]`, and `Document::edited` passes its tree | Smallest change for the callers (document, benches, tests) |
| Layers | The same edits move every layer | Layers parse with included ranges whose points are document points (host nodes'), so one point system serves all |
| Experiment or core | Core fix | Wrong colors |
| Version | Next patch, untagged | Fix before 1.0 |

## Files created / modified

Modified:

- `crates/glyph-syntax/src/edit.rs` (point anchoring, docs, tests),
  `lib.rs` (export unchanged), `parse.rs` (doc of `parse`).
- `crates/glyph-editor/src/document.rs`, `line_spans.rs` (tests).
- `crates/glyph-bench/benches/syntax.rs`, `typing.rs` (new argument).
- `crates/glyph-editor/proptest-regressions/line_spans.txt` (the
  failing case, kept as a regression).
- `docs/architecture/syntax.md`, `core.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Reproduce

1. Add the saved proptest case; it fails.
2. A `glyph-syntax` proptest over pieces with lone `\r`, `\r\n` and
   `\n`: after random edits, every node's start and end point in the
   edited tree equals a fresh parse's of the new text wherever the
   edited tree has the same nodes (the edit's own region excluded:
   text typed since the parse has no nodes). It fails today.
3. The same check after an incremental parse, which passes today (the
   probes above) and guards it.

## Phase B — Points from the tree

1. `ts_point(tree, before, byte)`: walk down with
   `goto_first_child_for_byte`, keep the last token ending at or
   before `byte` (or the token holding it), then count the `\n`s and
   bytes from its point to `byte` in the rope. Before the first token,
   count from `(0, 0)`.
2. `Run::edit` uses it for start and old end, and Tree-sitter-style
   advancing for the new end (`\r` no longer starts a row).
3. `input_edits` takes the tree; `Document::edited` passes it.

## Phase C — Docs, check

1. `syntax.md` (Parsing: rows of `InputEdit`, why), `core.md` (line
   breaks), the `edit.rs` doc comment.
2. `make ci`, bench `input_edits_one_char` (today 0.57 µs at 1 MB,
   1.2 µs at 100 MB; the tree walk should add a few µs) and the
   typing bench's `highlight_type_char`, roadmap row, changelog,
   version.

## Tests

- The saved `line_spans` case and Phase A's point tests pass.
- On an edited tree with a lone `\r` before the edit: `mif` and the
  indentation at a place after it answer as on a fresh parse.
- `edit.rs`'s `incremental_parse_equals_a_fresh_parse` also compares
  node points, not only kinds and bytes.
- The 121 layer proptest gets lone `\r` pieces.
- Every existing test unchanged; `make ci` green.

## Definition of done

- Edited and reparsed trees have a fresh parse's points with lone
  `\r`; the proptest case passes.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with a Fixed entry for highlights
  lost after editing a file with a lone `\r` line break.
- Docs updated; roadmap row `done`; `make ci` passes; incremental
  cache cleared.

## Open risks to watch during implementation

- Probes found reparsed points healthy; if the Phase A proptest finds
  a case where they are not, stop and ask (a fresh parse after edits
  with a lone `\r` would be the fallback).
- A token far from the byte (a long run of blank lines) makes the
  `\n` count long; bounded by the gap, measured in Phase C.
- `edit.rs` tests that pin today's rope rows change with the new
  rows; each such change is named in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The saved proptest case (`cc 51b64dd3…`) added to `proptest-regressions/line_spans.txt` | A named test, `kept_lines_after_a_lone_cr_equal_a_fresh_query`, runs the shrunk input; the proptest's body moved into a function both call | The seed's full hash was not saved anywhere, and a seed cannot be rebuilt from its shrunk value; the named test runs the exact input every time |
| Each edit's start anchored in the tree as edited by the later edits | Every point taken from the tree before any edit | Later edits lie after a retain, so they leave every node before them in place: both trees give the same points, and no edit has to be applied between lookups |
| Phase A: edited nodes' points equal a fresh parse's where the trees have the same nodes, edit region excluded | Every node of the edited and of the reparsed tree has the point Tree-sitter's lexer gives its byte (counting `\n` in the new text), edit region included; the reparsed tree also equals a fresh parse node for node with points when the fresh parse has no errors (Tree-sitter recovers from errors differently when it reparses, lone `\r` or not; its seed is saved in `glyph-syntax/proptest-regressions/edit.txt`) | A fresh parse's points are exactly those; checking against the text covers every node, with no matching of nodes. It fails with the old rows and passes now |
| `mif` and indentation tests that fail before the fix | `an_edited_tree_after_lone_crs_gives_a_fresh_parses_objects` and `..._indents_as_a_fresh_parse` pass before and after | A search of 400 000 random edits over Rust pieces with lone `\r`s found no case where the old rows changed a text object or an indentation answer that the new rows give as a fresh parse does: the edited points collapse only on nodes spanning the edit, which those queries did not reach. The tests stay as guards; the highlight test and the point proptest catch the bug |
| `ts_point` walks with `goto_first_child_for_byte` | `tree_point` uses `Node::first_child_for_byte` and `prev_sibling` | The same walk; node methods need no cursor state |
| 121 layer proptest gets lone `\r` pieces | Also compares each layer's range points, not only bytes | Layers take the same points; the check is free |

## Status

Done in 0.11.10 (untagged). `input_edits_one_char` went from 0.57 µs
to 3.9 µs at 1 MB and from 1.2 µs to 5.0 µs at 100 MB;
`highlight_type_char` stayed within noise (key 213 µs against 195 µs,
the key's highlights 136 µs against 144 µs, after the parse 93 µs
against 107 µs).

| Deferred | Why | Where it would go |
|---|---|---|
