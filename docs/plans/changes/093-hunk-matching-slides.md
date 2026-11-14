# Change 093 Implementation Plan — Hunk matching across slid changes

`make ci` fails on
`git_stage::staging_every_hunk_stages_the_text_and_unstaging_every_hunk_gives_head`
(master too): proptest found `head = "b\na\na\nc\n"`, `text =
"a\nc\nc\n"`, the second hunk staged. Unstaging every hunk then leaves
an extra `c` in the index. The cause is in change
[066](066-stage-hunks.md)'s matching: the diff `HEAD` → text puts the
added `c` before `HEAD`'s `c` (hunk base `3..3`), the diff `HEAD` →
index puts it after (staged base `4..4`). Both are right, since an
insertion or deletion next to equal lines can sit anywhere along them,
but `unstage_text` only matches ranges that touch, so the staged line
is not unstaged. `stage_text` has the same gap for unstaged changes
(index → text) against the hunks.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#staging).

## Scope recap

In scope:

- `stage_text` and `unstage_text` in `glyph-editor/src/git_diff.rs`
  match a staged (unstaged) change to a hunk by its range widened to
  every position it can slide to: up while the line before it equals
  its last line on each non-empty side and the line before is the same
  in both texts, down the same way with the line after and the first
  line. The spliced ranges stay the ones the diff gave, so the written
  text does not change for changes that already matched.
- The proptest regression file proptest wrote
  (`crates/glyph-editor/proptest-regressions/git_stage.txt`) is kept,
  so the case runs first every time.
- A plain test for the found case, for stage and unstage.

Out of scope: the line diff itself (it slides hunks as `git diff`
does, by design: [git.md](../../architecture/git.md#changed-lines)),
hunk commands other than stage and unstage, the gutter.

## Sources of truth

- The failing case above and the proptest in
  `crates/glyph-editor/tests/git_stage.rs`.
- git's xdiff "compaction" (`xdl_change_compact`): a group of added or
  removed lines can slide while the line leaving the group equals the
  one entering it; the same rule decides the widened range here.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where to fix | The matching in `stage_text` / `unstage_text` | The diffs are right and match git; only the pairing of two diffs over different texts is ambiguous |
| Widen which side | The staged / unstaged change, in the coordinates it is compared in | If the hunk could slide to meet it, the change can slide to meet the hunk along the same equal lines; one side is enough and needs no text `unstage_text` lacks |
| Splice ranges | Unchanged | Only which changes belong to the hunks moves; the text built for them stays as before |
| Over-matching | Accepted: a widened change may meet a neighbouring hunk across equal lines | Then which hunk owns it is ambiguous anyway; staging or unstaging it with either is what the user asked |
| Regression file | Checked in | Proptest's advice; the case keeps running first |
| Version | Patch, `0.5.7`, untagged | Fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/git_diff.rs` | Slide range of a change; used by `stage_text`, `unstage_text` |
| `crates/glyph-editor/tests/git_stage.rs` | The found case, stage and unstage |
| `crates/glyph-editor/proptest-regressions/git_stage.txt` | Created by proptest; kept |
| `Cargo.toml`, `Cargo.lock` | `0.5.7` |
| `docs/architecture/git.md` | Staging: matching across slides |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, `0.5.7` section, status |

## Phase A — Matching

1. The slide range function and its use in both functions; the plain
   test; the proptest passes, including longer runs (`PROPTEST_CASES`
   raised once locally).
2. Docs, changelog, version, roadmap, status; `make ci`.

## Tests

- New: the found case stages and unstages back to the text and `HEAD`.
- Existing: every `git_stage` test (hunk choice, counts, messages)
  unchanged; the proptest.
- `make ci`.

## Definition of done

- `make ci` passes.
- Version `0.5.7`, `CHANGELOG.md` `## [0.5.7] - <date> (untagged)`
  under **Fixed**: "**Experimental:** unstaging (and staging) every
  hunk could leave a line behind when the change sat next to equal
  lines."
- `git.md`, roadmap row and plan status filled.

## Open risks to watch during implementation

- A replacement (both sides non-empty) slides only when its own first
  and last lines repeat; the rule above covers it, the test should too.
- A long run of equal lines makes the widening walk it once per change;
  linear, but noted if a bench shows it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-14.

| Deferred | Why | Where it would go |
|---|---|---|
