# Change 087 Implementation Plan — Preview parse cap research

Change [081](081-picker-foundation.md) parses a closed file for the
picker preview when it is at most `PREVIEW_PARSE_BYTES` (1 MiB). Its
bench measured 227 ms to decode and parse a 1 MiB Rust file, so walking
the list over files near that size shows each preview about a quarter
second late, and one job at a time (`Latest<PreviewJob>`) makes the
next selection wait behind it. 081's open risk says to lower the cap
if that feels late. This change measures before choosing: parse cost
by size and grammar, what a lower cap, a plain-first answer, a
cancelled parse or a time budget would give, and ends with a
recommendation the maintainer approves. The chosen fix is a later
change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md)
(the preview job, `Latest`), [syntax.md](../../architecture/syntax.md)
(`parse`, highlights) and [editing-model.md](../../architecture/editing-model.md#pickers)
(preview, cache, generations).

## Scope recap

In scope:

- **Benches** in `crates/glyph-bench/benches/picker.rs`:
  - decode + `Rope::from_str` + `parse` for Rust, JSON and TOML at
    16, 64, 256, 512 KiB and 1 MiB (the 081 bench only did Rust at
    1 MiB), each part timed apart so the parse share is known;
  - the preview's first frame after the answer: `highlight_lines` over
    the 30 lines around the row's line, at those sizes;
  - a parse given a tree-sitter progress callback that checks an
    `AtomicU64` generation (tree-sitter 0.27 `ParseOptions`), to know
    what the check costs and how soon a cancel stops the parse;
  - a parse stopped by a time budget (the same callback, a deadline),
    at 25, 50 and 100 ms: what share of each size still gets a tree.
- **Walk simulation**: a pure function over the measured times (not
  real threads) that replays moving down a list at key repeat (30 / s,
  `down` held) over a mix of file sizes, under each candidate, and
  reports how many selections show their preview within 50 ms and the
  worst wait. The candidates:
  1. cap 1 MiB as now;
  2. cap 256 KiB;
  3. plain text first, parse after (two answers per file, the second
     dropped when stale);
  4. cancel a running parse when a newer selection asks (progress
     callback);
  5. time budget (parse given up past N ms, plain text shown).
- **A file-size survey** of real projects: the share of source files
  over 64, 256 and 512 KiB in this repo and a few large public ones
  (Linux `drivers/`, rust-lang/rust `compiler/`, a big JSON-heavy one),
  counted by a script, to weigh how often the slow case happens.
- **Results** in this plan's Status, and a recommendation (option,
  numbers) asked of the maintainer; the approved option becomes its own
  change.

Out of scope:

- Changing `PREVIEW_PARSE_BYTES`, the preview job or `Latest`: the
  follow-up change, once an option is chosen.
- Parsing on several threads at once, or incremental parsing across
  previews: no candidate needs them unless the numbers say so (then
  they are a further option to ask about).
- Highlight of open documents: they keep their own tree.

## Sources of truth

- `crates/glyph/src/preview.rs` (`read`, `decode`), `crates/glyph/src/find.rs`
  (`Latest`), `crates/glyph-syntax/src/parse.rs` (`parse`),
  `crates/glyph-editor/src/editor.rs` (`highlight_lines`).
- tree-sitter 0.27.1 `Parser::parse_with_options`, `ParseOptions::
  progress_callback` (returning `ControlFlow::Break` stops the parse).
- 081's bench numbers (Status of [081](081-picker-foundation.md)).
- `crates/glyph-bench/benches/syntax.rs` for input building (repeated
  `editor.rs` as valid Rust).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before changing the cap | Measure all five candidates, then ask | 081 left the cap to the maintainer; a lower cap loses colors on big files, the others cost code; numbers decide |
