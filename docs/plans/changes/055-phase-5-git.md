# Change 055 Implementation Plan — Phase 5: Git (docs)

Replace the phase 5 "VCS basics" of change
[009](009-phase-5-vcs-basics.md), which was planned but never written
into the roadmap, with a wider phase 5 "Git". Its base stays 009's
steps: base text, line diff, gutter signs, hunk commands, copy location
reference (S36–S40). On top of them comes the basic git integration
of the Zed editor, which the maintainer chose: changes shown inline in
the editor (deleted lines as read-only rows above the change), one
command to show or hide them, and staging or unstaging a hunk (S41,
S42). The maintainer also asked for a changed files list, a read-only
branch tree with copy hash and a review of all changes; their panels
are still being discussed, so they are listed as open items without
ids, and a later docs change gives them steps once decided.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [009](009-phase-5-vcs-basics.md),
[scope.md](../../architecture/scope.md),
[implementation-plan.md](../../implementation-plan.md).

## Scope recap

In scope:

- `docs/roadmap.md`: phase 5 "Git" in the phase list; row for this
  change; row of 009 set to `superseded by 055`.
- `docs/implementation-plan.md`: a "Phase 5 — Git" section with steps
  S36–S40 and a list of open items.
- `docs/architecture/scope.md`: **Could** gains "Git (diff signs and
  hunks, changed files, diff viewer, read-only branch log)"; **Not**
  gains "review mode with line annotations for AI agents" (from 009).
- `docs/plans/changes/009-phase-5-vcs-basics.md`: status only, set to
  superseded by 055 (it never landed, so it is not a record yet).

Out of scope:

- Any code: each step is its own change with a plan (S36 is change
  [056](056-git-backend.md)).
- Steps for the open items below; they get ids in a later docs change.
- Mercurial, Jujutsu and other VCSs: git only, as in 009.

## Sources of truth

- Change 009: steps S36–S40, their dependencies and out-of-scope list.
- Maintainer's discussion, 2026-11-07: gutter signs and hunks are the
  base; Zed's basic git integration is the model, plus one command to
  show and hide changes, no panels yet; a changed files list; branch tree read-only with copy hash; the
  side-by-side two-panel diff of PhpStorm is not wanted; PhpStorm's
  commit and log tool windows are the look liked so far; "the best
  option to work with git".
- Zed: gutter hunks, expanded hunks with deleted lines inline,
  revert / stage / unstage hunk, next / previous hunk, staged hunks
  drawn hollow.
- Prior art for the open items: PhpStorm commit and Git log tool
  windows, Zed project diff.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Phase name and place | Phase 5 "Git", after phase 4, replacing 009's "VCS basics" | Same place; the scope grew past basics |
| 009 | Marked superseded, steps S36–S40 taken over unchanged in intent | Planned and never landed, so its status may change; the steps stay valid |
| Git access | `git` CLI on workers, decided here for the whole phase (S36 fixes the details) | Exactly git's behaviour, the user's config, hooks, signing and credential helpers for free; no new dependency; `gix` runs no hooks and is a large tree, `git2` adds C libgit2 |
| Reversed 009 exclusions | Branch UI (read-only log), whole-file diff views and staging hunks are no longer excluded | Maintainer asked for them |
| Diff view | Inline in the editor as Zed does: deleted lines as read-only virtual rows above the change, changed words highlighted on both; no two-panel side-by-side | Maintainer finds two panels hard to use; inline keeps the real, editable document with LSP and undo |
| Show / hide | One command, `exp_git_diff_toggle`, shows or hides the inline changes of the whole focused view at once; no per-hunk toggle; signs stay | Maintainer asked for one command; signs alone keep the text compact |
| First repository write | Stage / unstage hunk (S42) by writing the index entry (change 066) | Part of Zed's basic integration; exact, no patch context or `git apply` fuzz; other writes wait for the panels discussion |
| Agent review mode | Stays under **Not** | Unchanged from 009; the diff viewer is for the user, not annotations for agents |
| Open items | Listed without step ids | Their shape is under discussion; ids would be reshuffled |
| Experiment | Every git diff step (S36–S39, S41, S42) lands behind `[experimental] git_diff = true`, off by default; commands `exp_git_diff_<action>` (for example `exp_git_diff_toggle`, `exp_git_diff_next_hunk`, `exp_git_diff_stage_hunk`), bound by no default key; with it off no `git` process runs | Maintainer's choice; diff signs, inline rows and index writes get tried in daily use before they are promised |
| What decides keeping it | A change promotes it after daily use shows: signs and inline rows match `git diff` (and `git diff --cached`), refreshes cost no noticeable delay on focus or save in large repositories, and stage / unstage never leaves the index different from what was shown; else it is changed or removed | Process rule: the plan names what decides |
| Log experiment | S44 and S45 are the experiment `git_log`, separate from `git_diff`; S43 (shapes) has no switch, nothing user-visible | Maintainer's choice; either can be tried alone |
| Log shape | Graph in its own tab drawn as graphics, branches and tags in a picker, details in a popup on command, copy hash, read-only; topological order, long lines cut with arrows, ancestry of the selected commit highlighted | Maintainer's choices, 2026-11-07 |
| Workflow experiment | S46–S50 are the experiment `git` (status, commit, sync, branches, conflicts), separate from `git_diff` and `git_log` | Maintainer agreed to the minimum flow without a terminal: see, stage, commit, sync, branch; tried apart from the views |
| No terminal | The whole minimum flow works inside Glyph, credentials included | Maintainer does not want an embedded terminal |
| S40 | Not part of the experiment | Copying `path:line` is not a diff feature and works outside a repository too |
| Version bump | None | Docs-only change (Markdown alone); skips bump and changelog |

