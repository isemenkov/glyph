# Change 199 Implementation Plan — Switch branch from the git log

Switch the current branch from the git log: `git_log_switch` on a
commit row switches to the branch or tag shown on it, picks among them
when there are several, and offers a detached `HEAD` at the commit when
there is none. It reuses the switch of change
[070](070-git-branches.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#branches) (Branches),
[editing-model.md](../../architecture/editing-model.md#git-log),
changes [059](059-git-log-view.md), [070](070-git-branches.md),
[071](071-git-conflicts.md).

## Scope recap

In scope:

- **`git_log_switch`** (`[git-log]` key `c`): the refs of the commit
  under the primary cursor of the focused log view (its `Commit::refs`,
  `Head` refs left out, the current branch left out).
  - One ref: switched to at once (070's `Request::GitSwitch`, its
    `SwitchTo` per kind: local, remote tracked, tag detached).
  - Several: the refs picker opens in `RefsMode::Switch { root }` over
    those refs only, 070's cells and `ret switch`.
  - None: a question `detach HEAD at <hash7>? (y/n)` (071's question);
    `y` switches with `git switch --no-guess --detach <id>` (new
    `SwitchTo::Commit`).
  - Only the current branch: `already on <branch>`.
- **Refusals**: 070's (`not a git repository`, `<cmd> is running`,
  `save or close modified files first`) plus `not in the git log`.
- **After**: 070's follow-up (bases, heads, log and disk check); the
  log cursor stays on the commit switched to.
- **Docs**: `git.md` (Branches), `editing-model.md` (git log keys),
  `keymap.md` (`[git-log]` table), `CHANGELOG.md`.

Out of scope:

- Creating a branch at the commit, deleting or renaming branches,
  reset of the current branch to the commit.

## Sources of truth

- `git-switch(1)` (`--detach <commit>`).
- 070's switch job, picker and refusals; 059's `Commit::refs`; 071's
  `(y/n)` question.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer; switch and log are core |
| Several refs on the row | Picker of those refs | A row with `main`, `origin/main` and a tag is common; guessing one would switch to the wrong kind |
| No ref on the row | Ask, then detach | Looking at an old commit's tree is the reason to switch there; a question since a detached `HEAD` is easy to commit on by mistake |
| Remote branch on the row | 070's rule: local of that name, else tracked | Same as the switch picker, one behaviour |
| Key | `c` in `[git-log]` | Free there (it edits text elsewhere); "checkout" |
| Version bump | Next patch, untagged | New backwards compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/199-git-log-switch.md` (this file)

Modified:

- `crates/glyph-git/src/branch.rs` (`SwitchTo::Commit`, its args)
- `crates/glyph-editor/src/git_log.rs` (command), `git_branch.rs`
  (picker over given refs, the question), `keymap.rs`
- `crates/glyph/src/git_branch.rs` (detach at a commit)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/git.md`, `editing-model.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Switch from the row

1. `SwitchTo::Commit`, the command with its one / several / none
   cases, the question.

## Phase B — Docs

1. Docs, keymap, changelog, version, roadmap, plan status.

## Tests

- `glyph-git`: `switch_args` for `SwitchTo::Commit`.
- Editor tests: one ref switches, several open the picker over them
  alone, none asks, `n` does nothing, current branch only, refusals.
- Job test in a temporary repository: detach at a commit, the log
  cursor kept on it after the refresh.
- `make ci`.

## Definition of done

- Switching from the log works as above.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` under **Added**: "`git_log_switch`
  (`c` in the git log) switches to the branch or tag on the commit
  under the cursor, or detaches `HEAD` there."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- The row's refs come from the load; a branch moved since then is
  switched to where it is now. The refresh after the switch shows it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A remote branch on the row follows 070's rule | Same rule, and a local branch that is the checked-out one runs nothing: `already on <branch>` (`BranchOutcome::AlreadyOn`, one `symbolic-ref` call before a local switch), in 070's picker too | The common row `HEAD -> main, origin/main` leaves `origin/main` alone, whose local branch is the current one; switching would do nothing and say `switched to main`. Maintainer: "make the best" |
| No ref: the detach question | Also no question when the row's only ref is a detached `HEAD`: `already at <hash7>` | Detaching where `HEAD` already is changes nothing |
| `Commit::refs` without `Head` refs | Remote `HEAD`s (`origin/HEAD`) left out too, as 070's ref list does; each ref takes date and upstream counts from the load's refs | `origin/HEAD` names no branch to switch to; the picker's cells match 070's |
| Picker over the row's refs | `RefsMode::Switch` gains `commit: Option<ObjectId>`; a resume reads the refs again and keeps those at the commit | Without it a resume would list every ref |
| `SwitchTo::Commit` | Also `SwitchRef` became an enum (`Ref { kind, name }`, `Commit(id)`) and the question is `PromptKind::GitDetach { root, id }` carrying its answer's data | `Request::GitSwitch` needs to carry a commit; no editor state for the question |
| Unsaved refusal in the job | Also checked in the editor before the picker or question opens | The picker or question would open only to be refused |
| Files modified | Also `picker/mod.rs`, `pickers.rs`, `prompt.rs`, `editor.rs` in `glyph-editor`, `activity.rs`, `app.rs` in `glyph`, `default_keymap.toml` in `glyph-config`, the editor's tests (command lists, default binding count), three command palette snapshots in `glyph-ui` (command count) | Mode, prompt kind, key and loader label; one more command |

## Status

Planned 2026-11-25. Done 2026-11-25 in 0.11.45 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Create a branch at the commit | Not asked for | Later change if asked |
| Reset the current branch to the commit | Not asked for; destructive | Later change if asked |
