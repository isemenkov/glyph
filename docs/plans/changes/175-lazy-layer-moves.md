# Change 175 Implementation Plan — Lazy layer moves

`Syntax::edit` runs on the UI thread at every keystroke and moves every
injected layer that does not lie wholly before the edit: a copy of the
layer (the parse job still shares it) and Tree-sitter's edit of its tree,
about 2 µs per layer. A 1 MB Markdown file has about 9 300 layers, so a
typed char costs 20 ms before the frame (0.75 ms in the 82 KB
`CHANGELOG.md`); 1 MB of PHP templates pays 2 ms. This change moves a
layer lying wholly after an edit only when something reads it, so a
keystroke costs the layers around the edit and the frame the visible
ones. Change [121](121-injections.md) deferred it ("lazy layer edits"),
change [123](123-markdown.md) gave the case that needs it.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md#injections) and its
[measurements](../../architecture/syntax.md#measurements).

## Scope recap

In scope:

- `Tree::edit` edits the document's tree and the layers the edit
  reaches at once, and only logs it for the layers wholly after it.
- A layer is brought up to date (its logged edits applied, in order,
  exactly as `Tree::edit` applies them today) the first time a reader
  asks for it, and kept so.
- Readers find their layers by byte range without bringing all of them
  up to date: highlights, `at`, `inside`, text objects, expand and
  shrink, indentation. Readers on workers (symbols, imports,
  `changed_bytes`, the injections of the next parse) bring up all they
  read, off the UI thread.
- Benches, docs, changelog, version.

Out of scope:

- Parsing injections only in the visible range (nvim's way): a larger
  change of what a parse produces; this one keeps every layer.
- Fewer layers for Markdown (paragraphs without markup left
  unparsed): a separate saving, not needed once moves are lazy.
- tree-sitter-php's slow reparse of HTML-heavy files: change 121's
  deferral.

## Sources of truth

- `crates/glyph-syntax/src/parse.rs` (`Tree::edit`, `all`, `at`,
  `inside`, `changed_bytes`), `inject.rs` (`Layer::moves`, `edit`,
  `edit_range`, the reuse of old layers), `highlight.rs`, `object.rs`,
  `indent.rs`, `symbol.rs`, `imports.rs`: every reader of a layer's tree
  or ranges; `LayerRef` is crate-private, so no other crate reads them.
- Tree-sitter 0.27 `ts_tree_edit`: an edit wholly before a tree only
  shifts it, and applying the same `InputEdit`s later in the same order
  gives the same tree as applying them at once.
- The `syntax` bench numbers of changes 121 and 123 as the baseline:
  `markdown_edit_one_char` 20 ms, `php_edit_one_char/php_html_1m`
  1.96 ms, `markdown_highlight_visible_lines` 1.8 ms,
  `php_highlight_visible_lines/php_html_1m` 1.74 ms.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What is deferred | The whole edit of a layer wholly after it: tree and ranges | Applying the logged `InputEdit`s later is the same work in the same order, so a layer brought up to date equals today's; no reader learns about offsets |
| Rejected: offsets carried through readers | — | Every reader takes positions from `tree_sitter::Node`s (highlights, objects, expand, indentation, symbols, imports); translating each is wide and easy to get wrong |
| Rejected: edits applied on the worker only | — | Highlights after the cursor would stand one char off until the parse lands, about 30 ms at 1 MB |
| Where the log lives | In the `Tree`: the edits since the parse, each with the number of layers, in start order, wholly before it; a layer still to move holds the log position it is at | Each edit moves a suffix of the layers in start order, so one entry per edit, not per layer; a layer's pending edits are the entries after its position whose suffix holds it |
| Finding layers by bytes | An index of the layers in order of their first range's start; a layer's start under the pending edits is its stored start plus their byte shifts, found by binary search | `at`, `inside` and highlights touch the layers near the bytes, not all |
| Bringing a layer up | A per-layer cell (`OnceLock`) holding the moved copy, filled by the first reader; the `Tree` stays `Send + Sync` and cheap to clone (copies share the cells already filled) | Readers take `&Tree`; a lock-free cell keeps that |
| Layers the edit reaches (overlap, or end at or after its start with start before it) | Moved at once, as today | They may change shape (ranges cut, `emptied`); a few per edit |
| Experiment or core | Neither: a refactor with no behaviour change | Not a feature or behaviour change |
| Version | Next patch, untagged | Performance refactor |

## Files created / modified

Modified:

- `crates/glyph-syntax/src/parse.rs`: the log, the start index, lazy
  `LayerRef`s, `all` / `at` / `inside` and a new range lookup.
- `crates/glyph-syntax/src/inject.rs`: `Layer` split into what a reader
  sees and the pending state; old layers brought up before reuse.
- `crates/glyph-syntax/src/highlight.rs`: layers by range.
- `crates/glyph-syntax/src/object.rs`, `indent.rs`, `symbol.rs`,
  `imports.rs`: through the new lookups (behaviour unchanged).
- `crates/glyph-bench/benches/syntax.rs`: a typed char followed by the
  highlights of the 200 lines around it (`*_edit_then_highlight`).
- `docs/architecture/syntax.md` (Injections, Measurements, Later),
  `CHANGELOG.md`, `Cargo.toml` version, `docs/roadmap.md`.

## Phase A — Log and lazy layers

1. `Tree::edit`: edit the root and the layers the edit reaches as now;
   for the rest push one log entry (the edit and the first index in
   start order wholly after it); no copy of the layer list when no
   layer is reached.
2. `LayerRef` from a slot: the stored layer if it is up to date, else
   the cell's moved copy, made on first read by applying the pending
   entries with today's `Layer::edit`.
3. A new parse starts with an empty log; old layers handed to the
   parse are brought up first (worker).

## Phase B — Readers by range

1. `layers_over(bytes)`: the layers whose extent, under the pending
   shifts, overlaps `bytes`, by binary search over the start index
   plus the layers whose extent holds it (a combined layer spans the
   file); depth order kept for painting.
2. `highlights`, `at`, `inside` on it; `all` stays for the worker
   readers and brings every layer up.

## Phase C — Measurements and docs

Benches before and after; syntax.md, changelog, version, roadmap row;
`make ci`.

## Tests

- Proptest: random edits of PHP, HTML and Markdown, then each layer
  read through the lazy path equals the same tree edited eagerly
  (test-only eager edit kept as the oracle): ranges, points,
  S-expressions; then a reparse from either equals a fresh parse (the
  existing incremental proptest, unchanged).
- An edit wholly before 1 000 Markdown layers leaves them unmoved
  (none brought up), and a highlight of the last line brings up only
  the layers over it.
- Clones of an edited tree read the same layers; a layer brought up
  through one clone is not moved twice.
- Every existing `glyph-syntax`, `glyph-editor` and `glyph` test
  unchanged; `make ci` green.

## Definition of done

- `markdown_edit_one_char` under 0.1 ms and
  `php_edit_one_char/php_html_1m` under 0.1 ms; the highlight benches
  and the new edit-then-highlight bench within 10 % of the old
  highlight numbers plus the moves of the visible layers.
- Highlights, objects, indentation and the outline unchanged after
  edits (tests).
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with a Changed entry (typing in
  files with many injected parts is faster).
- syntax.md updated; roadmap row `done`; `make ci` passes; incremental
  cache cleared.

## Open risks to watch during implementation

- Many edits between parses (a paste over 10 000 cursors, a fast typist
  on a slow parse): the log grows with them and a layer brought up late
  applies them all, as today's eager edit would have; cap the log
  (bring all up at a limit) if a bench shows a frame spike.
- The first frame after a keystroke brings up the visible layers; if a
  view of thousands of tiny layers is slow, measure before optimizing.
- `OnceLock` per slot doubles a layer's memory while both copies live;
  the stored one is dropped at the next parse.
- Reuse of old layers in the next parse reads `ranges`, `span`,
  `emptied` and `extent`: all must come from the brought-up layer.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The log, index and lazy `LayerRef`s in `parse.rs`, `Layer` split in `inject.rs` | A new `layers.rs` holds them (`Layers`); `Layer` is unchanged, `parse.rs` and the reuse in the next parse go through it | One place for the lazy state; nothing a reader sees changed shape |
| Each log entry counts the layers in start order wholly before it; layers found by binary search over stored starts plus shifts | The log holds the edits alone; the index (by first byte, with a max tree of last bytes) stays in the parse's bytes and a lookup maps its bounds back through the log; layers an edit reached carry their own bounds | A layer spanning many others (PHP's combined HTML layer) starts before them; a start-order search finds it only by a scan, the max tree in O(log n) |
| One `OnceLock` per slot | One per slot and edit state, made 64 at a time on first read; the cells of the state before the last edit kept for one more | A cell fills once, so it cannot follow later edits; the kept state lets a layer read every frame replay the newest edits alone |
| `Tree::edit` per `InputEdit` | `Syntax::edit` hands the whole batch to `Tree::edit`; the tree's `id` changes once per call | One cell state per batch, not per cursor of a multi-cursor edit |
| `object.rs`, `indent.rs`, `symbol.rs`, `imports.rs` moved to new lookups | Unchanged: they already read through `at`, `inside` and `all`, now lazy; only `highlight.rs` changed (`Tree::over`) | Nothing to change there |
| `changed_bytes` with `Arc::ptr_eq` | Compares the brought-up layers by address through `all` | Readers see `&Layer` |
| `php_edit_one_char/php_html_1m` under 0.1 ms | 0.25–0.31 ms (1.96–2.58 ms before, same run); `Layer::edit` also skips the ranges that end before the edit | Every edit reaches the one combined HTML layer (15 269 ranges): Tree-sitter's own copy and edit of its tree take 0.14 ms (it copies and moves its included ranges too), the copy of Glyph's ranges (the parse job shares the layer) and their move 0.11 ms. The floor is Tree-sitter's; the rest is the deferral below. Agreed with the maintainer |

## Status

Done in 0.11.31 (untagged). Same-run medians, eager before and lazy
after: `markdown_edit_one_char` 8.4 ms → 4.8–6 µs,
`markdown_edit_then_highlight` 11.3 → 1.48 ms (the highlights alone
1.48 ms), `php_edit_one_char/php_html_1m` 2.58 → 0.25–0.31 ms,
`php_edit_then_highlight/php_html_1m` 3.7 → 1.73 ms, `php_1m`
unchanged (no layers); highlight benches unchanged within noise.

| Deferred | Why | Where it would go |
|---|---|---|
| A big reached layer's ranges moved without a copy (chunks shared between copies) | Would save about 0.1 ms per key on the 1 MB PHP template, a wide change of how `Layer` keeps its ranges; Tree-sitter's 0.14 ms for its own tree stays | A change if typing in huge templates still matters |
| Injections parsed only in the visible range | Changes what a parse produces | A change if first parses of huge files matter |
| Unparsed plain Markdown paragraphs | A separate saving | A change if layer count still matters |
