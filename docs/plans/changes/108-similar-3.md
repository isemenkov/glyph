# Change 108 Implementation Plan — `similar` 3

The dependency check of 2026-11-14 found `similar` 3.2.1 beside the
2.7.0 Glyph uses. The maintainer asked for a plan to move to it.
`similar` does the line and char diff of formatting results
(`diff::diff`, used by `format` and LSP formatting) and the word diff
of the git changed-words highlight (`diff::words`). 3.2.1 reports line
diffs about 4x faster (Myers) and word diffs about 2x faster, with
fewer allocations. 3.0 removed APIs Glyph calls, and 3.2 changed what
`Algorithm::Myers` returns.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#diff) (`diff::diff`),
[git.md](../../architecture/git.md) (changed words),
[workspace.md](../../architecture/workspace.md) (the `similar` row).
Lands after change [107](107-minor-dependency-updates.md); the two
touch different packages.

## Scope recap

In scope:

- `similar = "3.2.1"` in `[workspace.dependencies]`, features
  unchanged (`text`, no defaults).
- `crates/glyph-core/src/diff.rs`: `diff`, `char_edits` and `words` on
  the 3.x API. `old_slices()` / `new_slices()` are gone; their
  replacements (`iter_old_slices`, `old_slice`, `new_slice`,
  `old_lookup` / `new_lookup`) as the 3.2.1 docs give them.
- The `old_range_at` workaround for 2.7.0's wrong old index on an
  insert after an equal run: kept or removed by what 3.2.1 does
  (Decisions).
- A `glyph-bench` bench for `diff::words`, so its speed is measured
  and kept.
- Docs: the `similar` row in workspace.md, the Diff section of
  core.md, the changed-words line of git.md if the algorithm changes.

Out of scope: `diff::lines` (git signs), which uses `imara-diff` and
stays; settling on one diff crate would be its own change. Newer
`similar` features (`Histogram`, `TextMerge`, whitespace modes).
`insta`, which keeps pulling `similar` 2 (Decisions).

## Sources of truth

- `similar` CHANGELOG 3.0.0 – 3.2.1 and the 3.2.1 docs on docs.rs:
  - 3.0.0: `old_slices` / `new_slices` removed; `iter_changes` panics
    on out-of-bounds ranges instead of truncating; inputs may be
    owned; MSRV 1.85, edition 2024.
  - 3.1.0 / 3.1.1: `+ use<..>` captures on iterator APIs; `Compact`
    and `DiffOp` cursor positions fixed.
  - 3.2.0: `Algorithm::Myers` gains heuristics that change its output;
    `Algorithm::RawMyers` keeps the shortest edit script.
  - 3.2.1: line and word diff speedups; a `Histogram` stack overflow
    fix.
- `crates/glyph-core/src/diff.rs` and its tests (property tests
  `old_with_the_changes_is_new`, `small_edits_of_a_text_round_trip`;
  exact-run tests such as
  `inserts_deletes_and_replaces_at_start_middle_and_end`,
  `changed_words_are_runs_of_chars_on_each_side`).
- `crates/glyph-bench/benches/navigation.rs`
  (`diff_10000_lines_100_changed`, about 5 ms on 2.7.0 per core.md).
