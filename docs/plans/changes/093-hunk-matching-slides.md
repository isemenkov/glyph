# Change 093 Implementation Plan — Hunk matching across differently aligned edits

`make ci` fails on
`git_stage::staging_every_hunk_stages_the_text_and_unstaging_every_hunk_gives_head`
(master too): proptest found `head = "b\na\na\nc\n"`, `text =
"a\nc\nc\n"`, the second hunk staged. Unstaging every hunk then leaves
an extra `c` in the index. The cause is in change
[066](066-stage-hunks.md)'s matching: the diff `HEAD` → text puts the
added `c` before `HEAD`'s `c` (hunk base `3..3`), the diff `HEAD` →
index puts it after (staged base `4..4`). Both are right, but
`unstage_text` only matches ranges that touch, so the staged line is
not unstaged. `stage_text` has the same gap for unstaged changes
(index → text) against the hunks.

A first draft of this plan widened each change along the equal lines
it can slide over. That fixed the found case but not the general one:
every file of up to 5 lines of `a`/`b`/`c` still gave failures where
the two diffs pair repeated lines differently, with no slide between
them (`head = "a\na\nb\na\nc\n"`, `text = "b\na\nb\nb\na\n"`, third
hunk staged: index → text changes index line 1, the hunk doing the
same edit sits at `HEAD` line 0), and `PROPTEST_CASES=20000` found a
new case on every run. No rule comparing two diffs' ranges closes it,
so this revision matches through all three diffs instead.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#staging).

## Scope recap

In scope:

- `stage_text` and `unstage_text` in `glyph-editor/src/git_diff.rs`
  group changes into **blocks**. An anchor is a line of the text the
  hunks are compared in (the document for staging, `HEAD` for
  unstaging) that all three diffs (`HEAD` → text, index → text,
  `HEAD` → index) leave unchanged and map to the same lines. A block is
  the run of lines between two anchors. Staging (unstaging) a hunk
  splices every unstaged (staged) change in its block. Between anchors
  the three texts correspond, so a block holds one edit however each
  diff aligned it.
- The proptest regression file proptest wrote
  (`crates/glyph-editor/proptest-regressions/git_stage.txt`) is kept,
  so the case runs first every time.
- A plain test with the found cases.

Open for approval (see Decisions): `Changes::compute`'s stage state per
hunk (staged, unstaged, partly) and `reverts` for
`exp_git_diff_revert_hunk` use the same touch matching and have the
same gap. A hunk can show as staged while its block has unstaged lines,
and revert then takes `HEAD`'s lines instead of the index's.

Out of scope: the line diff itself (it slides hunks as `git diff`
does, by design: [git.md](../../architecture/git.md#changed-lines)),
the gutter drawing.

## Sources of truth

- The failing cases above and the proptest in
  `crates/glyph-editor/tests/git_stage.rs`.
- An exhaustive local check (every `HEAD` and text of up to 4 lines of
  `a`/`b`/`c`, every choice of up to 3 hunks): stage every hunk gives
  the text, unstage every hunk gives `HEAD`. Run once with the
  prototype, not checked in (≈35 s).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where to fix | The matching in `stage_text` / `unstage_text` | The diffs are right and match git; only pairing diffs over different texts is ambiguous |
| How to match | Blocks between anchors that all three diffs map alike | Range touching (066) and sliding (first draft) both miss edits the diffs align at different repeated lines; anchors agreed by all three diffs guarantee each block's segments of `HEAD`, index and text correspond, so staging (unstaging) every hunk gives the text (`HEAD`) |
| Cost | One linear walk of the compared text's lines per command | The diffs that built `Changes` are already linear or worse; the walk runs once per stage or unstage, not per keystroke |
| Over-matching | Accepted: hunks with no anchor between them share a block and stage together | Which hunk owns the edits there is ambiguous; staging both is what keeps the index consistent |
| A change in a block with no hunk | Left alone | A staged edit the text has reverted shows no hunk to choose; as before |
| Stage state and revert | Recommended: the same blocks for `Changes::compute`'s stage state and `reverts`, in this change | One matching rule everywhere, so what the gutter shows is what stage, unstage and revert do; the alternative is a follow-up change |
| Splice ranges | The changes' own ranges | Between anchors the texts equal each other outside the changes, so splicing each change is the block's text |
| Regression file | Checked in | Proptest's advice; the case keeps running first |
| Version | Patch, `0.5.7`, untagged | Fix |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/git_diff.rs` | `LineMap`, `block_changes`; used by `stage_text`, `unstage_text` (and, if approved, `Changes::compute`, `reverts`) |
| `crates/glyph-editor/tests/git_stage.rs` | The found cases, stage and unstage |
| `crates/glyph-editor/tests/git_hunks.rs` | If approved: a revert case with differently aligned diffs |
| `crates/glyph-editor/proptest-regressions/git_stage.txt` | Created by proptest; kept |
| `Cargo.toml`, `Cargo.lock` | `0.5.7` |
| `docs/architecture/git.md` | Staging: matching by blocks |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, `0.5.7` section, status |

## Phase A — Matching

1. `LineMap` and `block_changes`, used by `stage_text` and
   `unstage_text`; the plain test; the exhaustive check once locally;
   the proptest at `PROPTEST_CASES=50000`, three runs.
2. If approved: stage state and `reverts` on the same blocks; a test.
3. Docs, changelog, version, roadmap, status; `make ci`.

## Tests

- New: the found cases (both proptest seeds and the exhaustive
  check's example) stage back to the text and unstage back to `HEAD`.
- Existing: every `git_stage` and `git_hunks` test (hunk choice,
  counts, messages, stage state) unchanged; the proptest.
- `make ci`.

## Definition of done

- `make ci` passes.
- Version `0.5.7`, `CHANGELOG.md` `## [0.5.7] - <date> (untagged)`
  under **Fixed**: "**Experimental:** staging or unstaging hunks could
  leave lines behind, or take a neighbour's, when the file repeats
  lines near the change."
- `git.md`, roadmap row and plan status filled.

## Open risks to watch during implementation

- Blocks are only as fine as the anchors: a file of mostly repeated
  lines around a partly staged region can make one block of several
  hunks. Correct, but staging one stages its neighbours.
- `Changes` keeps `staged` and `unstaged` from the last diff while
  `hunks` move with edits; after an edit the walk mixes moved and
  unmoved ranges, as the touch matching did. Same window as before
  (until the next diff, 100 ms).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Stage state and revert "if approved" | Done in this change | Approved; `Blocks::members` serves all four uses |
| `block_changes` | `Blocks` with `of_text`, `of_head`, `members` | One cut of the lines serves both stage state lookups in `Changes::compute` and the commands |
| Range helpers kept | `touches` and `any_touches` removed | Nothing uses them any more |

## Status

Landed 2026-11-14 as `0.5.7` (untagged). Exhaustive check (every
`HEAD` and text of up to 4 lines of `a`/`b`/`c`) clean; the proptest at
`PROPTEST_CASES=50000` passed three runs; `make ci` passed. The first
`make ci` run failed once on
`format::tests::a_hung_formatter_and_its_child_are_killed`, which
passed alone five times and on the rerun: flaky, unrelated.

| Deferred | Why | Where it would go |
|---|---|---|
| Flaky `a_hung_formatter_and_its_child_are_killed` | It reads `/proc` right after the kill, before the child may have exited under load; not this change's code | A follow-up change: wait for the child's exit with a deadline |
