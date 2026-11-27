# Change 206 Implementation Plan — Commit message leftovers and stale headings

The maintainer reports two faults of `git_commit`: after a couple of
commits the message of an earlier commit shows up again as the start
of the next message, and after pulling or switching to another branch
the commit opens with a stale message instead of the default text.

The first comes from the draft rule: git leaves the last commit's
message in `<git dir>/COMMIT_EDITMSG`, and `write_message` keeps any
non-comment text there as a draft unless it equals `HEAD`'s message.
Once `HEAD` moves by anything other than that commit (a pull, a
checkout, a reword, a rebase), the leftover no longer equals `HEAD`'s
message and is taken as a draft. The second has that cause too, plus
one more: a message document that is still open is only focused, never
written again, so its heading (`Committing on <branch>`) and staged
list stay as they were when it was opened. The maintainer asked to
include refreshing the open message's comment lines.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#commit) (Commit, the
draft rule), [git.md](../../architecture/git.md#watcher) (Watcher)
and change [068](068-git-commit.md).

## Scope recap

In scope:

- **Leftover rule**: text left in `COMMIT_EDITMSG` is a draft only when
  it is not the message of a commit `HEAD` recently pointed to. The
  messages compared are those of the last `REFLOG_DEPTH` (50) entries
  of `HEAD`'s reflog (`git log -g -n 50 --format=%B%x00 HEAD`), plus
  `HEAD`'s own message, which stays the check when the reflog is
  missing or empty (`core.logAllRefUpdates` off). All are compared
  after `strip` with the same prefix as today. A draft from a failed
  attempt (a hook refused it, the document closed unsaved after a
  save) matches no commit and is still kept.
- **Comment block of an open message**: the block Glyph writes below
  the draft (the heading line through the end: `Committing on
  <branch>` / `Committing on a detached HEAD` / `Amending <hash7>`,
  then `Staged:` and the files, or `No staged changes`) is written
  again in the open message document:
  - when `git_commit` or `git_commit_amend` runs while it is open
    (amend switching the heading to `Amending <hash7>` and back);
  - when the message's repository changes while it is open: a watcher
    event for it (`HEAD`, `index`, refs, operation files), or a Glyph
    job that moves `HEAD` or the index (switch, pull, stage, unstage,
    operation), the same points that call `refresh_all` today.
- **What is replaced**: the last line that is a Glyph heading (prefix,
  space, one of the three heading forms) through the end of the text,
  only when every line after it is a comment line or blank. Text above
  it, the user's own comment lines there included, is never touched.
  No heading found (the user removed it, or wrote text below it):
  nothing changes. Same block text: nothing changes (no revision, no
  save).
- **Modified state kept**: the replacement is one sealed revision
  (undo takes it back), selections mapped through it. A document that
  was modified stays modified. One that was unmodified is saved right
  after the refresh with that revision, marked so the save does not
  commit; it reads unmodified again and the file on disk matches.
- **Docs**: `git.md` (Commit: the draft bullet, a refresh bullet;
  Watcher: the message's repository is watched), `CHANGELOG.md`.

Out of scope:

- The draft text itself in an open document: never rewritten, also not
  when switching between commit and amend (amend's starting text is
  `HEAD`'s message only for a newly written document, as today).
- The reword message document (change 198): its heading names a fixed
  commit, nothing to refresh.
- Clearing `COMMIT_EDITMSG` after a commit: git writes it on every
  commit from any tool; the reflog rule covers terminal commits too.
- Merge, cherry-pick and revert drafts: unchanged.

## Sources of truth

- `crates/glyph/src/git_commit.rs` (`write_message`, `draft`, the job
  shape).
- `crates/glyph-git/src/commit.rs` (`Template`, `headed`, `strip`,
  `LAST_MESSAGE_ARGS`).
- `crates/glyph-editor/src/git_commit.rs` (`CommitState`,
  `git_commit_message`, `commit_saved`).
- `crates/glyph-editor/src/editor.rs` (`reload`: one sealed revision,
  selections mapped, `saved` set).
- `crates/glyph/src/app.rs` (`refresh_all` call sites, the save path
  that calls `commit_saved`), the watcher in `crates/glyph/src/git*.rs`.
- git-log(1) `--walk-reflogs`: `-n` counts reflog entries, `%B` is the
  entry's commit message; checked by hand that after a commit and a
  `checkout -b other HEAD~1` the newest `commit:` entry still carries
  the message left in `COMMIT_EDITMSG`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | A fix of existing behaviour |
| How to tell git's leftover from a draft | Compare with the messages of the last 50 `HEAD` reflog entries and `HEAD` | Covers every way `HEAD` moves after a commit (pull, checkout, reword, rebase, terminal commits) with no state of Glyph's own; a failed attempt's text was never committed so it still counts |
| Reflog depth | 50 entries, one call | A few checkouts and pulls between commits fit; cheap, capped by `MAX_ANSWER` |
| Only `commit:` entries | No: every entry | Rebase picks, cherry-picks and merges leave messages too; a real draft never equals a past commit's message |
| Missing reflog | `HEAD`'s message still compared | Today's behaviour stays the floor |
| When the open message refreshes | On `git_commit` / `git_commit_amend` and on every change of its repository while open | The heading and staged list are right whenever looked at, not only after asking again; staging from the status panel shows up at once |
| Which lines are replaced | The last Glyph heading line through the end, only if all after it are comments or blank | The block Glyph wrote is found by its own heading; the user's text and comments above are safe; a block the user broke is left alone rather than guessed at |
| Where the block is computed | A job (`Request::GitCommitComments { seq, repo, amend }`) returns the block text; the editor finds and replaces the block in the current text when the answer arrives | Git calls stay off the UI thread; replacing against the text as it is then avoids a version race with typing |
| Prefix of the refreshed block | The open document's kept prefix | Same prefix the commit strips with (`commit_saved` passes it) |
| Unmodified document after a refresh | Saved at once, the save marked as a refresh so `commit_saved` does not commit | A refresh must not make the buffer ask to be saved on close, and must not commit; writing from the editor keeps buffer and file equal without a disk race |
| Modified document after a refresh | Stays modified, nothing written | The user's unsaved text is theirs to save |
| Undo | The refresh is its own sealed revision | Same as a reload; undo stays truthful about what changed the text |
| Answers in flight | Sequence numbers, only the newest taken; watcher events already debounced (200 ms) | Same as `GitCommitMessage` |
| Watch | The message's repository is watched while the message is open | Its file lives in the git dir, so no open work-tree document may keep the watch; the watcher already keys by repository |
| Shared template code | `Template::comments()` (heading and staged lines) split from `Template::text()` | The new and the refreshed block are the same text by construction |
| Version bump | Next patch, untagged | Fix; no key, command or default users rely on changes |

## Files created / modified

- `crates/glyph-git/src/commit.rs`: `REFLOG_MESSAGES_ARGS`,
  `parse_messages`; `Template::comments`; `block_range(text, prefix)`
  finding the replaceable block (heading forms as constants shared
  with `write_message`); unit tests.
- `crates/glyph/src/git_commit.rs`: reflog messages read in
  `write_message`, `draft` takes the known messages; the heading and
  staged reading split into a helper shared with the new comments job;
  `CommitDone::Comments`; tests.
- `crates/glyph-editor/src/request.rs`: `Request::GitCommitComments`.
- `crates/glyph-editor/src/git_commit.rs`: `CommitState` sequence for
  refreshes, `refresh_commit_comments` (asks), `git_commit_comments`
  (answer: replace, seal, save quietly when it was unmodified),
  `commit_saved` skipping a refresh save; `git_commit` on an open
  message asks for a refresh.
- `crates/glyph/src/app.rs`: the refresh asked after `refresh_all`
  points and watcher events of the message's repository; the request
  routed to `CommitJobs`; `app/ssh.rs` and `activity.rs` list the new
  request beside `GitCommitMessage`.
- Watcher key for the open message's repository (`crates/glyph/src/`
  git watcher module).
- `docs/architecture/git.md`, `docs/roadmap.md` row 206,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Leftover rule

`REFLOG_MESSAGES_ARGS`, `parse_messages`; `write_message` collects the
reflog and `HEAD` messages (a failed reflog read counts as none,
logged at `debug`), `draft` drops a leftover equal to any of them.

## Phase B — Block text and finder

`Template::comments`, `block_range` in `glyph-git` with unit tests;
`Template::text` built from `comments`, output unchanged.

## Phase C — Comments job

`Request::GitCommitComments`, the job reading `HEAD`, branch, staged
and sequence state as `write_message` does and answering with the
block (or an error, logged at `debug`, nothing changed).

## Phase D — Editor refresh

Asking on `git_commit` with an open message and on repository changes;
applying the answer as one sealed revision; the quiet save of an
unmodified document and `commit_saved` ignoring it.

## Phase E — Triggers, watch, docs, version

App call sites, watcher key, `git.md`, changelog, version, roadmap
row.

## Tests

- `parse_messages`: several messages, a multi-line one, empty output.
- `block_range`: each heading form; user comments above kept; text
  below the block gives none; no heading gives none; the last heading
  wins when the draft quotes one above; another prefix.
- Leftover (binary crate, real repositories):
  - existing `the_last_commits_message_left_by_git_is_not_a_draft`;
  - commit, check out another branch at an older commit, stage: empty
    draft;
  - commit, move `HEAD` with `commit-tree` + `update-ref` (no
    `COMMIT_EDITMSG` write), stage: empty draft;
  - two commits in a row, then a third message: empty draft;
  - `core.logAllRefUpdates false`: the `HEAD` check still applies;
  - existing failed-attempt and failing-hook tests still keep drafts.
- Comments job: block after a branch switch names the new branch;
  amend gives `Amending <hash7>`; unstaged everything gives `No staged
  changes`.
- Editor (`crates/glyph-editor/tests/git_commit.rs`):
  - an open unmodified message gets the new block, reads unmodified, a
    `Save` is asked and its finish does not ask for `GitCommit`;
  - an open modified message gets the new block and stays modified, no
    `Save`;
  - typed text above the block and the cursor in it are kept; undo
    takes back only the refresh;
  - a stale answer (older sequence) is dropped; an unchanged block
    makes no revision;
  - `git_commit_amend` on an open commit message asks a refresh with
    `amend: true`;
  - a message without a heading is left as it is.

## Definition of done

- Phases A–E landed; `make ci` passes.
- Version raised one patch in `Cargo.toml` (and `Cargo.lock`), a
  `## [x.y.z] - YYYY-MM-DD (untagged)` entry under Fixed.
- `git.md` describes the reflog rule, the refresh and the watch.
- Roadmap row 206 filled with status and version.

## Open risks to watch during implementation

- The quiet save racing a real save (`:w` right as a refresh lands):
  the refresh marks only the revision it saved; a user save of a later
  revision commits as before. Test both orders.
- A refresh while `:wq` waits for the commit: no refresh is asked while
  a commit runs (`CommitJobs::busy`), the commit's own outcome closes
  the document.
- The message's repository watch when the work tree has no open
  document: the watch goes when the message closes.
- Reflog size: `-n 50` bounds the walk; check the call stays fast on
  this repository.
- Worktrees: `HEAD`'s reflog and `COMMIT_EDITMSG` are per worktree;
  running in `repo.root` picks the right ones.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Request::GitCommitComments { seq, repo, amend }` | Also carries `comment` | The job builds the block with the open document's kept prefix, which only the editor knows |
| `git_commit` on an open message asks a refresh | Asked when its `GitCommitMessage` answer is `Ready` for the open document | A refusal (`nothing staged`) then refreshes nothing, and the refresh takes the `amend` the answer set |
| No refresh while `CommitJobs::busy` | The editor's `CommitState` knows a commit runs (from `commit_saved` to `git_committed`) and asks none, and drops an answer arriving then | Keeps the rule in one place, next to the requests |
| The quiet save marked by the revision it saved | Marked by document; any save asked of it (`save_request`) clears the mark | A `:w` while the quiet save runs is held and dropped as covered by it, so the quiet save's finish must commit then; a revision mark would lose that commit |
| — | The quiet save puts back the status message it replaced (`<name> saved`) | A refresh is not the user's save; the message would say it was |
| `REFLOG_DEPTH` constant | The depth written in `REFLOG_MESSAGES_ARGS` (`--max-count=50`) | A `&[&str]` const cannot format a number in; one place either way |
| `activity.rs` lists the request beside `GitCommitMessage` | Listed with the requests that show nothing | A background refresh must not flash `opening the commit message` in the loader |
| — | `Editor::reload` split into `apply_sealed` and `map_views`, shared with the refresh | The refresh is the same sealed, outside revision as a reload, without its file fields |
| — | `Touched` gets `commit` and `#[allow(clippy::struct_excessive_bools)]` | Four independent flags; the allow is the crate's style for such structs |

## Status

Done in 0.11.55 (untagged); `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
