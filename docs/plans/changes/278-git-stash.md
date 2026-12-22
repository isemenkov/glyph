# Change 278 Implementation Plan — Git stash

`space g z` stashes the working tree's changes with an optional
message; `space g Z` opens a stash picker with each stash's files
previewed, to apply, pop or drop one.

Deferred in changes [059](059-git-log-view.md) and
[070](070-git-branches.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md) and the pickers of
[editing-model.md](../../architecture/editing-model.md#pickers).

## Scope recap

- `git_stash` (`space g z`): a prompt for the message (empty allowed),
  then `git stash push [--include-untracked] -m <message>`; untracked
  files included, as a toggle in the prompt hint (`A-u`). Open
  documents reload from disk as after a switch.
- `git_stash_list` (`space g Z`): picker of `git stash list` rows
  (index, branch, message, age), preview of the stash's diff;
  actions `ret` apply, `A-p` pop, `A-d` drop (asks first).
- Conflicts on apply go through the conflict flow of change 071.
- Before switching branches with changes that block the switch, the
  error offers `space g z` in its text.

Out of scope: stashing selected hunks or files, `stash branch`.

## Sources of truth

- `git stash push`, `list --format`, `show -p`, `apply`, `pop`, `drop`.
- `crates/glyph-git/src/operation.rs`, `branch.rs`;
  `crates/glyph-editor/src/git/`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `space g z`, `space g Z` | Free; `z` for stash as in lazygit; upper case is the stronger form (list) |
| Untracked | Included by default, toggle in the prompt | New files left behind surprise users |
| Drop | Asks first | Repository writes behind confirmation where data is lost |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-git/src/stash.rs` (new), `src/lib.rs`;
  `crates/glyph-editor/src/git/stash.rs` (new), picker kind and
  actions, `src/commands.rs`; `crates/glyph/src/` git jobs;
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/git.md`, `editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Commands and parsing

Args and list parser with tests.

## Phase B — Stash and picker

Prompt, picker, preview, actions, reload of open documents.

## Tests

- Temp repository: stash with and without untracked files; list shows
  it; apply restores; pop removes it; drop asks then removes.
- Apply with a conflict enters the conflict flow.
- `cargo nextest run -p glyph-git -p glyph-editor -p glyph` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Stash, list, apply, pop, drop work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Modified open documents not saved: stash takes the disk state; the
  prompt says unsaved changes are not stashed, or asks to save first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `A-p` pop | `A-P` pop | `A-p` toggles the preview in every picker; decided by the maintainer's "make the best" |
| Unsaved documents: the prompt says so, or asks to save first | Refused with `save or close modified files first`, as a branch switch; apply and pop too | The files change on disk under the unsaved text |
| `stash pop` / `drop` by the row's index | The job finds the stash's index again by its commit | A stash made or dropped meanwhile would make them take another one |
| — | Stash, apply and pop refused while files are conflicted | Git refuses too, and conflicts found afterwards are then the stash's |
| — | The preview lists the changed files before the diffs; `diff_line` tells the header lines of a later file | A stash's diff has several files, whose `---` / `+++` lines read as changes |
| The switch error names `space g z` | Names the keys bound to `git_stash`, else `:git_stash` | The keys can be bound anew |
| — | `FileDomain::request_git_preview` split out of `file_request` | Clippy's line limit |
| — | Three command palette snapshots show the two new commands in their count | The count of commands changed |

## Status

Done in 0.13.48 (untagged). `cargo nextest run -p glyph-git -p
glyph-editor -p glyph` passes in the dev container, `-p glyph-ui -p
glyph-config` too; `make lint` clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Restoring what was staged (`git stash apply --index`) | The plan names plain `apply`; `--index` fails when the index conflicts and needs a fallback | A new change |
