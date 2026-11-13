# Change 085 Implementation Plan — Missed mutants of the 2026-11-08 run

The first full mutation run (2026-11-08, cargo-mutants 27.1.0, the pure
crates) tested 5262 mutants: 4525 caught, 638 unviable, 12 timed out,
87 missed (`mutants.out/missed.txt`). Each missed mutant is a change to
the code no test notices. Kill each one with a test that checks the
behaviour it breaks; where a mutant cannot change behaviour, either
remove the redundant code that makes it possible or exclude it in
`.cargo/mutants.toml` with the reason.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) (mutation testing).

## Scope recap

Missed mutants per crate:

| Crate | Missed | Files |
|---|---|---|
| `glyph-config` | 6 | `key.rs` 4, `languages.rs` 2 |
| `glyph-core` | 15 | `search.rs` 6, `selection.rs` 4, `change.rs` 2, `grapheme.rs`, `history.rs`, `position.rs` 1 each |
| `glyph-editor` | 42 | `completion.rs` 26, `commands.rs` 7, `dashboard.rs` 5, `editor.rs` 3, `diagnostic.rs` 1 |
| `glyph-lsp` | 7 | `framer.rs` 6, `uri.rs` 1 |
| `glyph-syntax` | 17 | `indent.rs` 6, `object.rs` 6, `highlight.rs` 3, `parse.rs` 2 |

- In scope: the 87 missed mutants, by one of three actions:
  - **T**: a test that fails with the mutant and passes without it.
  - **R**: the mutated code is redundant; simplify it so the mutant no
    longer exists, behaviour unchanged.
  - **E**: an equivalent mutant (same behaviour, only speed differs, or
    an invariant rules it out); an `exclude_re` entry with its reason.
- Out of scope: the 12 timed-out mutants (they are detected, see the
  deferral table), the 638 unviable ones, the crates the run does not
  mutate, the run's speed (change 084's deferral), new features.

## Sources of truth

- `mutants.out/missed.txt` and `mutants.out/outcomes.json` of the
  2026-11-08 run; `mutants.out/diff/` holds each mutant's diff.
- cargo-mutants book: `exclude_re` regexes match the mutant's name as
  `cargo mutants --list` prints it.
- ropey 1.6: `Rope::char(len_chars)` panics, `line_to_char(len_lines)`
  returns `len_chars`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**; **R** or **E** only with the reason written next to it | A missed mutant usually marks untested behaviour; excluding it hides that. |
| Redundant code | **R** over **E** when the mutated expression has no effect | Code that cannot change behaviour is noise for readers too; removing it beats an exclusion that a line move can break. |
| Test place | Pure crates: their existing `#[cfg(test)]` modules or `tests/<topic>.rs`; `glyph-editor`: the existing `tests/<topic>.rs` modules of the one test binary | No new test files where a topic file exists; `tests/main.rs` needs no new `mod` line. |
| Constants (`MAX_BODY`, `HIGHLIGHT_LINE_LIMIT`) | Tests at the boundary with literal byte counts, not the constant | A test written with the constant moves with the mutant and kills nothing; the limits are documented values. |
| Classification below | A starting point: a **T** that turns out equivalent becomes **E** (or **R**) and goes in `Deviations` | Each verdict was read off the code around the mutant, not proven. |
| Checking the kills | `cargo mutants --list` for the excluded names; a mutation run over the touched files only when the maintainer asks (`make mutants ARGS="--file ..."`) | Mutation runs are started only on request; the regular check is `make ci`. |
| Version | Patch, 0.3.9 → 0.3.10, untagged | Tests, exclusions and behaviour-neutral simplifications; no user-visible change. Tagged only when asked. |

## Classification

### glyph-config

| Mutant | Action | Test or reason |
|---|---|---|
| `key.rs:110` `Modifiers::is_empty` → true / false, `==` → `!=` (3) | T | `Modifiers::NONE.is_empty()`, `!Modifiers::CTRL.is_empty()` |
| `key.rs:118` `bitor` `\|` → `^` | T | `SHIFT \| SHIFT == SHIFT` |
| `languages.rs:161` `unknown_placeholder` `+` → `-` / `*` (2) | T, else E | Placeholder right after `{path}`, a multi-byte char after the brace; E if the scan finds the same placeholder from either offset |

### glyph-core

