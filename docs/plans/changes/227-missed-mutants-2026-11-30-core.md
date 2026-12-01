# Change 227 Implementation Plan — Missed mutants of the 2026-11-30 run: glyph-core

The full mutation run of 2026-11-30 (`Mutants` workflow run 46418282178,
commit `9c41789`, Hetzner, about 12 h) tested 16 644 mutants: 14 513
caught, 1 822 unviable, 0 timed out, 309 missed. This change handles the
33 that `glyph-core` missed. Like [change 085](085-missed-mutants-2026-11-08.md),
each one is killed by a test, made impossible by removing redundant code,
or excluded with its reason. Changes 228–231 handle the other crates.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed | Functions |
|---|---|---|
| `diff.rs` | 17 | `lines` 3, `common` 9, `TextLines::estimate_tokens` 2, `join` 3 |
| `grapheme.rs` | 12 | `is_cap_point` 3, `grid_points` 5, `next_boundary_after` 1, `prev_boundary_before` 1, `uax_next_before` 2 |
| `line_table.rs` | 4 | `LineSpan::is_empty` 3, `Walk::extend` 1 |

- In scope: the 33 mutants. Each gets one of these actions:
  **T** (a test that fails with the mutant), **R** (simplify the
  redundant code so the mutant no longer exists) or **E** (exclude the
  equivalent mutant in `.cargo/mutants.toml`, with a reason).
- Out of scope: other crates (changes 228–231), unviable mutants, and
  the run's 20 processes killed by the memory limit. All 10 logged
  kills are mutants that make loops run forever, so tests did catch
  them, and none is in `glyph-core`.

## Sources of truth

- The run's `mutants.out` artifact: `missed.txt`, `outcomes.json`, and
  each mutant's patch under `diff/`.
- The code at `9c41789`. Since then change 225 has edited `grapheme.rs`,
  so its mutants are found by function name, not by line number.
- cargo-mutants: `exclude_re` matches the mutant's name as `--list`
  prints it.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T**. **R** or **E** only with the reason written next to it | Same rule as change 085: a missed mutant usually marks behaviour no test checks. |
| `lines` trimming (`SLIDE_CONTEXT` = 128) | One property test: on texts of 300+ lines made of several rope chunks, with edits more than 128 lines from both ends, `lines()` gives the same hunks as the untrimmed Myers diff of the whole texts | Trimming exists only for speed, so an untrimmed diff is the reference. The existing tests use texts too short to trim anything. |
| `common` mutants that only shorten the shared run | **E** | A shorter shared prefix or suffix only makes the diffed middle larger. The hunks stay the same and only speed changes. |
| `SCAN_CAP` (4096) tests | Literal byte counts, a cluster of combining marks crossing one to three grid points, with chars of 1–4 bytes ending at a grid point, read forward and backward | Same rule as the limits in change 085. Current tests never build a cluster longer than 4096 bytes. |
| Version | Next patch, untagged | Tests, exclusions and simplifications that change no behaviour; nothing user-visible. Tagged only on request. |

## Classification

| Mutant | Action | Test or reason |
|---|---|---|
| `diff.rs:100` `lines` `-` → `+` (`rest`) | T | Prefix and suffix overlap: 300 lines of `a\n` against 301. The property test covers it. |
| `diff.rs:103` `lines` `+` → `*` (`tail_of`) | T | Property test: the tail is one line off |
| `diff.rs:111` `lines` `-` → `+` (`inner`) | T | Property test: a tail over 0 indexes past the end |
| `diff.rs:145` `common` → 0 | E | No trimming: the same hunks, only slower |
| `diff.rs:168` `common` `!=` → `==` | E | It returns at the first equal chunk, so the run is shorter |
| `diff.rs:177` `common` `+=` → `*=` | E | `same` stays 0, so the run is shorter |
| `diff.rs:166` `common` `-` → `/` (2) | T, else E | The suffix is compared through chunks of different lengths. If no input makes the run longer, then E. |
| `diff.rs:172`, `:174` `common` `==` → `!=` (2) | T | The first different byte is a line break, after more than 128 shared lines, forward and backward: the mutant counts unequal bytes as shared |
| `diff.rs:181` `common` `-` → `/` (2) | T | The backward scan crosses chunks of unequal length |
| `diff.rs:218` `estimate_tokens` → 0 / 1 (2) | E | It is only a capacity hint for the interner |
| `diff.rs:282` `join` guard → true, `==` → `!=` (2) | T | `words("a b c", "x b y")` gives two removed runs and two inserted runs, not one |
| `diff.rs:282` `join` guard → false | T, else E | Two ops next to each other (a delete then a replace) join into one run. E if Myers never emits two such ops. |
| `grapheme.rs` `is_cap_point` `<` → `==` / `<=`, `\|\|` → `&&` (3) | T | A cluster starting at byte 0 and longer than 4096 bytes breaks at 4096; a text ending exactly at a grid point |
| `grapheme.rs` `grid_points` (5) | T | Clusters crossing two and three grid points, read forward and backward; a 3-byte and a 4-byte char ending at a grid point |
| `grapheme.rs` `next_boundary_after` `+` → `*`, `prev_boundary_before` `+` → `*` | T | A cluster crossing a grid point, starting after byte 0 |
| `grapheme.rs` `uax_next_before` guard → false, `\|\|` → `&&` | T | A cluster crossing a rope chunk edge near a grid point |
| `line_table.rs:27` `LineSpan::is_empty` (3) | T | An empty line and a non-empty line. Its only callers are in `glyph-editor` and `glyph-ui`, which this crate's mutation tests do not run. |
| `line_table.rs:184` `Walk::extend` delete `!` | T, else E | A line in one piece comes back borrowed (`Cow::Borrowed`). E if borrowing cannot be observed through the public API. |

## Files created / modified

- Tests: `crates/glyph-core/src/diff.rs` and `line_table.rs` test
  modules, `crates/glyph-core/tests/grapheme.rs`.
- `.cargo/mutants.toml`: **E** entries, each with its reason.
- `Cargo.toml`, `Cargo.lock`: next patch. `CHANGELOG.md`: its section.
- `docs/roadmap.md`: row 227.

## Phase A — diff.rs

The trimming property test, the `common` cases and the `join` case.
Check each **T** test with the mutant's patch from `mutants.out/diff/`
applied, then revert it.

## Phase B — grapheme.rs, line_table.rs

Long-cluster tests and the `LineSpan` tests, checked the same way.

## Phase C — Exclusions, version

The exclusions; `cargo mutants --list -p glyph-core` shows none of the
excluded mutants and still shows the mutants around them. Then the
version and the changelog.

## Tests

- Every **T** test fails with its mutant applied and passes without it.
- `docker compose run --rm dev cargo nextest run -p glyph-core`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- All 33 mutants have their action done or a `Deviations` row.
- Next patch in `Cargo.toml`; a `## [x.y.z] - YYYY-MM-DD (untagged)`
  section in `CHANGELOG.md` with a Changed line.
- Roadmap row and this plan's status filled; `CI` green.

## Open risks to watch during implementation

- The trimming property test builds 300+ line texts; keep its case
  count low so it stays under `CI`'s 10 s limit for pure-crate tests
  (change 221).
- The `grapheme.rs` line numbers in `missed.txt` are from before change
  225. Each patch is applied to the `9c41789` version, or found by
  function name.
- Some **T** verdicts may turn out to be equivalent; each change of
  verdict goes in `Deviations`.
- Applying patches by hand can leave a mutant in the tree. Check that
  `git diff` touches no `src` lines besides the planned **R** edits.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only when the maintainer asks | `Mutants` scope `diff`, on request |