| Where the benches live | `glyph-bench`, next to 081's `picker.rs` | Same inputs and harness; `cargo bench -p glyph-bench --bench picker` |
| Inputs | Repeated real sources: `editor.rs` (Rust), the workspace's `Cargo.lock` as TOML, a generated nested JSON | Valid files at every size, no downloads in benches |
| Walk simulation | Pure function over measured times in the bench crate, not threads | Repeatable and fast; real threads add noise without changing the order of results |
| Survey | A script run once by hand, counts recorded in Status, the script not kept | One-off data; nothing in the product reads it |
| Version bump | Patch, untagged: `0.4.1` if it lands next | Tooling (benches) only |

## Files created / modified

Modified:

- `crates/glyph-bench/benches/picker.rs` (benches, walk simulation).
- `crates/glyph-syntax/src/parse.rs`: a `parse_until(grammar, text,
  stop: impl FnMut() -> bool)` beside `parse`, so the bench can stop a
  parse; unit tests. Unused by the product until the follow-up.
- Docs: this plan's Status, `docs/roadmap.md`, `CHANGELOG.md`, root
  `Cargo.toml` version.

## Phase A — Cost by size and grammar

1. Inputs at five sizes for three grammars; benches for decode, rope,
   parse and the first frame's highlights, timed apart.

## Phase B — Stopping a parse

1. `parse_until` with a progress callback; unit tests (a stop that
   never fires gives the same tree as `parse`; one that fires at once
   gives `None`).
2. Benches: the callback's overhead with a stop that never fires, the
   time from the stop flag to `parse_until` returning, the share of
   each size parsed within 25 / 50 / 100 ms.

## Phase C — Walk simulation and survey

1. The simulation over Phase A and B numbers for the five candidates;
   a table of previews within 50 ms and the worst wait.
2. The size survey; counts in Status.

## Phase D — Results and recommendation

1. Status filled: tables, the recommended option with its numbers and
   costs (colors lost, code added, two answers per file), asked of the
   maintainer. The follow-up change is planned only after the answer.

## Tests

- `glyph-syntax` unit: `parse_until` with a never-firing stop equals
  `parse` (same S-expression), with an at-once stop is `None`, with a
  stop after N callbacks is `None` on a large input and a tree on a
  tiny one.
- `glyph-bench` simulation: a unit test of the replay on made-up
  times (one slow file delays the next selections under cap 1 MiB and
  not under cancel).
- `make ci` passes; the benches run (`cargo bench -p glyph-bench
  --bench picker`).

## Definition of done

- Phases A–D done; numbers and the recommendation in Status; the
  maintainer asked.
- `make ci` passes.
- `CHANGELOG.md`: `## [0.4.1] - YYYY-MM-DD (untagged)`, Changed:
  benches of the picker preview's parse cost; root `Cargo.toml`
  version raised one patch.
- Roadmap row with status.
- Incremental cache cleared after the last build.

## Open risks to watch during implementation

- Bench times in the dev container may differ from the maintainer's
  machine; the ratios between candidates matter more than the absolute
  numbers. If the maintainer wants host numbers, the bench command is
  given for a `make bench` run.
- The progress callback may be called too rarely on some grammars to
  stop quickly; Phase B measures it per grammar.
- `parse_until` adds API to `glyph-syntax` before a user exists; if the
  recommendation is a plain cap change, the follow-up removes it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.4.1` | `0.4.2` | Change 088 landed first and took `0.4.1` |
| Walk simulation and its tables in `picker.rs` | Own target `preview_walk` (`make bench ARGS="--bench preview_walk"`) printing Markdown tables; inputs shared in `benches/preview/mod.rs`, the replay in `benches/walk/mod.rs`; `picker.rs` keeps the divan benches | The simulation and the stop and budget tables print results, not divan timings; one run gives every table of this Status |
| Replay unit test in `glyph-bench` | `crates/glyph-bench/tests/walk.rs`, including `benches/walk/mod.rs` by `#[path]` | Bench targets (`harness = false`) do not run under `nextest`; an integration test does, in `make ci` |
| Five candidates | Six: plain first and cancel together added | The five numbers showed plain first fixes the wait on the big file and cancel the queue behind it, each only one of the two; the pair is the obvious next option and costs nothing beyond both |
| First frame through `highlight_lines` | `glyph_syntax::highlights` over the 30 lines' bytes | `highlight_lines` is `pub(crate)` in `glyph-editor`; the inputs have no line over `HIGHLIGHT_LINE_LIMIT`, so both query the same range |
| 081's `preview_parse_1m` kept | Replaced by `preview_parse` over all inputs (`rust_1m` among them) | Same measurement, now one of fifteen |
| Survey by cloning the projects | Blob sizes from GitHub's tree API (`git/trees/<sha>?recursive=1`, none truncated), this repo from `git ls-files` | Sizes only; no checkout of Linux needed |

