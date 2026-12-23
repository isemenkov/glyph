# Change 301 Implementation Plan — Grep shares a line's text between its matches

Change request: the maintainer asked for places to optimize, from the
last `Profile` run (51114309799, 2026-12-22, `d674d48` → `e90d1fe`).
Reading the code behind its `grep` numbers showed a freeze the benches
do not cover: a long line with many matches, as in minified JavaScript,
JSON or CSS.

- The worker (`crates/glyph/src/grep.rs`, `Collect::matched`) puts a
  copy of the whole line into every match and counts the chars from the
  line's start for each. No limit on a line's length.
- The UI thread (`cut_line`) collects the whole line into a
  `Vec<char>` for each match, to show 300 chars.
- `GrepState::found`, new with change 282, keeps every match while the
  picker is open, so the copies stay.

Measured with a standalone copy of both loops (dev container,
2026-12-23, two runs), 512 matches in one line:

| Line | Worker | UI thread | Text held |
|---|---|---|---|
| 100 KiB | 65–68 ms | 117–150 ms | 49 MiB |
| 1 MiB | 613–788 ms | 1.01–1.08 s | 511 MiB |

At the cap of 10 000 matches the 1 MiB line works out to about 20 s of
UI thread and 10 GiB, computed from the table, not measured.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md), changes
[082](082-picker-grep-and-prefixes.md) and
[282](282-replace-across-files.md).

## Scope recap

- The matches of one line share its text.
- A row costs the same however long its line is.
- Replace across files reads a shared line once, not once per match.
- A bench for matches in a long line.

Out of scope: what rows, preview and replace show; `GREP_CAP`; the
kept match map and the final sort (change
[302](302-grep-rows-carry-matches.md)); a search stopped by the length
of a line.

## Sources of truth

- `crates/glyph/src/grep.rs` (`Collect`), `crates/glyph-editor/src/grep.rs`
  (`GrepMatch`, `cut_line`), `crates/glyph-editor/src/replace_files.rs`
  (`replaced`, `change_item`, `apply_review`).
- "Rows" and "Replace across files" of the grep section in
  `editing-model.md`: the behaviour that stays.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Line text | `GrepMatch::line_text: Arc<GrepLine>`, made once per line; `GrepLine` holds the text, its char count and where its leading blanks end | Replace needs the whole line, so cutting it in the worker would lose data; the count and the blanks are what `cut_line` walks the line for |
| Place of a match | Its byte range in the text beside its char range | The row's 300 chars are found by walking at most 400 chars around the match |
| Counting chars | One forward walk over a line's matches, as `Collect::char_at` does for the file | Matches come in order; counting from the line's start each time is quadratic |
| Invalid UTF-8 | Ranges are mapped onto the decoded text while it is built | A replaced byte sequence changes the length, so the raw offsets cannot index the text |
| Replace | One `Rope` per distinct line, kept while the next match has the same `Arc`; the review's row is cut from around the match | `replaced` builds a rope of the whole line per match, `change_item` copies it three times |
| Line kept for applying | `begin_replace` takes `Arc<GrepLine>` instead of `String` | No copy per edit |
| Alternative: skip long lines | No | Users would miss matches without knowing |
| Experiment | No: fix of core behaviour | — |
| Version bump | Next patch, untagged | Fix, nothing visible changes |

## Files created / modified

- `crates/glyph/src/grep.rs`, `crates/glyph-editor/src/grep.rs`,
  `crates/glyph-editor/src/replace_files.rs`,
  `crates/glyph-editor/src/lsp/workspace_edit.rs`,
  `crates/glyph-editor/src/lib.rs` (export).
- Tests that build a `GrepMatch`: `crates/glyph-editor/tests/grep.rs`,
  `tests/replace_files.rs`, `crates/glyph-ui/tests/scene.rs`.
- `crates/glyph-bench/benches/grep.rs`.
- `docs/architecture/editing-model.md`, `docs/architecture/concurrency.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Bench

`long_line_batch`: 512 matches in one line of 100 KiB and of 1 MiB,
handed to `grep_result`. Record the medians before the fix.

## Phase B — Shared line

`GrepLine`, the byte range, the worker's single walk, `cut_line` over
the bytes around the match. The old `cut_line` stays in the tests as
the reference.

## Phase C — Replace

One rope per line in `accept_replacement`, bounded review rows, shared
lines in `begin_replace`.

## Tests

- `proptest`: the new `cut_line` equals the old one on lines with wide,
  combining and multi-byte chars, leading blanks, and lengths around 300
  chars.
- Worker: two matches in one line share one `Arc`; char ranges and file
  chars right after multi-byte chars; a line with invalid UTF-8.
- Replace: several matches in one long line, all replaced and undone in
  one step; the existing replace tests unchanged.
- `cargo nextest run -p glyph-editor`, `-p glyph` with a filter on
  `grep`, the scene tests of `glyph-ui`, then `make lint`. The full
  check is left to `CI`.

## Definition of done

- `long_line_batch` at 1 MiB within twice its time at 100 KiB, and under
  2 ms in the dev container.
- `grep/batch` no slower than before.
- Architecture docs name `GrepLine`; `Cargo.toml` at the next patch;
  `CHANGELOG.md` with a Fixed entry under an `(untagged)` heading;
  roadmap row and status filled.

## Open risks to watch during implementation

- One `Arc` keeps a whole long line alive for a single match, as the
  copy does today.
- A line of blanks alone, or a match inside the leading blanks: the
  proptest has to generate both.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Ranges mapped onto the decoded text | An end inside a char or an invalid sequence also moves past it | A regex may match bytes inside a char (`(?-u:…)`), which cannot index the text |
| One rope per line in `accept_replacement` | Applying also compares a shared line with the document once (`keep_unchanged`) | It compared the whole line for every edit |

## Status

Implemented in 0.13.57 (untagged). Medians in the dev container,
2026-12-23, before and after (two runs):

| Bench | Before | After |
|---|---|---|
| `long_line_batch`, 100 KiB | 94 ms | 0.93 / 1.04 ms |
| `long_line_batch`, 1 MiB | 993 ms | 0.84 / 0.85 ms |
| `batch` | 0.93 ms | 0.87 / 0.84 ms |

The benches cover the UI thread; the worker's time and the text held
were not measured again. All 2189 `glyph-editor` tests, the `grep`
tests of `glyph` and the scene tests of `glyph-ui` pass, the `cut_line`
property test also with 20 000 cases; `ci/test.sh` passes (157) and
`make lint` is clean. The full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
