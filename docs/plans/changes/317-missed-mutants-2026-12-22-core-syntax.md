# Change 317 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-core, glyph-syntax

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 30 in `glyph-core` and `glyph-syntax`.
Each is killed by a test (**T**), removed with redundant code (**R**),
or excluded as equivalent with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-core` `history/saved.rs` | 1 |
| `glyph-syntax` `highlight.rs` | 3 |
| `glyph-syntax` `indent.rs` | 1 |
| `glyph-syntax` `inject.rs` | 16 |
| `glyph-syntax` `layers.rs` | 4 |
| `glyph-syntax` `object.rs` | 4 |
| `glyph-syntax` `parse.rs` | 1 |

Out of scope:

- The other missed mutants: changes
  [318](318-missed-mutants-2026-12-22-text-editing.md),
  [319](319-missed-mutants-2026-12-22-explorer-files.md),
  [320](320-missed-mutants-2026-12-22-git.md),
  [321](321-missed-mutants-2026-12-22-git-log.md),
  [322](322-missed-mutants-2026-12-22-pickers.md),
  [323](323-missed-mutants-2026-12-22-lsp-popups.md),
  [324](324-missed-mutants-2026-12-22-rows-panels.md),
  [325](325-missed-mutants-2026-12-22-editor-core.md).
- The 8 819 mutants the run did not reach: change
  [326](326-resume-mutants-after-new-commits.md) makes it possible to
  finish it.
- New behaviour. A test that shows a bug is reported and gets its own
  change.

## Sources of truth

- `mutants.out` of run 51114372209: `missed.txt`, and each mutant's
  patch under `diff/`.
- The code at `e90d1fe`, whose line numbers the tables use. Later
  changes moved some lines, so a mutant is found by its function and
  text.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code, not yet run | Every mutant is applied to the code during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

11 **T**, 14 **T, else E**, 5 **E**. A number in brackets counts the
mutants of a row with more than one.

### `glyph-core` `history/saved.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `History::only` `:311` delete field `last_child` | T, else E | A history trimmed so that a kept revision loses all its children: redo there does nothing |

### `glyph-syntax` `highlight.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `overlap` `:114` `<` → `<=` | T, else E | An edit ending exactly where a highlight starts does not count it as changed |
| `ends` `:191` `<` → `==`, `<` → `>` (2) | T, else E | Editing inside a node of several bytes finds the highlights at both its first and its last byte |

### `glyph-syntax` `indent.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `delimited` `:325` `\|\|` → `&&` | T | A node whose only delimiter is missing its partner (opener and closer are the same child) gives no indent |

### `glyph-syntax` `inject.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `edit_range` `:170` `<` → `<=` | E | No bound reaches `GONE`, the same reason as the entry for `Layer::edit` |
| `Family<'a>::sort` `:456` `\|\|` → `&&`, `:457` `\|\|` → `&&`, `:458` `\|\|` → `&&` (3) | T, else E | Layers kept or searched again: one emptied, one only claimed, one only touched, one outside its host, each alone; the result equals a parse from scratch |
| `search` `:542` `\|\|` → `&&`, `:549` `\|\|` → `&&` (2) | T, else E | The same cases for a combined layer's ranges |
| `touched_before_new_ranges` `:592` `==` → `!=` | T | A layer whose ranges stay the same keeps its tree untouched; one with other ranges is marked |
| `touched_before_new_ranges` `:601` `<` → `>` | T | A range added before the layer marks the bytes between as changed |
| `touched_before_new_ranges` `:622` `<` → `>`, `<` → `==`, `&&` → `\|\|` (3) | T | A range gone from the layer marks its bytes; one still there does not |
| `touched_before_new_ranges` `:624` `<=` → `>` | T | The mark starts at the end of the range before the gone one |
| `touched_before_new_ranges` `:629` `+` → `*` | T, else E | An empty gone range still marks one byte |
| `Injections::touches` `:761` `<` → `<=` | E | A claim that only meets a layer's span makes the search take it in and find it again, the reason of the entry one column group earlier |
| `injections` `:813` `!=` → `==` | T | An empty search range in the middle of the text is skipped, one at its end is not |
| `intersect` `:922` delete field `end_point` | T | A range cut at its host's end carries the host's end point, not its own |

