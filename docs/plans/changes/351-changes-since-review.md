# Change 351 Implementation Plan — Changes since your last review

See everything that changed since you last reviewed, whoever changed it
and with whatever tool, and mark it as reviewed.

Step 4 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [349](349-agent-conversation.md),
[350](350-reload-while-focused.md) first. Roadmap row:
[roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- A snapshot of the project before each prompt and after each answer.
- `exp_agents_review`: the changed files in a picker, each opened with
  its inline changes against the last review; there, switch to the last
  answer or the whole conversation.
- `exp_agents_reviewed`: what was shown counts as reviewed; files not
  opened stay unreviewed.
- Changes that came neither from a save in Glyph nor from a reported
  edit are marked `agent or another program`.

Out of scope: projects without git (a message says why), ignored files
(named as a limit in the picker), the turn behind a line.

## Sources of truth

- Findings A6, C4 and its limits of change 339.
- `crates/glyph-git/src/index.rs`, `status.rs`, `commit_files.rs`;
  `crates/glyph/src/git.rs` (`Runner`).
- `crates/glyph-editor/src/git/diff.rs` (`ChangesBase`), `git/tree.rs`,
  `git/commit_files.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Snapshot | A copy of the index, `git add -A`, `git write-tree` | Found every kind of change tried, commands included, 10 to 74 ms in memory |
| Where its objects go | A folder in Glyph's state folder, mode `0700`, the repository's objects as alternate | The repository, its index and its status stay untouched |
| How long they stay | Until the conversation is deleted, at most 30 days | They hold copies of untracked files, which can be private |
| Base | A third `ChangesBase`, `Review` | Inline changes, words and highlighting work for it as for `HEAD` and the index |
| Hunk commands | Staging and reverting stay on `HEAD` and the index | A review base is no place to stage from |
| Untracked files over 10 MB | Left out and named | Copying them before each prompt would be slow and fill the disk |
| A snapshot that fails | The prompt is sent, the review says that this step is not covered | Reviewing must not stop work, nor claim to be complete |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-git/src/snapshot.rs`;
  `crates/glyph/src/git/snapshot.rs`.
- `crates/glyph-editor/src/agent/review.rs`, `git/diff.rs`,
  `picker/mod.rs`, `commands.rs`; `crates/glyph-ui/src/` where the base
  is named.
- `docs/architecture/agents.md`, `git.md`, `files.md` (state folder).
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Limits first

Submodules, LFS, files with filters, a cold disk, a merge in progress:
tried before the code, results in this plan.

## Phase B — Snapshots

Taking, comparing, removing old ones.

## Phase C — Review base

The third base in inline changes.

## Phase D — Review picker

Files, ranges, reviewed files, the mark for unknown origin.

## Tests

- Temp repository: edited, new, deleted, moved, untracked and mode
  changes, a commit and a switch of branch in between.
- Every file in `.git` is byte for byte the same after a snapshot.
- The four cases of A6: one answer, five answers, own edits in between,
  a commit in between.
- An edit while the review is open is not counted as reviewed.
- Missing objects give a message and `HEAD` as base, no crash.
- Bench: a snapshot of 20 000 files.
- `docker compose run --rm dev cargo nextest run -p glyph-git -p
  glyph-editor -p glyph`, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- No change by tool or command is missing from a review in the tests,
  the named limits aside.
- The time of a snapshot on the maintainer's disk is written down.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- `git gc` in the repository can remove objects a snapshot borrows; then
  that snapshot is lost and must say so.
- Filters of the project run on `git add` and can be slow or have
  effects.
- Files written while the snapshot runs land on either side.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waiting for approval.
