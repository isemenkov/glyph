# Change 083 Implementation Plan — Fast big-file search test

The mutation run's baseline fails: `glyph-editor::search
no_hits_without_whole_file_features` takes about 4.5 s alone in a debug
build and passes the 5 s `mutants` nextest timeout once five jobs run in
parallel. The test appends 768 KiB chunks one by one until the rope is
larger than `WHOLE_FILE_LIMIT` (256 MiB), so every run copies over
256 MiB of text, and each mutants job holds that much memory. Make the
test build its large file cheaply so it is fast in every profile.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md).

## Scope recap

- Build the rope in `no_hits_without_whole_file_features` by doubling a
  rope that shares its nodes (`Rope::clone` is cheap in ropey), so the
  text is over 256 MiB long but holds one 768 KiB chunk in memory.
- Out of scope: the `mutants` nextest timeout, `WHOLE_FILE_LIMIT`,
  editor code, other tests.

## Sources of truth

- ropey 1.6 `Rope::clone` (shares the tree, copy on write) and
  `Rope::append`.
- `.config/nextest.toml` `[profile.mutants]`: 5 s, terminate after one
  period.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix the test, not the timeout | Doubling a shared rope | Fixes the cause: the test is slow and memory heavy in every run, not only under mutants. Raising the timeout, for all tests or for this one, keeps the 4.5 s and 256 MiB per job and slows every hung mutant. |
| Shape of the text | Same chunk `"ab\n"`, length still over `WHOLE_FILE_LIMIT` | The assertions (first hit `0..1`, next `3..5`, no find-all hits) stay valid unchanged. |
| Version | Patch, 0.3.7 → 0.3.8, untagged | Test fix, no user-visible change; tagged only when asked. |

## Files created / modified

- `crates/glyph-editor/tests/search.rs`: the rope build in
  `no_hits_without_whole_file_features`.
- `Cargo.toml`, `Cargo.lock`: version 0.3.8.
- `CHANGELOG.md`: 0.3.8 section.
- `docs/roadmap.md`: row for 083.
- `docs/architecture/testing.md`: a line on building large inputs by
  sharing rope nodes, if the file has a place for test-input guidance.

## Phase A — Fast rope build

Replace the append loop with doubling a cloned rope until it is longer
than `WHOLE_FILE_LIMIT`. Measure the test alone in the dev container.
If it is still above 1 s, find where the time goes (`open_file` or
search walking the whole text) and stop to ask before changing more.

## Tests

- The changed test passes and runs well under 1 s alone.
- `make ci`.
- Restart `make mutants`: the baseline passes.

## Definition of done

- Test under 1 s, `make ci` green.
- Version 0.3.8 in `Cargo.toml`; `## [0.3.8] - YYYY-MM-DD (untagged)`
  in `CHANGELOG.md` with a Fixed line.
- Roadmap row and this plan's status filled.

## Open risks to watch during implementation

- `open_file` or `FileText::new` may scan every byte (line endings,
  encoding); then the doubling alone does not make the test fast.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A line in `testing.md` on large inputs from shared rope nodes | No edit | The file has no section for test-input guidance outside `glyph-core`'s generated text. |

## Status

Landed; version 0.3.8 (untagged). The test takes 0.03 s alone in a
debug build (was about 4.5 s).

| Deferred | Why | Where it would go |
|---|---|---|