### `glyph-syntax` `layers.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Layers::edit` `:37` `&&` → `\|\|` | E | Without edits, or without layers, there is nothing to move |
| `Cells::peek` `:117` → `None` | E | Without the kept copy the layer is replayed from an older one: the same layer, only slower, as for `Inner::get` |
| `Inner::replay` `:274` `>` → `==` | E | The same: a later start only saves replaying |
| `Inner::over` `:305` delete `!` | T | With layers moved by pending edits, a lookup finds them at the new place and not at the old one |

### `glyph-syntax` `object.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `shrink` `:93` `>` → `>=` | T, else E | Shrinking from a node of an outer layer never picks a sibling layer of the same depth |
| `Objects<'a>::find_in` `:290` `/` → `*` | T, else E | The previous object across a chunk edge, with objects in later chunks too |
| `Objects<'a>::chunk` `:314` `*` → `/` | T, else E | Objects in the third chunk are found once and only there |
| `between_brackets` `:522` `\|\|` → `&&` | T | A bracket pair whose closer is missing gives the whole node |

### `glyph-syntax` `parse.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `merged` `:256` `<` → `<=` | T, else E | Empty ranges given with full ones do not split or widen the merged list |

## Files created / modified

- Tests: the modules of the files above, where layers and ranges are
  private.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `glyph-core`, and `highlight.rs`, `indent.rs`, `object.rs`, `parse.rs`

## Phase B — `inject.rs`, `layers.rs`

Each phase: write the tests, apply each mutant by its text, see the
right test fail, revert it.

## Phase C — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-core -p glyph-syntax` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- All 30 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The layer and injection mutants (`inject.rs`, `layers.rs`) decide what
  is parsed again. Many only make more work. Each **T, else E** there is
  settled by comparing with a parse from scratch over the existing
  generators, not by reasoning alone.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `History::only` `:311` T, else E | R: the `last_child: None` it deletes is gone | No input tells it apart: the oldest revisions go first, each with its descendants, so only the new root loses children, and every other parent gets its `last_child` set again below. 8 000 random trims, 2 944 of which cut something, gave the same bytes. E is not possible: cargo-mutants 27.1.0 does not apply `exclude_re` to `delete field` mutants (noted in `testing.md`). |
| `delimited` `:325`: a node whose opener and closer are the same child | A byte inside a closer of several bytes (`</\|p>`, `e\|nd`) | The mutant joins the last two conditions, so it shows where the closer starts before the byte. |
| `sort` `:456`, `:457` T, else E | E, the entry pinned to the lines | After `search` a claim touches a single layer's span exactly when one touches its ranges, and an emptied layer's span meets the edit that emptied it. `:458` has the same column and text and is T. |
| `search` `:542` T, else E | E, the entry pinned to the line | Where a host stops holding a layer, its changed ranges already cover the bytes. `:541` has the same column and text and is caught. |
| `Inner::over` `:305`: a moved layer found at the new place and not at the old one | A layer whose first range was deleted is not found where that range was | The lookup without the moved layers never misses one, it only gives more. |
| `between_brackets` `:522`: a pair whose closer is missing | A body that starts with a bracket and does not end in one (PHP `fn($a) => (int) $a`) | A closer the parser made up still counts as a bracket. |
| `shrink` `:93`: a sibling layer of the same depth | The layer the range is in, not parsed again after an edit | Siblings never lie inside each other; the layer itself comes up again when its range is the bytes. |
| `find_in` `:290`, `chunk` `:314` through the objects found | Tests of the chunks searched and of what one holds | The mutants find the same objects and only search more text. |
| A script applies each mutant by its text and reverts it | All mutants behind a runtime switch in a scratch copy, one build, the crate's tests once per mutant | The working tree never held a mutant. |

## Status

Implemented in 0.13.78 (untagged), `CI` pending. All 30 mutants are
handled: 21 T, 1 R, 8 E. With each switched on the crates' tests ran
once: the 21 T mutants fail, the 8 E ones pass. About 50 000 random
edits of PHP, HTML, Markdown and Vue texts also gave the same layers
with and without the E mutants of `sort`, `search` and `touches`.
`cargo mutants --list` for the two crates shows exactly the 8 excluded
and the removed one fewer (2 362 → 2 353). The tests of both crates
pass and `make lint` is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
