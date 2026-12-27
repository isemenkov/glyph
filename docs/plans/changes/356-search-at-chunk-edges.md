# Change 356 Implementation Plan — Search finds the right match at a chunk's edge

Change request: the wrong match found during change
[340](340-missed-mutants-2026-12-24-core-syntax-lsp.md). Where one chunk
of the rope ends and the next begins, a search for literals of different
lengths can find a match that is too long, too short, or starts too
late. `aa|a` then selects `a ` with the space, and replacing deletes the
space; `Tests?` selects `Test` in `Tests`.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search) and changes
[031](031-search-and-replace.md),
[048](048-adjacent-search-matches.md) and
[314](314-search-past-the-span-end.md).

## Scope recap

The cause is in `regex-cursor` 0.1.5, its newest release (2025-02).
A pattern that is a few literals is searched as literals, without the
regex engine; other patterns use their first literals to skip ahead. In
both cases `find_n` in its `src/literal.rs` joins the end of one chunk
and the start of the next in a buffer, and goes wrong in two ways:

| Defect | Example, `¦` the chunk's edge | Found |
|---|---|---|
| To see whether a longer literal matches, it appends the next chunk from its first byte, though the buffer already holds the first bytes | `aa\|a` in ` ¦a b` | `a ` instead of `a` |
| | `Tests?` in `¦Tests` | `Test` |
| A short literal in the part read so far counts before a longer one that starts earlier and is not all read yet | `abab\|b` in `ab¦ab` | `b` instead of `abab` |

Both need literals of different lengths. Measured against a search over
the text in one piece, with random texts of about 10 KB and the rope's
usual chunks: 27 of 580 529 searches for `Tests?` were wrong, 925 of
1 076 866 for `aa|a`, 48 of 788 119 for `abab|b.`. Searches with literals
of one length were never wrong.

Every search goes through this: `/`, `n`, `N`, all matches, regex
selections and replacing in a buffer. Grep uses another engine and is
not affected.

Out of scope:

- Fixing or forking `regex-cursor`. A report upstream is up to the
  maintainer; the two defects above are what it needs.
- Making searches without the literal search faster.

## Sources of truth

- `regex-cursor` 0.1.5: `src/literal.rs` (`find_n`,
  `disambiguate_match`), `src/util/prefilter.rs` (`prefixes`),
  `src/engines/meta/strategy.rs` (`StrategyI::new`, `Pre`).
- `regex-syntax` 0.8.11 `hir::literal` (`Extractor`, `Seq`).
- A throwaway comparison of the engine with its own PikeVM over the text
  in one piece, 23 patterns, small and usual chunks.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | `glyph_core::search` turns the engine's literal search off (`Config::auto_prefilter(false)`) unless all the pattern's literals have one length | 0 wrong in about 30 million searches; no fork; a pattern whose literals have one length keeps its speed |
