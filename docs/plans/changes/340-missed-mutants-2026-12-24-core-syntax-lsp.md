# Change 340 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-core, glyph-syntax and glyph-lsp

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 35 in `glyph-core`,
`glyph-syntax` and `glyph-lsp`. Each is killed by a test (**T**),
removed with redundant code (**R**), or excluded as equivalent with its
reason (**E**), as in change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-core` `history/saved.rs` | 3 |
| `glyph-core` `search.rs` | 9 |
| `glyph-lsp` `client.rs` | 1 |
| `glyph-syntax` `highlight.rs` | 4 |
| `glyph-syntax` `indent.rs` | 1 |
| `glyph-syntax` `inject.rs` | 6 |
| `glyph-syntax` `layers.rs` | 2 |
| `glyph-syntax` `object.rs` | 4 |
| `glyph-syntax` `parse.rs` | 4 |
| `glyph-syntax` `symbol.rs` | 1 |

Out of scope:

- The other missed mutants: changes
  [341](341-missed-mutants-2026-12-24-text-editing.md),
  [342](342-missed-mutants-2026-12-24-explorer-pickers.md),
  [343](343-missed-mutants-2026-12-24-git.md),
  [344](344-missed-mutants-2026-12-24-lsp-popups.md),
  [345](345-missed-mutants-2026-12-24-rows-panels.md),
  [346](346-missed-mutants-2026-12-24-editor-core.md).
- The summary job that failed: change
  [347](347-mutation-verdicts-without-logs.md).
- New behaviour. A test that shows a bug is reported and gets its own
  change.

## Sources of truth

- `missed.txt` of both parts of run 51617556717, and each mutant's patch
  under `diff/`. The parts expire on 2026-12-28; the tables below name
  every mutant, so the plan does not need them.
- The code at `92d57da`, whose line numbers the tables use. Later changes
  move lines, so a mutant is found by its function and text.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **E** only with its reason | A missed mutant marks behaviour no test checks |
| Status of the classification | Read from the code around each mutant, not yet run | Every mutant is applied during the change. One classified wrongly goes to `Deviations` |
| **T, else E** | Write the test; exclude the mutant only when no input can tell it apart | Guessing "equivalent" would hide a gap for good. This run caught four exclusions that were such guesses |
| **T, else R** | Write the test; remove the field when nothing reads it | cargo-mutants 27.1.0 does not apply `exclude_re` to `delete field` |
| Where a test goes | Through the public API where the difference shows there, else in the module | A test of behaviour survives a refactoring |
| Limits | Literal values, not the constant | The constant moves with the mutant |
| How mutants are applied | In a scratch copy behind a runtime switch, as change 325 did | The working tree never holds a mutant, and one build serves all but those in constants |
| Experiment | No | Tests and exclusions only |
| Version bump | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour |

## Classification

14 **T**, 14 **T, else E**, 5 **E**, 2 **T, else R**.
A number in brackets counts the mutants of a row with more than one.

### `glyph-core` `history/saved.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `History::to_bytes` `:189` `>` → `>=` | T, else E | A size limit equal to what is left after dropping the oldest revisions keeps the rest |
| `History::only` `:311` `+` → `*` | T | After old revisions were dropped, going from one branch to another passes their common revision |
| `History::only` `:311` delete field `depth` | T, else R | The same test; the old depths are all off by one amount, so when only the root tells them apart the field goes. cargo-mutants cannot exclude `delete field` |

### `glyph-core` `search.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `non_empty` `:356` guard → true | T, else E | Repetitions of at least one whose inside can match empty: `(a*)+`, `(a*){2,}`, `(a*)+?` |
| `non_empty` `:365` delete field `min` | T, else R | `a*` before text without `a`: only non-empty matches. When the search skips the empty ones anyway, the field goes |
| `<impl Cursor for Until<'_>>::utf8_aware` `:494` → `false`, → `true` (2) | T, else E | A match with a Unicode word boundary at a chunk's edge; E if Ropey's chunks, which never split a char, make both answers right |
| `<impl Cursor for Until<'_>>::advance` `:499` `>` → `<`, `>` → `==`, `>` → `>=` (3) | T | A stop set during a search ends it at the next chunk not read before, and not while it goes back over read ones |
| `<impl Cursor for Until<'_>>::total_bytes` `:511` → `None` | T, else E | A pattern anchored at the text's end over several chunks; E if the engine takes it only as a hint |
| `last_match` `:804` `>` → `<` | T | The last match, found far from the limit, is settled |

### `glyph-lsp` `client.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Client::response` `:1489` `==` → `!=` | T | An error answer to a semantic token request forgets the ask |

### `glyph-syntax` `highlight.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `overlap` `:114` `<` → `<=` | T, else E | Two ranges that only touch do not overlap |
| `ends` `:191` `<` → `<=` | E | A one-byte range gives its byte twice, and widening by it twice is widening once |
| `ends` `:192` `+` → `*`, `+` → `-` (2) | T, else E | A changed node that shares only its first, or only its last, byte with the range widens it |

### `glyph-syntax` `indent.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `closers` `:291` `&&` → `\|\|` | T | A closer of a nested node, and another capture of the same node, are no closers of it |

