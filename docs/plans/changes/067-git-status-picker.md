# Change 067 Implementation Plan — Git status picker (S46, experiment `git`)

A picker over every changed file of the repository, so the user sees
what changed without opening files: staged and unstaged marks, new
(untracked), deleted, renamed and conflicted files. Enter opens a file
(with its inline changes shown when `git_diff` is on); keys in the
picker stage or unstage the whole file, untracked files included, or
everything. First step of the experiment `git` (repository workflow:
status, commit, sync, branches; change [055](055-phase-5-git.md)). A
file explorer with git marks is a later, separate change.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [056](056-git-backend.md), [066](066-stage-hunks.md),
[081](081-picker-foundation.md) (cells, actions, marks, preview,
resume, query history),
[editing-model.md](../../architecture/editing-model.md#pickers).

## Scope recap

In scope:

- **Experiment** `"git"` in `EXPERIMENTS`, row in `config.md`. Its
  commands are `exp_git_<action>`; `exp_git_diff_*` and `exp_git_log_*`
  stay with their own experiments (`Experiments::of_command` takes the
  longest matching name).
- **Command** `exp_git_status`: for the repository of the focused
  document (else of the working directory) runs `git status
  --porcelain=v2 -z --untracked-files=all --renames` (a read:
  `GIT_OPTIONAL_LOCKS=0`) and opens `PickerKind::GitStatus { root }`.
  No repository: `not a git repository`; clean: `no changes` and no
  picker.
- **Rows** as 081's cells, columns `[up_to(1), up_to(1), path()]`
  (`PickerKind::columns()`): the index letter, the worktree letter
  (git's `M`, `A`, `D`, `R`, `T`, `U`, `?` for untracked, empty for
  none) and the path (matched, cut left), renamed as `old → new`,
  relative to the root; order: conflicted, staged, unstaged, untracked,
  each by path. Three new `CellStyle`s colour the letters: `Added`
  (`diff-added`: `A`, `?`), `Changed` (`diff-changed`: `M`, `R`, `T`)
  and `Deleted` (`diff-deleted`: `D`, `U`) from 061; untracked `??`
  is `Dim`. Only the path cell is matched.
- **Actions** (081's table for `PickerKind::GitStatus`, hint row
  `ret open  C-v/C-s split  tab mark  A-s stage  A-u unstage  A-p
  preview`):

  | Key | Label | Does | Marks | Stays open |
  |---|---|---|---|---|
  | `ret` | open | open the file (a deleted file: `deleted in the work tree`); with `git_diff` on its view shows changes (`exp_git_diff_toggle` on) | Many (selected in view, rest as tabs) | no |
  | `C-v` / `C-s` | split | as `ret` into splits | Many | no |
  | `A-s` | stage | stage the rows' files | Many | yes |
  | `A-u` | unstage | unstage the rows' files | Many | yes |

  "Everything" is `A-a` (081's mark-all) then `A-s` or `A-u`. A
  `stays_open` action re-runs status (`rebuilt` for this kind asks the
  worker; rows replace the items as a resumed file list's chunk does),
  keeping query, selection and marks by path.
- **Preview** (the diff preview 081 deferred here): `Preview::Diff {
  root, path, staged }` read on a worker as `git diff --no-color
  [--cached] -- <path>` (staged when the row has only index changes,
  else the worktree diff; an untracked file shows its text as 081's
  `Preview::File`), through 081's preview job, cache and generations;
  drawn as a text with `+` lines in `diff-added`, `-` lines in
  `diff-deleted` and `@@` lines `Dim`, a third from the top at the
  first hunk. Toggled and scrolled with 081's keys.
- **Resume and history**: `space .` re-runs status and puts back
  query, selection and marks by path; queries kept under
  `git-status` in 081's history.
- **Stage / unstage a file**:
  - open document with unsaved edits: its current text is staged by
    066's blob write (whole text), so staging matches what is shown;
  - otherwise `git add -- <path>` (also stages deletions and untracked
    files), conflicted files too (marks them resolved, as `git add`);
  - unstage: `git restore --staged -- <path>`; a file not in `HEAD`:
    `git rm --cached --quiet -- <path>`.
  - All: `git add -A` / `git restore --staged .` (`git rm -r --cached
    .` on a repository without commits), after staging open modified
    documents' texts as above.
  - Errors: `cannot stage <path>: <first stderr line>`.
  - After each write the bases of open documents refresh (056).
- **Stage by pattern** (idea from oyui's `:add **/*md`): typed commands
  `:exp_git_add <glob>` and `:exp_git_unstage <glob>` (also in the
  palette). The glob is git's own pathspec magic, `:(glob)<glob>`
  relative to the repository root (`*` within a directory, `**`
  across), so no glob crate is needed: `git status --porcelain=v2 -z
  -- ':(glob)<glob>'` lists the matching changed files, then each is
  staged or unstaged by the file rules above (open modified documents
  by their shown text). Message `staged N files` / `unstaged N files`,
  or `no changed file matches <glob>`.
- **Parser** in `glyph-git`: porcelain v2 entries (ordinary `1`,
  renamed `2`, unmerged `u`, untracked `?`, ignored skipped), split at
  any byte.
- **Docs**: `editing-model.md` (pickers, experimental commands),
  `git.md`, `config.md`, `CHANGELOG.md`.

Out of scope:

- Discarding whole files (dangerous; hunk revert exists).
- A panel (on change [080](080-panels.md)'s docks) or file explorer
  view (later change).
- Ignored files.

## Sources of truth

- `git-status(1)` porcelain v2 format; `git-add(1)`, `git-restore(1)`,
  `git-rm(1)`; `gitglossary(7)` pathspec magic `glob`.
- oyui (github.com/emilien-jegou/oyui): bulk staging by glob, idea
  only.
- Picker keys and kinds (change 037), 066's blob staging.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | New `git` for status, commit, sync, branches (067–070) | Maintainer agreed; repository writes tried apart from the diff view |
| What decides keeping it | Promoted after daily use shows the whole flow (status, stage, commit, push, pull, switch) needs no terminal and never surprises (unexpected merge, lost staging, lost unsaved text); else changed or removed | Process rule |
| Where the list lives | A picker | Maintainer: no panels for now; file explorer later |
| Picker keys | `A-s` stage, `A-u` unstage as 081 actions on marked rows; all by `A-a` then one of them | 081 made `A-a` mark-all; explicit stage / unstage on marks replaces the stage-all toggle and never guesses the direction for a mixed selection |
| Diff preview | `Preview::Diff` through 081's preview job | 081 deferred diff previews to this change; one preview path and cache |
| Unsaved documents | Stage the shown text | Same rule as hunks (066); staging never takes stale disk text silently |
| Pattern staging | `:exp_git_add` / `:exp_git_unstage` with git's `:(glob)` pathspec | Maintainer approved the idea from oyui; git matches, so no new dependency and the same rules as `git add` |
| Version bump | Patch, untagged; the next patch at landing | Adding an experiment is a patch |

## Files created / modified

Created:

- `crates/glyph-git/src/status.rs`
- `docs/plans/changes/067-git-status-picker.md` (this file)

Modified:

- `crates/glyph-config/src/experimental.rs`
- `crates/glyph-editor/src/picker/` (`mod.rs` `GitStatus` kind and
  columns, `item.rs` `CellStyle::{Added, Changed, Deleted}`,
  `action.rs` its table, `preview.rs` `Preview::Diff`), `pickers.rs`
  (rows, actions, rebuild, resume), `commands.rs`, `request.rs`
- `crates/glyph-ui/src/picker.rs` (the three cell colors, diff line
  colors)
- `crates/glyph/src/preview.rs` (the diff read)
- `crates/glyph/src/git.rs`, `app.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `git.md`, `config.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Parser and picker

1. Experiment entry; porcelain v2 parser.
2. Picker kind, rows, order, open.

## Phase B — Staging keys

1. `A-s`, `A-u` on marked or selected rows with the rules above;
   refresh keeping query, selection and marks.
2. Diff preview; resume.
3. `:exp_git_add`, `:exp_git_unstage`.
4. Docs, changelog, version, roadmap, plan status.

## Tests

- Parser: each entry kind, rename with old path, spaces and newlines in
  names, split at every byte.
- Picker: order, cells and styles, open (several marked as tabs),
  deleted row message, `A-s` / `A-u` on marks and on the selected row,
  `A-a A-s` staging all, the action table's keys unique and none of
  081's picker keys; the diff preview (staged, worktree, untracked),
  `space .` re-running status.
- Binary in a temporary repository: stage and unstage modified,
  untracked, deleted, renamed and conflicted files; stage all; a
  modified open document stages its shown text; repository without
  commits; `:exp_git_add **/*.md` stages only Markdown files in every
  directory, `:exp_git_unstage docs/*` only files directly in `docs`,
  a pattern matching nothing gives the message.
- Experiment off: `exp_git_status` not registered.
- `make ci`.

## Definition of done

- The picker lists changes as `git status` does and stages and
  unstages files as above.
- Version raised one patch, `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "**Experimental:** `[experimental] git =
  true` adds `exp_git_status`, a picker of changed files with their
  diff previewed that stages and unstages them (`A-s`, `A-u`, on marked
  rows too), and `:exp_git_add` / `:exp_git_unstage` by glob."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `git status` with `--untracked-files=all` in a repository with huge
  untracked trees (build output not ignored) is slow; status runs on a
  worker, and the picker shows rows as they come if it passes 200 ms.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `git status --porcelain=v2 -z --untracked-files=all --renames` | `--branch` added | `# branch.oid (initial)` tells a repository without commits in the same call, which unstaging needs |
| Unstage a file not in `HEAD` with `git rm --cached --quiet` | `git restore --staged` for every file while `HEAD` names a commit (it drops entries not at `HEAD`); `git rm --cached -f --quiet` only without commits | `rm --cached` refuses a file with staged and unstaged changes (`AM`) without `-f`; `-f` is safe with `--cached`, which keeps the file |
| Stage all as `git add -A` / `git restore --staged .` after the open documents' texts | `A-a A-s` stages the marked rows in one `git add --pathspec-from-file=-` (paths NUL-separated on stdin), then writes the open documents' texts | `git add -A` after the texts would overwrite them with the disk text; the rows are what the user sees, so files appearing since are not staged |
| Per-file error `cannot stage <path>: …` | One call for all files without a text; when it fails each file is tried alone to name the failing one | One process for hundreds of rows, the message still names the file |
| Picker shows rows as they come past 200 ms | The picker opens once the whole status is read; `StatusReader` reads in pieces for a later stream | Showing partial rows needs the job to stream and the picker to settle late rows; left until a slow status shows up in use, noted in git.md's known limits |
| `Preview::Diff { root, path, staged }` | `old` added; `git diff --no-color --no-ext-diff -M [--cached] -- <path> [<old>]` | Without the old path a staged rename shows as a new file; `-M` and `--no-ext-diff` keep the preview independent of `diff.renames` and external diff tools |
| Diff drawn with `+` / `-` / `@@` colors | Also no line numbers and no current-line band; header lines before the first hunk dim | Line numbers of the diff text mean nothing there |
| Unstage rules for conflicted and untracked rows unspecified | Untracked rows and rows without index changes are left out; a conflicted file is not unstaged (`cannot unstage a conflicted file`) | `restore --staged` would drop the conflict stages; untracked paths make it fail |
| Messages for the picker unspecified; glob `no changed file matches <glob>` | `staged N files` / `unstaged N files` for the picker too; `no staged file matches <glob>` when matches have nothing staged | Same wording on both paths |
| Glob through `:(glob)` | The glob read runs with `GIT_LITERAL_PATHSPECS=0` (`GLOB_ENV`) | Every other call sets literal pathspecs, which turns the magic into part of the path |
| One row per status entry | A file deleted in the index and untracked (`git rm --cached`) is one `D?` row | Rows are keyed by path for marks and selection |
| Files modified as listed | Also created `crates/glyph-editor/src/git_status.rs`, `crates/glyph/src/git_status.rs`, `crates/glyph-editor/tests/git_status.rs`; modified `glyph-editor` `editor.rs`, `typed.rs`, `lib.rs`, `git_diff.rs` (`file_bytes` shared), `picker/rank.rs` (path bonuses), `tests/commands.rs`, `glyph` `main.rs`; `app.rs` gained `apply_settings` and two helpers to stay under the function length lint | The state and jobs got modules of their own as the git log's did |

## Status

Implemented 2026-11-14 as 0.5.5 (untagged); `make ci` passes.

Planned 2026-11-07. Amended 2026-11-13 for change 081: rows as cells,
`A-s` / `A-u` as actions on marked rows (`A-a` is 081's mark-all, so
stage-all became `A-a A-s`), the diff preview, resume and history.

| Deferred | Why | Where it would go |
|---|---|---|
| Discard whole file | Dangerous, not asked for | Later change if asked |
| Git marks in a file explorer | File explorer is its own later plan | That change or one after it |