| Mutant | Action | Test or reason |
|---|---|---|
| `change.rs:312` `keep_breaks` `<` → `<=` | T | Text ending in `\r`, an insert at its end (the mutant reads `char(len)` and panics) |
| `change.rs:378` `map_kept` `<` → `<=` | T | A position at the end of a retain followed by a replaced `\r` |
| `grapheme.rs:113` `prev_boundary_before` `>` → `>=` | R | The caller stops at byte 0 and a chunk start of 0 returns as a boundary, so the loop condition never ends the loop: `while from > 0` → `loop` |
| `history.rs:368` `History::path` `>` → `<` | T | Path between two branches of unequal depth |
| `position.rs:200` `clamped_char` `<=` → `>` | E | Both paths return the same char; the scan is only faster for short columns. A property test already compares them |
| `search.rs:20` `BACK_WINDOW` `*` → `/` / `+` (2) | E | The window's start size changes only how many doublings a backward search takes |
| `search.rs:102` `has_uppercase` range `\|\|` → `&&` | T | Smart case with `[A-z]`: uppercase start, lowercase end |
| `search.rs:316`, `:319` `last_match` (3) | T, else E | Small `window`, a multi-line pattern whose last match starts on the window's first line |
| `selection.rs:97` `merges_with` `<` → `<=` | T | Touching ranges `0..2`, `2..4` stay two ranges |
| `selection.rs:166` `Selection::is_empty` → false | E | Always false: a selection has at least one range; the method exists for clippy's `len_without_is_empty` |
| `selection.rs:213` `Selection::map` `<` → `<=` | T, else E | A range that maps to a point; E if both branches give the same range for equal ends |
| `selection.rs:235` `normalized` `>` → `>=` | T | Merging two ranges with the same end and opposite directions keeps the earlier one's direction |

### glyph-editor

| Mutant | Action | Test or reason |
|---|---|---|
| `commands.rs:452` `vertical_motion` `&&` → `\|\|` | T | Cursors that merge on a short line lose their sticky columns |
| `commands.rs:663` `extend_line_below` `-` → `/` / `+` (2) | R | `line_end` already clamps to the last line, so `.min(last)` and `last` go |
| `commands.rs:949`, `:959`, `:965` `snap_pasted` (3) | T | Paste of a lone line break in normal mode lands on a grapheme, not a block on the break; a paste that needs no snap |
| `commands.rs:1105` `buffer_close` → `Ok(())` | T | The typed close command closes the buffer |
| `completion.rs:50`, `:88`–`:111` `kind_tag` (12) | T | Every LSP kind 1–25 maps to its tag; an item with a kind uses it |
| `completion.rs:300`–`:352` `dollar` (5) | T | `$0` after a cursor is set, `\}` inside a placeholder, an unknown `${...}` form skipped to its `}` |
| `completion.rs:381`–`:408` `accept_edits` (10) | T | Other cursors before the primary and at it; additional edits that touch, overlap or sit inside a kept edit, and empty ones at its ends |
| `dashboard.rs:126`, `:135` `Dashboard::key` guards (2) | T | `C-j` and `C-esc` do nothing on the dashboard |
| `dashboard.rs:248` `close_dashboard` → `()` | T | Closing hides the dashboard |
| `dashboard.rs:325` `run_dashboard_row` `&&` → `\|\|` | T | New file from the dashboard when the focused document is unnamed but not empty opens a second document |
| `dashboard.rs:363` `typed_keys` `<` → `<=` | T, else E | E unless a typed command has an alias as long as its name |
| `diagnostic.rs:99` `map_diagnostics` `\|\|` → `&&` | E | The early return only skips work: no items or identity changes map to the same items |
| `editor.rs:130` `PendingJump::landing` `-` → `/` | T | A jump to a line past the end lands on the start of the last line, not the end of the text |
| `editor.rs:923` `Editor::show` `\|\|` → `&&` | T | Showing the same document with another selection pushes a jump |
| `editor.rs:981` `Editor::put` field `top` | T | The view keeps its scroll position when a document is put into it |

### glyph-lsp

| Mutant | Action | Test or reason |
|---|---|---|
| `framer.rs:5` `MAX_BODY` `*` → `+` (2), `:83` `>` → `>=` | T | `Content-Length: 67108864` waits for the body; `67108865` is `TooLarge` (headers only, no 64 MiB buffer) |
| `framer.rs:69` `>` → `>=` | T | A header of exactly 8192 bytes with no end yet waits for more |
| `framer.rs:78` `+` → `*` | T | A bad header followed by a valid message: the message decodes |
| `framer.rs:86` `+` → `-` | T | A too-large body partly present, then a valid message: the message decodes |
| `uri.rs:54` `path_from_uri` `\|` → `^` | E | `high << 4` and `low` share no bits, so `\|` and `^` agree |

### glyph-syntax

