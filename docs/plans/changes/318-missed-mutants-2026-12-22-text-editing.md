# Change 318 Implementation Plan — Missed mutants of the 2026-12-22 run: glyph-editor, text editing

The full mutation run of 2026-12-22 (`Mutants` workflow run 51114372209,
commit `e90d1fe`) was cut off after 8 765 of 17 584 mutants. Its
verdicts hold: 1 of 52 tested controls was caught. It missed 808
mutants; this change handles the 116 in `glyph-editor` under `edit/`.
Each is killed by a test (**T**), removed with redundant code (**R**),
or excluded as equivalent with its reason (**E**), as in change
[227](227-missed-mutants-2026-11-30-core.md).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed |
|---|---|
| `glyph-editor` `edit/comment.rs` | 3 |
| `glyph-editor` `edit/history.rs` | 1 |
| `glyph-editor` `edit/join.rs` | 2 |
| `glyph-editor` `edit/label.rs` | 32 |
| `glyph-editor` `edit/motion.rs` | 1 |
| `glyph-editor` `edit/move_text.rs` | 14 |
| `glyph-editor` `edit/number.rs` | 2 |
| `glyph-editor` `edit/object.rs` | 2 |
| `glyph-editor` `edit/object_scan.rs` | 20 |
| `glyph-editor` `edit/pairs.rs` | 1 |
| `glyph-editor` `edit/select.rs` | 1 |
| `glyph-editor` `edit/snippet.rs` | 19 |
| `glyph-editor` `edit/surround.rs` | 3 |
| `glyph-editor` `edit/words.rs` | 15 |

Out of scope:

- The other missed mutants: changes
  [317](317-missed-mutants-2026-12-22-core-syntax.md),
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

84 **T**, 9 **T, else E**, 23 **E**. A number in brackets counts the
mutants of a row with more than one.

### `edit/comment.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `toggle` `:146` `>` → `>=` | T | Removing the block comment `/* */`, whose only space is both the one after the opener and the one before the closer |
| `toggle` `:147` `>` → `>=` | E | The closer comes after an opener, so `close_start` is never 0 |
| `kept_selection` `:239` `>` → `>=` | T, else E | A cursor without a range, at the place a block comment opens |

### `edit/history.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `steps_text` `:140` `<` → `<=` | T, else E | The message of a step that ends where it began |

### `edit/join.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `join` `:45` `+` → `*` | T, else E | `Alt-J` selects each joined space as one character |
| `edits` `:91` `+` → `*` | T | Joining three indented lines in one go, in the middle of a text |

### `edit/label.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Assigned::label` `:108` `\|\|` → `&&` | T | `label` past the last target, with labels given, is `None` |
| `Columns<'_>::shows` `:243` `+=` → `*=` | T | A target after two inlay hints on a row scrolled sideways |
| `Columns<'_>::shows` `:251` `+` → `*`; `grapheme_end` `:298` `+` → `*` (2) | E | `next_grapheme_boundary` is past the position anywhere before the text's end, so `max` never picks the other side |
| `Ahead<I>::skip_to` `:275` → `()`, `<` → `==`, `<` → `>` (3) | E | `get` counts from where the window starts, so chars that are not dropped only stay in memory longer |
| `grapheme_end` `:294` `!=` → `==` | E | The ASCII path is a shortcut: the boundary search gives the same end, and line content holds no `\r` |
| `scan` `:325` `+` → `*` | T | On a wrapped line, a row's pairs end at that row |
| `scan` `:335` `<` → `<=` | T, else E | No pair starts at the row's end |
| `scan` `:345` `<=` → `>`, `:347` `+=` → `-=` (2) | T | Inlay hints before a target move it right: it leaves the view at the right edge, not earlier |
| `scan` `:359` `>=` → `<`, `:360` `+=` → `*=`, `+=` → `-=` (3) | T | In a view scrolled sideways, targets left of it are not labeled and those in it are |
| `scan` `:369` `-` → `/` | T | A second grapheme of two chars is not taken as its first char |
| `scan` `:380` `-` → `+` | T | The target's column on the second line of a text |
| `Editor::safe_labels` `:532` `!=` → `==` | T | Digits are no labels in normal and select mode |
| `Editor::search_prompt_open` `:610` → `true` | T | Without a search prompt the label keys do not go to the search |
| `Editor::label_search` `:671` `+` → `*` | T | Search labels when the first row shown is the second row of a wrapped line |
| `Editor::label_candidates` `:757` delete `!` | T, else E | Labels asked while the focused view is not in the layout still cover it, once |
| `Editor::label_key` `:1051` `\|\|` → `&&` | T | `Esc` and `Ctrl-c` each end label mode |
| `columns_of` `:1099` delete `!`, `&&` → `\|\|`, `>` → `==`, `:1102` `+` → `-` (4) | T | Labels with soft wrap on, with a width of 0, and with the view scrolled sideways: only the last cuts by column |
| `shown_at` `:1123` `<` → `<=` | T | A target on the first row under the view gets no label |
| `shown_at` `:1130` `-` → `+`; `origin_of` `:1156` `-` → `+`, `:1160` `-` → `+`, `+` → `*` (4) | T | Row and column of target and origin on a wrapped line below the first line, exact numbers |
| `origin_of` `:1146` `<` → `<=` | E | At the top row both branches give row 0 |

