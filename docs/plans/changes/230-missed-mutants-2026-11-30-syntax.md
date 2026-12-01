# Change 230 Implementation Plan — Missed mutants of the 2026-11-30 run: glyph-syntax

The full mutation run of 2026-11-30 (run 46418282178, commit `9c41789`)
missed 309 mutants. This change handles the 100 in `glyph-syntax`, the
same way as [change 227](227-missed-mutants-2026-11-30-core.md): kill
each with a test (**T**), remove the redundant code (**R**), or exclude
an equivalent one with its reason (**E**).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing) and
[syntax.md](../../architecture/syntax.md).

## Scope recap

| File | Missed | Functions |
|---|---|---|
| `inject.rs` | 47 | `touched_before_new_ranges` 12, `intersect` 8, `Layer::edit` 3, `Layer::holds` 2, `Host::holds` 3, `Family::sort` 3, `edit_range` 2, `shift` 3, `search` 2, `dirty` 2, `injections` 2, `Layer::moves`, `Layer::clips`, `span_of`, `overlap`, `Injections::touches` 1 each |
| `layers.rs` | 11 | `Layers::edit`, `Cells::peek` 2, `moved_byte`, `Base::over`, `Inner::get` 2, `Inner::replay` 3, `Inner::over` |
| `indent.rs` | 9 | `indent_in` 6, `header_before` 3 |
| `imports.rs` | 9 | `Exports::declared` 4, `binding_at`, `path_at`, `component_tag_at`, `programs`, `read_options` |
| `block.rs` | 7 | `code_blocks` 4, `multi_line` 3 |
| `grammar.rs` | 5 | `injected_only` 2, `reparses_from_old`, `has_blocks` 2 |
| `edit.rs` | 4 | `tree_point` |
| `object.rs` | 4 | `shrink` |
| `parse.rs` | 3 | `LayerRef::depth`, `changed_bytes` 2 |
| `highlight.rs` | 1 | `highlights` |

Out of scope: other crates (changes 227–229, 231) and unviable mutants.
The run's memory-limit kills of `layers.rs` `Base::over` (`*` → `/`)
were caught.

## Sources of truth

- `mutants.out` of run 46418282178 (`missed.txt`, `diff/`).
- tree-sitter 0.25: `Tree::edit`, `set_included_ranges`, and the
  range-intersection rules of its highlight crate's `intersect_ranges`,
  which `intersect` follows.
