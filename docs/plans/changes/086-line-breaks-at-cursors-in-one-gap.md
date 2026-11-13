# Change 086 Implementation Plan — Line breaks at cursors in one whitespace gap

`insert_newline` fails when two cursors sit in the same run of spaces or tabs. For each cursor, `indent::line_break` replaces the cursor position through the spaces and tabs after it. A second cursor inside that run gives an edit that starts inside the first one's, and `ChangeSet::from_edits` rejects the pair: "edit at char 3 starts before the end of the previous edit". Nothing is inserted, and the user sees that error.

The `commands_keep_the_cursor_model` proptest found it during change 085 (deferral table there). It is already at HEAD, and the random cases reach it about once in 3000: `text = "ZZ  aa"`, cursors at 2 and 3, `insert_newline`.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Code: `crates/glyph-editor/src/commands.rs` (`line_breaks`), `crates/glyph-editor/src/indent.rs` (`line_break`).

## Scope recap

- In scope: every cursor gets its line break when several cursors share one gap of spaces and tabs, with or without a syntax tree. That covers the paired-delimiter path of `line_break` too (`pairs::between`), when it can give overlapping edits.
- Out of scope: other multi-cursor edit commands (each needs its own evidence), and changes to indentation rules.

## Sources of truth

- The failing seed: `cc 5633a082dba40ca4c63a4f31e7b84d3ef5d43d95c574dc7a43f4c23b13a23d2d # shrinks to text = "ZZ  aa", seeds = [17359963759419637134, 15051658848951220359], steps = [Run("insert_newline", 1)]`.
- `ChangeSet::from_edits`: edits sorted and not overlapping.
- [editing-model.md](../../architecture/editing-model.md): multi-cursor edits apply at every cursor.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | `line_break` takes the next cursor's position as a limit and drops whitespace only up to it. `line_breaks` passes each sorted position the next one. | Each cursor keeps its own line break, as typing at several cursors inserts at each. The alternative, merging overlapping edits into one break, would silently lose cursors' breaks. |
| Paired delimiters | The same limit caps the `pairs::between` range. A case that still overlaps is merged into one edit, and the test shows which. | Cursors at both sides of `()` are a real case. |
| Regression | Commit `crates/glyph-editor/proptest-regressions/commands.txt` with the seed, plus a named test `two_cursors_in_one_gap_each_break_the_line` | The project commits proptest regressions; the named test documents the behaviour. |
| Expected result | `"ZZ| |aa"` (cursors at 2 and 3) → `"ZZ\n\naa"`, a cursor at the start of each new line | One break per cursor; each cursor drops only the space before the next cursor. |
| Version | Patch, 0.3.10 → 0.3.11, untagged | Bug fix, no config or key change. |

## Files created / modified

- `crates/glyph-editor/src/indent.rs`, `src/commands.rs`: the limit.
- `crates/glyph-editor/tests/commands.rs`: the named test;
  `crates/glyph-editor/proptest-regressions/commands.txt`: the seed.
- `Cargo.toml`, `Cargo.lock`: 0.3.11. `CHANGELOG.md`: Fixed entry.
- `docs/roadmap.md`: row for 086.
- `crates/glyph-ui/tests/snapshots/scene__dashboard_*.snap`: the version line, if its width changes (not for 0.3.11).

## Phases

1. Named test and seed, failing on HEAD.
2. Limit in `line_break` / `line_breaks`, with and without a tree, plus the paired-delimiter case.
3. `make ci`.

## Tests

- Named test: two and three cursors in one gap, with and without a syntax tree (Rust grammar), and cursors at both sides of `()`.
- The proptest with the committed seed passes.
- `make ci`.

## Definition of done

- The tests above pass, and `make ci` is green.
- Version 0.3.11; `## [0.3.11] - YYYY-MM-DD (untagged)` with a Fixed line.
- Roadmap row and this plan's status filled.

## Open risks to watch during implementation

- The syntax-tree path may compute indentation from the original text at each cursor, so the second break's indentation could differ from what a single break there would give. The test fixes the expected text.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `line_break` takes the next cursor's position as a limit | It takes a `room` range: from the end of the previous break's edit to the next cursor (or the text end). `pairs::between` searches backwards no further than its start | The backward search of `pairs::between` from the second cursor reached into the first cursor's edit, so an upper limit alone still overlapped |
| A paired-delimiter case that still overlaps is merged into one edit | No merge: with `room`, edits never overlap. A closer has to lie inside `room` to move to a line of its own (both `pairs::between` and the tree's `closing_on_next`), so only the cursor at the closer moves it | Merging would drop a cursor's break; without the closer rule `(\| \|)` and `fn f() {\| \|}` left an extra empty line, as both breaks moved the closer |
| Cursor spots from `ChangeSet::map_pos` | Counted from the chars each earlier edit removes and inserts | `map_pos(Assoc::Before)` at the end of the previous edit's deleted span maps back into it and merges the cursors |
| Seed in `crates/glyph-editor/proptest-regressions/commands.txt` | Seed in `crates/glyph-editor/tests/commands.proptest-regressions` | Where proptest reads the seeds of that integration test, next to the existing ones |
| Named test covers the three cases | Also a cursor before `(` and after `)`, and two cursors before spaces and a closer; `pairs::between` unit test covers `room` | Edges of the new limit |

## Status

Landed in 0.3.11 (untagged), 2026-11-13. `make ci` green.

| Deferred | Why | Where it would go |
|---|---|---|