## Phase 5 steps (text that goes into the implementation plan)

| Step | What | Crates, deps | Done when |
|---|---|---|---|
| S36 | Git backend and base text | New pure `glyph-git` (args and parsing), `glyph` (processes) | Change [056](056-git-backend.md): repository of an opened file, HEAD and index text of it read on a worker, refreshed on open, save, focus and changes in the git dir (inotify through `rustix`); no repository, untracked, binary or too large gives no base and no error; `git` missing gives one message |
| S37 | Line diff and hunk model | Pure code (place decided here), `imara-diff` | Change [060](060-diff-hunks.md): Hunks of a base vs the current text on a worker over a rope clone, debounced after edits, stale results dropped; property test: applying the hunks to the base gives the current text |
| S38 | Diff signs in the gutter | `glyph-ui` | Change [061](061-diff-signs.md): Added / changed / deleted markers in the gutter beside diagnostic and mark signs, staged and unstaged told apart (decided here); scrollbar ticks; theme keys; scene snapshots |
| S39 | Hunk commands | Editor crate | Change [062](062-hunk-commands.md): Next / previous / first / last hunk, select hunk, revert hunk(s) under the selections as one undoable transaction; `exp_git_diff_` names, no default bindings while experimental; tests as text + selections + command → text + selections |
| S40 | Copy location reference | Editor crate, `glyph` | Change [063](063-copy-location.md): `path:line` or `path:start-end` of each selection, path relative to the repository root (or the working directory outside one), to the clipboard |
| S41 | Inline changes | Editor crate, `glyph-ui` | Changes [064](064-virtual-rows.md) (virtual rows, generic) and [065](065-inline-changes.md) (the diff on them): Virtual rows (drawn, not in the rope; cursor and hit testing skip them) carry a hunk's deleted lines above it, highlighted by the document's language; changed words marked in deleted and added lines; `exp_git_diff_toggle` shows or hides them per view; scrolling, the scrollbar and line numbers count the rows right; scene snapshots |
| S42 | Stage and unstage hunk | `glyph-git`, `glyph` | Change [066](066-stage-hunks.md): Hunk(s) under the selections staged or unstaged by writing the new index blob (`hash-object`, `update-index --cacheinfo`) after checking the index did not change; the shown text is staged, saved or not; base refreshed after; failures shown as a message |
| S43 | Shape pipeline | `glyph-render` | Change [057](057-shape-pipeline.md): anti-aliased segments, curves, circles, rounded boxes from signed distance fields; PNG references; bench |
| S44 | Commit graph layout | `glyph-git` | Change [058](058-commit-graph-layout.md): `git log` parsing, lanes, forks, merges, HEAD chain in lane 0, colors, cut lines, lane cap; property tests on random histories |
| S45 | Git log view | `glyph-editor`, `glyph-ui`, `glyph` | Change [059](059-git-log-view.md): log tab with the drawn graph, branch picker (jump, filter), details popup on command, copy hash; read-only |
| S46 | Git status picker | `glyph-git`, `glyph-editor`, `glyph` | Change [067](067-git-status-picker.md): changed files with staged / unstaged marks, untracked included; open; stage / unstage a file or everything |
| S47 | Commit and amend | `glyph-git`, `glyph` | Change [068](068-git-commit.md): message document in `COMMIT_EDITMSG`, saving it commits; hooks and signing through `git` |
| S48 | Push, pull, fetch | `glyph-git`, `glyph` | Change [069](069-git-sync.md): background jobs with progress, pull fast-forward only, credential prompts in the minibuffer through askpass |
| S49 | Switch and create branches | `glyph-git`, `glyph-editor`, `glyph` | Change [070](070-git-branches.md): switch by the refs picker, create with a name prompt, branch in the status line |
| S50 | Conflict resolution | `glyph-editor`, `glyph-ui`, `glyph` | Change [071](071-git-conflicts.md): conflict blocks inline, take ours / theirs / both / base, staged on save without markers, merge / rebase state in the status line, continue and abort |

