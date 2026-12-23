# Change 305 Implementation Plan — Research: keys that read the whole text

Change request: the maintainer asked for plans to investigate places to
optimize, from the numbers of the `Profile` run 51114309799 (2026-12-22,
`e90d1fe`). Two kinds of keys do work on the UI thread that grows with
the text or the number of cursors.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search) and
[editing-model.md](../../architecture/editing-model.md). Same shape as
change [098](098-profiling-research.md): numbers and one recommendation
per item; every fix is a change of its own.

## Findings to research

| # | Finding | Evidence (profile server) | Where |
|---|---|---|---|
| W1 | Each char typed in a `/` or `?` prompt searches the document on the UI thread, up to 256 MiB of it | `preview_search` calls `search::outcome` directly | `crates/glyph-editor/src/editor/search.rs` |
| W2 | A `/` miss from the first char reads the text twice: to the end, then all of it again after wrapping | 100 MB: `next_miss` 29.3 ms, `all_miss` 14.6 ms; 1 MB: 196 and 98 µs | `find_next` (`glyph-core/src/search.rs`) |
| W3 | A `?` miss costs over four times one pass, since each doubled window reads the one before again | 100 MB: `prev_miss` 67.8 ms; 1 MB: 0.41 ms | `last_match` |
| W4 | One char typed at 10 000 cursors is over a frame in large texts | 1 MB 2.1 ms, 100 MB 12.8 ms, 1 GB 35 ms; 1 000 cursors at 1 GB 1.4–1.6 ms | `ChangeSet` built and applied over the rope |

`core.md` records W2 to W4 on the dev machine and accepts them: change
028 allowed scans on the UI thread up to 0.5 s. That bound predates W1's
question: whether it should hold for each typed char of a prompt.

## Scope recap

- What a user feels: the longest stall per key in the search prompt, by
  text size, for literals and regexes, hits and misses.
- The candidates below measured as prototypes in the benches.

Out of scope: any change to product code; `find_all`, which runs on a
worker; `s`, `S`, `K` and `A-K` prompts beyond recording their cost; the
10 000-cursor cost of drawing and history.

## Sources of truth

- The files above; `crates/glyph-bench/benches/search.rs`,
  `large_file.rs`; "Search" in `core.md`.
- Change 028 for the 0.5 s bound.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before fixes | Benches and a recommendation per item, no product change | Moving the preview to a worker changes what a key shows and when |
| Candidates for W1 | (a) as now; (b) a worker job per typed char, cancelled by the next one, the view moving when it answers; (c) a scan of a bounded size on the UI thread, the rest on a worker | (c) keeps nearby hits instant; what `ret` does before the answer has to be settled for (b) and (c) |
| Candidates for W2 | (a) as now; (b) after wrapping, scan only up to the first match that could not have been found before | A match may cross the start position, so the end of the second scan needs care |
| Candidates for W3 | (a) as now; (b) each window scanned once, plus an overlap; (c) windows of a fixed size | Regexes without a length bound, `^` and matches over lines decide whether (b) is right |
| W4 | Split into building the edits, applying them to the rope and moving the selection; candidates only if one part takes most of it | The profile gives the sum only |
| Worth a fix | A key over 16.7 ms at 100 MB or less, or a W2/W3 fix that at least halves its time with the same results | One 60 Hz frame |
| Experiment | No: research | — |
| Version bump | Next patch, untagged | Tooling (benches) |

## Files created / modified

- `crates/glyph-bench/benches/search.rs`, `large_file.rs`.
- This plan, `docs/architecture/core.md` (numbers), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — The prompt

W1: a query typed char by char at 1, 10, 100 and 256 MB, with a literal,
a case-insensitive one and a regex; hit near, hit far, miss.

## Phase B — The scans

W2 and W3 candidates. Each prototype gives the same match as the present
code on random texts, patterns and starts.

## Phase C — Cursors

W4 split into its parts at 1 000 and 10 000 cursors.

## Tests

- The comparison of phase B, run in the bench file before timing.
- `cargo clippy -p glyph-bench --all-targets`, the two benches run once,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- Numbers and one recommendation for each of W1 to W4; the maintainer's
  choice recorded; fixes listed in the deferral table.
- `core.md` has the new numbers; `Cargo.toml` at the next patch;
  `CHANGELOG.md` with an entry under an `(untagged)` heading; roadmap
  row and status filled.

