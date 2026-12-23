# Change 312 Implementation Plan — `/` and `?` read the text once

Change request: the maintainer took the recommendations of change
[305](305-research-whole-text-keys.md). A `/` that finds nothing reads the text twice, a `?` almost five times:
72 and 166 ms at 100 MB, against 36 for one pass.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search).

## Scope recap

- `find_next`: the scan after wrapping ends where no match from before the cursor can reach.
- `find_prev`: each doubled window reads only what is new in it plus the reach of a match; its wrapped pass stops where a match past the cursor can start.
- The same matches as now.

Out of scope: patterns whose matches have no bound and can cross lines (`(?s)a.*b`, `\s+x`), which read as now; where a search runs.

## Sources of truth

- `find_next`, `find_prev_in`, `last_match` in `crates/glyph-core/src/search.rs`.
- `crates/glyph-bench/benches/search_scans/mod.rs` (`next_once`, `prev` with `Windows::Doubled`), checked against them.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Reach of a match | From the parsed pattern: its longest match in bytes, and the end of the line when it cannot hold a line break; the nearer of the two | Covers nearly every typed pattern, with exact results |
| Windows | Doubled, as now | As fast as fixed ones at 100 MB, and the same match for patterns that cross lines |
| Regex cache | One per search | A window needs no new one |
| Experiment | No | The same matches |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-core/src/search.rs`.
- `crates/glyph-bench`: `benches/search.rs`, `benches/search_scans/` and `tests/search_scans.rs` lose these candidates; the stopping cursor stays until change [313](313-prompt-search-on-a-worker.md).
- `docs/architecture/core.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — `/`

The reach and the wrapped scan.

## Phase B — `?`

The windows and the wrapped pass; the prototypes gone.

## Tests

- Property tests: the scans of today, kept in the test module, find the same as the new ones over the 34 patterns of `tests/search_scans.rs`, random starts, bounds and window sizes.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph-bench`.
- `make lint`; the full check is left to `CI`.

## Definition of done

- `next_miss` and `prev_miss` at 100 MB within 10 % of `all_miss`.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- With change [310](310-empty-matches-skipped.md) the reach comes from the form that is searched with, not from the typed pattern.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Each window reads what is new in it | Also skips a window that starts where the one before did | In a line longer than the window, doubling gives the same start again |
| The wrapped pass of `?` stops where a match past the cursor can start | From the text's end it reads nothing | No match can end past it |
| `a_backward_search_counts_skips_over_all_windows` as it was | Its limit is 30 skips, not 45 | The search now skips each empty match once, about 40 in all |

## Status

Done, 0.13.69 (untagged). The tests of `glyph-core`, `glyph-editor` and
`glyph-bench` pass (2431) and `make lint` is clean. The full check is
left to `CI`.

`search` at 100 MB, medians in ms, one run before and five short ones
after:

| Bench | Before | After |
|---|---|---|
| `next_miss` | 75.0 | 33.0 to 33.3 |
| `prev_miss` | 205.7 | 32.9 to 33.3 |
| `all_miss` | 39.2 | 33.0 to 33.3 |

A property test with random patterns showed that `regex-cursor` 0.1.5
can miss a match on a rope that it finds in the same text as one string:
`(?:ab|\b)b` for some places of the span and the chunk edges. It did so
before this change too; as the scans now have other spans, it can miss
at other places. The 34 patterns show no difference.

| Deferred | Why | Where it would go |
|---|---|---|
| The match `regex-cursor` misses | Not from this change, and in a dependency | A change of its own |
