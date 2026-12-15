# Change 293 Implementation Plan — The recorded `line_spans` failure as a fixed test

Change 112 saw `line_spans::tests::kept_lines_equal_a_fresh_query_with_the_edited_tree`
fail once on text `" \r{a{ //fn {/*\r/* \r/*\r  \rfn \rfn a  /////*fn \n{"`
with edit `(235, 3, None)`, and the seed was not saved. The test has
since been renamed and its generator changed: the old seed, replayed on
2026-12-12, passes but no longer draws that input. This change adds the
recorded input as a fixed test and fixes the code if it fails.

Deferred in change [112](112-git-explorer-symbols-core.md). Roadmap
row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md) (highlights per line) and
`crates/glyph-editor/src/line_spans.rs`.

## Scope recap

- A unit test with the recorded text and edit, run through the same
  check as the property tests (kept lines equal a fresh query with the
  new tree), with the grammar of the original test.
- Fails: the cause is found and fixed in this change; the plan records
  it. Passes: the test stays as a regression, Status says the fault is
  gone.

Out of scope: other `line_spans` changes.

## Sources of truth

- Change 112's status (the recorded input).
- `crates/glyph-editor/src/line_spans.rs` and its tests.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Test, fix if it fails | The recorded input is the only evidence left |
| Version | Next patch, untagged | A test or a fix |

## Files created / modified

- `crates/glyph-editor/src/line_spans.rs` (test; code if it fails).
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Test

The fixed case, mapped to the current test's input shape.

## Phase B — Fix (only if it fails)

Cause and fix.

## Tests

- `cargo nextest run -p glyph-editor line_spans` in the dev container,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- The case is a test; it passes.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged;
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The edit's meaning `(235, 3, None)` must be read from change 112's
  generator in git history (`git show` of that version) to rebuild it
  exactly.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.13.23 (untagged). The recorded case maps to deleting the
first three characters (`" \r{"`: `235 % 47 = 0`) and is the test
`kept_lines_after_lone_crs_in_comments_equal_a_fresh_query`, run with
and without the frame drawn before the new tree. It passes on the
current code, so Phase B was not needed: the fault is gone. Checked
that the input still shows the fault: the same case, in the old
test's shape, on change 112's commit (`ce2d997`) fails at line 1 (a
kept comment span where a fresh query has none). Changes since that
touched `line_spans.rs` and may have fixed it: `df62d1b` (Tree-sitter
points after a lone CR) and `ec6297d` (recolor whole nodes after an
edit); not bisected, as the plan needs no cause for a passing case.

| Deferred | Why | Where it would go |
|---|---|---|
