# Change 341 Implementation Plan — Missed mutants of the 2026-12-24 run: glyph-editor, text editing

Change request: plans from the last mutation run. The full run of
2026-12-24 (`Mutants` workflow run 51617556717, commit `92d57da`, two
servers) holds and is complete: 17 924 mutants tested, 489 missed, 4 of
204 controls caught. This change handles the 89 in `glyph-editor` under
`edit/`. Each is killed by a test (**T**), removed with redundant code
(**R**), or excluded as equivalent with its reason (**E**), as in change
[325](325-missed-mutants-2026-12-22-editor-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `edit/comment.rs` | 5 |
| `glyph-editor` `edit/indent.rs` | 1 |
| `glyph-editor` `edit/jump.rs` | 5 |
| `glyph-editor` `edit/label.rs` | 19 |
| `glyph-editor` `edit/motion.rs` | 6 |
| `glyph-editor` `edit/move_text.rs` | 10 |
| `glyph-editor` `edit/number.rs` | 1 |
| `glyph-editor` `edit/object.rs` | 3 |
| `glyph-editor` `edit/object_motion.rs` | 1 |
| `glyph-editor` `edit/object_scan.rs` | 15 |
| `glyph-editor` `edit/select.rs` | 1 |
| `glyph-editor` `edit/snippet.rs` | 9 |
| `glyph-editor` `edit/surround.rs` | 2 |
| `glyph-editor` `edit/words.rs` | 11 |

Out of scope:

- The other missed mutants: changes
  [340](340-missed-mutants-2026-12-24-core-syntax-lsp.md),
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

54 **T**, 13 **T, else E**, 21 **E**, 1 **T, else R**.
A number in brackets counts the mutants of a row with more than one.

### `edit/comment.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `toggle_comments` `:57` `+` → `*` | T, else E | Toggling a comment where the line's text starts right at an injected language |
| `toggle` `:141` `<` → `<=` | E | At the close marker the char is the marker's own, no space |
| `text_end` `:204` `>` → `>=` | T, else E | A line of whitespace alone; E if only lines with text get here |
| `char_at` `:216` `<` → `<=` | T | A line comment marker that ends the text is removed |
| `kept_selection` `:232` `>` → `>=` | E | An empty range holds no char, so no line break |

### `edit/indent.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `column` `:165` `%` → `+` | T | `tab` after text that holds a tab |

### `edit/jump.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `JumpList::back` `:229` `-` → `+`, `+` → `*`, `+` → `-`, `>` → `==`, `>` → `>=` (5) | T | Going back from a jump list one below its limit, at it, and at it with the present place already in the list |

### `edit/label.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Assigned::groups` `:96` `-` → `+` | T | The number of groups with one more target than labels, with and without an auto-jump |
| `Assigned::groups` `:97` `\|\|` → `&&` | T | One group with an auto-jump, and one without labels |
| `Assigned::find_index` `:127` `<` → `<=` | T | The label after the last target's finds nothing |
| `Columns<'_>::shows` `:236` `+` → `*` | T, else E | An inlay right after the char, at the view's right edge |
| `Columns<'_>::shows` `:241` `<=` → `>` | T | A target pushed past the right edge by an inlay before it gets no label |
| `grapheme_end` `:294` `&&` → `\|\|` | T, else E | A pair whose first char is a prepended mark (U+0600) before a letter, and a `\r\n` |
| `grapheme_end` `:295` `+` → `*` | E | The ASCII path is a shortcut: the boundary search gives the same end |
| `grapheme_end` `:298` `+` → `-` | T | A pair that starts with `é` at the text's start: the mutant subtracts from 0 |
| `Editor::jump_labels` `:517` → `Vec::leak(Vec::new())`, → `Vec::leak(vec![Default::default()])` (2) | T | The labels set are the ones given back |
| `Editor::jump_marks` `:574` guard → true | T | Node labels show in their own view, not in another of the same document |
| `Editor::jump_marks` `:593` guard → true | E | Whatever closes or replaces a search prompt drops its labels first, the reason `search_prompt_open` is excluded for |
| `Editor::search_labels` `:625` → `false` | T | `search_labels` says what was set |
| `Editor::search_label_target` `:733` `\|\|` → `&&` | T | A search label typed after an edit made the labels stale does not jump |
| `Editor::label_jump` `:878` `!=` → `==` | T | After an auto-jump into another view, going back restores that view's selection |
| `Editor::label_key` `:1060` `>` → `>=`, `:1064` `>` → `>=` (2) | T | Space and backspace with a single group end the labels |
| `shown_at` `:1134` `-` → `+` | T | The column of a label on the second row of a wrapped line |
| `origin_of` `:1150` `<` → `==` | T | The labels nearest to a cursor above the rows shown are measured from the first row |

### `edit/motion.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `next_paragraph` `:444` `-` → `+`, `-` → `/` (2) | T, else E | `] p` from the last line, blank and not; E if the line past the text reads as blank as the last one does |
| `prev_paragraph` `:484` `+=` → `*=`, `+=` → `-=` (2) | T | `[ p` from inside a paragraph's first line goes to its start |
| `prev_paragraph` `:487` `>` → `>=` | E | The loop compares only lines below the first, which start past 0 |
| `repeat_last_motion` `:846` delete field `now` | T, else R | A repeated motion runs with the time of the repeat. When no motion reads it, the field goes |

### `edit/move_text.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `kept` `:161` `<=` → `>` | T | A backward and a forward range moved next to a combining mark keep their direction and whole graphemes |
| `place_blocks` `:319` `<` → `<=` | T | Lines moved down past the last line stop there |
| `build` `:416` `-` → `+` | T | The selection after moving a block of lines away from the text's start |
| `reindent` `:461` `+` → `-` | T | A line that starts with a closer, moved into a deeper block |
| `shift_lines` `:522` `>` → `>=` | E | An empty range holds no char, so no line break |
| `shift_lines` `:529` `&&` → `\|\|`, `>` → `>=` (2) | T, else E | A cursor in insert mode at a line's start, indented |
| `shift_changes` `:588` `>` → `>=` | T | Unindenting lines without indent changes nothing and makes no undo step |
| `move_inside_lines` `:640` `==` → `!=` | T | Two ranges on one line moved left: the second stops at the first; on two lines it does not |
| `move_inside_lines` `:650` `<` → `<=` | E | With nothing stepped over both edits are empty |

### `edit/number.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Form::separated_at` `:168` `-` → `+` | T | `999_999` counted up is `1_000_000` |

### `edit/object.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `plain` `:328` `-` → `+` | T | Any bracket takes the innermost pair, also when an outer one of another kind ends earlier in the text than its size suggests |
| `any_quote` `:364` `-` → `/` | T | Any quote takes the shortest of two pairs around the cursor |
| `quote_ends` `:557` `<` → `<=` | T, else E | A range that starts on a quote |

### `edit/object_motion.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `landed` `:226` `<` → `<=` | T | In select mode, an object that starts at the anchor extends to its end |

### `edit/object_scan.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `indentation` `:32` `-` → `/` | T | A range that ends right after a line break does not take the next line's block |
| `Block::around` `:69` `<` → `<=` | T, else E | A block that ends the text; E if the line past it reads as blank and is dropped again |
| `Block::around` `:74` `<` → `<=`, `:77` `>` → `>=` (2) | T, else E | The object on a blank line among blank lines, with text before and after |
| `subword` `:140` `&&` → `\|\|`, `>` → `>=`, `&&` → `\|\|` (3) | T | A subword at `_` as the text's first char, in `__`, and on a space after a word |
| `literal` `:290` `>` → `>=`, `+` → `*` (2) | E | A literal's first char is a digit, which ends the loop |
| `url_end_bracket` `:304` delete arm `'}'` | T | A URL in braces ends before the closing one |
| `url` `:327` `<` → `<=` | E | At the `:` itself the range is empty either way and dropped |
| `url` `:346` `>` → `>=` | E | The char before that end is the `/` of `://` |
| `url` `:349` `>` → `>=`, `+` → `-` (2) | T | `http://` alone is no URL |
| `url` `:352` `+` → `*` | E | The end is always past the scheme's `:` |

### `edit/select.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `copy_on_line` `:170` `\|\|` → `&&` | T, else E | A selection of two lines copied below the line before the last |

### `edit/snippet.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Parser::dollar` `:344` `!=` → `==`, `:347` `+=` → `*=`, `+=` → `-=` (3) | T | An unknown `${...}` form gives no text and goes on after its `}` |
| `Parser::skip_transform` `:386` delete arm `'\\'`, `+=` → `*=` (2) | T | A transform with an escaped slash |
| `Parser::skip_transform` `:393` `&&` → `\|\|` | T | A `$` in the pattern of a transform and a `${1}` in its format |
| `uuid` `:765` `<<` → `>>` | T | The first half of two UUIDs differs |
| `uuid` `:766` `<<` → `>>` | T | The variant digit of many UUIDs is always 8, 9, a or b |
| `Editor::take_placeholder` `:1235` `<` → `<=` | E | Deleting an empty range changes nothing |

### `edit/surround.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `find` `:159` `-` → `+` | T | The nearest pair of any bracket, as for the object |
| `whole_lines` `:215` `>` → `>=` | E | A cursor returned before, and a range ending where its line starts is empty |

### `edit/words.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `mask` `:47` `\|` → `&`, `:48` `<<` → `>>`, `:49` `<<` → `>>`, `-` → `/`, `:50` delete arm `b'_'` (5) | E | The mask only skips words that cannot match; any mapping used for word and query alike lets every match through |
| `WordSet::is_empty` `:64` → `false` | T | `is_empty` of an empty set and of one with a word |
| `scan` `:107` delete `!` | T | A word that runs over two chunks of the rope is one word |
| `candidates` `:278` delete `!` | T | An upper-case letter in the query makes it match case, a lower-case one not |
| `candidates` `:297` `&` → `^` | T | `ee` finds `éé`, a word without an ASCII letter |
| `candidates` `:297` `&` → `\|` | E | It only keeps every word for the matcher, which refuses the wrong ones |
| `candidates` `:326` `>` → `>=` | E | With exactly as many as the limit nothing is cut |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `comment.rs`, `indent.rs`,
  `jumps.rs`, `labels.rs`, `motions.rs`, `move_text.rs`, `numbers.rs`,
  `object_motions.rs`, `objects.rs`, `repeat.rs`, `select.rs`,
  `snippets.rs`, `surround.rs`, `word_completion.rs`; the modules of
  `edit/` where the difference does not show outside.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — Labels and jumps

## Phase B — Comments, indentation, moving lines, motions and numbers

## Phase C — Objects, surround, snippets, words

Each phase: write the tests, see the right one fail with each mutant on
and all pass with none on.

## Phase D — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 89 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Several `usize` mutants only fail because a debug build panics on
  overflow. A test should check the result as well.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Assigned::groups` `:96` T | E | A target is left out only with an auto-jump, and then there is one group whatever the count |
| `place_blocks` `:319` T | E | The count is cut to the lines past the last run, so no step leaves the text |
| `build` `:416` T | E | A block holds its ranges whole, so no position lies past its end |
| `origin_of` `:1150`: a cursor above the rows shown | Seen through a search whose preview scrolled away from where it began | The view follows the cursor everywhere else |
| `separated_at` `:168`: `999_999` counted up | `0xfff_fff_ffff` counted up | Decimal groups are always three digits, where both signs give the same |
| `scan` `:107`: a word that runs over two chunks | A word that ends right where a chunk does | The first is one word with the mutant too |
| `toggle_comments` `:57`: text starting right at an injected language | Text starting right after one | At the start the mutant finds the same language |
| `skip_transform` `:386`, `:393`: an escaped slash, a `$` in the pattern | The escaped slash with a `${1}` in the format, and a bare `$1` in the format | Without a brace in the format both ways end at the same `}` |
| Files of the tests | `tests/` `comment.rs`, `labels.rs`, `motions.rs`, `move_text.rs`, `object_motions.rs`, `select.rs` and the modules of `edit/`; the other files of `tests/` not | The difference shows there, or the helpers are there |
| Every **E** mutant alone leaves the crate's tests passing | The 30 in three sets, those of one expression in different sets | They sit in independent code; alone each leaves the tests of `edit/` and of the touched files passing |

## Status

Implemented in 0.13.99 (untagged); `CI` has not run on it yet. All 89
mutants are handled: 58 T, 1 R (`repeat_last_motion`: no repeatable
motion reads the time), 30 E. Of the 13 **T, else E**, 7 are T and 6 are
E (`text_end`, `next_paragraph` twice, `Block::around` three times).
With each T mutant on, at least one new test fails; with none on they
pass. With the E mutants on, the crate's tests pass. `cargo mutants
--list` leaves out those 30 and no others. The tests of `glyph-editor`
pass and `make lint` is clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
