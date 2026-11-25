# Change 198 Implementation Plan — Reword a commit from the git log

Change the message of a commit from the git log: `git_log_reword` on a
commit of the current branch opens its message in a message document,
as commit and amend do (change [068](068-git-commit.md)); saving it
rewrites the commit. `HEAD` is amended without the staged changes; an
older commit is rewritten with the commits after it, without touching
the work tree or the index.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#commit) (Commit, Log and
graph), [editing-model.md](../../architecture/editing-model.md#git-log),
changes [059](059-git-log-view.md), [068](068-git-commit.md),
[071](071-git-conflicts.md).

## Scope recap

In scope:

- **`git_log_reword`** (`[git-log]` key `R`): the commit under the
  primary cursor of the focused log view.
- **Refusals**, before the message opens and again when it is saved:
  outside the log `not in the git log`; a commit `HEAD` does not reach
  (`merge-base --is-ancestor <id> HEAD`) `<hash7> is not on the current
  branch`; a merge, rebase, cherry-pick or revert stopped in the
  repository `finish the <operation> first`; a push, pull or fetch
  running in it `<cmd> is running` (070's rule); `HEAD` moved since the
  message opened `the branch moved, reword again`.
- **Pushed commits**: when a remote branch contains the commit
  (`branch -r --contains <id>`), a question `<hash7> is already pushed;
  rewrite it? (y/n)` before the message opens; `n` does nothing.
- **Message document**: `<git dir>/REWORD_EDITMSG` (its own file, so a
  commit draft in `COMMIT_EDITMSG` is kept), opened in the focused
  view: the commit's message, a blank line, then comment lines with
  068's prefix rules (`core.commentChar`, `auto`): `Rewording <hash7>
  on <branch>` (`on a detached HEAD`) and, for an older commit,
  `<n> later commits get new ids`. A reword document already open is
  focused, not written again. Language `git-commit` as 068.
- **Reword on save**: as 068's commit on save. Only comments and blank
  lines: `empty message, not reworded`; the same message after
  stripping: `message unchanged`, nothing run.
  - `HEAD`: `git -c core.commentChar=<prefix> commit --amend --only
    --cleanup=strip -F <file>` (068's environment: hooks, signing and
    identity from the user's config). `--only` with no paths leaves the
    staged changes out of the commit.
  - An older commit: the commits from it to `HEAD` (`rev-list --reverse
    --topo-order --parents --ancestry-path=<id> <id>~..HEAD`, or
    `<id>..HEAD` plus `<id>` for a root commit), oldest first; each is
    recreated with `git commit-tree <tree> -p <new parents> -F <message
    file>`, its author name, mail and date passed as
    `GIT_AUTHOR_*` (committer is the user, as a rebase does), the
    message the new one for `<id>` and its own (`cat-file commit`, raw
    bytes) for the rest, `-S` when `commit.gpgSign` is true. Merges
    keep every parent, mapped when rewritten. Then `git update-ref -m
    "reword: <subject>" <HEAD's ref> <new> <old>`: the old value check
    makes a branch moved meanwhile fail instead of being overwritten.
    The trees do not change, so the work tree, the index and staged
    changes stay as they are and no conflict can happen.
- **Outcome**: the document closes (kept if edited since the save),
  `reworded <hash7> <subject>` (`reworded <hash7>, <n> commits
  rewritten`); failure keeps it, `reword failed: <first stderr line>`,
  whole stderr at `warn`. Then the bases, heads and the log are read
  again (068's follow-up), the log cursor going to the new commit (old
  id mapped to new for the views on the old one). The loader says
  `rewording`.
- **Docs**: `git.md` (new `### Reword`), `editing-model.md` (git log
  keys), `keymap.md` (`[git-log]` table), `CHANGELOG.md`.

Out of scope:

- Rewording commits not on the current branch, several commits at
  once, squash, fixup, reorder, drop (interactive rebase).
- Moving other local branches that contain the rewritten commits.

## Sources of truth

- `git-commit(1)` (`--amend --only`), `git-commit-tree(1)`,
  `git-update-ref(1)` (old value), `git-rev-list(1)`
  (`--ancestry-path=<commit>`, git 2.38), `git-rebase(1)` (committer of
  rewritten commits).
- 068's message document and commit job; 071's operation reading;
  069's busy roots; 071's `(y/n)` question.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer; the git log is core since change 112 |
| Which commits | Any reachable from `HEAD` | Maintainer's answer; rewording only `HEAD` leaves the common typo in an older commit to the terminal |
| `HEAD` | `commit --amend --only` | Runs the user's hooks and signing like any commit; `--only` keeps staged changes out, which plain `git_commit_amend` would take in |
| Older commits | `commit-tree` per commit, then `update-ref` with the old value | Trees are unchanged, so no work tree, index or conflict handling; merges kept; atomic and refused if the branch moved. `git rebase -i` with a scripted editor needs a clean work tree (or autostash), linearizes merges unless `--rebase-merges` and can stop half way |
| Hooks of the rewrite | Not run (`commit-msg`, `post-rewrite`) for older commits | `commit-tree` runs none; named in the risks; rebase would run them but costs the above |
| Committer | The user, now | What rebase and amend do; the author is kept |
| Pushed commits | Ask first | Rewriting shared history is the one dangerous case; a yes is enough, as git allows it too |
| Message file | `REWORD_EDITMSG` in the git dir | Keeps the commit draft of 068; git ignores unknown files there |
| Key | `R` in `[git-log]` | Free there (it edits text elsewhere, the log refuses it); "rename" of a commit |
| Version bump | Next patch, untagged | New backwards compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/198-git-log-reword.md` (this file)
- `crates/glyph-git/src/reword.rs` (args, `rev-list` parsing, raw
  commit message and author reading, the template)
- `crates/glyph-editor/src/git_reword.rs` (command, refusals, the
  question, the message document, save)
- `crates/glyph/src/git_reword.rs` (jobs)

Modified:

- `crates/glyph-git/src/lib.rs`, `commit.rs` (shared template parts)
- `crates/glyph-editor/src/lib.rs`, `request.rs`
  (`Request::GitRewordMessage`, `Request::GitReword`), `git_log.rs`
  (cursor mapping), `git_commit.rs` (save routing), `keymap.rs`
  (default `[git-log]` key)
- `crates/glyph/src/app.rs`, `git.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/git.md`, `editing-model.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Pure parts

1. `glyph-git`: `--amend --only` args, ancestry list args and parser,
   raw commit reading (tree, parents, author, message bytes),
   `commit-tree` and `update-ref` args, template text.

## Phase B — Command and message document

1. `git_log_reword`, refusals, pushed question, message document
   opening (reusing 068's path routing for save).

## Phase C — Jobs

1. Message job, `HEAD` amend job, rewrite job, outcome and follow-up,
   cursor kept on the new commit.

## Phase D — Docs

1. Docs, keymap, changelog, version, roadmap, plan status.

## Tests

- `glyph-git` unit tests: args, ancestry parsing (merges, root),
  raw commit parsing (encoding header, multi-line author, no trailing
  newline), template.
- Editor tests: refusals, the question, document reuse, empty and
  unchanged messages, save routing apart from 068's commit.
- Job tests in a temporary repository: reword `HEAD` with staged
  changes kept staged and out of the commit; reword an older commit in
  a linear history and across a merge (trees equal, authors kept,
  parents mapped, work tree and index untouched); root commit; branch
  moved between read and update refused; detached `HEAD`; pushed
  commit detected via a local bare remote.
- `make ci`.

## Definition of done

- Rewording works as above for `HEAD` and older commits; the log shows
  the new message with the cursor on it.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` under **Added**: "`git_log_reword`
  (`R` in the git log) changes the message of a commit on the current
  branch; later commits are rewritten, the work tree and staged
  changes stay."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `commit-tree` and `commit.gpgSign`: check whether it honours the
  config itself; signing many commits may prompt once per commit.
- `--ancestry-path=<commit>` needs git 2.38; older git needs the plain
  `--ancestry-path <id>~..HEAD` with a root case.
- Commits with `encoding` headers or non-UTF-8 messages: messages of
  the later commits pass through as raw bytes.
- No `commit-msg` / `post-rewrite` hooks for older commits; a project
  relying on them (Gerrit `Change-Id`) keeps the old trailer since the
  message text is kept, but the hook does not run on the new text.
- Long branches (thousands of commits after the target): one
  `commit-tree` process each; measure, and batch with `fast-import` if
  slow.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `commit --amend --only` | With `--allow-empty` and `i18n.commitEncoding=UTF-8` | Git refuses to amend a commit that changes nothing; the file is UTF-8 whatever the config says |
| `rev-list … --parents --ancestry-path=<id> <id>~..HEAD`, `<id>..HEAD` for a root | `--ancestry-path <id>..HEAD` with `<id>` put first, parents from the commit objects | `<id>~` is only the first parent: on a merge it lists the merged side too. One form for roots and merges, works before git 2.38 |
| `cat-file commit` per commit, `-F <message file>` | `cat-file --batch`, 256 commits a call; message on stdin | One process less per commit, no files |
| Raw message bytes | `i18n.commitEncoding` set to each commit's `encoding` header | `commit-tree` would drop the header; a non-UTF-8 message without one is still converted by git (known limit) |
| `branch -r --contains` | `for-each-ref --count=1 --contains` over `refs/remotes` | Plumbing, stops at the first |
| `HEAD` moved refuses | Another branch at the same commit refuses too | The message names the branch it rewrites |
| Open document focused | `already rewording <hash7>` for another commit; a document on the file not from a reword is closed, modified it refuses | Saving must not give one commit another's text |
| Log cursor mapped | Also for later commits, the place the log was left without a view, and a reload landing before the outcome | The message document covers the log's view, and the git dir watcher can reload first |
| `lib.rs`, `request.rs`, `git_log.rs`, `git_commit.rs`, `keymap.rs` | Also `default_keymap.toml` (in place of `keymap.rs`), `prompt.rs`, `breadcrumbs.rs`, `editor.rs`, `project.rs`, `status_bar.rs`, `activity.rs`, `app/ssh.rs`, `profile.rs` | Prompt kind, `reword` in the status line and breadcrumbs, loader label, job kind |

## Status

Done 2026-11-25, 0.11.47 (untagged). `commit-tree` does not read
`commit.gpgSign`, so `-S` is passed. About 3 ms a rewritten commit (500
in 1.5 s in the dev container), so no `fast-import`.

| Deferred | Why | Where it would go |
|---|---|---|
| Squash, fixup, reorder, drop | Interactive rebase, not asked for | Later change if asked |
| Moving other branches containing the commit | Not asked for; git's rebase does not either | Later change if asked |
