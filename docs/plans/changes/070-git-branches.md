# Change 070 Implementation Plan — Switch and create branches (S49, experiment `git`)

Change branch from Glyph: `exp_git_switch` picks a local or remote
branch (or a tag, detached) and switches to it; `exp_git_branch_create`
asks for a name and creates and switches to a new branch at `HEAD`.
The status line shows the current branch. Part of the experiment
`git` ([067](067-git-status-picker.md), [055](055-phase-5-git.md));
reuses the refs picker of change [059](059-git-log-view.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [056](056-git-backend.md), [059](059-git-log-view.md),
[files.md](../../architecture/files.md#changes-on-disk).

## Scope recap

In scope:

- **`exp_git_switch`**: modified (unsaved) documents in the repository
  refuse it with `save or close modified files first`. Otherwise the
  refs picker of 059 (`PickerKind::Refs`, its `for-each-ref` parser)
  opens in switch mode, current branch left out (059's cells, amended
  for change [081](081-picker-foundation.md)); in this mode the kind's
  action table has `ret` labelled `switch`, so the hint row reads
  `ret switch`; Enter runs:
  - local branch: `git switch <name>`;
  - remote branch `<remote>/<name>`: `git switch <name>` when a local
    one of that name exists, else `git switch --track <remote>/<name>`;
  - tag: `git switch --detach <tag>`.
  
  Blocked by local changes: `cannot switch: <first stderr line>`
  (git's own message names the files). Success: `switched to <name>`.
- **`exp_git_branch_create`**: a plain prompt `new branch: `; the name
  checked with `git check-ref-format --branch` (`not a valid branch
  name`), an existing one refused (`branch <name> exists`); then `git
  switch -c <name>`; `created and switched to <name>`. Local changes
  come along, as with git.
- **After a switch**: the disk check of open documents (pulled-in
  versions reload, files gone show `deleted on disk`), bases refresh,
  an open log refreshes.
- **Status line**: with `git` on, the focused view's status line shows
  the branch of its document's repository after the file name:
  `<branch>`, or `(<hash7>)` when detached, `(no commits)` on an unborn
  branch; read with `git rev-parse --abbrev-ref HEAD` (and `--short
  HEAD`) on the same refreshes as the base (056); none outside a
  repository.
- 059's refs parser and picker kind move to the experiment-neutral part
  of `glyph-git` / `glyph-editor` if 059 is not landed first; if it is
  landed, they are reused as they are.
- **Docs**: `editing-model.md`, `ui.md` (status line), `git.md`,
  `CHANGELOG.md`.

Out of scope:

- Delete, rename, reset branches; checkout of single files; stash of
  local changes before a switch.

## Sources of truth

- `git-switch(1)` (`--track`, `--detach`, `-c`),
  `git-check-ref-format(1)`, `git-rev-parse(1)`.
- 059's refs picker; change 046 status line.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Unsaved documents | Refuse | A switch rewrites files on disk; unsaved text would then conflict on save |
| Remote branch | `--track` a new local branch | Git's DWIM; what PhpStorm's checkout of a remote branch does |
| Tags | Detached switch | The only way to look at a tag's tree; status line shows the hash |
| Branch in status line | Yes, with `git` on | The user must see which branch a commit goes to without a terminal |
| Order | After 059 | Reuses its refs picker and parser |
| Version bump | Patch, `0.3.22`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/070-git-branches.md` (this file)

Modified:

- `crates/glyph-git/src/` (switch, check-ref-format, rev-parse args
  and parse)
- `crates/glyph-editor/src/picker/` and `pickers.rs` (switch mode,
  its action table), `commands.rs`,
  `request.rs`, `document.rs` (branch of the repository)
- `crates/glyph-ui/src/status_bar.rs`
- `crates/glyph/src/git.rs`, `app.rs`, `disk.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `git.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Switch and create

1. Switch mode, rules per ref kind, follow-ups.
2. Create with validation.

## Phase B — Status line and docs

1. Branch in the status line.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Binary in a temporary repository with a local bare remote: switch
  local, remote (tracking created), tag (detached); blocked by local
  changes; unsaved document refuses; create valid, invalid and
  existing names; files of the other branch reload.
- Status line scene snapshots: branch, detached, unborn, none.
- `make ci`.

## Definition of done

- Switch and create work as above; the branch shows in the status line.
- Version `0.3.22`, `CHANGELOG.md` `## [0.3.22] - <date> (untagged)`
  under **Added**: "**Experimental:** `exp_git_switch` and
  `exp_git_branch_create`; the status line shows the current branch."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Switching while a sync job (069) runs: refused with `<cmd> is
  running`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.22` | `0.5.11` | The plan predates the 0.4 and 0.5 releases; one patch step from 0.5.10 |
| Branch read with `rev-parse --abbrev-ref HEAD` (and `--short HEAD`) | `symbolic-ref --quiet --short HEAD` and `rev-parse --verify --quiet --short=7 HEAD` | `--abbrev-ref HEAD` fails on an unborn branch, so `(no commits)` could not be told from an error |
| Remote branch: `git switch --track <remote>/<name>` | `git switch --no-guess -c <branch> --track refs/remotes/<remote>/<branch>`, the name split at the longest configured remote | Git derives the local name from the refspec, which can differ from the local branch checked for; the explicit name keeps the check and the switch on one branch, and a remote name may hold `/` |
| `git switch <name>`, `--detach <tag>` | `--no-guess` on every switch, a tag as `refs/tags/<tag>` | A missing local branch is never made by git's guess; a full ref name cannot be read as an option or a branch |
| Switch mode of `PickerKind::Refs { filter }` | `PickerKind::Refs { mode: RefsMode }`: `Jump`, `Filter`, `Switch { root }`; `Target::Ref` carries its `RefKind` | The switch picker needs its repository and each ref's kind; one enum keeps the three uses apart |
| Branch read on the base refreshes (056) | Also with `git` on and `git_diff` off: discovery, watcher and refresh run for the head alone, no base read | 056's backend ran only with `git_diff`; the status line is part of `git` |
| Refused while a sync runs: switch | Also create, also while the refs are read; the sync's busy roots are read, not held | Creating moves `HEAD` too; holding them would need a sync command for a switch, and git's `index.lock` already keeps a sync from overlapping |
| Messages as planned | Also `switching to <name>…` and `no other branch or tag` | A large checkout shows nothing otherwise; an empty picker says nothing |
| Files: `commands.rs`, `request.rs`, `document.rs`, `disk.rs` | `git_branch.rs` created in `glyph-git` (`branch.rs`), `glyph-editor` and the binary; `PromptKind::Branch` in `prompt.rs` and `editor.rs`; the head in `glyph-editor/src/git.rs`; `disk.rs` unchanged (the binary's existing file check runs after a switch); `git` experiment line in `experimental.rs` and `config.md` | Same layering as 068 and 069 |

## Status

Planned 2026-11-07. Amended 2026-11-13 for change 081: switch mode as
the refs kind's action table. Implemented 2026-11-14, 0.5.11
(untagged). Tests: 6 `glyph-git` unit tests (head state and label,
branch names, switch args, remote split, error line), the picker
action tables with the switch kind, 7 editor tests (experiment off,
asking with modified files, rows without the current branch and `ret
switch`, newest read only, refusals and messages, resume, the create
prompt, the head label), 7 job tests on a clone of a local bare remote
(refs, remote tracked then switched by its local name, tag detached,
local changes blocking, unsaved and busy refusals, create with invalid,
existing and valid names keeping local changes, files of the other
branch reloading and a gone one reading as modified), 2 refresh tests
(`git` alone reads branch, detached, unborn and no base; `git_diff`
alone reads no head), 2 scene tests (branch snapshot; detached, unborn,
none).

| Deferred | Why | Where it would go |
|---|---|---|
| Delete, rename branches | Not asked for | Later change if asked |
| Stash before switch | Not asked for | Later change if asked |