| Mutant | Action | Test or reason |
|---|---|---|
| `highlight.rs:13` `HIGHLIGHT_LINE_LIMIT` `*` → `+` / `/` (2) | T | A 4096-byte line is highlighted, a 4097-byte one is not |
| `highlight.rs:71` `highlights` `<` → `<=` | T, else E | A zero-width capture paints nothing; E if an empty capture never changes the result |
| `indent.rs:43` `indent_for_newline` (3) | T | Newline right at the start and right at the end of an ignored node (string, comment) indents normally |
| `indent.rs:85` `delimited` (3) | T | Named first child, cursor before the opener, cursor after the closer: no delimited indent |
| `object.rs:76` `shrink` `<` → `<=` | T | A zero-width named child is skipped |
| `object.rs:205`, `:213`, `:226` `between_brackets`, `skip_whitespace` (5) | T | Inner of brackets padded with whitespace, of a single-child node, of a non-bracket node |
| `parse.rs:39` `Tree::to_sexp` (2) | T | The S-expression of a one-line Rust source equals a literal |

## Files created / modified

- Tests: `glyph-config` `key.rs`, `languages.rs`; `glyph-core`
  `search.rs`, `tests/change.rs`, `tests/history.rs`,
  `tests/selection.rs`; `glyph-editor` `src/completion.rs`,
  `tests/commands.rs`, `tests/dashboard.rs`, `tests/jumps.rs`,
  `tests/editor.rs`; `glyph-lsp` `framer.rs`; `glyph-syntax`
  `highlight.rs`, `indent.rs`, `object.rs`, `parse.rs` (test modules).
- **R**: `crates/glyph-core/src/grapheme.rs`,
  `crates/glyph-editor/src/commands.rs`.
- `.cargo/mutants.toml`: `exclude_re` entries for the **E** mutants,
  each with its reason.
- `Cargo.toml`, `Cargo.lock`: version 0.3.10.
- `CHANGELOG.md`: 0.3.10 section.
- `docs/roadmap.md`: row for 085.
- `docs/architecture/testing.md`: the rule that a missed mutant is
  killed by a test, removed as redundant code, or excluded with a
  reason, and that limits are tested with literal values.

## Phase A — glyph-config, glyph-lsp, glyph-syntax

Tests for the 30 mutants of the three small crates;
`docker compose run --rm dev cargo nextest run -p <crate>` per crate.
Each new test is checked against its mutant by applying the diff from
`mutants.out/diff/` and seeing it fail, then reverting it.

## Phase B — glyph-core

Tests for the **T** mutants, the `grapheme.rs` simplification, the
exclusions for `position.rs`, `search.rs:20` and `selection.rs:166`.

## Phase C — glyph-editor

Tests for `completion.rs`, `commands.rs`, `dashboard.rs`, `editor.rs`;
the `extend_line_below` simplification; the `diagnostic.rs` exclusion.

## Phase D — Exclusions and docs

`.cargo/mutants.toml` entries; `cargo mutants --list` in the container
shows none of the excluded names and still lists the mutants around
them. `testing.md`, changelog, version.

## Tests

- Every **T** test fails with its mutant's diff applied and passes
  without it (checked per test, phases A–C).
- The **R** simplifications keep the existing tests green; the property
  tests on graphemes and line selection cover them.
- `make ci`.

## Definition of done

- Each of the 87 mutants has its action done or a `Deviations` row;
  `make ci` green.
- Version 0.3.10 in `Cargo.toml`; `## [0.3.10] - YYYY-MM-DD (untagged)`
  in `CHANGELOG.md` with a Changed line.
- `testing.md` rule, roadmap row and this plan's status filled.

## Open risks to watch during implementation

- `exclude_re` matches the name with its line and column, so regexes
  name the function, not the line, to survive edits. Constant mutants
  (`BACK_WINDOW`) carry no function name: their regex names the file
  and operator, which would also hide a future constant in
  `search.rs` mutated the same way. Each regex is checked against
  `--list`.
- Some **T** verdicts may be equivalent after all (marked "T, else E");
  each change of verdict goes in `Deviations`.
- The `glyph-editor` mutants were tested late in a slow run; a mutant
  missed there because a test timed out under load would show as
  caught on rerun. The per-test check against the mutant diff settles
  each one.
- Applying mutant diffs by hand risks leaving one in the tree:
  `git diff` is checked clean of `crates/*/src` changes outside the
  planned **R** edits before `make ci`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `languages.rs:161` T, else E | R: `end + 1` became `placeholder.len()` | The placeholder there is always `%{path}`, and resuming the scan one byte earlier or later finds the same next `%{`. The mutants were equivalent, and the new expression has no arithmetic to mutate. |