## Status

Implemented 2026-11-13. Version 0.4.2 (untagged). Numbers: release
build in the dev container (Xeon E5-2630 v4, 20 threads),
`make bench ARGS="--bench preview_walk"` (medians of 7) and
`--bench picker -- preview` (divan) agree within noise.

**Cost by size and grammar** (ms). Decode and rope are under 1 % of
the job at every size; the parse is the cost, linear at 4–7 MB/s. The
first frame's highlights (30 lines) take 0.06–0.4 ms at any size.

| Grammar | 16 KiB | 64 KiB | 256 KiB | 512 KiB | 1 MiB | Decode + rope at 1 MiB |
|---|---:|---:|---:|---:|---:|---:|
| Rust | 3.1 | 14.0 | 62 | 143 | 275 | 0.86 |
| JSON | 3.0 | 12.2 | 55 | 113 | 198 | 0.73 |
| TOML | 2.0 | 8.1 | 32 | 66 | 140 | 0.77 |

**Stopping a parse** (`parse_until`, 1 MiB). Tree-sitter asks about
every 0.02 ms (5 600–10 300 checks); the longest gap is 0.2 ms (Rust),
1.6 ms (JSON), 1.0 ms (TOML). From the stop to `parse_until`
returning, the dropped parser's state included, takes 3.3–4.1 ms. A
cancel thus ends a parse within about 5 ms of the newer selection.
The check itself (an `AtomicU64` load) is lost in the noise: divan
medians 245 / 252 ms (Rust), 197 / 199 ms (JSON), 160 / 136 ms (TOML)
without / with it.

**Time budget**: within 25 and 50 ms only files up to 64 KiB get a
tree (TOML 256 KiB at 50 ms on one run, not the next); within 100 ms
up to 256 KiB (TOML 512 KiB).

**File-size survey** (sources only):

| Project | Files | Over 64 KiB | Over 256 KiB | Over 512 KiB | Over 1 MiB | Largest |
|---|---:|---:|---:|---:|---:|---:|
| Glyph (`.rs .toml .json .md`) | 324 | 4 (1.2 %) | 0 | 0 | 0 | 138 KiB |
| Linux `drivers/` (`.c .h`) | 34 423 | 2 070 (6.0 %) | 286 (0.83 %) | 170 (0.49 %) | 115 (0.33 %) | 23 MiB |
| rust-lang/rust `compiler/` (`.rs`) | 2 240 | 114 (5.1 %) | 2 (0.09 %) | 1 (0.04 %) | 0 | 630 KiB |
| SchemaStore (`.json`) | 3 488 | 161 (4.6 %) | 36 (1.0 %) | 18 (0.52 %) | 7 (0.20 %) | 7.2 MiB |

About 5 % of sources are over 64 KiB and under 1 % over 256 KiB; the
slow case is rare per file but certain in a long walk through a big
tree, and in generated-code or data directories (register headers,
schemas) whole runs of big files sit next to each other.

**Walk** at 30 rows a second (`down` held), 120 rows, Rust (the
slowest grammar; JSON and TOML show the same order with smaller
waits). Per cell: stops whose preview shows within 50 ms / worst wait
for any preview / worst wait for colors, ms. "Stop" is every row the
walk could stop on.

