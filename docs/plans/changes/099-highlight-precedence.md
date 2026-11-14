# Change 099 Implementation Plan — Highlight precedence independent of the queried range

Found while planning change [100](100-highlights-per-line.md): a
line's colors can depend on where the highlight query's byte range
starts. `glyph_syntax::highlights` sorts captures by their start and
end after cutting them to the range, so a capture whose node begins
before the range ties with, or sorts after, a smaller node it would
come before uncut, and can win bytes it loses over a wider range. The
pane queries from the screen's top line, so scrolling by one line can
recolor text. Change 100 caches spans per line, which needs every
line's colors fixed however it is queried.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md#highlighting).

## Scope recap

In scope: order the captures by their node's own start and end (and
pattern, as now), then paint each cut to the range. Tests that a
line's spans are the same queried alone, from the line above and over
a whole sample.

Out of scope: the precedence rules themselves (smaller node wins, later
pattern wins for one node; unchanged); the per-line cache (change 100).

## Sources of truth

- `crates/glyph-syntax/src/highlight.rs` `highlights`: the
  `captures.sort_unstable_by` over cut bounds.
- `tree-sitter-highlight` 0.27.1 precedence as recorded in
  [syntax.md](../../architecture/syntax.md#highlighting): defined on
  nodes, not on a range.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Sort key | The node's `start_byte`, `end_byte` (descending) and the pattern index; the cut bounds only for painting | The rules are about nodes; a range must only clip what is painted |
| Version | Patch 0.5.17, untagged | Fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-syntax/src/highlight.rs` | Sort by node bounds; tests |
| `docs/architecture/syntax.md` | One line: colors do not depend on the range |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. A failing test first: a Rust sample where a node starting above the
   range overlaps a smaller node of an earlier pattern (a capture
   spanning several lines, such as an attribute or a macro body, over
   an identifier or literal on a later line), queried from that line
   and from the file start.
2. The sort key change; the tests pass.

## Tests

- The phase 1 case: equal spans on the line whatever the range starts.
- Over the Rust, JSON and TOML samples of the module: for every line,
  the spans queried for that line alone equal the whole-sample spans
  cut to the line.
- Existing precedence tests (`inner_node_beats_its_parent`,
  `last_pattern_wins_for_one_node`, `byte_range_clips_the_spans`)
  unchanged.

## Definition of done

- Tests above pass; version and changelog entry (Fixed); `make ci`
  passes.

## Open risks to watch during implementation

- No sample shows the difference with the bundled queries: then the
  test builds one with a small query of its own over the Rust grammar,
  and the change is still made, since change 100 depends on the
  property.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase 1 sample: a multi-line node over an identifier or literal on a later line | A string spanning three lines inside `#[doc = …]`; the middle line is the case | The pane queries whole lines with their line break, so the cut bounds tie only for a line lying inside both nodes |
| Samples of the module | The Rust, TOML and JSON samples moved into constants, plus the attribute sample, the derive sample and a multi-line JSON sample | Shared by the existing sample tests and the per-line test |

## Status

Planned 2026-11-14; landed 2026-11-14 as 0.5.17 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
