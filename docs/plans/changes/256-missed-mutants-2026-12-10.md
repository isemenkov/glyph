# Change 256 Implementation Plan — Missed mutants of the 2026-12-10 run

The partial mutation run of 2026-12-10 (run 48493720635, commit
`d674d48`) missed 41 mutants: 13 in `glyph-core`, 28 in `glyph-editor`,
none in `glyph-config`. As in
[change 227](227-missed-mutants-2026-11-30-core.md), each is killed by a
test (**T**), made impossible by removing redundant code (**R**), or
excluded as equivalent with its reason (**E**).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing). Why the
run is partial, and why these 28 counted as caught on 2026-11-30:
change [253](253-mutation-runs-without-replayed-seeds.md).

## Scope recap

| File | Missed | Functions |
|---|---|---|
| `glyph-core/src/diff.rs` | 11 | `lines` |
| `glyph-core/src/grapheme.rs` | 2 | `Graphemes::next` |
| `glyph-editor/src/code_block.rs` | 16 | `Source::key`, `Edges::reader`, `edit_by_indent`, `map_by_indent` 3, `drop_changed` 2, `BLANK`, `Sig::packed`, `Sigs::splice` 2, `Reader::sig`, `drawn_end`, `indent_blocks`, `anchor` |
| `glyph-editor/src/breadcrumbs.rs` | 4 | `SymbolCache::edited`, `queue_breadcrumb_symbols` 3 |
| `glyph-editor/src/explorer.rs` | 3 | `is_marked`, `clear_marks_of`, `filter_cursor` |
| `glyph-editor`, one each | 5 | `command.rs`, `commands.rs`, `cursor.rs`, `dashboard.rs`, `document.rs` |

Out of scope: the 3 451 `glyph-editor` mutants whose kill is void and
the 7 335 not tested. Only a new run can say which of them are missed;
those go to later changes.

## Sources of truth

- `mutants.out` of run 48493720635: `missed.txt`, `diff/`, `log/`.
- The code at `d674d48`, on which the line numbers below are.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **R** or **E** only with the reason | Rule of change 085 |
| `lines`, growing the context above | **R** if the argument below holds in the property test, else **T** | Seven mutants sit on a check that seems never to matter |
| Limits | Literal values (`268_435_456`) | `whole_file_limit_is_inclusive` uses the constant, which moves with the mutant; rule in `testing.md` |
| Verdicts | Each **T** is checked by applying the mutant, each **E** by its reason and the passing suite | Change 231 skipped the recheck |
| Version | Next patch, untagged | Tests, exclusions and a simplification without a change of behaviour |

## Classification

### glyph-core

| Mutant | Action | Test or reason |
|---|---|---|
| `diff.rs:114` `>` → `<`, `:117` (4), `:126` (2) | R, else T | The growth above. A hunk slid down as far as it goes starts at or after the first unequal line, since above it both texts are equal. The heuristic moves it up at most 100 lines and reads 20 more plus one, within the 128 kept lines. Then `top` and `above` go, and the doc comment says why |
| `diff.rs:121` `>` → `>=`, `+` → `*`, `-` → `/` | E | Each only diffs again with more context in more cases, which gives the same hunks |
| `diff.rs:129` `*=` → `+=` | E | More, smaller steps to the same hunks; only slower |
| `grapheme.rs:120` `&&` → `\|\|`, `<` → `<=` | E | The chunk is looked up again where it is still the right one, or at the text's end, where the iterator is done |

### code_block.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `:214` `key` → default | T, else E | Same text under another grammar: the edges are found again. E if every grammar and tab width change already clears them |
| `:663` `map_by_indent` `<` → `<=` | T | A block that starts in an earlier chunk and ends at the last line above the edit, which the edit then makes longer |
| `:755` `drop_changed` `+` → `*` | T | A changed range whose last line opens a block that ends in another chunk |
| `:988` `splice` `-` → `+` | T | `splice(2..=3, …)` with six signatures: the mutant takes it for an edit of equal length |
| `:1002` `splice` `>` → `<` | T | A small last leaf is merged with the one before: assert the number of leaves, sizes chosen so that one remains |
| `:1092` `drawn_end` guard → true | T | `drawn_end(&(0..=3), 1, Some(2))` is `None` |
| `:1231` `indent_blocks` `>` → `>=` | T | `f() {` followed by `}` is no block by indentation |
| `:401` `reader`, `:600` `edit_by_indent`, `:623` `map_by_indent`, `:1040` `Reader::sig` | E | Kept signatures are dropped or ignored and measured again from the same text |
| `:665` `map_by_indent` `>` → `>=` | E | A block that starts at the first line below the edit reads only lines after it, so moving it is right |
| `:739` `drop_changed` `+` → `*` | E | Touching ranges stay two: the same lines are covered and compared |
| `:887` `BLANK` `-` → `/` | E | Blank then reads as not measured, so blank lines are measured again |
| `:902` `Sig::packed` `-` → `/` | E | Only for an indent past 2^31 cells, as the entries beside it |
| `:1259` `anchor` → 0 | E | The scan starts at the top instead of the nearest top-level line: the same blocks, only slower |

### breadcrumbs.rs

