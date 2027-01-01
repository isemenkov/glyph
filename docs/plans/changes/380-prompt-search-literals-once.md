# Change 380 Implementation Plan — A search pattern's literals extracted once

Change request: read the last `Profile` run and fix what it shows. One of
its two slowdowns is real: typing a case-insensitive pattern in a `/` or
`?` prompt takes 11 to 24 % longer than a week before.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search) and change
[356](356-search-at-chunk-edges.md), which brought the slowdown.

## What the run says

[53019444568](https://github.com/isemenkov/glyph/actions/runs/53019444568),
base `87bad1f` (0.13.90), head `2e82b97` (0.13.130), 31 confirmed changes:

| Confirmed | Change | Cause |
|---|---|---|
| `server_keys`, 12 of 13 | 15 to 50 % faster | Breadcrumb symbols no longer all mapped, change 338 |
| `frames`, `virtual_rows`, 4 | 24 to 44 % faster | Long lines, changes 336 and 337 |
| `server_keys` `ret_middle_10000_tokens` | 8 % slower, 97 to 105 µs | Not looked into: see deferrals |
| `search` `prompt*` with `AnyCase`, 12 | 11 to 24 % slower | This plan |
| `search` `prompt_empty/1m_next_Boundary_Miss` | 11 % slower, 1.76 to 1.96 ms | The same function; measured again in phase B |
| `popups` `word_candidates_50000/zq` | 75 % slower, 34 to 59 µs | No change in the product: see below |

`word_candidates_50000/zq` is a loop over 50 000 bit masks. Its code did
not change between the two commits (`edit/words.rs` only gained tests),
and on the maintainer's machine both binaries take 85 µs. What differs is
where the compiler put the loop, which the server's CPU minds. Nothing to
fix.

The prompt is slower on the maintainer's machine too: `1m_next_AnyCase_Near`
takes 3.2 ms instead of 2.7 for a whole pattern typed (table below).

That is about 50 µs per key. No key comes near a frame: the longest of
`AnyCase_Near` is 0.22 to 0.29 ms. The plan is worth it because it is
small and every key of every search pays, not because anyone sees it.

## Cause

Every key compiles the pattern anew (`Query::new`, 61 % of the time).
Since change 356 `literal_search` extracts the pattern's literals to see
whether they all have one length. When they do, it drops them, and
`regex-cursor` extracts the same ones again: 8.6 % of the time for ours,
7.5 % for its own.

Without case, `s` also matches `ſ` and `k` the Kelvin sign, both longer in
UTF-8. Short patterns with these letters have literals of different
lengths, so since 356 they need the engine, where before they were
searched as literals alone. That is the price of the right match, and
stays.

A throwaway build with the fix below, in turns with both commits (40
samples, two runs each), is back at the old speed:

| Benchmark | `87bad1f` | `2e82b97` | With the fix |
|---|---|---|---|
| `1m_next_AnyCase_Near` | 2.65 to 2.66 ms | 3.17 to 3.25 ms | 2.60 to 2.61 ms |
| `1m_prev_AnyCase_Near` | 3.27 ms | 3.92 to 4.08 ms | 3.27 to 3.29 ms |
| `1m_next_AnyCase_Miss` | 5.13 to 5.35 ms | 5.47 to 6.26 ms | 4.98 to 5.38 ms |
| `1m_prev_AnyCase_Miss` | 5.38 to 5.56 ms | 5.77 to 6.95 ms | 5.27 to 5.54 ms |

## Scope recap

1. Literals that are only a prefilter are handed to `regex-cursor`
   instead of being extracted twice.

Out of scope: `regex-cursor` itself; compiling on the worker; which
match is found, which stays the same everywhere.

## Sources of truth

- `regex-cursor` 0.1.5 `src/engines/meta/strategy.rs`: `StrategyI::new`
  uses a prefilter it is given as it uses its own; `Pre::from_prefixes`
  goes without the engine only for an exact set of literals.
- `crates/glyph-core/src/search.rs`: `literal_search`, `compile`.
- The run's artifact, and local runs of both commits with the same flags.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Literals of one length, not exact | Given as the prefilter, `auto_prefilter(false)` | The library would build the same prefilter from the same literals, extracted by the same calls. The engine behind it is the same |
| Literals of one length, exact | Left to the library, as now | Only it can go without the engine, which is worth more than the second extraction |
| A `Query` kept between keys | Not taken | Each key has another pattern, and the last one is kept already |
| Experiment | No | The same results, sooner |
| Version bump | Next patch, untagged | No change of behaviour |

## Files created / modified

- `crates/glyph-core/src/search.rs`: `literal_search` and its tests.
- `docs/architecture/core.md` (numbers), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — One extraction

`literal_search` returns the default only for an exact set of one length.
Without a finite set the literal search stays off, as today. Otherwise it
sets the prefilter, cut to the shortest when the lengths differ. The
library ignores it for a pattern anchored at the start, as its own.

## Phase B — Measure

`search` on the commit before and after, in turns, same flags, 40
samples: `1m_.*_AnyCase_.*`, `1m_.*_Literal_.*`, `1m_next_Boundary_Miss`,
`all_literals` and the misses at 100 MB.

## Tests

- `literals_of_different_lengths_are_cut_to_the_shortest` gains the third
  case: `a+b` has a prefilter given and `auto_prefilter` off (today the
  default); `foo` and `foo|bar` keep the default.
- The existing property tests hold the matches against a search of the
  text in one piece (`literals_find_what_they_find_in_one_piece`) and stay
  as they are.
- Locally `cargo nextest run -p glyph-core` and `make lint`; the full
  check is left to `CI`.

## Definition of done

- No benchmark of phase B slower beyond its noise; `AnyCase` faster, with
  the numbers below. If it is not faster, the change is dropped and this
  plan says so.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled; `CI` green.

## Open risks to watch during implementation

- The prefilter must come from the same steps as the library's
  (`optimize_for_prefix_by_preference`, `LeftmostFirst`). A newer
  `regex-cursor` may change them; then only speed differs, not matches.

## Deviations

None yet.

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| `ret_middle_10000_tokens`, 8 % slower | 8 µs of one key, and the run's flamegraphs of `server_keys` cannot say where (change [379](379-profile-run-true-and-faster.md)) | The first `Profile` run after 379 |
