# Change 176 Implementation Plan — Current project on the dashboard

The dashboard lists recent projects but leaves the current root out
(`listed(&self.project_root, …)`), and nothing else on it names the
project Glyph has open or its branch. With several projects in use, the
start screen does not say which one this window is in. This change adds
one line under `Glyph <version>`: the open project's root, and its
branch when the root is in a git repository.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#dashboard),
[editing-model.md](../../architecture/editing-model.md#dashboard) and
[git.md](../../architecture/git.md#branches).

## Scope recap

In scope:

- A project line between the version and the menu: `cod-folder`, a
  space, the root as the project rows show it (`~` for `$HOME`), then,
  in a repository, two spaces, a branch icon, a space and the `HEAD`
  label the status line uses (`main`, `(1a2b3c4)` detached, `(no
  commits)` unborn). With `icons = false` the icons and the spaces after
  them are left out.
- Shown only when a project is open: the project root is neither empty,
  `/` nor `$HOME` (the rule `project::recorded_root` uses for recording
  a project).
- The line is information: not a row, never selected, skipped by
  `j` / `k`, digits and the pointer; every key and click works as
  before.
- A `HEAD` read of the project root's repository, independent of open
  documents (at start the dashboard usually has none), kept current
  while a dashboard is open.
- Docs, changelog, version.

Out of scope:

- The merge, rebase, cherry-pick or revert in progress, a modified
  mark, ahead/behind counts: later, if wanted.
- The project or branch in the window title.
- Making the line a row (e.g. `ret` opens the explorer or the switch
  picker).

## Sources of truth

- `crates/glyph-ui/src/dashboard.rs`: `Plan`, `block`, the version
  line, row hit tests.
- `crates/glyph-editor/src/dashboard.rs`: `show_dashboard`,
  `Dashboard`, `root_label`.
- `crates/glyph-git/src/branch.rs`: `Head`, `Head::label`,
  `parse_head_state`; `crates/glyph/src/git.rs`: `discover_in`,
  `read_head`, the `Watched` slots (`watch_log`, `watch_explorer`,
  `kept`), `refresh_all` on focus gained.
- `crates/glyph/src/project.rs`: `recorded_root`'s rule for a usable
  root.
- `SymbolsNerdFontMono-Regular.ttf` and `glyphnames.json` of Nerd Fonts
  v3.5.1 for the branch icon's code point.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer, 2026-11-24) | Asked before the plan |
| Where | One line, centred on its own, right under `Glyph <version>`; the blank line and the menu move one line down | Reads as the dashboard's heading; the rows keep their keys and order |
| Rejected: current project as row 1 of "Recent projects" | — | Running it would do nothing, and it would shift every other project's key |
| Selectable | No | It carries no action; keys and clicks stay as they are |
| When a project is open | Root not empty, `/` nor `$HOME` | Same rule as recording a project; Glyph started in `~` has no project |
| Branch source | A project-level `HEAD` read: `Request::ProjectHead { seq, root }`, the job runs `discover_in(root)` then `read_head`; `Editor::set_project_head(seq, root, head)` takes only the newest answer for the current root | Per-document heads need an open document in the repository; the dashboard usually has none |
| Rejected: the focused document's head | — | Missing at start and after closing the last file, and may be another repository than the project |
| Keeping it current | Read when a dashboard shows and when the root changes under an open one; while one is open its git dir is watched (a third `Watched` slot, `Project`) and a change there, focus gained and a finished branch switch read it again; nothing runs while no dashboard is open | Same triggers as a repository refresh; no cost off the dashboard |
| Before the answer | The path shows at once, the branch part when the read lands | The line's place does not depend on the branch, so nothing moves |
| Narrow window | The branch part is dropped first, then the path is cut from the left after a `…`, as the project rows | The path is what names the project |
| Branch icon | `cod-git_branch` if the bundled face has it (checked against `glyphnames.json` 3.5.1 in Phase B), else `cod-source_control` U+EA68; new `Icon::Branch`, text mark nothing | Codicon family, like the folder |
| Colors | Path in the text color, branch in `git-branch` | Existing theme keys; no new key |
| Errors | `git` missing goes through `Git::failed` (one message, as other git jobs); any other failure logs at `debug` and shows no branch | The dashboard should not report git errors the status line would not |
| Version | Next patch, untagged | New feature, backwards compatible, before 1.0 |

## Files created / modified

Modified:

- `crates/glyph-editor/src/dashboard.rs`: `CurrentProject { label,
  head }`, `Editor::current_project()`, the read request from
  `show_dashboard` and on a root change, `set_project_head`,
  `project_repo()` for the watcher.
- `crates/glyph-editor/src/request.rs` (or where `Request` lives):
  `Request::ProjectHead`.
- `crates/glyph/src/git.rs`: the job, `Watched::Project`, the re-reads
  on a change, focus gained and a finished switch.
- `crates/glyph/src/app.rs`: routing the request, the watch after
  requests (next to `watch_explorer`).
- `crates/glyph-ui/src/dashboard.rs`: the project line in `Plan`,
  shaping and drawing; rows and hit tests one line down when shown.
- `crates/glyph-ui/src/icons.rs`: `Icon::Branch`.
- Tests: `crates/glyph-editor/tests/dashboard.rs`, the `glyph-ui`
  dashboard tests, `crates/glyph/src/git.rs` tests.
- `docs/architecture/ui.md` (Dashboard, Icons table),
  `docs/architecture/editing-model.md` (Dashboard),
  `docs/architecture/git.md` (Branches: the project head),
  `CHANGELOG.md`, `Cargo.toml` version, `docs/roadmap.md`.

## Phase A — Editor state

1. `Editor::current_project() -> Option<CurrentProject>`: `None` for an
   empty, `/` or `$HOME` root; else the root label and the last head
   read for it.
2. `show_dashboard` and a root change under an open dashboard queue
   `Request::ProjectHead` with a new `seq`; `set_project_head` drops
   older numbers and answers for another root, and returns whether it
   took it.
3. `project_repo()`: the read repository while a dashboard is open,
   else `None`.

## Phase B — Read job and watching

1. The job: `discover_in(root)`; outside a repository `None`; else
   `read_head(repo.root)`; answer `(Repo, Option<Head>)`.
2. `Watched::Project` slot fed by `project_repo()` after each batch of
   requests; `kept` counts it; a change in its git dir, focus gained
   and `git_branch_done` queue a new read while a dashboard is open.
3. `Icon::Branch` with the code point checked in the bundled face.

## Phase C — Drawing

1. `Plan` gets `project_y` and the line's shaped text; `total` counts it
   when shown; `rows_y` and row hit tests follow it.
2. Width: whole line centred; too wide drops the branch part, then cuts
   the path from the left after `…`.
3. Docs, changelog, version, roadmap row; `make ci`.

## Tests

- Editor: no current project for an empty root, `/` and `$HOME`; the
  label under `$HOME` uses `~`; `show_dashboard` queues one read; an
  older `seq` or another root's answer is dropped; a root change under
  an open dashboard reads again; `project_repo()` is `None` once the
  dashboard closes.
- Dashboard keys: `j` from the version area still lands on the first
  menu row; row `n`'s click and hover hit the same rows as before the
  line, one line lower.
- UI layout: the line sits one line under the version and the rows
  start two lines under it; no line and the old layout for no project;
  path without branch outside a repository; a narrow window drops the
  branch, then cuts the path with `…`; `icons = false` has no icons.
- Binary (temp repositories, as the existing git tests): a branch with
  commits, detached, unborn, a directory outside any repository; a
  commit made on another branch from outside (a change in the git dir)
  queues a read while the dashboard is open and none once it closed.
- Every existing test unchanged; `make ci` green.

## Definition of done

- The dashboard shows the open project and its branch as above, and the
  branch follows `git switch` run inside or outside Glyph while it is
  open.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with an Added entry (the dashboard
  shows the open project and its branch).
- ui.md, editing-model.md and git.md updated; roadmap row `done`;
  `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- Linked windows share one project root; each window's dashboard shows
  the same line, and the watch slot must stay while any window shows a
  dashboard.
- A project root inside a repository's subdirectory cannot happen
  (`walk::project_root` stops at `.git`), but a root switched to from
  the project picker might be one; `discover_in` finds the repository
  above, which is the branch that root is on, so that is right.
- The branch icon may be missing from Nerd Fonts 3.5.1's codicons; the
  fallback is named in Decisions.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Focus gained and `git_branch_done` queue a new read | `Git::refresh_all` asks the editor for one (`refresh_project_head`), so focus gained, a finished switch and also commits, syncs, operations, index writes and a watcher overflow read it while a dashboard is open | The repository refresh's own triggers, in one place; a commit on an unborn branch now names the branch without waiting for the watcher |
| Every existing test unchanged | Test helpers only: `glyph-ui`'s `Case::dashboard` opens no project (empty root) and the new `Case::project` opens one; `glyph-editor`'s `taken()` leaves `ProjectHead` out as it does `GitRepo` | Existing assertions and snapshots stay as they were |

## Status

Done (0.11.32, untagged). The branch icon is `cod-git_branch` U+EC6F,
in `glyphnames.json` 3.5.1 and the bundled codicon block, so the
fallback was not needed.

| Deferred | Why | Where it would go |
|---|---|---|
| Operation in progress, modified mark, ahead/behind | Out of this change's scope | A later dashboard change |
| Project and branch in the window title | Separate feature | A window title change |