| Mutant | Action | Test or reason |
|---|---|---|
| `:331` `!=` → `==` | T | Two edits before the pause: the pause counts from the second one |
| `:330` guard → true | T, else E | The server starts listing symbols while the tree's are shown: it is asked at once, without the pause |
| `:335` guard → true | T, else E | The same change while a request is out: no second one |
| `:102` `<` → `<=` | T, else E | A symbol with an empty range stays after an edit elsewhere. E if an empty range is never in the chain |

### Others

| Mutant | Action | Test or reason |
|---|---|---|
| `command.rs:297` `set_wanted` → `()` | T | Moving down over a short line in a wrapped view comes back to the same column |
| `commands.rs:751` `==` → `!=` | T | The same with two cursors, and two that merge |
| `cursor.rs:92` `&&` → `\|\|` | T | A backward selection extended past its anchor in a text that ends in a line break, the anchor not at the end |
| `dashboard.rs:154` guard → true | T | `o` without `ctrl` opens no window |
| `document.rs:24` `*` → `+` | T | The limit is 268 435 456 bytes |
| `explorer.rs:372` `is_marked` | T | A marked row reads as marked, its neighbour does not |
| `explorer.rs:465` `clear_marks_of` → `()` | T | After moving marked rows, the ones that failed to move stay marked and the moved ones do not |
| `explorer.rs:502` `filter_cursor` → 0 | T | The cursor after typing and after moving left |

That is 19 mutants planned as **T**, 7 as **R** and 15 as **E**.

## Files created / modified

- `crates/glyph-core/src/diff.rs` (the simplification and its doc
  comment, tests).
- `crates/glyph-editor`: `src/code_block/tests.rs`, `src/document.rs`,
  `tests/breadcrumbs.rs`, `wrap.rs`, `select.rs`, `dashboard.rs`,
  `explorer.rs`, `file_ops.rs`.
- `.cargo/mutants.toml`: **E** entries by function name.
- `docs/architecture/core.md` if `lines` is simplified;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — glyph-core

First the argument for `top`: the property test over runs of equal
lines, with `top` removed, 100 000 cases by hand. Then **R** or **T**.

## Phase B — code_block.rs

## Phase C — breadcrumbs, explorer, the single ones

## Phase D — Exclusions, version

`cargo mutants --list` per crate shows exactly the excluded and removed
mutants fewer.

## Tests

- Every **T** test fails with its mutant applied and passes without it.
- `cargo nextest run -p glyph-core -p glyph-editor` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- All 41 mutants have their action done or a `Deviations` row.
- `git diff` shows no `src` change besides the planned ones.
- `Cargo.toml` at the next patch; `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The existing exclusions for `code_block.rs` match by column. New ones
  must not hide other operators at the same column in that function.
- If `top` does matter for some input, the seven mutants become **T**
  and that input is the test.
- Several verdicts come from reading the code. A wrong **E** hides a
  gap, so any doubt ends as **T**.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `lines` without `top` (**R**) | **T** for the seven mutants, no change of `src`: `blank_lines_added_at_the_end_land_as_in_the_whole_diff` | `top` matters. In 2 of 100 000 random pairs of texts ending in blank lines only growing the context above gave the whole diff's hunks. `imara-diff` 0.2 scores a split with only blank lines after it by the split's line number modulo 256, which depends on how many lines are left out above |
| `diff.rs:121` `-` → `/` as **E** | **T**: `a_hunk_sliding_to_blank_lines_before_one_trimmed_line_lands_as_in_the_whole_diff` | With one line left out below, the mutant does not grow the context for a hunk 121 lines above the edge |
| `code_block.rs:663` as **T** | **E** | By indentation the scan of a chunk cuts an open block at the first line past the chunk, which the edit leaves alone: the mutant keeps the range a new scan gives |
| `breadcrumbs.rs:330`, `:335` as **T**, else **E** | **E** | Setting or dropping the server's features forgets what was asked and the request out, so the two guards never differ |
| `explorer.rs:465`: after moving marked rows | After trashing them | Taking rows to move them clears the marks already |
| `command.rs:297`, `commands.rs:751`: moving down | Half pages, the two-cursor cases in `tests/pages.rs` | Only the page motions use these functions |
| `docs/architecture/core.md` only if `lines` is simplified | The two new tests named | It lists the tests of `lines` |

## Status

Done 2026-12-11 in 0.13.18 (untagged): 24 mutants killed by tests, 17
excluded, no `src` change outside test modules.

- Each of the 24, applied alone with the run's own diff, fails only new
  or extended tests.
- The 17 excluded ones pass the tests: the three of `diff.rs` one at a
  time on the `diff` tests, the other 14 in two batches on both crates'
  full suites.
- `cargo mutants --list`: `glyph-core` 921 → 916, `glyph-editor` 12 220
  → 12 208, exactly the 17.
- All 2 008 tests of the two crates pass; `make lint` is clean. The full
  check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Mutants with a void kill (3 451) and untested ones (7 335) | Need a run with change 253 | A full run on request, then follow-up changes |
| Hunks in blank lines at the end of a text differ from `git diff`, and sometimes from the whole diff | Found here, a change of behaviour: 1 → 2 blank lines after 50 others gives 50, `git diff` 51. About 300 of 100 000 random texts ending in blank lines also differ between `lines` and the whole diff, so `core.md` and the doc comment of `lines` promise too much | Its own change |
