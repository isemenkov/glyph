# Change 068 Implementation Plan — Commit and amend (S47, experiment `git`)

Commit the staged changes from Glyph, the way git's own editor flow
works but inside the editor: `exp_git_commit` opens a commit message
document, and writing it commits. `exp_git_commit_amend` does the same
starting from the last commit's message. Hooks, signing and the
user's config apply, since `git commit` does the work. Part of the
experiment `git` ([067](067-git-status-picker.md),
[055](055-phase-5-git.md)).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [056](056-git-backend.md),
[files.md](../../architecture/files.md#saving),
[editing-model.md](../../architecture/editing-model.md#editor-state).

## Scope recap

In scope:

- **Commands**:
  - `exp_git_commit`: nothing staged (`git diff --cached --quiet`
    exits 0): message `nothing staged` and nothing opens. Otherwise
    opens the message document.
  - During a merge, cherry-pick or revert (`MERGE_HEAD`,
    `CHERRY_PICK_HEAD` or `REVERT_HEAD` in the git dir) the draft
    starts from `<git dir>/MERGE_MSG`, and committing is refused while
    a conflicted file is left (`resolve conflicts first: <path>`), so
    a merge can be finished from Glyph (change
    [071](071-git-conflicts.md)).
  - `exp_git_commit_amend`: always opens it (amending only the message
    is allowed), filled with the last commit's message (`git log -1
    --format=%B`); a repository without commits: `no commit to amend`.
- **Message document**: a file `<git dir>/COMMIT_EDITMSG` (git's own
  file, so `git commit` from a terminal sees the same draft), opened in
  the focused view, language `git-commit` when a grammar is
  configured, else plain. Content: the draft (empty for a new commit,
  or the amended message), a blank line, then comment lines starting
  with the comment char (`git config core.commentChar`, `#` by
  default): `Committing on <branch>` (or `amending <hash7>`), `Staged:`
  and `git diff --cached --name-status` as `  M path`. A draft left by
  an earlier attempt (non-comment text in an existing file) is kept.
- **Commit on write**: when that document is saved (`:write`, `:wq`,
  `buffer_close` after a save), the binary runs `git commit
  --cleanup=strip -F <git dir>/COMMIT_EDITMSG` (plus `--amend`) as a
  blocking job, stdin null, no timeout, message `committing…` after
  200 ms. Results:
  - success: the document closes, message `committed <hash7>
    <subject>` (from `git log -1 --format=%h%x00%s`), bases refresh;
  - empty message after cleanup: `empty message, not committed`, the
    document stays;
  - a hook or signing failure: `commit failed: <first non-empty stderr
    line>`, the full stderr logged at `warn`, the document stays so the
    message is not lost.
  
  Closing the document without saving commits nothing and keeps any
  saved draft in the file.
- **Status bar** shows `commit` as the document's language name, not
  the path, while it is the message document.
- **Docs**: `editing-model.md`, `git.md`, `CHANGELOG.md`.

Out of scope:

- Commit of unstaged changes (`commit -a`): stage first with 067.
- Signing options, `--no-verify`, author override: the user's git
  config decides.
- Interactive hooks (they get stdin null; a hook waiting on input
  ends when `git` sees end of input).

## Sources of truth

- `git-commit(1)` (`-F`, `--cleanup`, `--amend`), `githooks(5)`,
  `git-config(1)` (`core.commentChar`); git's `COMMIT_EDITMSG`
  convention.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Message entry | A real document, not a prompt line | Multi-line messages with the full editor; same flow as git's editor; the draft survives a failed hook |
| Trigger | Save of the message document | Matches "save and close the editor" of git's flow without a separate confirm |
| File | `<git dir>/COMMIT_EDITMSG` | Git's own draft file; no Glyph-only state |
| Failures | Document stays, first stderr line shown, rest logged | Hook output can be long; the message must not be lost |
| Version bump | Patch, `0.3.20`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/068-git-commit.md` (this file)

Modified:

- `crates/glyph-git/src/` (commit, cached name-status, config args and
  parse)
- `crates/glyph-editor/src/commands.rs`, `document.rs` (message
  document flag), `request.rs`
- `crates/glyph/src/git.rs`, `disk.rs` (after save), `app.rs`
- `crates/glyph-ui/src/status_bar.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `git.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Message document

1. Template, comment char, amend text, draft kept.

## Phase B — Commit job

1. Commit on save, results, close, refresh.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Template: new, amend, custom comment char, existing draft kept.
- Binary in a temporary repository: commit, amend message only, amend
  with new staged changes, empty message, failing `pre-commit` and
  `commit-msg` hooks keep the document, nothing staged, no commits yet
  (first commit works; amend refused).
- `make ci`.

## Definition of done

- Commit and amend work as above.
- Version `0.3.20`, `CHANGELOG.md` `## [0.3.20] - <date> (untagged)`
  under **Added**: "**Experimental:** `exp_git_commit` and
  `exp_git_commit_amend` open a commit message; saving it commits."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- GPG signing with a terminal pinentry fails without a terminal; a
  graphical pinentry works. The failure message says so through git's
  stderr line.
- A long `pre-commit` hook (tests) blocks only the job; the document
  shows `committing…`; a second write while it runs waits for it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-07.

| Deferred | Why | Where it would go |
|---|---|---|
| `--no-verify`, author, sign-off options | User config covers the common cases | Later change if asked |