### `glyph-syntax` `inject.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Family<'a>::sort` `:470` `&&` → `\|\|` | T | Two combined patterns in one host, only one of them with new ranges |
| `Family<'a>::sort` `:477` delete `!` | T | A combined layer the edit leaves alone is kept, not parsed again; an emptied one is parsed |
| `search` `:541` `\|\|` → `&&` | T, else E | A claim that touches a layer's span but none of its ranges, and the other way round; E for the reason of the neighbouring exclusion in `Family::sort` |
| `touched_before_new_ranges` `:622` `<` → `<=` | E | No bound reaches GONE, as for the same comparison of the start, excluded already |
| `dirty` `:645` guard → false | T, else E | Ranges that overlap are one; E if searching the shared bytes twice only costs time |
| `query` `:776` `>` → `>=` | E | A query without patterns finds nothing, so asking it is only slower |

### `glyph-syntax` `layers.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Cells::peek` `:120` `%` → `+` | E | It finds no layer, or none in its place; `Cells::peek` → `None` is excluded already: the layer is replayed from an older copy |
| `Inner::replay` `:273` `<=` → `>` | T, else E | A layer read at an older entry of the log than the kept copies |

### `glyph-syntax` `object.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:213` `*` → `+` | T | The chunk is 16384 bytes |
| `placed_in` `:369` `==` → `!=` | T, else E | Comments found by two patterns come in text order |
| `placed_in` `:375` `<` → `<=`, `<` → `==` (2) | T | Two comments that touch, `/* a *//* b */`, are two objects; one inside another is none of its own |

### `glyph-syntax` `parse.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Tree::edit` `:84` `+` → `*` | T, else E | An edit right before an injected range looks at that range again |
| `changed_bytes` `:233` guard → false | T, else E | The changes of a tree parsed from an edited old one, next to the same without the kept list |
| `changed_bytes` `:243` guard → false | E | A layer kept as it is has no changed ranges against itself |
| `run` `:340` `&&` → `\|\|` | T | Parsing under another grammar, and with other language names, takes no old layers |

### `glyph-syntax` `symbol.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `in_python_class` `:231` `&&` → `\|\|` | T | A function in an `if` in a class body, and one in another function, is no method |

## Exclusions to remove

The run tests every excluded mutant as a control and names the caught
ones. Each of these is caught by a test about the very behaviour, so it
is no equivalent mutant:

| Exclusion | Caught by | Why the reason was wrong |
|---|---|---|
| `touched_before_new_ranges` `:622:47` `&&` → `\|\|` | `a_range_added_to_a_layer_marks_the_gap_before_it` | "No bound reaches GONE" makes the first comparison always true, so with `\|\|` every old range counts as gone, also those still there |
| `injections` `:813:36` `\|\|` → `&&` | `an_empty_range_is_searched_only_at_the_texts_end` | An empty range inside the text is searched |
| `Inner::over` `:311:52` `<` → `<=` | `a_layer_whose_first_range_is_deleted_is_not_over_its_place` | A moved layer starting at `below` is reported |

`replace anchor -> usize with 0` matches no mutant any more: the function
is gone. Its entry goes too.

## Files created / modified

- Tests: the modules of `history/saved.rs`, `search.rs`, `client.rs`,
  `highlight.rs`, `indent.rs`, `inject.rs`, `layers.rs`, `object.rs`,
  `parse.rs` and `symbol.rs`.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `glyph-core` and `glyph-lsp`

## Phase B — `glyph-syntax`

Each phase: write the tests, see the right one fail with each mutant on
and all pass with none on.

## Phase C — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-core -p glyph-syntax -p glyph-lsp` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 35 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The exclusions of `inject.rs` and `layers.rs` name columns, some also
  lines. A new test in the same file moves no code above it, a removed
  field does.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `History::only` `:311` `+` → `*` T, delete field `depth` T, else R | Both R: the field is gone | The cut history is only written out, and the bytes hold no depths; reading them back counts them anew |
| `closers` `:291`: a closer of a nested node, and another capture of the same node | Only the other capture is tested | The query runs with a start depth of 0, so it matches no nested node |
| `run` `:340`: another grammar, and other language names | Only other names are tested | Tree-sitter gives no tree when the old one is of another language |
| `placed_in` `:375`: a comment inside another is none of its own | Not tested | The two comments that touch kill both mutants |
| `Tree::edit` `:84`: an injected range right after an edit | A multi-line comment right after an edit is colored again | The same byte, seen in the highlights |
| Every **E** mutant leaves the crate's tests passing | One property test failed in the first runs, with the mutants and without | It found a bug that was there before, see the deferral table; without its seed all pass |

## Status

Implemented in 0.13.97 (untagged); `CI` has not run on it yet. All 35
mutants are handled: 22 T, 2 R, 11 E. Of the 14 **T, else E**, 8 are T
and 6 are E (`utf8_aware` twice, `total_bytes`, `dirty`, `placed_in`
`:369` and `changed_bytes` `:233`). With each T mutant on, at least one
new test fails; with none on they pass. With each E mutant on, the
crate's tests pass. The three wrong exclusions are caught by the tests
the plan names, and the new tests catch none of the kept exclusions
near them. `cargo mutants --list` leaves out the 11 and no others, and
shows the three again. The tests of the three crates pass and
`make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
| A wrong match where two chunks of the rope meet: `aa\|a` in `éaa a éa` finds `a ` with the space. Found by `a_form_finds_what_skipping_finds`, which fails on the rare random case that hits it; also at `be0e2e5` | A bug gets its own change | Change [356](356-search-at-chunk-edges.md) |