## Open risks to watch during implementation

- Few people search files of 100 MB. If W1 is fine at 10 MB, the
  recommendation may be to leave it.
- The 1 GB inputs need memory: run those benches alone.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The comparison of phase B run in the bench file | Prototypes in `benches/search_scans/` and `benches/edit_breaks/`, checked by `tests/search_scans.rs` and `tests/edit_breaks.rs` | The check runs in `CI` with the other tests, as change 304 does |
| Only the files listed | Also `benches/common/mod.rs` (text of any size), `glyph-bench/Cargo.toml` (`regex-cursor` and `regex-syntax`, both in the workspace already), `docs/architecture/testing.md`, `workspace.md` | The prompt needs 10 and 256 MB; the prototypes need the regex engine |
| W1 with a literal, a case-insensitive one and a regex | Also `\b` and an alternation, at 1 MB only | One key of theirs takes over 0.3 s per MB (W5) |
| W4 split into building, applying and moving the selection | Also `keep_breaks`, which each edit runs first | It turned out to be the largest part |

## Status

Measured 2026-12-23, 0.13.61 (untagged). The maintainer took the
recommendations on 2026-12-23. The full check is left to `CI`.

Dev container (Core i3-6100T), generated text of random chars. Searches
start at the text's start for `/` and at its end for `?`, the worst
case. The prototypes gave the same match as the product, or as a copy of
its scan where the window size had to vary, for 34 patterns over 15
texts of several windows and 20 000 small ones per direction (once, in
an optimized build); the tests keep a smaller share of that.

### W1: the prompt

The longest key of a query typed char by char, in ms, two runs (one at
10 MB, one for whole words at 1 MB). "Far" is at the other end of the
text. A hit within 100 lines never took over 1.1 ms with these patterns.

| `/` | 1 MB | 10 MB | 100 MB | 256 MB |
|---|---|---|---|---|
| Literal, far | 0.2 / 0.3 | 2.4 | 35 / 23 | 62 / 77 |
| Literal, miss | 0.3 / 0.3 | 5.3 | 67 / 52 | 63 / 71 |
| Any case, far | 0.6 / 0.8 | 4.6 | 45 / 35 | 95 / 91 |
| Any case, miss | 0.8 / 1.0 | 8.8 | 94 / 71 | 98 / 102 |
| Regex, far | 0.9 / 0.9 | 4.1 | 46 / 35 | 93 / 98 |
| Regex, miss | 1.0 / 1.0 | 7.4 | 88 / 75 | 95 / 106 |
| Whole word, miss | 0.8 | 7.0 | 160 / 143 | 130 / 127 |

| `?` | 1 MB | 10 MB | 100 MB | 256 MB |
|---|---|---|---|---|
| Literal, far | 0.5 / 0.5 | 5.8 | 62 / 58 | 127 / 132 |
| Literal, miss | 0.5 / 0.7 | 11 | 115 / 120 | 133 / 133 |
| Any case, far | 0.9 / 1.1 | 9.8 | 93 / 80 | 207 / 204 |
| Any case, miss | 1.2 / 1.8 | 18 | 184 / 167 | 206 / 212 |
| Regex, far | 1.1 / 1.3 | 10 | 89 / 85 | 190 / 186 |
| Regex, miss | 1.5 / 1.5 | 18 | 175 / 170 | 224 / 203 |
| Whole word, miss | 0.9 | 17 | 321 / 313 | 256 / 228 |

A miss at 256 MB costs little more than one at 100 MB: the 256 MiB scan
limit counts both passes, so the second one is cut short. Up to 10 MB
`/` is well within a frame and `?` at its edge; at 100 MB every key after
the first few is 2 to 19 frames.

Scanning 4 MiB on the UI thread, candidate (c), takes at most 3.3 ms in
the quieter run (5.5 in the other) at 100 MB (`prompt_bounded`). For (b)
and (c) a search has to stop when the next char comes: a cursor that
looks at a flag at each rope chunk costs nothing measurable (35.7 ms
against 35.8) and ends the search 0.05 to 0.06 ms after the flag is set,
0.09 at most.

