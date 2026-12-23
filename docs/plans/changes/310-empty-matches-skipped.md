# Change 310 Implementation Plan — Patterns that match empty no longer freeze

Change request: the maintainer took the recommendations of change
[305](305-research-whole-text-keys.md). A search skips each empty match by starting a new one a char later, so
`\b` on the way to `\bword\b`, or `foo|` on the way to `foo|bar`,
costs 0.3 to 1.7 s per MB on the UI thread, for one key.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search).

## Scope recap

- A pattern gets a second form that finds only its non-empty matches in one scan, where that form exists.
- The rest stops after a set number of empty matches and says so.
- Every search gains: `/`, `?`, `n`, `N`, `s`, `S`, the hits on the worker, `:replace`.

Out of scope: the prompt on a worker (change [313](313-prompt-search-on-a-worker.md)); which matches are found.

## Sources of truth

- `crates/glyph-core/src/search.rs` (`Query`, `Scan`, `Matches`, `replacements`).
- `crates/glyph-editor/src/search.rs` (`outcome`, `run`).
- `prompt_empty` in `crates/glyph-bench/benches/search.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Non-empty form | Rewritten from the parsed pattern: an alternation loses its empty last branch and all after a branch that always matches (`foo\|` → `foo`, `\|foo` → nothing), a greedy `x*` becomes `x+` and `x?` becomes `x`, a lazy one nothing, a group its inside | One scan at full speed with the same matches. A limit alone would miss a far `foo`; moving it to the worker would leave seconds of work per key |
| Never more than empty (`\b`, `^`, `$`) | No match, without a scan | Nothing to go to |
| Other patterns that can match empty (`a*b*`, `\b\|foo`) | The loop as now, stopped after 50 000 skips (about 20 ms) on the UI thread, with the message `search stopped: the pattern matches empty text` | A rewrite of these can change which match is preferred; a plain "no match" would be false |
| Worker | No limit on skips | It blocks nobody |
| Captures in `:replace` | The original pattern run at each match the new form found | The groups keep their numbers and names |
| Experiment | No | A fix: the same matches |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-core/src/search.rs`, `crates/glyph-editor/src/search.rs`, `error.rs`.
- `crates/glyph-bench/benches/search.rs`: `prompt_empty` at 100 MB too.
- `docs/architecture/core.md`, `editing-model.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — The non-empty form

In `Query`, used by every search of the module.

## Phase B — The limit

The skip count, the third answer "stopped" and its message.

## Tests

- Property test: for random patterns built from literals, classes, `|`, `*`, `?`, lazy forms, groups and `\b`, and random texts, `find_next`, `find_prev`, `find_all`, `matches_in` and `replacements` equal the loop of today.
- `\b`, `^`, `$`, `foo|`, `|foo`, `x*`, `x*?`, `(foo|)`, `a*b*` by name; the message when stopped.
- `cargo nextest run -p glyph-core -p glyph-editor`.
- `make lint`; the full check is left to `CI`.

## Definition of done

- `prompt_empty`: `foo|` costs what `foo` costs; no key over 50 ms at 1 MB with any pattern.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- A rewritten branch must not change the preferred match; when unsure a pattern keeps the loop.
- `?` scans doubling windows: the skips are counted over the whole search, not per window.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `a*b*` and `\b\|foo` are the only patterns named as keeping the loop | Assertions around one part that has a form keep a form too: `^\s*`, `\s*$`, `\b(foo\|)` | Same matches, checked by the property test. With the loop, `:s/\s*$//` over more than 50 000 lines would have stopped instead of replacing |
| One limit per search | One limit shared by all searches of a command: ranges, windows, counts | Many selections would each have had 20 ms |
| Files as listed | Also `glyph-editor/src/edit/label.rs`, `replace_files.rs`, `glyph-bench/tests/search_scans.rs`, tests in `glyph-editor/tests/search.rs` | They call the searches whose signature changed |
| `prompt_empty` as it is, at 100 MB too | Also a pattern that keeps the loop, `(\b\|missing)` | Measures the limit |

## Status

Implemented, not closed: the new property test passes in a `glyph-core`
build but panics in a workspace build, as `CI` makes, on an overflow in
`regex-cursor` that older patterns hit too. Change
[314](314-search-past-the-span-end.md) fixes it and lands first or
together with this one.

Longest key in `prompt_empty` (`/`, `?`): at 1 MB `\b…` 1.1 and 2.3 ms,
`missing|word` 2.2 and 2.8 ms, the limit 30 and 34 ms; at 100 MB the
limit 26 and 32 ms.

| Deferred | Why | Where it would go |
|---|---|---|
