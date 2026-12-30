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

Tried by shell on 2026-12-30, git 2.98.0, `git-lfs` 3.8.1, in throwaway
repositories; "untouched" is every file in `.git` byte for byte as before.

| Case | Found | So |
|---|---|---|
| Submodule | Its commit is seen, files changed in it are not | A named limit |
| Repository inside, not a submodule | As a submodule, with a warning; without a commit `git add` stops | `--ignore-errors`, the folder named |
| File that cannot be read | `git add` stops; with `--ignore-errors` the rest is taken, exit status 1 | Taken, the file named |
| LFS | Content is right, but the filter copies the file into `.git/lfs` | `lfs.storage` set to Glyph's folder: untouched |
| Other filters | Run on each file whose size or time changed; a required one that fails stops `git add` | The step is not covered, with git's reason |
| Merge in progress | Files as they are, markers included; untouched | Nothing |
| Split index | Writes a new `sharedindex` into `.git` | `core.splitIndex=false`: untouched |
| Sparse checkout | A file outside it is refused | `--sparse` |
| No commit yet, linked worktree, borrowed objects, file system monitor | Right and untouched | Nothing |

Time on the maintainer's disk (ext4), the first snapshot, one with
nothing changed, and one with the files' contents out of memory (their
names and times stayed in it, dropping those needs root):

| Repository | First | Again | Contents out of memory |
|---|---|---|---|
| Glyph, 1390 files | 270 ms | 135 ms | 239 ms |
| 20 000 files | 1304 ms | 509 ms | 1239 ms |
| Glyph and 20 untracked files of 9 MB | 4358 ms | 841 ms | not tried |

Slower than the 10 to 74 ms of change 339, which were in memory. So the
prompt waits visibly, for at most 10 seconds.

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
| States stay until the conversation is deleted, at most 30 days | Until it is closed or Glyph quits; what a crash left goes with the next conversation | A closed conversation cannot be opened again before change [355](355-several-conversations.md), so nothing could use them |
| A snapshot before each prompt | Before each that starts a turn; the answer to one sent during a turn starts at the state after that turn | The agent is changing files then, a state in between would split its answer at a random place |
| `.git` is byte for byte the same | The bytes are; git sets the time of objects and shared indexes it uses | It does so with every object it would write again, and it keeps them from `git gc` |
| `core.splitIndex=false` for `git add` (Phase A) | For every call that writes the index | `git write-tree` split it again |
| A repository inside without a commit is named (Phase A, git 2.98) | Also with the shorter message of git 2.47 | The dev container has that version |
| Not planned | A file opened from the last answer counts as reviewed only when it did not change between the last review and that answer | Else changes never shown would count |
| Not planned | A review whose list arrives in insert mode says so and opens nothing | It would take the keys of a text being typed |
| Not planned | The preview of a deleted file says that `ret` shows it | Its text can be in Glyph's folder, which previews do not read |
| Reviewed state per conversation | Kept by a new conversation that takes the place of one that ended | What was not reviewed would be lost with a crash of the agent |
| `commands.rs`, `crates/glyph-ui/src/` where the base is named | Commands in `agent.rs`; the base is named in `git/diff_split.rs`; `crates/glyph-ui/src/gutter.rs` for its marks | Where the commands and names of their kind are |
| Files as listed | Also `git.rs`, `document.rs`, `file_ops.rs`, `editor/documents.rs`, `git/blame.rs`, `git/commit_files.rs`, `git/status.rs`, `pickers.rs`, `picker/action.rs`, `item.rs`, `rank.rs`, `request/agent.rs`, `request/git.rs`, `lib.rs`; in `glyph` `agent.rs`, `app.rs`, `app/agent.rs`, `app/git.rs`, `app/syntax.rs`, `git.rs`, `git/diff.rs`, `main.rs`, `paths.rs`; the fuzz target `git_output.rs`, the bench `git_snapshot.rs`; `docs/keymap.md`, `docs/architecture/editing-model.md`, `testing.md` | Wiring, tests and the keys of the new picker |

## Status

Implemented 2026-12-30, 0.13.113 (untagged). A scripted agent that
changes files by commands, in a real repository, had every change listed
after one and after five answers, own edits in between included; a commit
and a switch of branch are tried on the states alone. Not tried with the
real `claude` or in the window. A state of 20 000 files takes 581 ms the
first time and 44 ms with nothing changed in the bench (files in memory,
dev container); on the maintainer's disk see Phase A, measured with the
same calls by shell. The tests of `glyph-git`, `glyph-editor`, `glyph`
and `glyph-ui` pass, `make lint` and `ci/test.sh` are clean. The full
check is left to `CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| Files changed inside a submodule | The state holds its commit only; each would need a state of its own | None planned |
| Ignored files, projects without git, the turn behind a line | Out of scope | None planned |
