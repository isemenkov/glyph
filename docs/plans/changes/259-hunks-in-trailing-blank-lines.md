# Change 259 Implementation Plan — Hunks in blank lines at the end of a text

Git signs sit on the wrong line when the blank lines at the end of a
file change: after 50 lines and one blank, adding a second blank marks
line 51, where `git diff` marks line 52. Everything that uses the hunks
(signs, going to, reverting and staging hunks) works with that position.

Found in change [256](256-missed-mutants-2026-12-10.md), which deferred
it. Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds
on [core.md](../../architecture/core.md), changes
[060](060-diff-hunks.md) and [233](233-diff-trim-slide-edge.md).

## Scope recap

A hunk that can slide is placed by git's indent heuristic, which scores
each position by the lines around it. `imara-diff` 0.2.0 (the latest
version; its `master` is the same) scores three cases unlike git:

| Case | git | `imara-diff` 0.2.0 |
|---|---|---|
| Only blank lines between the split and the end of the text | Counts them | Takes the split's line number modulo 256 as the count |
| Nothing but blank lines after a line indented less than the one before | End of a block (23) | Start of a block (24) |
| Exactly 20 blank lines, then the start or end of the text | Stops at 20, indent 0 | Goes on, finds no indent |

The first case makes the score depend on how many equal lines `lines`
left out above, so its result also differs from the diff of the whole
texts, against its doc comment.

Measured with a throwaway prototype of git's scoring, hunks compared
with those of `git diff --no-index -U0` (git 2.47.3), texts whose hunks
differ:

| Texts | Pairs | Today | Git's scoring |
|---|---|---|---|
| Up to 400 lines, then 0 to 5 blank ones changed to 0 to 5 | 20 000 | 11 054 | 0 |
| Repeated runs with blank lines, with and without lines after | 20 000 | 2 130 | 1 484 |
| Up to 60 random short lines, one or two edits | 20 000 | 227 | 140 |
| Files changed in this repository's last 500 commits | 6 201 | 80 | 80 |

So the fault is frequent in texts that end in blank lines, and did not
show in this repository's history. No pair that was right got wrong. With git's scoring, the trimmed diff equals the
whole one for every pair, even without growing the context above; today
it differs for 93.

Out of scope: the pairs that still differ. The ones looked at have
other lines marked as changed, not another position, so the Myers step
differs, not the scoring.

## Sources of truth

- git's `xdiff/xdiffi.c`: `get_indent`, `measure_split`,
  `score_add_split`, `score_cmp`, `xdl_change_compact`.
- `imara-diff` 0.2.0: `slider_heuristic.rs`, `postprocess.rs`.
- `crates/glyph-core/src/diff.rs`: `lines`, `middle_hunks`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A fix, not an experiment | `core.md` promises `git diff`'s hunks |
| Fix | Our own scoring in `glyph-core`, passed to `Diff::postprocess_with`, which takes any function | Right in all three cases, no fork; diff and sliding stay `imara-diff`'s |
| Alternative: correct `imara-diff` upstream and wait | Not taken alone | No release since 2025-06-14. Reporting it is worthwhile, but only on the maintainer's word |
| Alternative: a patched copy of `imara-diff` | Not taken | A git dependency or a vendored crate to maintain for one function |
| Alternative: correct only the result, for hunks in trailing blanks | Not taken | Leaves the other two cases, and the dependence on the trimmed lines |
| Origin of the code | Written from the rules, with git's weights as named constants; no code copied | git's `xdiff` is LGPL, Glyph is MIT |
| Where | A private module `diff/slide.rs` | `diff.rs` has over 1 000 lines with its tests |
| Growing the context above | Removed (`top`, `above`) | A hunk slid down as far as it goes starts at or after the first changed line. The heuristic moves it up at most 100 lines and reads 20 more, within the 128 kept. It was needed only because of the fault |
| `SLIDE_REACH` | 121 instead of 122, checked at the boundary | `imara-diff` reads one line more than git to tell 20 blank lines from the end |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-core/src/diff/slide.rs` (new), `src/diff.rs`.
- `.cargo/mutants.toml`: the entries for `lines`, one of which names a
  line.
- `docs/architecture/core.md`, `git.md`, `code-map.md`, `workspace.md`
  (what `imara-diff` is used for); `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Failing tests