- `insta` 1.49.0's manifest: `similar = "2.1.0"` with `inline`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Algorithm | `Algorithm::Myers` (3.2 with heuristics) if every existing exact-run test still passes or its new runs are no larger than the old ones; otherwise `Algorithm::RawMyers`, named in Deviations with the case | Users get the small edits that keep cursors and marks in place; the heuristics are where the speedup is measured, but a larger edit for a formatter result would move cursors, which is the reason `diff::diff` exists |
| Exact-run tests that change | Updated only under the rule above, each change listed in Deviations with old and new runs | The tests pin today's output, not a requirement; the round-trip property tests stay the requirement |
| `old_range_at` workaround | A test on raw ops first: an insert after an equal run in line, char and word diffs. Correct old index on 3.2.1 → workaround and its doc sentence removed; still wrong → kept, the comment names 3.2.1 | The fix in 3.1.1 may cover it; the comment must say which version it is for |
| Duplicate `similar` | Accepted: `insta` 1.49.0 needs `similar` ^2.1, so 2.7.0 stays in dev builds of `glyph-ui` beside 3.2.1, a `cargo deny` duplicate warning (`multiple-versions = "warn"`) | Dev-only: compile time of the snapshot tests, nothing in the binary; the speedup is in the editor. An `insta` release on `similar` 3 drops it, seen by `make deps-check` |
| Word diff bench | `glyph-bench` `git_diff`: `words_1000_lines`, 1000 line pairs each with a few changed words, run before (on 2.7.0) and after | `diff::words` runs per changed line of every git hunk and has no bench; without one the gain is a claim |
| Version | Patch, untagged, next free at landing | Dependency bump; behaviour stays (same texts out), speed changes |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml` | `similar = "3.2.1"`, version |
| `Cargo.lock` | `similar` 3.2.1 beside 2.7.0, version |
| `crates/glyph-core/src/diff.rs` | 3.x API; workaround kept or removed; op-index test |
| `crates/glyph-bench/benches/git_diff.rs` | `words_1000_lines` |
| `docs/architecture/workspace.md` | `similar` row: version, duplicate through `insta` |
| `docs/architecture/core.md` | Diff section: version, workaround sentence, measured time |
| `docs/architecture/git.md` | Changed words: algorithm, only if `RawMyers` |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Entry, row, status |

## Phase A — Baseline on 2.7.0

1. Add `words_1000_lines` to `git_diff.rs`.
2. Run `make bench ARGS="--bench navigation -- diff_"` and `make bench
   ARGS="--bench git_diff -- words_"`; record the medians in Status.

## Phase B — Move to 3.2.1

1. Raise the requirement; the next build resolves 3.2.1 for
   `glyph-core` and keeps 2.7.0 for `insta`. Confirm with `cargo tree
   -i similar@3.2.1` and `cargo tree -i similar@2.7.0`.
2. Port `diff`, `char_edits`, `words` to the 3.x accessors.
3. Add the op-index test; decide the workaround.
4. `cargo nextest run -p glyph-core`; apply the algorithm rule to any
   exact-run failure.

## Phase C — Measure and record

1. The two benches again; compare with Phase A.
2. Docs, version, changelog, roadmap row, plan status; `make ci`;
   `make deps-check`.

## Tests

- New: the op-index test of Phase B.3 (raw `ops()` of a line, char and
  word diff with an insert after an equal run, old index asserted).
- Existing: the property tests must pass unchanged; exact-run tests
  pass or change only under the algorithm rule.
- `make ci` passes.

## Definition of done

- `glyph-core` builds on `similar` 3.2.1; `cargo tree -i similar`
  shows 2.7.0 only under `insta`.
- Property tests unchanged and passing; any exact-run change listed in
  Deviations.
- Before/after medians for `diff_10000_lines_100_changed` and
  `words_1000_lines` in Status.
- Version bumped one patch step, `CHANGELOG.md` entry (Changed: faster
  diff of formatting results and of changed words, with the measured
  factor), roadmap row landed, docs updated.

## Open risks to watch during implementation

- `iter_changes` panicking on out-of-bounds ranges: Glyph uses `ops()`,
  not `iter_changes`; if the port moves to it, the workaround's ranges
  must be in bounds.
- The deadline: `DIFF_DEADLINE` (500 ms) behaviour after the
  heuristics. A test past the deadline (if any) may give different
  runs; same rule as exact-run tests.
- The measured speedup is smaller than upstream's on Glyph's inputs:
  report it as measured; the move still drops a version with a known
  wrong-index bug if Phase B.3 shows it fixed. If it is slower, stop
  and ask.
- Resolving two `similar` versions: check the lockfile diff touches
  only `similar` and the workspace versions.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Features unchanged (`text`, no defaults) | `std` added: `features = ["std", "text"]` | 3.0 made `std` a feature; without it `similar` is `no_std`, its `Instant` is `()` so `deadline` does not take ours, and lookups fall back to `BTreeMap` |
| Op-index test on fixed inputs | Fixed inputs (four that 2.7.0 gets wrong, found by a scratch run of 600 000 random diffs on both versions: 26 131 wrong on 2.7.0, none on 3.2.1) plus a property test that every op of a line, char and word diff starts where the one before ends | 2.7.0's wrong indices were on deletes' new index as well as inserts' old index; a property test keeps both checked |
| `similar` row and Diff section only, git.md if `RawMyers` | The `words_1000_lines` measurement added under git.md's Diff measurements | The bench is in `git_diff`, where the other git diff numbers are |
| One baseline run per bench | Three runs of 500 samples per bench and version, medians averaged | The first runs of 100 samples varied by more than the change (`words_1000_lines` 3.7 ms then 4.1 ms on the same build) |

## Status

Landed 2026-11-14 as 0.5.21 (untagged).

`Algorithm::Myers` kept: every exact-run test passes unchanged on
3.2.1. The `old_range_at` workaround is removed: 3.2.1's ops are
contiguous (new tests `ops_start_where_the_op_before_ends`,
`ops_of_any_texts_are_contiguous`). `cargo tree -i similar@2.7.0`
shows it only under `insta`.

Medians (dev container, three runs of 500 samples each, averaged):

| Bench | 2.7.0 | 3.2.1 | Factor |
|---|---|---|---|
| `navigation` `diff_10000_lines_100_changed` | 4.92 ms | 3.40 ms | 1.45x |
| `git_diff` `words_1000_lines` | 3.61 ms | 3.47 ms | 1.04x (within noise) |

The word diff gains little on Glyph's input: lines of about 80 chars,
where the per-diff setup outweighs the tokenizer and hash speedups
upstream measured on larger texts.

| Deferred | Why | Where it would go |
|---|---|---|
| One diff crate for lines, chars and words (`imara-diff` or `similar` 3 `Histogram`) | Different decision: git hunk edges depend on `imara-diff`'s slider heuristic | Own change, if wanted |
| Dropping the dev duplicate of `similar` 2 | Needs an `insta` release on `similar` 3 | `make deps-check`, then an `insta` bump |
