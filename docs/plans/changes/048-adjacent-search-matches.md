# Change 048 Implementation Plan — Adjacent search matches on the rope

`make ci` during change [046](046-gutter-scrollbar-tab-bar.md) found a
failing input for glyph-core's `find_all_equals_a_string_search`
proptest: in `"\u{301}é\u{301}\u{301}é\u{301}"` the literal
`"\u{301}é\u{301}"` matches bytes 0..6 and 6..12, but `find_all` sees
only the first. Fix it so every search path finds each match.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#search) and change
[031](031-search-and-replace.md).

## Scope recap

In scope:

- Root cause, checked with a throwaway test: the query's own regex
  finds both matches on the `&str`; over the rope
  (`Input<RopeyCursor>`) `Regex::find_iter` yields 0..6 and stops,
  case-sensitive or not, with a char before the text too; a single
  `Regex::find` with the span set at 6 finds 6..12. So
  `regex-cursor` 0.1.5's iterator (`util::iter::Searcher` reusing one
  cursor across searches) loses a match starting right at the
  previous match's end in this text. 0.1.5 is its latest release
  (workspace.md: a prototype, last release 2025-02); there is nothing
  to bump to.
- `glyph_core::search` stops using the library's iterators: a private
  iterator runs `Regex::find` (and `Regex::captures` for replace) on a
  fresh `Input` from the previous match's end each time, stepping one
  char past an empty match so it cannot stall. Used by `matches`
  (hence `find_all`, `matches_in`, `find_next`, `find_prev_in`'s
  windows) and `replacements`.
- The proptest seed stays in
  `crates/glyph-core/proptest-regressions/search.txt` (checked in, as
  proptest recommends), plus unit tests naming the case for find-all,
  find-next from the first match's end, find-prev, matches-in and
  replace.

Out of scope:

- Patching or forking `regex-cursor`; an upstream report is up to the
  maintainer.
- Any other search behaviour.

## Sources of truth

- `regex-cursor` 0.1.5 `src/engines/meta/regex.rs` (`find_iter`,
  `captures_iter` over `iter::Searcher`), and `regex-automata`'s
  documented iteration rule (resume at the match end; after an empty
  match, one position on).
- The failing proptest and its reference (`find_iter` on `&str`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix site | Own iteration in `glyph_core::search` with `find` / `captures` on a fresh `Input` per match | The library's single search is right, its iterator is not; workspace.md keeps the library behind this one module |
| Cost | One `RopeyCursor::at` (rope seek, O(log n)) per match | Next to the regex search itself; `find_all` on 100 MB is benched (`search` target) before and after |
| Empty matches | Next search from one char past the empty match's end | Same rule as `regex-automata`'s iterator; matches are filtered to non-empty anyway |
| Upstream | Not part of this change | A report needs the maintainer's account |
| Version | 0.3.1, patch, untagged | A fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-core/src/search.rs` | Private iterators for matches and captures; `matches` and `replacements` use them; unit tests |
| `crates/glyph-core/proptest-regressions/search.txt` | The seed, kept |
| `Cargo.toml`, `Cargo.lock` | 0.3.1 |
| `docs/architecture/core.md`, `workspace.md` | Why search iterates itself |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Fix and tests

Iterators, call sites, unit tests; `make test` for glyph-core and
glyph-editor's search tests.

## Phase B — Measure and docs

`make bench ARGS="--bench search"` before and after (numbers in
Status), docs, changelog, version, `make ci`.

## Tests

- The failing case through `find_all`, `matches_in`, `find_next` from
  char 3 and from 0, `find_prev` from the end, and `replacements`
  replacing both matches.
- Existing search, replace and proptests unchanged and passing; the
  seed file replayed.

## Definition of done

- Tests pass; `make ci` green.
- 0.3.1 in `Cargo.toml` and `Cargo.lock`; `## [0.3.1] - YYYY-MM-DD
  (untagged)` with a Fixed entry.
- core.md / workspace.md updated; search bench numbers in Status.
- Roadmap row and status filled; incremental cache cleared.

## Open risks to watch during implementation

- The per-match seek slows `find_all` on dense hits; if the 100 MB
  case regresses by more than 10 %, seek only when the previous cursor
  is past the new start.
- Other inputs where the library's single `find` is also wrong: the
  proptests run against `&str` as the reference and would show them.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Regex::find` / `Regex::captures` per match | `search_with` / `search_captures_with` with one `Cache` (and one `Captures`) per scan | The same single search without taking a cache from the regex's pool per match |
| Unit tests for the named case | Plus `empty_matches_step_one_char`: empty matches before multi-byte chars and a byte bound inside a char | The one-char step is new code of this module |

## Status

Implemented, 0.3.1 (untagged). `make ci` green (1319 tests); the
proptest seed replays and passes.

`make bench ARGS="--bench search"`, medians before → after:

| Bench | 1 MB | 100 MB |
|---|---|---|
| `all_common` | 632 µs → 749–922 µs | 84.8 ms → 90.3–92.1 ms (+6–9 %) |
| `all_miss` | 312 µs → 313 µs | 42.4 ms → 43.0 ms |
| `next_miss` | 627 µs → 634 µs | 86.2 ms → 90.8 ms |
| `prev_miss` | 1.24 ms → 1.31 ms | 200 ms → 192 ms |

The 100 MB dense case stays under the 10 % limit, so the seek is
unconditional (two `all_common` runs after, both shown).

| Deferred | Why | Where it would go |
|---|---|---|
| Report to `regex-cursor` | Needs the maintainer's account | Maintainer |
