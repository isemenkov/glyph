# Change 060 Implementation Plan — Line diff and hunk model (S37)

Turn the `HEAD` and index texts that change [056](056-git-backend.md)
keeps on each document into hunks against the current text: which
lines were added, changed or deleted, and for each whether the change
is staged, unstaged or partly staged. Computed on a worker over rope
clones, after the base arrives and after edits, and carried through
edits until the next result so nothing jumps while typing. Part of the
experiment `git_diff` (change [055](055-phase-5-git.md)). Nothing is
drawn yet: S38 draws signs, S39 adds commands.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [056](056-git-backend.md),
[core.md](../../architecture/core.md),
[concurrency.md](../../architecture/concurrency.md).

## Scope recap

In scope:

- **Line diff** in `glyph-core::diff` (pure, next to the formatting
  diff of change 051): `lines(base: &Rope, current: &Rope) ->
  Vec<LineHunk>`, `LineHunk { base: Range<usize>, current:
  Range<usize> }` in lines, from `imara-diff` 0.2: lines interned
  (`InternedInput`, compared with their line breaks, so a changed
  ending is a change), `Diff::compute(Algorithm::Myers, …)`, then
  `postprocess_lines` (git's slider rules with the indent heuristic,
  on by default in git since 2.14), then `hunks()`. Imara's Myers
  bounds pathological inputs with its own heuristics, so no deadline.
- **Dependency**: `imara-diff = "0.2.0"` in `[workspace.dependencies]`
  (Apache-2.0; pulls `hashbrown` 0.15, a third version beside 0.16 and
  0.17, accepted: `multiple-versions` is `warn`), used by `glyph-core`.
  `similar` stays for the formatting diff of 051 and the word diff of
  065.
- **Hunk model** in `glyph-editor` (`git_diff.rs`):
  `Changes { hunks: Vec<Hunk>, unstaged: Vec<LineHunk>, version }`,
  `Hunk { base: Range<usize> (HEAD lines), current: Range<usize>,
  kind: Added | Changed | Deleted, stage: Unstaged | Staged | Partly }`.
  - `hunks` = diff(HEAD, current); `unstaged` = diff(index, current),
    kept for S39 revert and S42 staging.
  - A hunk is **Staged** when no `unstaged` hunk touches its current
    range (a deletion touches the line boundary it sits on), **Unstaged**
    when its current text equals the index's there and no part of it is
    in diff(HEAD, index) (that is, every line of it is in an `unstaged`
    hunk), else **Partly**.
  - No `HEAD` side (a file added to the index): the whole file is one
    Added hunk, staged as above against the index. No index side
    (conflict): diff(HEAD, current), all Unstaged, `unstaged` empty.
  - No base: no `Changes`.
- **Worker**: a blocking job per document over rope clones of the
  three texts, at most one per document (newest request waits in place
  of an older, as parses), asked when a base arrives and 100 ms after
  the last edit (debounce deadline joins `about_to_wait`'s
  `WaitUntil`). Result tagged with document version and base
  generation; `Editor::set_changes` drops a result for an older
  version or base.
- **Through edits**: until the next result, each transaction maps the
  hunks' current line ranges (lines inserted or removed before a hunk
  shift it; an edit inside or touching a hunk widens it to cover the
  edit and marks it Unstaged and Changed, or Added if it was). Lines of
  an edit outside every hunk become a provisional Changed / Added hunk.
  So signs follow typing at once and the worker corrects them.
- **Limits**: documents without whole-file features get no `Changes`
  (056 gives them no base already).
- **Docs**: `git.md` (hunk model, staging rule, debounce),
  `core.md` (`diff::lines`), `concurrency.md`, `CHANGELOG.md`.

Out of scope:

- Drawing (S38), commands (S39), word diff (S41b, change 065),
  writes (S42).
- Diff options (`diff.algorithm`, whitespace ignore): Myers, as git's
  default.

## Sources of truth

- `imara-diff` 0.2.0 docs (`InternedInput`, `Diff::compute`,
  `postprocess_lines`, `hunks`), `glyph_core::diff` (change 051).
- git's `xdiff/xdiffi.c` slider heuristics (`diff.indentHeuristic`).
- Zed's buffer diff: hunks against `HEAD` with a secondary status from
  the index; Helix's diff worker with debounce.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Crate | `imara-diff` 0.2.0 for the line diff | Its slider postprocessing with the indent heuristic is git's, so hunk edges match `git diff` (`similar` has none and shifts ambiguous hunks, e.g. a block split at the wrong closing brace); interned lines and its Myers are much faster than `similar` on large files (Helix uses it for the same signs). 051 turned it down only for a third `hashbrown`, a duplicate that `cargo deny` warns about and does not ban; the cost is compile time, not users |
