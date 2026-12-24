# Change 333 Implementation Plan — Push, fetch and switch never read a name as an option

Change request: fix the possible force push found by change
[299](299-security-checks.md): `git push`, `git fetch` and `git switch`
get branch and remote names that git can read as options.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md) and changes
[069](069-git-sync.md) and [070](070-git-branches.md).

## Scope recap

- A push that sets the upstream names both sides in full.
- No name is read as an option by `push`, `fetch` or `switch`.
- The current branch is read by its full name, so a tag of the same name
  no longer changes it.

Out of scope: which names Glyph accepts for a new branch (a leading `-`
is refused already), `push` with an upstream (it passes no name),
`push.default`.

## Cause

Tried with git 2.98.0 on the host and 2.47.3 in the dev container, in
scratch repositories:

- `git push --set-upstream origin -f` reads the branch `-f` as `--force`
  and overwrites the diverged remote branch. Git refuses to create a
  branch `-f`, but `git clone` makes one when the remote's `HEAD` names
  it. So a prepared repository can do this.
- `git switch --no-guess -f` does not switch to the branch `-f`.
- With a tag and a branch both named `main`, `git symbolic-ref --short
  HEAD` prints `heads/main`. `parse_upstream` then looks for
  `refs/heads/heads/main` and finds no upstream: a pull says there is
  none, and a push sets it again.

## Sources of truth

- `git-push(1)`, `git-switch(1)`, `gitcli(7)` (`--end-of-options`).
- `crates/glyph-git/src/sync.rs` (`push_args`, `fetch_args`),
  `branch.rs` (`switch_args`), `commit.rs` (`BRANCH_ARGS`), `reword.rs`
  (`FULL_BRANCH_ARGS`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Push | `push --progress --set-upstream --end-of-options <remote> refs/heads/<b>:refs/heads/<b>` | Neither name can be an option, and a tag of the same name cannot make it ambiguous. Works on both git versions, and git still sets the upstream |
| Fetch | `--end-of-options` before the remote's name; `--all` stays an option | A remote name comes from the config |
| Switch | `--end-of-options` before a local branch's name | `git switch` refuses `refs/heads/<b>`, so a full name is not possible here |
| `-c <branch>` | Unchanged | Git takes the next word as the name and refuses one that starts with `-` |
| Current branch | `BRANCH_ARGS` reads `symbolic-ref --quiet HEAD`; one parser cuts `refs/heads/`. All four callers use it; `FULL_BRANCH_ARGS` goes | Needed: with the short name `heads/main` the full refspec would fail where a push works today. One reader keeps the callers from differing |
| `HEAD` on a ref outside `refs/heads/` | Treated as detached | It is no branch, and nothing can be pushed as one |
| Alternative: refuse names that start with `-` | Not taken | Leaves such a branch unusable and does not fix the tag case |
| Experiment | No | A fix |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-git/src/sync.rs`, `branch.rs`, `commit.rs`, `reword.rs`,
  `lib.rs`.
- `crates/glyph/src/git.rs`, `git/sync.rs`, `git/branch.rs`,
  `git/commit.rs`, `git/reword.rs`.
- `docs/architecture/git.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`, this plan.

## Phase A — Failing tests

The tests below, seen failing on the present code.

## Phase B — The current branch by its full name

## Phase C — Arguments of push, fetch and switch

## Phase D — Docs and version

## Tests

- In `glyph-git`: the exact arguments of push, fetch and switch with a
  plain name and with `-f`; the branch parser on `refs/heads/main`,
  `refs/heads/heads/main`, a ref outside `refs/heads/` and no output.
- In `glyph`, with real repositories:
  - pushing from a branch `-f` whose remote branch diverged is rejected
    and leaves every remote ref as it was;
  - pushing a new branch `-f` creates it and sets its upstream;
  - switching to `-f` ends on it;
  - with a tag named like the branch, push goes to the upstream, pull
    fast-forwards, and the status line shows `main`.
- The existing tests of both crates; `make lint`. The full check is left
  to `CI`.

## Definition of done

- Each new test of `glyph` failed before the fix and passes after.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Security and a
  Fixed entry under an `(untagged)` heading; `git.md`, roadmap row and
  status filled.

## Open risks to watch during implementation

- Texts that show the branch name (status line, commit template) come
  from the same reader: they must not start to show `refs/heads/`.
- `reword.rs` needs the full ref for `update-ref`: it keeps it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Cause: `push --set-upstream origin -f` overwrites the remote branch | It does with `push.default = current`; with git's default, `simple`, git refuses the push (`The current branch -f has no upstream branch`). The test sets `current` | Seen in the first run of the test |
| `crates/glyph/src/git.rs` changes | Unchanged; the parsing it uses is in `parse_head_state` | Nothing to change there |
| All callers use the parser directly | Sync, switch and the commit heading share `read_branch` in `git/commit.rs`; the status line goes through `parse_head_state` | One reader |
| No test of a new branch with a tag of its name | Added | The full refspec is what makes that push right |

## Status

Implemented 2026-12-24, 0.13.90 (untagged); `CI` green on `87bad1f`. The six new
tests of `glyph` failed before the fix and pass after. All 840 tests run
of `glyph-git` and `glyph` pass (3 skipped); `make lint` is clean.

Nothing deferred.
