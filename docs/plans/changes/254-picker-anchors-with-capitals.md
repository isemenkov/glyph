# Change 254 Implementation Plan — Picker anchors with capital letters

In pickers `^README` does not find `README.md`, and `Rs$` does not find
`MainRs`. A `^` or `$` word with a capital letter matches only when the
*whole* text equals it. Lower-case words work. Found by the property
test `narrowing_and_threads_rank_as_from_scratch`, whose rare failures
also spoiled the last two mutation runs (change
[253](253-mutation-runs-without-replayed-seeds.md)).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) (Ranking).

## Scope recap

Reproduced on `d674d48`, item `BB`, files and jumps picker alike:

| Query | Matches scoring every item | Matches narrowing the last ranking |
|---|---|---|
| `^` | 1 | 1 |
| `^B` | **0**, should be 1 | 0 |
| `^BB` | 1 | **0** |
| `^bb` on `bb` | 1 | 1 |

The cause is in `nucleo-matcher` 0.3.1, `exact_match_impl`: for an ASCII
text and an ASCII word in case-sensitive mode it compares
`haystack == needle` instead of `haystack[start..end] == needle`. Smart
case makes a word with a capital case-sensitive. The branch for
`Utf32Str::Unicode` texts slices correctly. Narrowing (change 103) is
right by itself: it relies on longer words only removing matches, which
the bug breaks.

In scope: every place that parses fzf words: `picker::rank` (all
ranked pickers, the explorer filter, `%column:` words), the git tree
filter (`git/tree.rs`) and the symbol tree filter (`lsp/symbols.rs`).

Out of scope: completion and word ranking, which use fuzzy words only
and never reach this code.

## Sources of truth

- `nucleo-matcher` 0.3.1 `src/lib.rs` (`exact_match_impl`,
  `prefix_match`, `postfix_match`) and `src/pattern.rs`. 0.3.1 is the
  newest release on crates.io (checked 2026-12-11).
- fzf's documented `^`, `$` and smart case.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A fix, not an experiment | `^` and `$` are documented picker syntax |
| Fix | When a pattern has a `Prefix`, `Postfix` or `Exact` word with an ASCII capital, give the matcher the text as `Utf32Str::Unicode` | The correct branch of the same function; scores and indices stay `nucleo`'s |
| Alternative: patch or fork the crate | Not taken | A vendored MPL-2.0 copy to maintain for one line. An upstream report costs nothing, but is outward-facing and left to the maintainer |
| Alternative: check anchors ourselves | Not taken | Would repeat its whitespace trimming, scoring and indices |
| One place | `picker::rank`'s `Haystack` and `picker::tree::haystack` both take the decision from one helper on the parsed pattern | Three callers with the same bug |
| Speed | Only affected queries pay for the char copy; the buffer is reused per item | All other queries keep the ASCII path |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-editor/src/picker/rank.rs`, `picker/tree.rs`,
  `git/tree.rs`, `lsp/symbols.rs`.
- Tests in those modules.
- `docs/architecture/editing-model.md`, `docs/architecture/workspace.md`
  (`nucleo-matcher` row: the defect and the workaround),
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Failing tests

Literal expectations, as the property test's oracle calls the same
crate and shares the bug:

- `^README` finds `README.md`, not `docs/README.md`; `Rs$` finds
  `MainRs`; `^Main$` finds `Main` alone; `!^README` drops `README.md`.
- `%path:^Src` against its cell.
- The same for the git tree and symbol tree filters, with the matched
  char indices.
- `^`, `^B`, `^BB` typed one by one over `BB`, narrowed and from
  scratch.

## Phase B — Fix

The helper, then its three callers. The oracle in `rank.rs` gets the
same text form, so it checks narrowing and threads and no longer the
crate's defect.

## Tests

- Phase A fails before and passes after.
- The property test with `PROPTEST_CASES=100000`, once, by hand.
- `cargo nextest run -p glyph-editor` in the dev container; the
  `picker` bench of `glyph-bench` for a lower-case query before and
  after; `make lint`. The full check is left to `CI`.

## Definition of done

- The table above reads 1 in every row.
- `CHANGELOG.md` has a Fixed entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The 100 000 cases may find another input where typing on adds a
  match. `extends` then gets one more exception here if it has the same
  cause, else its own change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A pattern with such a word gets the text as chars | Only the affected words get chars, the others keep the bytes | The 100 000 cases found `a\u{301} ^B` on `BA`: the first word matches the text's chars but not its bytes, so adding `^B` brought a match back |
| A helper that `Haystack` and `picker::tree::haystack` call | A type, `WordPattern` in the new `picker/pattern.rs`, which parses, scores and gives indices; `picker::tree::haystack` is gone | Splitting the words needs two patterns; the three callers cannot forget it |

## Status

Done 2026-12-11 in 0.13.14 (untagged); `CI` comes after the push.

- The five tests of phase A failed before and pass after; every row of
  the table reads 1. `cargo nextest run -p glyph-editor`: 1823 passed.
- The property test passes 100 000 cases; the input the first run found
  is kept in `proptest-regressions/picker/rank.txt`.
- `picker` bench, median over 100 000 items, before and after:
  one cell `file` 6.17 and 6.47 ms (+5 %), `mod5fil` 7.43 and 7.60 ms;
  two cells `file` 33.0 and 32.9 ms, `mod5fil` 13.8 and 13.8 ms.

| Deferred | Why | Where it would go |
|---|---|---|
| Upstream report to `nucleo` | Posts publicly; the maintainer's call | GitHub issue |