- `lines` on fixed pairs with the hunks `git diff` gives, stated
  literally: 1 → 2, 2 → 1, 3 → 5 and 8 → 9 blank lines after 50 and after
  300 others, 15 → 150 after 364, and one pair each for the second and
  third case of the table.

## Phase B — The scoring

`slide.rs` with a unit test per rule and weight. `middle_hunks` uses it,
and so does `untrimmed` in the tests.

## Phase C — Without growing above

`top` and `above` go; the doc comments of `lines`, `SLIDE_CONTEXT` and
`SLIDE_REACH` say why one side is enough. The property tests gain texts
that end in blank lines.

## Tests

- Phase A fails before phase B and passes after.
- The comparison of the prototype again, by hand, with the final code:
  no pair of the first row may differ from git, no pair that is right
  today may become wrong, and `lines` must equal the whole diff for all.
- The tests of change 256 for `lines` stay; they compare with the whole
  diff. Its mutants of `top` go with the code.
- The diff benchmarks of `git.md` before and after.
- `cargo nextest run -p glyph-core -p glyph-editor` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- The fixed pairs give `git diff`'s hunks.
- No diff benchmark is slower beyond its noise.
- `CHANGELOG.md` has a Fixed entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- git slides the removed lines first, `imara-diff` the added ones. No
  difference was traced to that; if one is, it is recorded here and not
  fixed in this change.
- A test in `glyph-editor` or `glyph-ui` may expect today's position of
  a sign in trailing blank lines.
- The hunks of one document come from three diffs (`HEAD`, index, text).
  All use `lines`, so they stay consistent with each other.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A fixed pair for the second case (23, not 24) | A unit test of the score | No pair shows it: in 1.5 million random ones the difference of 1 never changed a hunk |
| Three cases scored unlike git | Four: a form feed is text for git, blank for `imara-diff` | Found in the comparison: 20 000 pairs of one inserted run with form feeds and vertical tabs all match git with it as text |
| No pair that is right today becomes wrong | Two of 66 173 do, both random short lines with form feeds | They were right by luck: the old form feed error made up for another choice of `imara-diff`'s Myers among equal lines. Of 20 000 such pairs without form feeds none gets worse |
| Slide order: recorded if traced, not fixed | Traced, not fixed | With `imara-diff` patched to slide the removed lines first, as git does, the pairs that differ go from 54 to 35 (repeated runs), 201 to 189 (random) and 71 to 70 (history) |
| `SLIDE_REACH` checked at the boundary | A test of its own, `a_hunk_moved_up_all_the_way_for_lack_of_one_blank_line_is_diffed_again` | With 120 it fails; no other test did |

## Status

Done 2026-12-11 in 0.13.19 (untagged). `CI` runs after the push.

Hunks compared again with the final code, against `git diff -U3` (git
2.56.1; `-U0` drops equal lines at the end first and differs from `-U3`
in 104 of the pairs). New random pairs, so the counts of today's code
are not those of the scope recap:

| Texts | Pairs | Before | After |
|---|---|---|---|
| Ending in 0 to 5 blank lines, changed to 0 to 5 | 20 000 | 13 320 | 0 |
| Repeated runs with blank lines | 20 000 | 1 278 | 54 |
| Random short lines, one or two edits | 20 000 | 447 | 201 |
| Files changed in the last 500 commits | 6 173 | 71 | 71 |

- `lines` equals the whole diff for all of them; before, 104 differed.
- With the old scoring `hunks_in_blank_lines_at_the_end_match_git_diff`,
  `blank_lines_added_at_the_end_land_as_in_the_whole_diff` and
  `hunks_sliding_through_long_runs_equal_the_whole_diff` fail.
- Diff benchmarks, two runs each on a loaded machine, medians before →
  after: many changes 14.9 → 13.6 ms (1 MiB), 4.44 and 4.83 → 4.74 and
  4.88 s (256 MiB); one change 0.47 and 0.43 → 0.43 and 0.44 ms; past
  the edge 0.90 and 0.75 → 0.75 and 0.73 ms. No difference beyond the
  noise.
- All 2 018 tests of `glyph-core` and `glyph-editor` pass; `make lint`
  is clean. No test expected the old position of a sign.

| Deferred | Why | Where it would go |
|---|---|---|
| Hunks that still differ from git's (71 of 6 173 files in the history) | Two other causes: `imara-diff`'s Myers choosing other lines, nearly all of them, and its slide order | Its own change |
| Reporting the fault to `imara-diff` | Public, needs the maintainer's word | An issue upstream |
