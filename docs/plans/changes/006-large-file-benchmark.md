# Change 006 Implementation Plan — Large-file benchmark

Spike K1 of the [implementation plan](../../implementation-plan.md#text-core):
measure what the text core costs on large and pathological inputs before
any editor state is built on it. `divan` benches in `glyph-core` time
open, clone, edits with one and many cursors, undo, position
conversions, grapheme stepping, viewport slicing and a full pass over
the text, on 1 MB, 100 MB and 1 GB of text, one 1 GB line and one huge
grapheme cluster. A second bench target measures resident memory of the
rope and the history from `/proc`. From the numbers, the plan sets the
size and line-length limits past which whole-file and whole-line
features turn off, and writes them into
[core.md](../../architecture/core.md#large-files). No library code
changes; a bench that breaks a budget becomes a follow-up change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md),
[testing.md](../../architecture/testing.md),
[risks.md](../../architecture/risks.md) ("Huge files, long lines"),
changes [003](003-rope-and-positions.md),
[004](004-selections-and-transactions.md), [005](005-undo-tree.md).

## Scope recap

In scope:

- `crates/glyph-core/benches/large_file.rs` (time, `divan`) and
  `crates/glyph-core/benches/large_file_memory.rs` (resident memory,
  plain `main`), shared input generator in
  `crates/glyph-core/benches/common/mod.rs`.
- `divan` as a dev-dependency of `glyph-core`; `make bench`.
- Inputs generated in memory from a fixed seed, no files on disk:
  multi-line text of 1 MB, 100 MB, 1 GB; one 1 GB line; one grapheme
  cluster of 10 MB (a base char followed by combining marks).
- The operations, budgets and limit rule in the Decisions below;
  numbers, host and limits in `core.md` "Large files"; `risks.md`,
  `testing.md`, `workspace.md` updated.

Out of scope:

- Reading from and writing to disk, encoding detection, atomic save:
  S13. Disk speed is not the core's cost and file I/O runs on a worker.
- Search over large files: S19 (`regex-cursor`), which adds its own
  bench to this file.
- Typing latency end to end, shaping, rendering: K2, K3, S35.
- Tree-sitter parse time and LSP sync cost: S20, S22. The limit set
  here is a ceiling from the text core alone; those steps may lower it
  for their feature and say so in their plan.
- Implementing the limits (status bar message, features turned off):
  the document layer in S06 / S13 reads the values from `core.md`; the
  config keys for them land in S08.
- Fixing a cost the benches expose (e.g. column conversion on a long
  line, a huge grapheme cluster): a follow-up change each.
- `mmap` or a lazy rope: only if the numbers say loading fully does not
  hold (see Open risks).

## Sources of truth

- [core.md "Large files"](../../architecture/core.md#large-files):
  load fully, turn off whole-file features past a limit, validate with
  a benchmark first.
- [testing.md "By layer"](../../architecture/testing.md#by-layer):
  `divan` benches, open 1 MB / 100 MB / 1 GB, single 1 GB line, memory.
- `divan` 0.1.21 docs (`#[divan::bench]`, `args`, `sample_count`,
  `sample_size`, `Bencher::with_inputs`, `counter(BytesCount)`,
  `AllocProfiler`); `ropey` 1.6.1 docs (`Rope::from_reader`, `chunks`,
  `slice`, clone sharing nodes).
- `proc(5)`: `/proc/self/status` `VmRSS` and `VmHWM`, and
  `/proc/self/clear_refs` (writing `5` resets `VmHWM`, Linux 4.0+).
- Helix and Vim large-file handling (Helix has no limit and slows
  down on long lines; Vim's `synmaxcol` and the LargeFile plugin):
  read for what a limit turns off, nothing copied.

## Decisions

### Harness

| Decision | Proposal | Why |
|---|---|---|
| Timing harness | `divan` 0.1.21, `default-features = false`, dev-dependency of `glyph-core` only; `[[bench]] name = "large_file", harness = false` | Named in `testing.md`; attribute benches with an argument per input, throughput counters and allocation counts. No default features drops `clap`'s help and wrap code. `criterion` is heavier and counts no allocations. MIT OR Apache-2.0, passes `deny.toml` |
| Memory harness | `[[bench]] name = "large_file_memory", harness = false`, plain `main` with std only: reads `VmRSS` before and after building each structure and `VmHWM` (peak) after resetting it through `clear_refs`, prints one table | Resident memory is what the user sees; `divan`'s allocation counts give bytes allocated per sample, not what stays live or the peak. `/proc` needs no `unsafe` and no crate; a bench target may do I/O, the library still does none |
| Allocation counts | `#[global_allocator] static ALLOC: divan::AllocProfiler = divan::AllocProfiler::system()` in the timing bench | Allocation count per keystroke shows hidden copies even when time looks fine |
| Where | `crates/glyph-core/benches/`, public API only | Measures what the document layer will call; nothing is made public for the bench |
| Build profile | `cargo bench` default `bench` profile (inherits `release`: thin LTO, one codegen unit) | Same code the release binary runs |
| Make target | `make bench` → `$(DEV) cargo bench -p glyph-core $(ARGS)`; not part of `make ci`. `make ci` compiles and lints both targets through `clippy --all-targets` | Benches are slow and noisy; the build check keeps them compiling |

### Inputs

| Decision | Proposal | Why |
|---|---|---|
| Generator | Small local xorshift generator, fixed seed, in `benches/common` (no `rand`). Lines of 0–120 bytes, mostly ASCII code-like text with about 1 in 50 chars non-ASCII (2-, 3-, 4-byte UTF-8, a combining mark, a ZWJ emoji), `\n` breaks with every 10th line `\r\n`. Built once per input and shared across that input's benches | Deterministic numbers without a dependency; mixed widths make char, byte, UTF-16 and grapheme counts differ as in real files. In memory keeps 2+ GB of fixtures off a disk at 85 % use |
| Inputs | `1M`, `100M`, `1G` multi-line; `line-1G`: the 1 GB text with breaks replaced by spaces; `cluster-10M`: `a` followed by combining marks to 10 MB, one grapheme | The sizes `testing.md` names, plus the case most likely to freeze an editor that steps by grapheme (minified files, generated data, fuzzed input) |
| Self-check | Before benching, each input is checked once: byte length within 1 % of the target, `len_lines()` as expected (1 for the long line and the cluster), `\r\n` and non-ASCII present in multi-line text | A broken generator would make every number meaningless |
| Samples | 1 GB inputs `sample_count = 5`; others `divan` defaults; two full runs compared before a limit is set, the slower median recorded | Keeps a 1 GB open bench under a minute; the host runs a desktop, so one run is not enough |

### Measured operations

Each runs on every input where it makes sense (edits and positions on
all; viewport lines on multi-line; viewport slice and grapheme on
`line-1G` and `cluster-10M`).

| # | Operation | Stands for | Budget |
|---|---|---|---|
| 1 | `Rope::from_reader(&bytes[..])` (UTF-8 check, rope build), throughput in bytes/s | Open, on a worker after the read (S13) | Recorded; feeds the limit |
| 2 | `chunks()` into `io::sink()`, throughput | Save without the disk; one full pass (initial parse, LSP `didOpen`) | Recorded; feeds the limit |
| 3 | `Rope::clone` | Snapshot sent to every worker | < 1 ms |
| 4 | One char inserted in the middle through `Transaction::apply` with a one-range selection | Typing | < 1 ms |
| 5 | 1 000 and 10 000 cursors spread evenly, one char each, one `ChangeSet` through `Transaction::change_by_selection`, selection mapped | Multi-cursor edit, the base case of the editing model | 1 000: < 4 ms; 10 000: recorded |
| 6 | `History::apply` of (4) then `undo` | One edit with history | < 1 ms |
| 7 | 200 single-char inserts grouped into one revision (compose per keystroke); time per keystroke at the 200th, then one undo | Insert session | per keystroke < 1 ms; undo < 4 ms |
| 8 | `char_to_line_col`, `line_col_to_char`, `line_col_to_encoded(Utf16)`, `encoded_to_line_col(Utf16)` at the last char | Status bar, every LSP position | < 1 ms |
| 9 | `next_grapheme_boundary` / `prev_grapheme_boundary` in the middle | Cursor `h` / `l` | < 1 ms |
| 10 | 200 lines from the middle, each line's chunks walked | One frame of a viewport | < 1 ms |
| 11 | Long line: `slice` of 10 000 chars from the middle, chunks walked | One frame of a horizontally scrolled long line | < 1 ms |

| Decision | Proposal | Why |
|---|---|---|
| Budgets | UI-thread operations 3, 4, 6, 7 (per keystroke), 8, 9, 10, 11: under 1 ms at every input. 5 at 1 000 cursors and 7's undo: under 4 ms (a quarter of a 60 Hz frame). 1 and 2 run on workers: no frame budget | Typing must never miss a frame; a quarter frame leaves room for render and syntax. Margins are wide on purpose, so desktop noise does not decide |
| Memory | From the memory bench, per multi-line input: rope resident bytes over input bytes, peak during open over input bytes; history: resident bytes after 10 000 sealed single-char revisions, per revision. Budget: rope at most 1.5× input, open peak at most 2.5× (input bytes plus rope) | Tells whether 1 GB fits on an ordinary machine and how fast history grows, which the deferred history limit (005) needs |

### Limits

| Decision | Proposal | Why |
|---|---|---|
| Whole-file limit | From the throughputs of 1 and 2 (median over 100 MB and 1 GB): the size at which open plus one full pass takes 1 s on the bench host, rounded down to a power of two MiB. Above it, whole-file features (highlighting, LSP sync, whole-file search) start off | Throughput is linear in size, so a fitted rate gives a limit between the three sizes instead of picking one of them. 1 s is the longest a file may take to become fully featured; the editor stays usable meanwhile because both run on workers |
| Long-line limit | The shortest line length at which 8, 9 or 11 on `line-1G` breaks its budget, found by scaling the rate measured at 1 GB, rounded down to a power of two KiB. If none breaks at 1 GB, the core sets no line limit. Lines past the limit get no per-line features (highlighting of that line, column display in UTF-16) | Per-line costs are the ones that freeze the UI thread; scaling from 1 GB gives the crossover without benching many line lengths |
| Huge grapheme cluster | If 9 on `cluster-10M` breaks its budget, record the cluster length where it crosses 1 ms and propose a cap on grapheme scanning as a follow-up change. No change here | A real freeze risk, but fixing it touches `grapheme` and needs its own tests |
| Where they go | `core.md` "Large files": both limits, the rule, the medians, memory ratios and the host (CPU model, cores, RAM, kernel, toolchain) | A later run on another host can compare; S06, S13 and S08 read the values from here |
| Broken budget elsewhere | Stop, report the operation, input, number and a proposed fix as a follow-up change; limits are still set from the numbers as they are | The spike measures; fixes are reviewed changes |

| Decision | Proposal | Why |
|---|---|---|
| Version bump | Patch, `0.1.5` → `0.1.6`, untagged | Tooling with no user-visible behaviour, before 1.0; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-core/benches/common/mod.rs`
- `crates/glyph-core/benches/large_file.rs`
- `crates/glyph-core/benches/large_file_memory.rs`
- `docs/plans/changes/006-large-file-benchmark.md` (this file)

Modified:

- `Cargo.toml`: `divan` in `[workspace.dependencies]`, version
  `0.1.6`; `Cargo.lock`.
- `crates/glyph-core/Cargo.toml`: `divan` dev-dependency, two
  `[[bench]]` entries.
- `Makefile`: `bench` target, listed in `help`.
- `docs/architecture/core.md`: "Large files" with numbers, budgets and
  limits.
- `docs/architecture/workspace.md`: `divan` row.
- `docs/architecture/testing.md`: "Performance" row: what exists now
  and which steps add the rest (parse S20, typing latency S35).
- `docs/architecture/risks.md`: "Huge files, long lines" row, with the
  huge-cluster case.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.6` section.

## Phase A — Harness and inputs

1. `divan` dependency, both `[[bench]]` entries, `make bench`, version
   `0.1.6`.
2. Generator with self-check; benches 1–3.
3. `make bench ARGS="--bench large_file -- --test"` (each bench once),
   `make lint`.

## Phase B — Edit, history, position and viewport benches

1. Benches 4–11 with the allocation profiler.
2. Memory bench.
3. `--test` run, then two full `make bench` runs; medians kept in the
   plan's Status.

## Phase C — Limits and docs

1. Compare against the budgets; set both limits by the rule; follow-up
   proposals for each broken budget.
2. `core.md`, `workspace.md`, `testing.md`, `risks.md`;
   `CHANGELOG.md`, plan status, roadmap row; relative links checked.
3. `df -h /`, `make ci`; clear the incremental cache.

## Tests

- No unit or property tests: the benches use only tested public API.
- The generator's self-check (see Inputs) runs at the start of both
  bench targets and fails the run on a bad input.
- `make bench ARGS="-- --test"` runs every timing bench once and fails
  on a panic or an error result inside a bench; the memory bench runs
  in full (it is a single pass).
- `make ci` passes (`df -h /` first).
- No diff mutation run: no module added to a pure crate's library;
  `cargo mutants --list --package glyph-core` (lists only, runs
  nothing) is checked for bench files; if any appear, `benches/**`
  goes to `exclude_globs` in `.cargo/mutants.toml`.

## Definition of done

- `make bench` runs every listed bench on every input; two runs'
  medians, memory ratios and host recorded in the Status section and
  in `core.md`.
- Whole-file and long-line limits written in `core.md` "Large files"
  with the rule and numbers behind them; every budget met, or each
  broken one reported with a follow-up proposal in the deferral table.
- `workspace.md`, `testing.md`, `risks.md` updated.
- Root `Cargo.toml` version `0.1.6`; `CHANGELOG.md` has
  `## [0.1.6] - <date> (untagged)` with an `Added` entry for the
  large-file benchmarks and `make bench`.
- `make ci` green; `cargo deny` passes, no new duplicate versions
  without a reason in `deny.toml`; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- 1 GB inputs: source bytes plus rope plus a clone are about 3 GB live;
  the host has 31 GB, 19 GB available. No bench copies the whole text
  (`to_string`); inputs are dropped before the next input is built.
- `divan` keeps outputs alive until a sample ends; a 1 GB open bench
  with several iterations per sample would hold several ropes.
  `sample_size = 1` for 1 GB.
- `divan` pulls `clap`, `regex-lite`, `condtype` and proc-macro crates
  (dev-only). A duplicate version against later dependencies shows in
  `cargo deny`; handled when it appears.
- `line_col_to_encoded` and `char_to_line_col` may walk a 1 GB line
  from its start for the column. Breaking the budget is the long-line
  limit's input; a faster conversion over `ropey`'s chunk metadata is
  a follow-up change.
- `History` merge composes the whole group per keystroke; bench 7
  shows whether that stays cheap at 200 keystrokes or the 1 000-cursor
  case needs a smaller representation.
- `clear_refs` needs a kernel with soft-dirty support (default on
  Arch); if writing it fails, the bench reports peak as unavailable
  instead of failing.
- If open of 1 GB takes many seconds or the rope is far over 1.5×, the
  "load fully" decision in `core.md` is in question: stop and ask
  rather than adding `mmap` here.
- 003–005 still wait for their mutation runs (`Last run: never`); the
  maintainer skipped mutation testing this session. This change adds
  no library code, so it does not add to that backlog.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Benches in `crates/glyph-core/benches/`, `divan` dev-dependency of `glyph-core`, `make bench` → `cargo bench -p glyph-core` | New crate `crates/glyph-bench` (bench targets only, no library, not pure) with `divan` and `glyph-core` as dev-dependencies; `make bench` → `cargo bench -p glyph-bench`; crate row in `workspace.md` | `glyph-core`'s dev-dependency `ropey/small_chunks` is active for its own benches, so they would time a rope with tiny chunks, not the one the binary runs. Building the benches from another package leaves `glyph-core`'s dev-dependencies out (checked with `cargo tree -e features`). Raised with the maintainer, who left the choice to the implementation |
| Grapheme stepping on `line-1G` and `cluster-10M` | On every input | Cheap, and shows the normal-text cost next to the pathological one |
| Inputs built once per input and shared | Benches grouped in one module per input; a one-slot cache builds an input on first use and drops the previous one | `divan` runs benches sorted by path, so a module per input keeps one input alive at a time |
| Bench 7 as one bench | `session_keystroke` (200th keystroke) and `session_undo` | Separate medians; the setup asserts the 200 keystrokes merged into one revision |
| History memory: resident growth after 10 000 revisions | Growth with history minus growth of the same edit loop without history, each measurement in its own process | The loop alone grows the rope (leaf splits) by a similar amount; one process per run keeps freed memory from hiding the next run's growth |
| `sample_size = 1` for 1 GB | `sample_size = 1` for open and full pass on every input; other benches pick their own sample size; `sample_count = 5` for the 1 GB inputs | Only the benches that build or walk the whole text are slow; tiny ops need several iterations per sample for timer precision |
| Lines of 0–120 bytes | 0–120 bytes plus at most one trailing multi-byte piece (up to 11 bytes) | The line ends after the piece that reaches the length |
| Self-check | Also checks that `cluster-10M` is one grapheme | Otherwise the cluster benches would measure ordinary text |
| `cargo mutants --list --package glyph-core` | `cargo mutants --list --workspace` | Covers `glyph-bench` too; no bench file is listed, so no `exclude_globs` entry |

## Status

Planned 2026-11-02. Implemented 2026-11-02, version 0.1.6 (untagged).
`make bench` runs every bench on every input (two full runs of about
80 s each, plus the memory target); `make ci` green, `cargo deny`
passes, no duplicate versions.

Results (full tables, host and rule in
[core.md](../../architecture/core.md#large-files), slower median of
two runs):

- Open: 593 MB/s at 100 MB, 447 MB/s at 1 GB (2.24 s); full pass
  51 GB/s and 22 GB/s. Whole-file limit: 1.95 ns per byte, 1 s at
  489 MiB, rounded down to **256 MiB**.
- Long lines: positions, grapheme steps and a 10 000-char slice on the
  1 GB line all stay under 2 µs; **no line limit** from the core.
- Budgets met: clone ≤ 17 ns; one insert ≤ 5.1 µs; 1 000 cursors
  ≤ 2.9 ms (budget 4 ms); history apply + undo ≤ 5.1 µs; 200th
  keystroke ≤ 1.5 µs, group undo ≤ 1.5 µs; positions ≤ 2.9 µs;
  viewport 200 lines ≤ 123 µs, long-line slice ≤ 1.0 µs. 10 000
  cursors (recorded): 4.6 ms at 1 MB, 43 ms at 1 GB.
- Memory: rope 1.15–1.19× input (budget 1.5×), open peak 2.15–2.20×
  (budget 2.5×), history 544 B per sealed one-char revision. "Load
  fully" holds; no `mmap`.
- **Broken budget:** grapheme stepping in the middle of the 10 MB
  cluster: next 91 ms, previous 32 ms (budget 1 ms). About 37 ns per
  char forward, so 1 ms at a cluster of about 27 000 chars. Follow-up
  below.

| Deferred | Why | Where it would go |
|---|---|---|
| Cap on grapheme scanning (e.g. treat a boundary as found after a fixed number of chars) for huge clusters | Breaks the 1 ms budget at about 27 000 chars in one cluster; touches `grapheme` and needs its own tests | Follow-up change, before S06 opens user files |
| 10 000 cursors at 1 GB take 43 ms | Recorded, no budget; one change set over a long rope | S17 (multiple selections), if it needs that many |
| Disk read and write speed | Not the core's cost; workers do I/O | S13 |
| Search on large files | No search yet | S19, adds a bench here |
| Parse and LSP sync cost on large files | No parser or client yet | S20, S22 |
| End-to-end typing latency | Needs window and render | K2, S35 |
| Implementing the limits and their config keys | Needs documents and config | S06 / S13, S08 |