| Algorithm | Myers plus `postprocess_lines` | Git's default algorithm and default heuristic, so the signs agree with `git diff` |
| Where | Line diff in `glyph-core`, hunk model in `glyph-editor`, job in `glyph` | Pure code property-tested; the editor owns document state; the binary runs jobs |
| Base of the signs | `HEAD`, with staged / unstaged from the index | One set of hunks shows all uncommitted work; staging status rides on it (Zed's model), so staging a hunk keeps its sign, now hollow |
| Debounce | 100 ms after the last edit | Mapping through edits keeps signs correct meanwhile; the diff runs once per typing pause |
| Experiment | Part of `git_diff` | 055 |
| Version bump | Patch, `0.3.12`, untagged | Experiment work is a patch |

## Files created / modified

Created:

- `crates/glyph-editor/src/git_diff.rs`
- `docs/plans/changes/060-diff-hunks.md` (this file)

Modified:

- `crates/glyph-core/src/diff.rs` (`lines`)
- `crates/glyph-editor/src/document.rs`, `editor.rs` (changes, mapping
  through transactions, `set_changes`, requests)
- `crates/glyph/src/app.rs`, `git.rs` (job, debounce)
- `Cargo.toml` (version, `imara-diff`), `crates/glyph-core/Cargo.toml`,
  `Cargo.lock`
- `docs/architecture/git.md`, `core.md`, `concurrency.md`,
  `workspace.md` (`imara-diff` row, `similar` row's note updated),
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Line diff

1. `imara-diff` in the workspace; `make deny` passes (duplicate
   `hashbrown` warning only).
2. `diff::lines` with postprocessing; tests.

## Phase B — Hunk model

1. Kinds, staged rule, missing-side cases.
2. Mapping through transactions; provisional hunks.

## Phase C — Job and wiring

1. Request, debounce, stale drop; experiment gate.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Property (`diff::lines`): applying the hunks to the base, replacing
  each `base` range with the `current` range's lines, gives the current
  text; hunks are sorted, disjoint and non-empty on at least one side.
- Same output as `git diff --no-index -U0` on a fixed set of file
  pairs (expected hunks recorded from git once, checked in as tests),
  including sliders git moves with the indent heuristic (a function
  added between two functions, a block added before a closing brace).
- Staged rule: all staged, all unstaged, partly (half a hunk staged),
  staged deletion, conflict, new staged file.
- Mapping: random edits applied to text with hunks; the mapped hunks
  cover exactly the lines that differ from the base (property: after
  mapping, recomputing gives hunks inside the mapped ones).
- Stale results dropped by version and base generation.
- `make ci`.

## Definition of done

- Every document with a base has `Changes` matching git's view after
  each edit pause; tests above pass.
- Version `0.3.12`, `CHANGELOG.md` `## [0.3.12] - <date> (untagged)`
  under **Added**: "**Experimental:** `git_diff` computes the changed
  lines of each file against `HEAD` and the index."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Imara's Myers has no deadline; measure a 256 MiB file (the
  whole-file limit) with many changes and record. If it holds the
  worker for long, cap by input size (one hunk over the whole file)
  and record under Deviations.
- `imara-diff` 0.2's `hashbrown` 0.15 adds compile time; if a later
  release moves to the tree's `hashbrown`, a bump drops the duplicate.
- Line-break changes (CRLF to LF) make every line a change; correct by
  git's rules, noisy; left as is.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.12` | `0.4.14` | Changes 057 to 059 landed first at 0.4.11 to 0.4.13; one step up from there |
| `diff::lines` interns every line of both texts | Equal lines at both ends are found by comparing chunks and left out, but for `SLIDE_CONTEXT` (128) kept so sliders and the indent heuristic see the same context; lines are `Cow<str>` tokens, borrowed when in one chunk; `diff::line_count` is public for the editor's mapping | The open risk measured: interning `RopeSlice` lines of a 256 MiB text took 13 s even with no change; now 66 ms for one change, 78 ms for none, 3.5 s for 712 000 hunks ([git.md](../../architecture/git.md#diff-measurements)). No size cap: the worst case holds one worker while the mapped hunks stay shown |
| Unstaged: "its current text equals the index's there and no part of it is in diff(HEAD, index)" | Unstaged when no hunk of diff(`HEAD`, index) touches the hunk's `HEAD` lines | The first clause contradicts "unstaged"; the "that is" clause, nothing of it in the index, is what is implemented |
| diff(index, text) and diff(`HEAD`, index) always run | Skipped when the index blob is the `HEAD` blob: diff(index, text) is the `HEAD` diff, diff(`HEAD`, index) empty | The common case (nothing staged) ran the same diff twice |
| A side without text: not covered | A `HEAD` side without text gives no `Changes`; an index side without text counts as no index (all `Unstaged`) | Nothing to compare against for the signs; the index only sets the staging status |
| Job and debounce in `app.rs` and `git.rs` | `DiffJob`, `DiffDone`, `Diffs` in a new `crates/glyph/src/git_diff.rs`; `Git` owns the queue and runs the jobs (`GitDone::Diffed`), `app.rs` only routes `GitDiff`; the debounce is an editor deadline (`Editor::deadline` / `tick`, `popup.rs`) | Keeps `App` within the function length lint and the diff state with the rest of git; editor deadlines already join `about_to_wait`'s `WaitUntil` |
| Mapping property: recomputing gives hunks inside the mapped ones | Property: the lines outside the mapped hunks equal the `HEAD` lines they are paired with, after one to three random edits | The planned property is false where a hunk edge can slide over repeated lines (the recomputed hunk sits elsewhere, equally right); the new one is exact and implies the mapped hunks are a correct, wider diff |
| No bench | `glyph-bench` target `git_diff` (1 MiB and 256 MiB; one, many, no changes) | To measure the open risk and keep the numbers reproducible |

## Status

Planned 2026-11-07. Implemented 2026-11-13: `diff::lines` with
`imara-diff` 0.2 (hunks equal to `git diff -U0` on the recorded pairs,
indent-heuristic sliders included), `Changes` with kinds and the
staging rule, mapping through edits, `GitDiff` requests at once on a
base and 100 ms after the last edit, one diff job per document, stale
results dropped by version and base generation; the `git_diff` bench.
Version 0.4.14, untagged. `make ci` passes (2009 tests).

| Deferred | Why | Where it would go |
|---|---|---|
| `diff.algorithm` and whitespace options | Not asked for | Later change if asked |
