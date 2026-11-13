# Change 009 Implementation Plan — Phase 5: VCS basics

Add a fifth roadmap phase, after phase 4, that gives Glyph basic git
awareness: diff signs in the gutter against the repository version of
the file, navigation between changed hunks, revert of a hunk, and a
command that copies a `path:line` reference of the selection. This
change only puts the phase into the docs (roadmap, implementation plan,
scope) with ordered steps; each step gets its own plan when it is
picked. A full review tool with annotations for coding agents (as
revdiff does) is explicitly left out.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [scope.md](../../architecture/scope.md),
[ui.md](../../architecture/ui.md),
[concurrency.md](../../architecture/concurrency.md),
[files.md](../../architecture/files.md),
[workspace.md](../../architecture/workspace.md).

## Scope recap

In scope:

- `docs/roadmap.md`: phase 5 "VCS basics" in the phase list; row for
  this change.
- `docs/implementation-plan.md`: a "Phase 5 — VCS basics" section with
  steps S36–S40 and their dependencies on earlier steps.
- `docs/architecture/scope.md`: VCS basics under **Could**; the review
  tool with agent annotations under **Not**.

Out of scope (for phase 5, not only this change):

- Any code: each step is its own change with a plan.
- Mercurial, Jujutsu and other VCSs: git only.
- Blame, log, commit, branch, stash or merge-conflict UI.
- Writing to the repository: staging or unstaging hunks.
- A side-by-side or inline diff view of a whole file or commit range.
- A review mode with line annotations exported for AI agents.

## Sources of truth

- [revdiff](https://revdiff.com/): the feature set this phase takes a
  small part of (gutter, hunk jumps) and leaves the rest of.
- Helix's diff gutter (`helix-vcs`, `gix` + `imara-diff`) and its
  `]g` / `[g` hunk motions: prior art for a selection-first editor.
- `git` documentation for `git show <rev>:<path>`, `git ls-files`,
  `git rev-parse --show-toplevel`.
- Current docs: scope feature tiers, the implementation-plan phase
  tables, which this change copies in shape.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Place in the roadmap | Phase 5, after phase 4 | Maintainer asked for it after the current roadmap; nothing in phases 1–4 waits for it |
| Scope tier | **Could** | Useful daily, but the editor is complete without it |
| VCSs | Git only | One backend keeps maintenance low; others can follow behind the same provider seam if asked |
| Read-only | Phase 5 never writes the repository | Revert changes the buffer, not git; staging needs index writes and conflict handling |
| Agent review tool | Under **Not** in `scope.md`, next to "embedded AI tools" | Revdiff already does it in a terminal next to Glyph; rebuilding it adds surface for no gain |
| Copy-reference command | In phase 5 (S40) | Gives agent workflows `path:line` without AI code in Glyph; uses the repository root found in S36 |
| Git access (`git` process vs `gix`) | Decided in S36; proposal: `git` process on a worker | No large new dependency; LSP already spawns processes the same way; `gix` stays the fallback if process cost or parsing proves bad |
| Diff base (HEAD vs index) | Decided in S36 | Both are common; the choice changes what "changed" means to the user |
| Diff algorithm and crate (`imara-diff`, `similar`, own) | Decided in S37 | Std has none; pick by measured speed on the K1 files and license |
| Where the diff model lives | Decided in S37; proposal: pure code in `glyph-editor` or a new pure crate, git I/O in the binary | Pure crates do no I/O ([workspace.md](../../architecture/workspace.md)); the hunk model stays property-testable |
| Hunk key bindings | Decided in S39 | Keymap is settled in S08; bindings go next to the motion keys there |
| Version bump | None | Docs-only change (Markdown alone); skips bump and changelog |

## Phase 5 steps (text that goes into the implementation plan)

| Step | What | Crates, deps | Done when |
|---|---|---|---|
| S36 | Git base text | `glyph` (process or `gix`, decided here) | For an opened file: repository root, tracked or not, base text (HEAD or index, decided here) read on a worker; refreshed on open, save, focus regained and HEAD / index change; no repository, untracked, ignored, binary or over the K1 size limit gives no base and no error; `git` missing gives one status message |
| S37 | Line diff and hunk model | Pure crate (decided here); diff crate (decided here) | Hunks (added, changed, deleted) of base vs current text, computed on a worker over a rope clone, debounced after edits, results carry document version and stale ones are dropped; property test: applying the hunks to the base gives the current text |
| S38 | Diff signs in the gutter | `glyph-ui` | Added / changed / deleted markers in the S30 gutter, ordered against diagnostic and mark signs; theme keys for the three colors; draw-command snapshots |
| S39 | Hunk commands | Editor crate | Next / previous / first / last hunk, select hunk, revert hunk(s) under the selections as one undoable transaction; registry names and default bindings; tests as text + selections + command → text + selections |
| S40 | Copy location reference | Editor crate, `glyph` | Command copies `path:line` or `path:start-end` of each selection, path relative to the repository root (or the working directory outside one), to the clipboard (S15) |

Depends on: S12 (workers, stale results), S13 (open, save, focus
check), S15 (clipboard), S20 (themes), S30 (gutter signs), K1 (size
limit). Phase 5 exit: full mutation run; risk review.

## Files created / modified

Created:

- `docs/plans/changes/009-phase-5-vcs-basics.md` (this file)

Modified:

- `docs/roadmap.md`: phase 5 in the phase list; row for this change.
- `docs/implementation-plan.md`: "Phase 5 — VCS basics" section with
  the table above.
- `docs/architecture/scope.md`: **Could** gains "VCS basics (git diff
  signs, hunk navigation and revert)"; **Not** gains "review mode with
  annotations for AI agents".

## Phase A — Docs

1. Add phase 5 to the phase list in `roadmap.md`.
2. Add the phase 5 section to `implementation-plan.md` after phase 4.
3. Update the feature tiers in `scope.md`.
4. Fill this plan's status, set the roadmap row to `landed`.
5. Check every relative link in touched docs resolves.

## Tests

No code, so no tests, no build, no `make ci` and no mutation run.
Check: relative links in the three touched docs and this plan resolve.

## Definition of done

- Roadmap, implementation plan and scope agree on phase 5 and its
  out-of-scope list.
- No version bump and no `CHANGELOG.md` entry (docs-only).
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- Step numbers S36–S40 assume no step is added to phases 3–4 before
  this lands; phase 4 items get step ids only when picked, so they
  would take numbers after S40.
- The `scope.md` **Not** entry closes a door the maintainer might
  want open later; it is worded as the full review mode only, so diff
  views stay possible as a later change.
- S36's refresh on HEAD / index change may need a file watcher, which
  no step adds yet; S36 decides between a watcher and refresh on focus
  only.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-02. Superseded by change
[055](055-phase-5-git.md) on 2026-11-13: never landed; its steps
S36–S40 continue there in the wider phase 5 "Git".

| Deferred | Why | Where it would go |
|---|---|---|
| Staging / unstaging hunks | Writes the repository | Later change after phase 5 if asked |
| Blame gutter | Not needed for diff signs; extra git calls per line | Later change after phase 5 if asked |
| Mercurial, Jujutsu | Git only for now | Provider behind the S36 seam, own change |
| Whole-file diff view | Larger UI; gutter covers the daily case | Phase 4-style optional item |