- The existing property tests `incremental_layers_equal_a_fresh_parse`
  and `lazily_moved_layers_equal_eagerly_moved_ones` (`inject.rs`) and
  `incremental_parse_equals_a_fresh_parse` (`edit.rs`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Incremental layers | Widen the generators of the two `inject.rs` property tests rather than add one test per mutant: edits placed exactly at a range's start and end, edits that empty an injection range or join two ranges, injections that touch (`a.end == b.start`), and nested layers of depth 2 | The boundary mutants of `touched_before_new_ranges`, `edit_range`, `shift`, `holds`, `dirty` and `intersect` all change results only at an edge that the current pieces never produce. A fresh parse is the reference for all of them. |
| Layer caching (`layers.rs`) | **E** when the mutant only drops a cached copy, so the layer is replayed from an older copy. **T** when it takes a copy from after the asked point | A replayed layer equals the cached one by design (`lazily_moved_layers_equal_eagerly_moved_ones`). Only the cost differs. |
| Over-touching and over-dirtying | **E** when a mutant only adds a touch (an edit that changes no byte) or widens a dirty range | Either one only makes tree-sitter lex or repaint more; the parse and highlights stay the same. |
| Grammar flags | **T** with literal grammars: `injected_only` true for the inline Markdown grammar and false for Rust; `reparses_from_old` false for inline Markdown; `has_blocks` true for Rust and false for a grammar without `blocks.scm` | Each flag is read only by other crates or by a path no current test drives. |
| Version | Next patch, untagged | Tests and exclusions; no user-visible change. |

## Classification

| Mutant | Action | Test or reason |
|---|---|---|
| `inject.rs` `touched_before_new_ranges` (12) | T, else E for those that only add touches | Property test: a new range after a token that runs into it, and a range emptied by an edit (the two upstream behaviours the doc comment names). Also a unit test: unchanged ranges with `emptied` set |
| `inject.rs` `intersect` (8) | T | Unit tests: parent and child ranges that touch, are empty, or have equal ends, compared with literal expected ranges |
| `inject.rs` `Layer::edit`, `edit_range`, `shift` (8) | T | Property test: edits at a range's edges; `shift` → `()` with an edit before a layer's span |
| `inject.rs` `Layer::moves` → true | E | Editing a tree that lies wholly before the edit is a no-op; only cost |
| `inject.rs` `Layer::holds`, `Host::holds`, `Layer::clips`, `Injections::touches` (7) | T | Unit tests: bytes ending exactly at a range's end, an empty range at a range's start, two ranges that touch |
| `inject.rs` `Family::sort` (3), `search` (2) | T | Layers in the same host that start at the same byte; a search for a byte at a layer's end |
| `inject.rs` `span_of` delete arm | T | The span of a layer with ranges |
| `inject.rs` `dirty` (2) | T, else E | Two edits that touch (`a.end == b.start`) give one range. Merging non-touching ranges only widens the repaint (E). |
| `inject.rs` `overlap` `<=` → `>` | T | Lists whose ranges end at the same byte |
| `inject.rs` `injections` (2) | T | Property test: an injection at the edit's edge |
| `layers.rs` `Cells::peek` (2), `Inner::get` guards (2) | E | A missing copy means a replay from an older one: the same layer, only slower |
| `layers.rs` `Inner::replay` (3), `Inner::over`, `Base::over`, `moved_byte`, `Layers::edit` (7) | T, else E | `lazily_moved_layers_equal_eagerly_moved_ones` with batches whose edits start at a layer's end. E for those that only pick an older copy. |
| `indent.rs` `indent_in` (6) | T | Newline with the cursor at a node's first and last byte; a header statement nested in a delimited node, and one that is the node itself |
| `indent.rs` `header_before` (3) | T | Tabs before the cursor; cursor at the line's end; a comment starting right at the cursor |
| `imports.rs` `Exports::declared` (4) | T | `declared("a")` among two names gives the byte of `a` |
| `imports.rs` `binding_at`, `path_at` | T | Cursor right after the binding; cursor on the closing quote |
| `imports.rs` `component_tag_at`, `programs`, `read_options` | T | A Vue template with a native tag; a nested script layer of depth 2; `components` with a non-object value |
| `block.rs` `code_blocks` (4), `multi_line` (3) | T | A block ending exactly at the asked range's start; an empty range; a block whose last line is blank; a one-line block |
| `grammar.rs` (5) | T | Literal grammars (decision above) |
| `edit.rs` `tree_point` (4) | T, else E | `tree_point` only picks the point it counts from; a test comparing it with a full count at node edges settles which mutants change the result |
| `object.rs` `shrink` (4) | T | Selection equal to a nested layer's root range; a layer at depth 1 under depth 0 |
| `parse.rs` `LayerRef::depth` → 1 | T | The root layer's depth is 0 |
| `parse.rs` `changed_bytes` (2) | T | Two old trees with different serials; changed ranges that touch |
| `highlight.rs` `highlights` `&&` → `\|\|` | T, else E | A capture wholly outside the asked lines is not returned. E if the caller clips it anyway. |

## Files created / modified

- Tests: test modules of `inject.rs`, `layers.rs`, `indent.rs`,
  `imports.rs`, `block.rs`, `grammar.rs`, `edit.rs`, `object.rs`,
  `parse.rs`, `highlight.rs`.
- `.cargo/mutants.toml`: **E** entries with reasons.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`.

## Phase A — inject.rs property generators

Widen the two property tests. Check each mutant against them with its
patch applied, then revert. Record which mutants survive.

## Phase B — inject.rs and layers.rs unit tests, exclusions

Unit tests for the mutants that survived Phase A. Settle each "T, else
E" mutant.

## Phase C — the other files

Unit tests, checked the same way.

## Phase D — Exclusions, version

Check the exclusions against `cargo mutants --list -p glyph-syntax`.
Then the version and the changelog.

## Tests

- Each **T** test fails with its mutant applied and passes without it.
- The widened property tests keep 256 cases and stay under the 10 s
  limit for pure-crate tests (change 221).
- `docker compose run --rm dev cargo nextest run -p glyph-syntax`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 100 mutants have their action done or a `Deviations` row.
- Next patch in `Cargo.toml`; an untagged `CHANGELOG.md` section.
- Roadmap row and this plan's status filled; `CI` green.

## Open risks to watch during implementation

- A widened generator may find a real bug in incremental injections.
  It is fixed in its own change with a plan; its seed is committed in
  that change.
- Tree-sitter's own edge behaviour may make some "touch" mutants
  equivalent; each such verdict goes in `Deviations`.
- About 15 exclusions in one file are a lot. Their regexes name
  functions, not lines.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Widen both `inject.rs` property tests (Phase A) | Only `incremental_layers_equal_a_fresh_parse` widened (edits from or up to a range's bound, over a range whole, over the gap between two); `lazily_moved_layers_equal_eagerly_moved_ones` kept as it was | The widened lazy test finds a real bug: in a PHP page of scripts, deleting a layer's range whole and then inserting at byte 0, `Tree::at(0..0)` gives no layer while the eagerly moved layers give four (seeds below). It fails about once in 20 000 generated cases, roughly one run of 256 in 80, and killed no mutant. Per the open risk it goes to its own change. |
| Kills through the widened generators | None of the planned property-test kills came: every **T** below is a unit test | 4000 cases per mutant over both property tests killed none of the 15 left below; their only failures were the bug above, which fails without the mutant too. |
| `touched_before_new_ranges` (12) T, else E | 3 E (a zero-width touch; the two GONE checks of the `gone` filter that no range reaches); 9 left missed | No generated edit makes tree-sitter keep a token the touches exist for. A test needs a hand-made old tree and ranges; left to the follow-up. |
| `Family::sort` (3), `search` (2), `injections` `>` → `>=` T | Left missed | Same: the property tests reach no case where keeping or not searching a layer differs from a fresh parse. Follow-up. |
| `intersect` (8) T | 2 T (`a_node_over_two_host_ranges_is_cut_at_the_gap`), 6 E | Empty ranges push nothing and the hosts they step past end before every later range; a host ending at the range's start or end gives the same pieces; the other two assign or check what already holds. |
| `Layer::edit`, `edit_range`, `shift` (8) T | 5 T (`a_layer_an_edit_emptied_stays_emptied`, `shift_moves_bounds_past_an_edit_and_keeps_those_before`), 3 E | `edit_range` at the edit's start sets the point the bound already has; no range bound reaches GONE: tree-sitter gives it only on 32-bit overflow. |
| `Layer::clips`, `Injections::touches` T | E | Every caller drops empty clips; a claim that only meets a span makes the search take the layer in and find it again. |
| `span_of` delete arm T | E | Only single layers' spans are read; `span_of` gives combined ones'. |
| `dirty` (2) T, else E | E | Both mutants only merge more: every byte stays covered. |
| `injections` `\|\|` → `&&` | E | An empty range searched too only finds matches whose layers the search then takes in and finds again. |
| `layers.rs` (11) | 2 T (`Cells::peek`, by `layers_read_back_after_many_edits_equal_eagerly_moved_ones` over 4100 layers), 9 E | `peek` with `%` or `*` takes another slot's copy once the cells pass 64 or 4096 layers: a wrong layer, not a slower one. The rest replay from the same or an older copy, or give one of the few more layers `over` may give. |
| `indent_in` (6) T | 3 T (`a_header_inside_a_delimited_node_indents_from_its_own_line`), 3 E | `:147` `<` → `<=` is the old `indent_for_newline` exclusion, renamed with the function. The two `&&` → `\|\|` need a header statement holding the delimited node around the byte, which only a missing closer right at the byte gives; an every-byte check of 26 Python, Lua and SQL texts found no input telling them apart. |
| `header_before` (3) T | 2 T (`a_header_reads_only_its_own_line`), 1 E | `descendant_for_byte_range` takes only nodes ending past the start, so `at..at` finds the node `at..at + 1` does. |
| `imports.rs` `programs` T | E | Every layer inside a Vue script block is its own script layer: the ECMAScript grammars inject nothing. |
| `block.rs` (7) T | E | The walk reaches only nodes ending past the range's start (`goto_first_child_for_byte` skips those ending at it); a sibling at the range's end or a one-line node adds no block; a block starts with a non-blank token and the byte after its trimmed end is on its last line. |
| `edit.rs` `tree_point` (4) T, else E | E | Tree-sitter's points count rows and byte columns as `advance_rows` does, so counting from any node before the byte gives the same point. |
| `highlight.rs` `highlights` T, else E | E | A capture outside the clips paints no byte: the paint loop cuts each one to them. |
| `object.rs` `shrink` (4) | T, through HTML and Markdown selections over several trees | As planned; the cases were found by an every-range check of the fallback. |
| `parse.rs` `changed_bytes` | Its kept changes checked with an HTML tree | Only a grammar with injections keeps its root's changes. |

Seeds of the lazy layer lookup bug (`lazily_moved_layers_equal_eagerly_moved_ones` with the widened generator, each failing without a mutant):

```
cc 4760126889134c5645d89453f4fcf46696ebdb3190c19a5292595d8ef5e7921b # shrinks to pieces = [3], batches = [([(Index(0), 0, 0, 3, Index(0))], Index(0), 0, false), ([(Index(0), 0, 0, 0, Index(0))], Index(0), 0, true)], grammar = Php
cc 8fefbc9e38bac49ddcb924246f37f4804482699a04e0be0ccee3c2cff6cc2374 # shrinks to pieces = [0, 7, 3, 7, 3], batches = [([(Index(0), 0, 0, 3, Index(3689348814741910324))], Index(0), 0, false), ([(Index(0), 0, 7, 0, Index(0))], Index(0), 0, true)], grammar = Php
cc 257fb0b8e5c867c2e7f4685aa4a0dd65fa3a0b93db5deb77a345f76620f0d054 # shrinks to pieces = [6], batches = [([(Index(0), 0, 17, 3, Index(0))], Index(0), 0, false), ([(Index(0), 0, 11, 0, Index(0))], Index(0), 0, false), ([(Index(14757395258967641293), 0, 0, 0, Index(0))], Index(0), 0, true)], grammar = Php
```

## Status

Implemented in 0.12.21 (untagged). Of the 100 mutants, 40 are T,
0 R, 45 E, and 15 stay missed for the follow-up below. Each mutant was
applied to the code by its diff, the crate's tests run, then reverted
(proptest failure persistence off): the 40 T mutants fail, the 45 E
mutants pass. `cargo mutants --list -p glyph-syntax` lists exactly
those 45 fewer (1100 → 1055); the other pure crates list the same
15 608 as before. `glyph-syntax` tests pass (153, 3.3 s) and `make
lint` is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| The lazy layer lookup bug and the lazy test's widened generator, with the seeds above | A behaviour fix, outside a test-only change | A follow-up change with a plan |
| Tests for the 15 missed mutants of `touched_before_new_ranges` (9), `Family::sort` (3), `search` (2) and `injections` (1) | No generated input reaches them; each needs a hand-made old tree | The same follow-up or its own change |
| A rerun over the touched files | Runs start only on request | `Mutants` scope `diff`, on request |