### `edit/motion.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `prev_paragraph` `:492` `&&` → `\|\|` | T | `[ p` with a count from inside a paragraph passes the bound only when it is cut there |

### `edit/move_text.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `real_lines` `:66` `>` → `>=` | T | An empty text has one line, not none |
| `line_span` `:84` `-` → `+`, `-` → `/` (2) | T | A selection reaching into the empty last line ends at the last real line |
| `line_end` `:89` `+` → `*` | T, else E | The end of the last line without a break |
| `width` `:117` `/` → `*`, `+` → `*`, `+` → `-`, `*` → `+` (4) | T | The width of ` \t`, `\t\t` and `   \t` at tab widths 4 and 3 |
| `kept` `:156` `<` → `<=` | T, else E | An empty old range keeps the forward direction |
| `kept` `:162` `\|\|` → `&&` | T | A one-character selection stays one block after its line moves |
| `shift_lines` `:533` `>` → `<`, `>` → `==` (2) | T | A selection ending at a line's start stays off the next line when lines are indented |
| `shift_changes` `:585` `<` → `<=` | T, else E | Unindenting a last line of spaces shorter than the indent unit, without a break after it |
| `move_inside_lines` `:635` `>` → `>=` | E | With `end == to` both edits are empty |

### `edit/number.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Form::separated_at` `:166` `-` → `+` | T | `1_000_000` counted up to a longer number keeps groups of three |
| `prefixed` `:229` `+` → `-` | T | `0x1_g`: the separator without a digit after it is no part of the number |

### `edit/object.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `quote_ends` `:544` `>` → `>=`, delete `!` (2) | T | A quote object from a selection that ends at the line's end, past it, and from a cursor at the line break |

### `edit/object_scan.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `indentation` `:32` `-` → `+` | T | The indentation object of a selection whose last char ends its line |
| `indentation` `:39` `&&` → `\|\|` | T | A selection equal to the block grows to the header; a cursor, a different selection and `around` do not |
| `Block::around` `:60` `+` → `*` | E | Every line from `first` to `last` is blank here, so starting at `last` itself adds nothing |
| `Block::around` `:69` `+` → `*` | T, else E | A block that reaches the text's last line |
| `Block::around` `:74` `<` → `>` | T | A block after blank lines starts at its first line with text |
| `subword` `:163` `&&` → `\|\|`, `+` → `-`, `:166` `-` → `+`, `-` → `/` (4) | T | `around` a subword in `foo__bar`, `foo_`, `_foo` and `a_b` |
| `holds` `:195` `<` → `<=` | T | A cursor right after a number or an address is not on it |
| `holds` `:197` `<=` → `>`, `&&` → `\|\|` (3) | T | A selection inside, across each end of and around a number |
| `literal` `:266` delete arm `(Some('0'), Some('o' \| 'O'))` | T | `0o17` is one number |
| `url_end_bracket` `:303` delete arm `']'` | T | `[https://a.b/c]` leaves the closing bracket out; `https://a.b/[c]` keeps it |
| `url` `:319` `&&` → `\|\|` | T | `a:b`, `a:/b` and `a//b` are no addresses |
| `url` `:327` `<` → `>`, `:328` `+=` → `-=` (2) | T | `3http://a.b`: the address starts at the first letter |
| `url` `:349` `<` → `<=` | T | `://a.b` without a scheme is no address |
| `url` `:352` `+` → `-` | E | `end` is at least `at + 3`, so `max` never picks the other side |

