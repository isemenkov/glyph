# Change 296 Implementation Plan — Command palette snapshots

Three `glyph-ui` scene snapshots show the command palette's match
count, `n/239`. Changes 261, 266, 267 and the insert-mode `C-w` /
`C-u` change added six commands without updating them, so the three
tests fail: `command_palette_in_a_narrow_window_leaves_the_doc_out`,
`command_palette_shows_names_keys_and_docs_in_columns`,
`the_palette_previews_the_doc_and_keys`. The test health check of
2026-12-15 found them, failing in every run.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- The three snapshots take the count 245; nothing else in them
  changes.

Out of scope: making the snapshots independent of the command count.

## Sources of truth

- `cargo nextest run -p glyph-ui`: the snapshot diffs, the count only.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Fix of test data | The palette is right; the snapshots are old |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-ui/tests/snapshots/scene__command_palette_in_a_narrow_window_leaves_the_doc_out.snap`,
  `scene__command_palette_shows_names_keys_and_docs_in_columns.snap`,
  `scene__the_palette_previews_the_doc_and_keys.snap`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Snapshots

The new snapshots accepted, without insta's `assertion_line` header.

## Tests

- `cargo nextest run -p glyph-ui` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- The three tests pass; `Cargo.toml` at the next patch, untagged;
  changelog entry; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- None.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Plan before the change | The snapshots were accepted while the failure was examined, the plan written right after | Found during the test health check; the maintainer had asked for the best course |

## Status

Done in 0.13.29 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
