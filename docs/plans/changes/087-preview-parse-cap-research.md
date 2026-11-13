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

## Status

Planned 2026-11-13.

| Deferred | Why | Where it would go |
|---|---|---|
| Changing the cap or the preview job | Waits for the measured choice | Follow-up change after this one |
| Parallel or incremental preview parsing | Only if no candidate is good enough | A further option, asked with the results |