### `edit/pairs.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `next_char` `:32` `<` → `<=` | E | At the text's end the next boundary is the end itself, never one past it |

### `edit/select.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Spot::on` `:223` `<` → `<=` | T | Copying a cursor past the end of a last line that has no break |

### `edit/snippet.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `Parser::skip_transform` `:405` `+=` → `-=` | T | A variable transform with flags, `${TM_FILENAME/a/b/gi}`, is skipped up to its brace |
| `resolve` `:519` `+=` → `*=` | T | Two unknown variables in one snippet become two separate placeholders |
| `Variables::get` `:750` `<` → `<=` | T | The offset in UTC is `+00:00`, west of it `-05:00` |
| `uuid` `:766` `\|` → `^` | E | The bits set are cleared just before, so `\|` and `^` agree |
| `SnippetSession::selection` `:892` `<=` → `>`, `&&` → `\|\|`, `:897` `&&` → `\|\|`, `<=` → `>` (5) | T | With two cursors, `Tab` keeps the primary cursor in its own copy of the snippet |
| `SnippetSession::touched_by` `:925` `+` → `-`, `:926` `+=` → `*=`, `+=` → `-=` (3) | T | After two deletions before and in the snippet, only the second one touches it |
| `Editor::snippet_at` `:1022` `!=` → `==`, `&&` → `\|\|` (3) | T | `TM_CURRENT_LINE` on lines ending in `\n` and `\r\n` |
| `Editor::snippet_at` `:1026` `<` → `<=` | T | A snippet expanded in a word at the end of a text without a last break |
| `Editor::select_stop` `:1110` `>` → `>=` | T | A stop with one choice opens no menu |
| `Editor::take_placeholder` `:1214` `\|\|` → `&&` | T | Typing in insert mode outside a snippet, and in a snippet outside insert mode, takes no placeholder |
| `Editor::take_placeholder` `:1223` `<` → `<=` | T | At an empty stop typing takes no placeholder |

### `edit/surround.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `whole_lines` `:215` `&&` → `\|\|` | T | Selections of a whole line, a whole line without its break, and a part up to the next line's start |
| `removed` `:290` `>` → `<` | T | Removing a tag alone on its line drops the line; with text beside it, it does not |
| `removed` `:296` `>` → `>=` | T | Removing a tag alone in a one-line text |

### `edit/words.rs`

| Mutant | Action | Test or reason |
|---|---|---|
| `:24` `*` → `+` | T | The limit is 8388608 bytes |
| `mask` `:46` → `0`, → `1`, `:48` delete arm `b @b'a'..= b'z'`, `-` → `/`, `:49` delete arm `b @b'0'..= b'9'`, `:50` `<<` → `>>` (6) | E | The mask only skips words that cannot match; any mapping of a byte to bits, used for word and query alike, lets every match through |
| `<impl Hasher for WordHasher>::write` `:204` `^` → `&`, `^` → `\|` (2) | E | Any hash function finds the same words |
| `candidates` `:283` `==` → `!=` | T | `cafe` finds `café`, and `café` does not find `cafe` |
| `candidates` `:330` `-` → `+` | T | One candidate more than the limit: the best ones stay, none is lost |
| `candidates` `:330` `-` → `/` | E | Selecting one place later leaves the same candidates before it |
| `folded_subsequence` `:347` → `true` | E | A check before the matcher, which decides |
| `folded_subsequence` `:351` `==` → `!=` | T | A lower-case query over words with capitals finds its subsequences |
| `indexed` `:362` `&&` → `\|\|` | T | Words of generated documents and of ones over the limit are not indexed |

## Files created / modified

- Tests: `crates/glyph-editor/tests/` `labels.rs`, `move_text.rs`,
  `objects.rs`, `numbers.rs`, `snippets.rs`, `surround.rs`, `join.rs`,
  `comment.rs`, `motions.rs`, `select.rs`, `word_completion.rs`; the
  module of a private function where only it shows the difference.
- `.cargo/mutants.toml`: an entry per **E**, naming the function, with
  its reason above it.
- The files in the scope table only where an **R** turns up.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — `label.rs`