| Candidate | 1 MiB among 16 KiB (1 in 8) | 256 KiB among 16 KiB (1 in 4) | all 512 KiB | all 1 MiB | survey mix | Files colored |
|---|---|---|---|---|---|---|
| cap 1 MiB (now) | 20 % / 311 / 311 | 75 % / 63 / 63 | 0 % / 286 / 286 | 0 % / 549 / 549 | 94 % / 276 / 276 | all ≤ 1 MiB |
| cap 256 KiB | 100 % / 3 / 3 | 75 % / 63 / 63 | 100 % / 0 / – | 100 % / 1 / – | 100 % / 14 / 14 | ≤ 256 KiB only |
| plain first | 32 % / 269 / 311 | 100 % / 29 / 63 | 35 % / 143 / 286 | 18 % / 274 / 549 | 95 % / 242 / 276 | all ≤ 1 MiB |
| cancel | 88 % / 276 / 276 | 75 % / 63 / 63 | 0 % / 149 / 149 | 0 % / 281 / 281 | 99 % / 276 / 276 | all ≤ 1 MiB |
| **plain first + cancel** | **100 % / 5 / 276** | **100 % / 5 / 63** | **100 % / 6 / 149** | **100 % / 6 / 281** | **100 % / 5 / 276** | all ≤ 1 MiB |
| budget 25 ms | 100 % / 26 / 3 | 100 % / 25 / 3 | 100 % / 25 / – | 100 % / 26 / – | 100 % / 26 / 14 | ≤ 64 KiB only |
| budget 50 ms | 88 % / 51 / 21 | 75 % / 50 / 20 | 0 % / 101 / – | 0 % / 101 / – | 99 % / 51 / 21 | ≤ 64 KiB only |
| budget 100 ms | 75 % / 101 / 71 | 75 % / 63 / 63 | 0 % / 186 / – | 0 % / 201 / – | 98 % / 101 / 71 | ≤ 256 KiB only |

What the numbers say:

- Every one-answer option (cap, cancel, budget) makes the stop on a
  big file wait for its parse or its budget; every option without a
  cancel makes the rows after it wait in the queue behind that parse.
  Plain first fixes the first, cancel the second; only the two
  together fix both.
- A lower cap and a short budget are fast only by dropping colors:
  cap 256 KiB loses them on 0.8 % of Linux driver sources and every
  file of the 512 KiB and 1 MiB runs; a 25 ms budget on everything
  over 64 KiB (5 % of sources). A 50 or 100 ms budget is slower than
  key repeat, so it queues like the cap.

**Recommendation: plain first + cancel**, the cap staying at 1 MiB.
The worker sends the decoded text as soon as it has it (under 1 ms at
1 MiB), then parses with `parse_until`, stopping when a newer
preview generation is asked (an `AtomicU64` the editor raises with
each request); the tree comes as a second answer that adds colors to
the shown text. Gains: a preview within 6 ms of every stop in every
mix, colors on every file up to 1 MiB, no queue. Costs: two answers
per file (`PreviewDone` gains a colors-only answer, the editor keeps
the shown text and adds the tree when the generation still matches),
the generation counter shared with the worker, and a big file the walk
stops on shown plain until its parse ends (275 ms at 1 MiB Rust),
when before it showed nothing until then.
`parse_until` stays: the follow-up uses it.

Asked of the maintainer: plain first + cancel (recommended), or one
of the others above. Chosen 2026-11-13: plain first + cancel, built in
change [089](089-preview-plain-first-cancel.md).

| Deferred | Why | Where it would go |
|---|---|---|
| Changing the cap or the preview job | Waits for the measured choice | Follow-up change after this one |
| Parallel or incremental preview parsing | No candidate needs it: plain first + cancel already shows every preview within 6 ms | A further option only if colors on big files must come sooner |
