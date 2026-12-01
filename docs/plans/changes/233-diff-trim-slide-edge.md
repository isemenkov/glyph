# Change 233 Implementation Plan — Line hunks that slide past the trimmed edge

`diff::lines` is documented to give hunks as `git diff` does, but its
trimming of equal ends (`SLIDE_CONTEXT`, 128 lines) breaks that when a
hunk slides through a run of equal lines longer than the kept context.
Found in [change 227](227-missed-mutants-2026-11-30-core.md): 150
unique lines, one changed line, 10 unique lines, then 300 lines `a`
with one deleted, then 150 unique lines. The whole diff (and
`git diff`) puts the deletion at base line 460, the trimmed diff at
289, where the middle ends. Both are valid diffs, but the git signs mark
a different line than `git diff`. This change makes the trimmed result
equal the whole diff.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md) (`diff::lines`).

## Scope recap

- In scope: `diff::lines` gives the same hunks as the untrimmed diff of
  the whole texts, for every input.
- Out of scope: the char diff (`diff::diff`), word diff, and the speed
  of inputs with no hunk near a trimmed edge, which keep their path.

## Sources of truth

- imara-diff 0.2's `postprocess_with_heuristic`: how far a group slides
  and how many lines around a split point the indent heuristic reads
  (the reason `SLIDE_CONTEXT` is 128).
- git's `xdl_change_compact`, which imara-diff follows.
- The case above, kept as a test.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A fix of documented behaviour, not an experiment | `lines` is documented to match `git diff`; no new setting or command. |
| Detection | After the trimmed diff, a side counts as touched when a hunk on it lies within the heuristic's reach (slide limit plus scored lines, read from imara-diff 0.2) of that side's trimmed edge | Only then can lines past the edge change where the hunk lands; elsewhere the trimmed result is already the whole one. |
| Recovery | Diff again with that side untrimmed (both sides if both are touched) | Exact by construction, and simple. Growing the context step by step could still stop inside a run, and costs a diff per step. |
| Cost | Accepted: one more diff, only in the touched case | Myers over texts that are mostly equal is near linear; the common case (no hunk near an edge) stays one trimmed diff. A bench case in `glyph-bench` `navigation` shows it. |
| Version | Next patch, untagged | A fix; tagged only on request. |

## Files created / modified

- `crates/glyph-core/src/diff.rs`: the check and the second diff; tests.
- `crates/glyph-bench`: a case with a hunk sliding through a long run.
- `.cargo/mutants.toml`: the `lines` `:103` exclusion from change 227
  is removed (the mutant becomes observable).
- `docs/architecture/core.md`: the known gap removed, the rule stated.
- `Cargo.toml`, `Cargo.lock`: next patch. `CHANGELOG.md`: Fixed.
- `docs/roadmap.md`: row 233.

## Phase A — Tests first

The case above (deletion and insertion, the run after the change and
before it) and a property test: texts of 300+ lines with runs of 100 to
400 equal lines next to the edits, trimmed hunks equal the whole diff.
Both fail now.

## Phase B — The fix

Read the heuristic's reach from imara-diff, the edge check, the second
diff. The tests of phase A and change 227 pass; the `:103` mutant
fails a test.

## Phase C — Bench, docs, version

The bench case before and after; `core.md`; version and changelog.

## Tests

- Phase A tests, and the existing `lines` tests
  (`line_hunks_match_git_diff`, the trimming property of change 227).
- `docker compose run --rm dev cargo nextest run -p glyph-core`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- Trimmed hunks equal the whole diff in the phase A tests.
- The `:103` exclusion removed and the mutant killed.
- Next patch in `Cargo.toml`; a `## [x.y.z] - YYYY-MM-DD (untagged)`
  section in `CHANGELOG.md` with a Fixed line.
- Roadmap row, `core.md` and this plan's status filled; `CI` green.

## Open risks to watch during implementation

- If the heuristic's reach is not a fixed bound in imara-diff 0.2, the
  check falls back to "a hunk touches the edge line", plus a property
  test showing it is enough; otherwise a deviation.
- The property test's texts must stay small enough for `CI`'s 10 s
  limit on pure-crate tests.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Recovery: diff the touched side again untrimmed | Diff it again with four times that side's context, repeated until no hunk lands within the reach; untrimmed once the context covers the equal lines | Measured on the bench case, untrimming took 1 MiB from 0.19 ms to 5 to 10 ms and 256 MiB from 72 ms to 3.5 s, and the check also fires for a hunk that slid only 6 lines (a short run near the change). The maintainer chose the best option for users. The check reruns after each diff, so a run longer than the context only grows it again; the steps cost at most 4/3 of the last diff. Now 0.37 ms and 72 ms. |
| Reach read from imara-diff as the slide limit plus scored lines | `SLIDE_REACH` = 122: `MAX_SLIDING` 100, `MAX_BLANKS` 20, the line at the split and the one read that tells 20 blanks from the text's end; the check is on the first and last hunk | Sliding itself is unbounded (`slide_down` goes as far as the lines allow), so the bound is on where the heuristic puts a hunk relative to that slide's end, not on the slide. A group aligned with a removal lands as over the whole texts (no other-side lines past the edge). With the reach set to 1 the property test fails; 3000 cases pass at 122. |
| Trimming inline in `lines` | `equal_ends` counts the equal lines at both ends, `middle_hunks` diffs between two edges | The loop needs the counts before the context is taken off. |
| `:103` mutant killed through `lines` | Killed by the unit test `equal_ends_count_whole_equal_lines` | Through `lines` it stays equivalent: one line less context never changes the result now that a hunk near the edge is diffed again. |
| Bench case in `glyph-bench` `navigation` | `git_diff` (`slide_past_edge_1mib`, `slide_past_edge_256mib`) | The `diff::lines` benches live in `git_diff`; `navigation` benches `diff::diff`. |

## Status

Implemented in 0.12.17 (untagged). Phase A tests failed before the fix
(deletion placed at 289, `git diff` at 460) and pass after; the `:103`
exclusion is removed and its mutant fails `equal_ends_count_whole_equal_lines`.
`glyph-core` tests pass and `make lint` is clean; the full check is
left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
