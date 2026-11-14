# Change 071 Implementation Plan — Conflict resolution (S50, experiment `git`)

Resolve merge conflicts inside Glyph. Conflicted regions of a file
(git's `<<<<<<<` / `|||||||` / `=======` / `>>>>>>>` markers) are
drawn as colored blocks with their sides labelled; commands go between
conflicts and take ours, theirs, both or the base for the conflicts
under the selections, as one undoable edit; a saved file with no
markers left is staged as resolved. The status line shows when a
merge, rebase, cherry-pick or revert is in progress, and two commands
continue or abort it. Neither oyui nor our earlier plans cover this
(oyui lists `git mergetool` as planned). Part of the experiment `git`
([067](067-git-status-picker.md), [055](055-phase-5-git.md)).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [067](067-git-status-picker.md), [068](068-git-commit.md),
[061](061-diff-signs.md), [ui.md](../../architecture/ui.md).

## Scope recap

In scope:

- **Conflict parsing** (`glyph-editor`, pure, `conflict.rs`): regions
  of a document's text from marker lines at a line start, marker size
  7 (git's default `conflict-marker-size`): `<<<<<<< <label>`, an
  optional `||||||| <label>` (diff3 / zdiff3 style), `=======`,
  `>>>>>>> <label>`. `Conflict { whole, ours, base: Option, theirs,
  labels }` in line ranges. An unclosed or out-of-order marker ends
  parsing of that region (it is plain text). Parsed only for documents
  whose file `git status` reports unmerged (`u` entries, 067's
  parser), re-parsed on each edit for the edited lines' region.
- **Drawing** (`glyph-ui`): marker lines dimmed (`comment` color) with
  their labels shown as a badge after the marker (`ours: HEAD`,
  `theirs: feature/x`, `base`); line backgrounds over each side:
  `conflict-ours-background` (blue 12 %), `conflict-theirs-background`
  (mauve 12 %), `conflict-base-background` (overlay 10 %); a `!` in
  the diff column (061) in `conflict` (peach) on every line of a
  conflict; scrollbar ticks in `conflict`, before diff ticks. With
  `git_diff` off the column is not there and only backgrounds and
  ticks show.
- **Commands** (registry, `exp_git_conflict_<action>`, no default
  keys), on every conflict touched by a selection, one transaction:
  - `exp_git_conflict_next`, `exp_git_conflict_prev` (count, jump
    list, as hunk motions in 062);
  - `exp_git_conflict_ours`, `_theirs`, `_base` (a conflict without a
    base section: `no base in this conflict`), `_both` (ours then
    theirs), `_both_reverse` (theirs then ours);
  - after the edit the selections cover the kept lines; message
    `resolved N conflicts, M left`.
  
  Whole file: select all (`%`) first; no separate command.
- **Resolved on save**: when a document of an unmerged file is saved
  with no conflict left, the binary runs `git add -- <path>`; message
  `<name> resolved`; a save with markers left says `<name>: N
  conflicts left`. Bases and the status picker refresh.
- **Operation state**: the git dir is checked on each refresh (056):
  `MERGE_HEAD` → merging, `rebase-merge/` or `rebase-apply/` →
  rebasing (`n/m` from `msgnum`/`end`), `CHERRY_PICK_HEAD`,
  `REVERT_HEAD`. The status line shows `MERGING`, `REBASING 2/5`,
  `CHERRY-PICKING`, `REVERTING` after the branch (070) in
  `conflict` color.
- **Continue and abort**:
  - `exp_git_continue`: conflicted files left: `resolve conflicts
    first: <path>`; merging, cherry-pick, revert: opens the commit
    message document of 068 (draft from `MERGE_MSG`); rebasing: `git
    rebase --continue` with `GIT_EDITOR=true` (keeps each message), and
    a next conflicting step shows `rebase stopped: N conflicted files`;
  - `exp_git_abort`: asks `abort the merge? (y/n)` (rebase, etc.), then
    `git merge --abort` / `rebase --abort` / `cherry-pick --abort` /
    `revert --abort`; modified (unsaved) documents in the repository
    refuse it first, since abort rewrites files; open documents reload
    after (disk check).
- **Theme keys** `conflict`, `conflict-ours-background`,
  `conflict-theirs-background`, `conflict-base-background` in
  `config.md`.
- **Docs**: `editing-model.md`, `ui.md`, `git.md`, `config.md`,
  `CHANGELOG.md`.

Out of scope:

- Starting merges or rebases from Glyph: pull is fast-forward only
  (069) and no merge command is planned, so today conflicts come from
  outside (another tool, a merge left from before). A plan for merge
  and rebase commands would make this the main path.
- A three-pane merge view (local | result | remote), as IntelliJ and
  git-pincer; the inline blocks are the agreed style (no two-panel
  views).
- Binary-file conflicts (take ours / theirs of a whole file with
  `git checkout --ours/--theirs`): later change.
- Re-creating conflict markers (`git checkout -m`).

## Sources of truth

- `git-merge(1)` "How conflicts are presented" (markers, diff3,
  zdiff3), `gitattributes(5)` `conflict-marker-size`,
  `git-rebase(1)`, `git-cherry-pick(1)`, `git-revert(1)`; git dir
  state files (`MERGE_HEAD`, `rebase-merge/msgnum`, `end`).
- Zed and VS Code inline conflict decorations; IntelliJ resolver for
  the command set (accept ours, theirs, both).
- oyui (github.com/emilien-jegou/oyui): conflicts planned there, not
  done; nothing taken.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Style | Inline on the real text, markers kept as lines | Matches the inline diff the maintainer chose; the file stays editable for hand merges |
| Source of conflicts | Markers in the buffer, only for files git reports unmerged | What git wrote is what the user edits; no marker-like text in normal files is ever treated as a conflict |
| Commands on selections | Yes, no "all" variants | `%` then the command covers the whole file, as other selection commands |
| Mark resolved | `git add` on a save with no markers left | The step people forget; PhpStorm does the same |
| Continue / abort | Included, abort confirmed | Without them a conflict cannot be finished without a terminal |
| Experiment | Part of `git` | 055 |
| Version bump | Patch, `0.3.23`, untagged | Experiment work |

## Files created / modified

Created:

- `crates/glyph-editor/src/conflict.rs`
- `docs/plans/changes/071-git-conflicts.md` (this file)

Modified:

- `crates/glyph-editor/src/commands.rs`, `document.rs`, `request.rs`
- `crates/glyph-ui/src/pane.rs`, `gutter.rs`, `scrollbar.rs`,
  `status_bar.rs`
- `crates/glyph-config/src/theme.rs`
- `crates/glyph-git/src/` (operation state, continue / abort args)
- `crates/glyph/src/git.rs`, `disk.rs`, `app.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `git.md`, `config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Parsing and drawing

1. Marker parser with diff3 base; unmerged gate; incremental re-parse.
2. Backgrounds, badges, `!` marks, ticks, theme keys.

## Phase B — Commands and resolve

1. Navigation and take commands.
2. Stage on save without markers.

## Phase C — Operations

1. State detection and status line.
2. Continue and abort.
3. Docs, changelog, version, roadmap, plan status.

## Tests

- Parser: two-way and diff3 conflicts, several in a file, CRLF, an
  unclosed marker, markers not at a line start, a file not unmerged
  (no conflicts), labels.
- Commands: text + selections + command → text + selections for ours,
  theirs, base, both, both reverse; several conflicts; undo restores.
- Binary in a temporary repository: make a merge conflict, resolve with
  commands, save stages it, `exp_git_continue` commits with the merge
  message; a rebase with two conflicting steps continues through both;
  abort after confirmation restores the branch; unsaved document
  refuses abort.
- Scene snapshots: conflict blocks with and without base, status line
  states.
- `make ci`.

## Definition of done

- Conflicts show, resolve, stage and finish as above.
- Version `0.3.23`, `CHANGELOG.md` `## [0.3.23] - <date> (untagged)`
  under **Added**: "**Experimental:** merge conflicts are shown inline
  with commands to take ours, theirs, both or the base
  (`exp_git_conflict_*`); saving a file without conflicts stages it;
  `exp_git_continue` and `exp_git_abort` finish or abort a merge,
  rebase, cherry-pick or revert."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `rebase --continue` with `GIT_EDITOR=true` keeps messages; a
  `reword`/`edit` step of an interactive rebase started elsewhere stops
  as git does and shows git's message.
- Custom `conflict-marker-size` attributes change marker length;
  read through `git check-attr conflict-marker-size` per file if a
  test repository shows it matters, else documented as a limit.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.23` | `0.5.13` | The plan predates the 0.4 and 0.5 releases; one patch step from 0.5.12 |
| A `!` in the diff column on every conflict line | A 3 px `conflict` bar over the whole conflict in the diff column, drawn over the hunks' marks there | The column is 4 px and holds bars only; no glyph fits. The maintainer asked for the best option |
| Badge `ours: HEAD`, `theirs: feature/x`, `base` | Badge `ours`, `base`, `theirs` after the marker line; the label stays on the line, dimmed | The label would show twice. The maintainer asked for the best option |
| Re-parse the edited lines' region on each edit | The whole document once per edited version, only for unmerged files | A line scan; no region bookkeeping that could drift. The maintainer asked for the best option |
| Unmerged from `git status` `u` entries (067's parser) | `CONFLICTED_ARGS` (`diff --name-only --diff-filter=U`) on each refresh, keeping the path git knows the file by | No untracked-file scan on every refresh; the path is what `git add` takes |
| `crates/glyph-editor/src/conflict.rs` | `git_conflict.rs` in `glyph-editor` and in the binary, `operation.rs` in `glyph-git` | Named as the other git modules; same layering as 068–070 |
| Rebase step from `msgnum` / `end` | Also `rebase-apply/next` / `last`; `rebase-apply/applying` (`git am`) is no rebase | An apply-backend rebase writes those |
| Unsaved documents refuse abort | Also `rebase --continue`; for abort checked before asking and again after | Both rewrite files |
| `GIT_EDITOR=true` | `REBASE_ENV`: also `GIT_SEQUENCE_EDITOR=true`, `GIT_TERMINAL_PROMPT=0` | Nothing may wait for an editor or a terminal |
| Messages as planned | Also `no merge, rebase, cherry-pick or revert in progress`, `no conflicts`, `no conflict here`, `no next conflict`, `no previous conflict`, `not aborted`, `<op> aborted`, `cannot abort the <op>: <line>`, `rebase finished`, `rebase stopped: <line>`, `cannot mark <name> resolved: <line>` | Each outcome says what happened |
| A stage request for the resolved file | 067's `GitStageFiles` with `resolve: Some(<name>)`; `git_files_staged` takes it | Same job, queue and status picker refresh |
| Files: `commands.rs`, `document.rs`, `request.rs`, `disk.rs`, `app.rs` | Also `prompt.rs` (`PromptKind::GitAbort`), `git.rs` and `git_status.rs` in the editor and the binary, `editor.rs`, `experimental.rs` (the `git` line); `document.rs` and `disk.rs` unchanged (the state is in `GitState`; after a rebase step or abort `App::check_files` runs, as after a switch) | Same layering as 070 |
| Binary test: resolve with commands, save stages, `exp_git_continue` commits | Commands, save staging and continue in editor tests; in a temporary repository the jobs: a merge continues to `Commit` with the draft from `MERGE_MSG` (068's commit job does the commit, tested there) | A unit test has no window to run the whole app in |
| `conflict-base-background` overlay 10 % | Overlay 2 `#9399b2` at 10 % | Overlay 0 at 10 % is not visible on the base color |

## Status

Planned 2026-11-07. Implemented 2026-11-14, 0.5.13 (untagged).
Tests: 5 `glyph-git` unit tests (each operation's file, rebase steps
and precedence, `git am`, labels and abort lines, error lines), 5
parser tests (two-way, diff3 and several, CRLF and no trailing break,
unclosed, out-of-order and odd markers, `conflicts_in`), 12 editor
tests (parsed only when unmerged and after edits, status label and
the experiment, each side, an empty side, several in one undo step,
outside a conflict, next and prev with the jump list, save stages,
save with markers left, continue, abort prompt, experiment off), 5 job
tests in temporary repositories (merge continue, abort with unsaved
refusal, rebase through two conflicting steps, rebase abort, busy and
no repository), 1 refresh test (operation and unmerged read, cleared
after `git add` and the commit), 1 scrollbar test, 3 scene snapshots
(two-way with badges and the bar over a hunk, diff3 without the diff
column, the status line operation). `make ci`: fmt, clippy, nextest
(2254 of 2254), doc tests and `cargo deny` pass.

| Deferred | Why | Where it would go |
|---|---|---|
| Merge and rebase commands | Not asked for; pull is fast-forward only | Later change if asked |
| Binary-file conflicts | Rare in text work | Later change if asked |
| Three-pane merge view | Inline style chosen | Not planned |
