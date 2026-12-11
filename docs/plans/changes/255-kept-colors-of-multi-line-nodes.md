# Change 255 Implementation Plan — Colors of multi-line nodes after an edit

Typing `*` after `/*` in a Rust block comment of several lines turns it
into a doc comment, but only its first lines change color. The later
lines keep the plain comment color until they are edited or the
highlights are dropped for another reason. The dark theme draws doc
comments in another color and italic, so the comment shows in two
styles. The way back, `/**` to `/***`, has the same fault.

Found while tracing the rare failures of the property test
`kept_lines_equal_a_fresh_query_with_the_edited_tree`, which also
spoiled the mutation run of 2026-11-30 (change
[253](253-mutation-runs-without-replayed-seeds.md)).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md) and change
[100](100-highlights-per-line.md).

## Scope recap

Measured on `d674d48` with a throwaway test:

| Case | Right after the edit | After the new tree |
|---|---|---|
| Rust `/* a⏎ b⏎*/`, `*` typed at 2 | kept lines equal a fresh query | **line 2 keeps `comment`, fresh is `comment.documentation`** |
| Rust `/** a⏎ b⏎*/`, `*` typed at 2 | equal | **line 2 keeps `comment.documentation`, fresh is `comment`** |
| JavaScript, the same edit | equal | equal (one capture for both) |
| The property test's failing input of 2026-11-30 | 9 lines differ | equal |
| 40 000 random Rust texts and edits | 1 differs | equal |

So there are two different things:

1. **A lasting bug.** A node's highlight can depend on its children or
   its text. Tree-sitter's changed ranges cover the new child, not the
   rest of the parent, so the parent's other lines are kept.
2. **A test that asks too much.** On the edited tree that is not parsed
   yet, a fresh query can differ from the kept lines. That tree is a
   stand-in for a moment, and the new tree corrects it.

In scope: both. Out of scope: block edges (`code_block.rs`), which
already compare old and new blocks, and highlight queries.

## Sources of truth

- tree-sitter's `Tree::changed_ranges` and `Node::has_changes`.
- `glyph_syntax::changed_bytes`, `highlights`; `LineSpans`;
  `Editor::parse_result`; `crates/glyph/src/parse.rs`, where the parse
  worker computes the changed ranges.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A fix, not an experiment | Wrong colors |
| Fix | A second list beside `changed_bytes`: the changed ranges, widened to the whole range of every captured node that crosses a line end and meets a changed range or has edited text, in the old or the new tree. `LineSpans` drops by this list | Exactly the nodes whose highlight can differ on lines the changed ranges leave out |
| Where | On the parse worker, next to `changed_bytes` | It runs a highlight query over the changed ranges, which does not belong on the UI thread |
| Block edges | Keep the unwidened list | A long comment would push them over their compare limit and drop chunks for nothing |
| Alternative: drop all lines on a new tree | Not taken | Undoes change 100: every key would query the whole screen again |
| The property test | Compares after the new tree, with the widened ranges, and draws from pieces that include `/**`, `///`, `*` and `!` | Tests what the user sees. The old pieces could hardly build a doc comment, so it never found the lasting bug |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-syntax/src/parse.rs`, `highlight.rs`, `lib.rs`.
- `crates/glyph/src/parse.rs` and the parse outcome it fills;
  `crates/glyph-editor/src/editor/highlight.rs`, `line_spans.rs`.
- Callers of `parse_result` in tests and benches: the `common` modules
  of `glyph-editor` and `glyph-ui`, `glyph-bench` `typing` and `frames`.
- `docs/architecture/syntax.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Failing tests

The two Rust cases of the table as unit tests, the rewritten property
test, and one injected case (Rust in a Markdown fence). They fail now.

## Phase B — Widened ranges

The function in `glyph-syntax` with its own tests: a single-line node
adds nothing, a multi-line one its whole range, a function body (not
captured) nothing, layers included.

## Phase C — Wiring

Worker, outcome, `parse_result`, callers, docs.

## Tests

- Phase A fails before and passes after; the property test once by hand
  with `PROPTEST_CASES=100000`.
- The query count of `a_typed_char_queries_its_line_only` unchanged.
- `cargo nextest run -p glyph-syntax -p glyph-editor -p glyph-ui`; the
  `typing` bench before and after; `make lint`. The full check is left
  to `CI`.

## Definition of done

- A block comment changes color as a whole.
- A typed char outside multi-line nodes still queries one line.
- `CHANGELOG.md` has a Fixed entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Typing inside a long captured node (a block comment, a raw string, a
  large heredoc) now queries its visible lines again on each parse. If
  the `typing` bench shows it, compare the node's capture in the old
  and new tree and widen only when it differs.
- `has_changes` is set on every ancestor of an edit. Only captured
  nodes may count, or one key in a function would drop the function.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned; waiting for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| Kept colors that differ from the edited, unparsed tree | Corrected by the next tree; 1 of 40 000 random cases | Nowhere unless seen |