| `change.rs:378` `map_kept` T | E | A position at a retain's end maps to the same place through whatever op follows: the next replace's start, the next retain's start, or `len_after`. |
| `selection.rs:97` `merges_with` T | E | `normalized` sorts the ranges by `(from, to, anchor)`, so `self.from() == other.to()` only when both are the same point, which `self == other` merges. The touching-ranges test already existed and passes with the mutant. |
| `selection.rs:213` `map` T, else E | E | Inner ends that meet mean no text was inserted at that point, so the outer ends meet there too. |
| `completion.rs:399` `accept_edits`, the `(from == to && a < from && from < b)` clause (3 mutants) | R: the clause is removed | For `from == to` it is the first clause `from < b && a < to` again. Tests for empty and touching additional edits at both ends of the word were added anyway. |
| `commands.rs:959` `snap_pasted` T | E | Every non-cursor paste ends in normal mode, where `fit_selection` or `fit_focused` makes a one-grapheme range the same block afterwards. In the 2026-11-08 run and in the first check here, `commands_keep_the_cursor_model` failed with the mutant applied, but the failing case was an `insert_newline` bug that is already at HEAD (see the deferral table), not the mutant. |
| `commands.rs:949`, `:965` tests: a lone line break pasted in normal mode | Insert-mode `C-r` of `e` before a combining mark: the cursor ends after the completed cluster | Normal-mode pastes are fitted by their callers, so only the cursor placement shows what `snap_pasted` does. |
| `commands.rs:663` R: `.min(last)` and `last` removed | Also `line + 1` became `line.saturating_add(1)` in `line_end` | Without the clamp, a huge count reaches `line_end` unclamped, and `+ 1` could overflow. |
| `dashboard.rs:363` `typed_keys` T, else E | E | No typed command has an alias as long as its name. |
| `highlight.rs:13` test: highlighted at 4096 bytes, not at 4097 | `HIGHLIGHT_LINE_LIMIT == 4096` in `glyph-syntax` | `glyph-editor` applies the limit, but its tests do not run against `glyph-syntax` mutants (`test_workspace = false`). |
| `highlight.rs:71` T, else E | E | An empty capture fills no bytes. |
| `indent.rs:43` (3) T | Two T (newline right at the start of a string or block comment); `:55` is E | `descendant_for_byte_range(b, b)` only returns nodes that end after `b`, and so do their parents, so `byte < end` always holds. |
| `object.rs:213:15` T | E | The first non-space byte after the opener stops the trim loop before `end` reaches `start`. |
| `object.rs:226` test: brackets padded with whitespace | The inner range of an unclosed empty body (`struct S {  `, tree-sitter's MISSING `}`) is empty | The closer is the only spot where `skip_whitespace` can step onto whitespace at `to`. |
| Test places from the files list | `history.rs`, `change.rs`, `selection.rs` and `dashboard.rs` (key guards) in their unit test modules. `vertical_motion` in `tests/motions.rs`; `snap_pasted` in `tests/registers.rs`; `PendingJump::landing` in `tests/navigation.rs`; `Editor::put` and `buffer_close` in `tests/tabs.rs` | Each topic file already had the helpers the test needs. |
| Roadmap summary: tests for 78 | 65 T, 8 R, 14 E | The classification above is final. |
| Files list | Also four `glyph-ui` dashboard snapshots: the centered version line moved 4 px left | The dashboard shows `CARGO_PKG_VERSION`, and `0.3.10` is one character longer than `0.3.9`. |

## Status

Landed in 0.3.10 (untagged). All 87 mutants are handled:

| Crate | T | R | E |
|---|---|---|---|
| `glyph-config` | 4 | 2 | 0 |
| `glyph-core` | 7 | 1 | 7 |
| `glyph-editor` | 34 | 5 | 3 |
| `glyph-lsp` | 6 | 0 | 1 |
| `glyph-syntax` | 14 | 0 | 3 |

Each T test was checked against its mutant: the mutant's diff applied, the crate's tests run, then reverted. The four overlap mutants on the rewritten line 399 were applied by hand. `.cargo/mutants.toml` holds 13 exclusions covering the 14 E mutants (the two `BACK_WINDOW` mutants share one). Each regex matches only its mutant among the run's outcomes. `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| `insert_newline` with several cursors makes overlapping edits: `commands_keep_the_cursor_model` fails on `text = "ZZ  aa", seeds = [17359963759419637134, 15051658848951220359], steps = [Run("insert_newline", 1)]` with "edit at char 3 starts before the end of the previous edit". It is already at HEAD and shows in about 1 of 3000 cases. | A bug outside this change's scope | Change 086, which also commits the regression seed |
| The 12 timed-out mutants (`Context::count`, `close_buffer`, `goto_next_paragraph`, `Dashboard::select` …) | They are detected: a test hangs instead of failing, which costs the run its timeout per mutant | A follow-up change making those tests fail fast |
| Rerun of the touched files to confirm the kills | Mutation runs are started only when the maintainer asks | `make mutants ARGS="--file ..."` on request |
