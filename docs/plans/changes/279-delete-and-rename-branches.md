# Change 279 Implementation Plan — Delete and rename branches

The branch picker (`space g b`) gets `A-d` to delete the selected
local branch and `A-r` to rename it.

Deferred in change [070](070-git-branches.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md) and the picker actions of
[editing-model.md](../../architecture/editing-model.md#pickers).

## Scope recap

- `A-d`: asks, then `git branch -d <name>`; when git refuses because
  the branch is not merged, a second question offers `-D` naming the
  commits that would be lost (count). The current branch cannot be
  deleted. Remote branches and tags: not offered.
- `A-r`: a prompt with the old name, then `git branch -m <old> <new>`
  with the name checked as `git_branch_create` checks it.
- The picker stays open and lists again; the status line updates when
  the current branch is renamed.

Out of scope: deleting remote branches (`push --delete`), tags.

## Sources of truth

- `git branch -d / -D / -m`, `git rev-list --count <upstream>..<branch>`.
- `crates/glyph-git/src/branch.rs`; the `git_switch` picker.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `A-d` delete, `A-r` rename in the branch picker | `A-d` deletes in every other picker |
| Unmerged | Second question, then `-D` | Never lose commits on one key |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-git/src/branch.rs`; `crates/glyph-editor/src/git/`
  (branch picker actions), `src/request/git.rs`; `crates/glyph/src/`
  git jobs.
- `docs/keymap.md` (picker actions table),
  `docs/architecture/git.md`, `editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Actions

Args, the two actions, questions, tests.

## Tests

- Temp repository: delete a merged branch; an unmerged one asks twice;
  the current branch is refused; rename the current and another branch;
  an invalid name is refused.
- `cargo nextest run -p glyph-git -p glyph-editor -p glyph` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Delete and rename work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A branch checked out in another worktree: git refuses; the message is
  shown as is.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