| How the lengths are known | From `regex_syntax::hir::literal`, with the same calls `regex-cursor` makes: the prefixes, optimized by preference; kept only when `min_literal_len` and `max_literal_len` are both `Some` and equal | The same literals the engine would use. No finite set also means off: such a pattern has no literal search, except a very large alternation, which has the defects too |
| Not: search again from the match's start | | Fixes the first defect only; `abab\|b` still starts wrong |
| Not: a patched copy of the crate | | Two defects in a third-party algorithm, a copy to maintain and audit; its own fix for the first left the second |
| Not: literal search off for all patterns | | A set such as `wrong\|error\|fatal` would take 20 ms instead of 4 for 10 MB, for no gain |
| Cost | Patterns with literals of different lengths go through the DFA. For 10 MB without a match: `ask` 9 ms instead of 3, `aa\|q` 20 instead of 9, `abab\|zz` 20 instead of 3 | Correct matches come first. `s` and `k` are affected without an uppercase letter in the pattern: they also match `ſ` and `K`, which are longer |
| Experiment | No, a fix | |
| Dependencies | None added or bumped; `regex-syntax` is already one of `glyph-core` | |
| Version bump | Next patch, untagged | A fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-core/src/search.rs` | The rule, used for the pattern's own regex and for its form; tests |
| `crates/glyph-core/proptest-regressions/search.txt` | The seed that found it: `cc 6d82d94ece24c2a14ae3982e8fc118e82db27e363d2a53ca8a87da872fce960e` |
| `docs/architecture/core.md` | Search: the rule and why; the bench numbers |
| `docs/architecture/workspace.md` | `regex-cursor`: the defect |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phase A — Tests that fail

The tests below, with the old code: each fails.

## Phase B — The rule

One function gives the engine's configuration for a parsed pattern.
`Query::new` and `Find::new` build with it. A comment names
`regex-cursor` 0.1.5 and the defect. Error messages of invalid patterns
stay as they are.

## Phase C — Bench, docs, version

The `search` bench before and after, for a pattern with literals of one
length, one of different lengths, and a miss of each.

## Tests

- `aa|a` in `éaa a éa` finds chars 1..3, 4..5 and 7..8 (unit tests build
  ropes with small chunks, so the edge is inside the text).
- `ab|a` and `Tests?` find the longer text, and `abab|b` the earlier one,
  with the edge at every place of the match.
- Replacing `aa|a` in that text leaves the spaces.
- A property test: alternations and optional ends of short literals, with
  `s`, `ſ`, `k` and `K` among the letters, find over the rope what they
  find in the text in one piece.
- The literal search stays on for `foo`, `foo|bar` and `a+b`, and is off
  for `aa|a`, `ask` and `abab|b.`.
- `cargo nextest run -p glyph-core` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- The tests above pass, and those of Phase A failed before.
- No bench of a pattern with literals of one length is slower beyond
  noise; the others are recorded in `core.md`.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section under Fixed
  ending in `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A search on the UI thread has a bound chosen for its speed
  ([core.md](../../architecture/core.md#search)). If a pattern now
  exceeds the budget there, stop and ask.
- An update of `regex-cursor` may extract literals in another way or fix
  the defects. The property test shows the first; the second makes the
  rule removable.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Literal search off unless all literals have one length | Literals of different lengths are cut to the shortest and given to the engine as a prefilter; off only without a finite set of literals. Approved by the maintainer | Off broke the bounds of the UI thread: a miss of `foo~\|ba~` took 0.57 s at 256 MiB and 8.3 ms per key of a prompt, one of `\bfoo~\|\bba~` 16 s and 247 ms, as the engine is slow with `\b`. Cut, they take 30 ms at 100 MB and up to 1.4 ms per key, as before the change |
| The pattern's regex built from its text | Parsed once, both regexes built from the parsed pattern | The rule needs the parsed pattern; the error messages are the same |
| `ask` listed as off, tests of on and off | Tests of the length the literals are cut to | The new rule |
| Benches not among the files | `all_literals` in `crates/glyph-bench/benches/search.rs`, and its line in `docs/architecture/testing.md` | Phase C needs it |
| One seed | Two: also the one the new property test found on the old code (`ss?`) | It fails without the rule |

## Status

Implemented in 0.13.98 (untagged); `CI` has not run on it yet. The new
tests and the plan's seed fail with the literal search left on for all
patterns; with the rule all 223 tests of `glyph-core` pass and
`make lint` is clean. `all_literals` over 100 MB, the fastest of six
short alternating runs, before and after: `fn` 72 and 71 ms, `foo~|bar~`
33 and 33, `fn|let` 76 and 80, `foo~|ba~` 31 and 30. The longest key of
a prompt typing `missing|word` stays at 2.2 ms.

| Deferred | Why | Where it would go |
|---|---|---|
| A report to `regex-cursor` | Needs the maintainer's account | The maintainer |
| `\b` in a pattern without literals to look for: a miss of `\b\w+~` takes 7.5 s at 100 MB and 310 ms per key of a prompt, before this change too | Another cause: the slow engine takes over | A change of its own |