## Phase B — `object.rs`, `object_scan.rs`, `number.rs`, `surround.rs`, `select.rs`, `pairs.rs`

## Phase C — `snippet.rs`, `words.rs`

## Phase D — `move_text.rs`, `join.rs`, `comment.rs`, `motion.rs`, `history.rs`

Each phase: write the tests, apply each mutant by its text, see the
right test fail, revert it.

## Phase E — Exclusions, version

`cargo mutants --list` no longer shows the excluded mutants and still
shows their neighbours. Then the version and the changelog.

## Tests

- Every **T** test fails with its mutant and passes without it; every
  **E** mutant leaves the crate's tests passing.
- `cargo nextest run -p glyph-editor` in the dev container, then `make
  lint`. The full check is left to `CI`.

## Definition of done

- All 116 mutants are handled or have a `Deviations` row.
- `git diff` touches no code besides tests and named **R** edits.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Some of these can be real bugs seen for the first time, such as
  removing `/* */` or labels beside inlay hints. A test that fails
  without its mutant is a bug: stop and report it, as a change of its
  own.
- A mutant applied by hand can stay in the tree. A script applies and
  reverts them, and the diff is read at the end.
- Tests run under a 10 s limit in `CI`; none may wait on real time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `line_span` `:84` (2) T | R: `.min(lines - 1)` is gone | A range ending on the empty line after a final break ends at its start, so it already counts to the line before |
| `line_end` `:89` T, else E | R: the branch is gone | The rope gives the text's end as the start of the line past the last one |
| `quote_ends` `:544` (2) T | R: the check is gone; tests of ranges at and past a line's end added | A range past the line's end has no quote of the line after it, which already gives `None` |
| `kept_selection` `:239`, `scan` `:335` T, else E | T | A gap in insert mode where the comment opens moves with its text; on a last line without a break, in a view that cuts by column, the mutant reads past the text |
| `steps_text` `:140` T, else E | E | A step that ends where it began never gets there: it is told as no change |
| `join` `:45` T, else E | E | Outside insert mode an empty range is placed as the block at its char; the same result in normal and select mode, with combining marks, after undo and redo |
| `Editor::search_prompt_open` `:610` T | E | Every way a search prompt closes or is replaced drops its labels first, so none are left to ask about |
| `Block::around` `:69`, `kept` `:156`, `shift_changes` `:585` T, else E | E | The line past the text reads as blank and is dropped again; an empty range returned before; the char after the leading whitespace always exists, as blank lines are left out |
| `url` `:352` E | T | It underflows for `://` at the text's start |
| `folded_subsequence` `:347` E | T | A unit test of the function shows it |
| `resolve` `:519`: two unknown variables become two placeholders | Two unknown variables after the last possible index mirror each other | With their own indices the ids are never compared |
| `Columns::shows` `:243`: the inlays' width | The count of inlays passed: the mutant loops forever, which the test's time limit ends | Column 22 is `next += 1` |
| `kept` `:162`, `removed` `:296` through the API | In their modules | No command found that shows the difference |
| An entry per **E** | The entries also cover two more mutants of `uuid` and one of `WordHasher::write` that the run did not report; `^` → `&` there is named by its line | The same operator in the same function, equivalent for the same reason. `&` over the last bytes of a word is not excluded: it finds the same words, but so slowly that a mutation run counts it as caught |
| Each mutant applied by its text, then reverted | All mutants behind a runtime switch in a scratch copy, one build, the new and changed tests once per mutant | The working tree never held a mutant |
| The crate's tests once per **E** | Once with one **E** of each function on together, once more for the second ones; the third and later ones of a function against the tests of words, labels, completion, popups and snippets | The full tests take two minutes a run; no mutants of different functions depend on each other |

## Status

Implemented in 0.13.83 (untagged), `CI` pending. All 116 mutants are
handled: 84 T, 5 R, 27 E. With each of the 84 switched on, at least one
of the new or changed tests fails, or runs out of time for the one that
loops forever (`Columns::shows` `:243`); with none on they pass. With
the 27 and the 3 more the exclusions cover switched on, no test fails.
`cargo mutants --list` leaves out those 30 and no others under `edit/`.
No test showed a bug. The tests of `glyph-editor` pass and `make lint`
is clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only on approval | The next run |