**Recommendation: (c), after W2, W3 and W5.** Those leave a miss at one
pass, about 36 ms at 100 MB for an any-case literal and within a frame
at 10 MB; only a worker takes the rest off the UI thread. (b) would make
nearby hits wait for a worker too. Proposed for `ret` before the answer:
the prompt closes and the view moves when the answer comes, unless
another key is pressed first; that is for the fix's plan to settle.

### W5: patterns that match empty (new)

Found while measuring W1. A search skips empty matches by starting a new
search one char on. A pattern that matches empty everywhere so searches
once per char, on the UI thread, and it takes one key to get there:
`\b` on the way to `\bword\b`, or `foo|` on the way to `foo|bar`.

| One key at 1 MB, two runs | `/` | `?` |
|---|---|---|
| `\b` | 452 / 319 ms | 967 / 643 ms |
| `missing\|` | 778 / 596 ms | 1 650 / 1 215 ms |

The cost grows with the text: by these numbers `\b` freezes the window
for over 3 s at 10 MB and over 30 s at 100 MB. The 0.5 s of change 028
is broken from 1 or 2 MB on.

**Recommendation: fix first, as a bug.** A pattern whose longest match
is empty (`\b`, `^`, `$`) has no match to go to and needs no scan. One
that may match more (`foo|`, `x*`) still needs its scan, so its skips
have to be limited on the UI thread and, with W1 (c), go on in the
worker, looking at the stop flag at each skip. The worker's `find_all`
has the same loop. Not prototyped.

### W2: `/` misses

| `next_miss` | 1 MB | 100 MB |
|---|---|---|
| (a) now | 0.90 ms | 71.9 ms |
| (b) wrapped scan up to the last match that can start before the cursor | 0.21 ms | 35.8 ms |

`now` at 1 MB was noisy, 0.45 ms at its fastest: twice, not four times.
The end comes from the parsed pattern: its longest match in bytes, or
the end of the cursor's line when it cannot match a line break. Only
patterns without either (`(?s)a.*b`, `\s+x`) read all again, as now.

**Recommendation: (b).** Half the time, the same results.

### W3: `?` misses

| `prev_miss` | 1 MB | 100 MB |
|---|---|---|
| (a) now | 0.86 ms | 166 ms |
| (b) doubled windows, each read once plus the reach of a match | 0.31 ms | 35.2 ms |
| (c) windows of 256 KiB, read once | 0.22 ms | 35.3 ms |

The wrapped pass also stops where a match past the cursor can no longer
start, so a miss is one pass instead of almost five.

**Recommendation: (b).** As fast as (c) at 100 MB, and it keeps every
window start, so also the match found for patterns that cross lines,
which (c) can change.

### W4: many cursors

One char typed at 10 000 cursors; medians in ms:

| Part | 1 MB | 100 MB | 1 GB |
|---|---|---|---|
| Building the edits | 0.40 | 0.62 | 0.42 |
| `keep_breaks` | 5.2 | 28.7 | 55.0 |
| Applying them | 2.6 | 16.2 | 37.7 |
| Moving the selection | 0.22 | 0.22 | 0.22 |
| All four in turn | 8.9 | 43.5 | 93.6 |
| All four, `keep_breaks` without applying | 3.6 | 15.0 | 40.5 |

At 1 000 cursors all four take 2.1, 5.5 and 13.0 ms, and 0.92, 2.1 and
5.0 ms with the candidate.

The profile's sum left out `keep_breaks`: before each edit the editor
applies it to a copy of the rope, only to see whether a `\r` met a
`\n`. That is over half of the key. The chars next to each edit in the
old text answer the same (0.07 to 0.10 ms); 50 000 random edits agree
(`tests/edit_breaks.rs`).

**Recommendation: fix `keep_breaks`**, applying the edit to a copy only
when a break does join. A key costs 57 to 66 % less, under a frame at
100 MB. Applying the edits is what remains, `ropey` copying one leaf per
cursor; no candidate.

| Deferred | Why | Where it would go |
|---|---|---|
| Patterns that match empty do not search once per char (W5) | Research only | Change [310](310-empty-matches-skipped.md) |
| `keep_breaks` without applying the edit (W4) | Research only | Change [311](311-keep-breaks-without-applying.md) |
| `/` and `?` read the text once (W2, W3) | Research only | Change [312](312-searches-read-text-once.md) |
| Prompt search bounded on the UI thread, the rest on a worker (W1) | Research only | Change [313](313-prompt-search-on-a-worker.md), which keeps `ret` as it is |
