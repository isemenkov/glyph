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
| Version `0.3.20` | `0.5.6` | The plan predates the 0.4 and 0.5 releases; one patch step from 0.5.5 |
| Code in `glyph/src/git.rs`, `disk.rs`, `document.rs` (a flag) | New `git_commit.rs` in `glyph-git`, `glyph-editor` and `glyph`, as 067's `git_status.rs`; the editor's commit state names the message document by id; the commit starts from `App::saved` | Same shape as the status picker; no document field for one experiment |
| A draft is any non-comment text in an existing file | Not when it is `HEAD`'s message | Git leaves the last message in `COMMIT_EDITMSG` after every commit, so it would show up as a draft each time |
| `git commit --cleanup=strip -F` | `git -c core.commentChar=<prefix> commit …` | Under `auto` git picks a prefix no line starts with, which would keep the comment lines written with `#` |
| Calls with `glyph_git::ENV` | `COMMIT_ENV`: only `GIT_TERMINAL_PROMPT=0` | Hooks run in the user's locale (`LC_ALL=C` would change their output and tools) |
| — | Stderr past 64 KiB read and dropped, for every call | A hook writing much would block on a full pipe; the commit has no time limit |
| Empty message found by git | Checked before running `git commit` | No hook runs for a message that cannot commit |
| Conflicts checked during a merge, cherry-pick or revert | Checked for every commit | `git stash pop` leaves conflicts without `MERGE_HEAD` |
| "A second write waits" | It waits, and is dropped when the running commit commits | Its message was the one just committed; running it would commit again |
| — | A pending quit waits for a running commit; a failed commit cancels it | `:wq` on the last view would otherwise exit before the commit, or hide its failure |
| — | Files checked against the disk after a commit | Git rewrites `COMMIT_EDITMSG` during a commit; the next save would see a changed file |
| `amending <hash7>` | `Amending <hash7>`; `No staged changes` when none; `Committing on a detached HEAD` | Same form as `Committing on <branch>`; plan did not name the empty and detached cases |
| `commit` as language name, not path | `commit` in the status line's file name slot; the language slot shows the language as usual | Reading of the plan line: the path is what is replaced |
| Language `git-commit` when configured | The language named `git-commit` in `languages.toml`, whatever its file types | Grammars are built in; the name is how the user configures it |

## Status

Implemented 2026-11-14, 0.5.6 (untagged). Tests: 11 binary tests in a
temporary repository (template, comment char, draft kept and git's
leftover not, amend message only and with staged changes, empty message,
`pre-commit` and `commit-msg` failures, a hook writing 300 KB, first
commit, merge with conflicts), 10 `glyph-git` unit tests, 12 editor
tests, 1 status bar test. `make ci`: fmt, clippy, doc tests and `cargo
deny` pass; nextest 2153 of 2154, the failure being
`git_stage::staging_every_hunk_stages_the_text_and_unstaging_every_hunk_gives_head`,
a proptest case that fails on master too (change 066's hunk matching),
fixed in change [093](093-hunk-matching-slides.md).

| Deferred | Why | Where it would go |
|---|---|---|
| `--no-verify`, author, sign-off options | User config covers the common cases | Later change if asked |
| A `git-commit` grammar | No grammar for it is built in | A grammar change |