Depends on: S12 (workers), S13 (open, save, focus check), S15
(clipboard), S20 (themes), S30 (gutter signs, scrollbar ticks), K1
(size limit).

Open items (no step ids yet, discussed next):

- Review of all changes: one view over every changed file's hunks
  (Zed's project diff), also for a commit from the log.
- Panels: settled by change [080](080-panels.md) (left, right and
  bottom docks); the status list and the log can become panels in
  their own changes on it.
- File explorer: its own later change; git marks in it after that.
- Not in the minimum flow: discard of whole files, merge and rebase
  commands, stash, force push, pull with merge or rebase, branch
  delete and rename.
- A dock (left and bottom panels): settled by change
  [080](080-panels.md).

Steps S36–S39, S41 and S42 are the experiment `git_diff` (off by
default); S44 and S45 are the experiment `git_log`; S46–S50 the
experiment `git`; S40 and S43 are
not experiments. Promoting either is its own change.

Phase 5 exit: full mutation run; risk review.

## Files created / modified

Created:

- `docs/plans/changes/055-phase-5-git.md` (this file)
- `docs/plans/changes/056-git-backend.md` (S36, its own change)
- `docs/plans/changes/057-shape-pipeline.md`,
  `058-commit-graph-layout.md`, `059-git-log-view.md` (S43–S45)
- `docs/plans/changes/060-diff-hunks.md` to `066-stage-hunks.md`
  (S37–S42, S41 as 064 and 065)
- `docs/plans/changes/067-git-status-picker.md` to
  `071-git-conflicts.md` (S46–S50)

Modified:

- `docs/roadmap.md`: phase 5 in the phase list; rows for 055 to 071;
  009 row `superseded by 055`.
- `docs/implementation-plan.md`: "Phase 5 — Git" section after phase 4.
- `docs/architecture/scope.md`: **Could** and **Not** entries.
- `docs/plans/changes/009-phase-5-vcs-basics.md`: status line.

## Phase A — Docs

1. Add phase 5 to the phase list in `roadmap.md`, rows for 055 to
   071, mark 009 superseded.
2. Add the phase 5 section to `implementation-plan.md` after phase 4.
3. Update the feature tiers in `scope.md`.
4. Set 009's status to superseded by 055.
5. Fill this plan's status, set the roadmap row to `landed`.
6. Check every relative link in touched docs resolves.

## Tests

No code, so no tests, no build, no `make ci`. Check: relative links in
the touched docs and this plan resolve.

## Definition of done

- Roadmap, implementation plan and scope agree on phase 5, its steps
  and its open items; 009 reads superseded.
- No version bump and no `CHANGELOG.md` entry (docs-only).
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- The open items may change S37–S42 details; those steps decide them
  in their own plans.
- S41's virtual rows touch view layout, scrolling, hit testing and
  every pane component; it is the largest step and may split.
- Step ids after S50 are taken by whichever open item is planned
  first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Open item "File explorer: its own later change" | Written as landed in change 073, git marks a later change | 073 landed after this plan was written |
| Open items listed panels twice ("Panels" and "A dock") | One "Panels" item | Both said settled by change 080 |
| Step and open item links relative to `docs/plans/changes/` | Prefixed `plans/changes/` in `implementation-plan.md` | That file lives in `docs/` |

## Status

Planned 2026-11-07. Landed 2026-11-13: phase 5 "Git" in the roadmap
phase list, implementation plan and scope; 009 superseded. Docs-only,
no version bump.

| Deferred | Why | Where it would go |
|---|---|---|
| Steps for the open items | Still under discussion | Later docs change after the discussion |
| Blame gutter | Not asked for | Later change if asked |
| Per-hunk show / hide (Zed's "toggle selected diff hunks") | Maintainer chose one toggle for the whole view | Later change if asked |
| Mercurial, Jujutsu | Git only | Own change behind the `glyph-git` seam |
