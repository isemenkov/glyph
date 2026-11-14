# Change 062 Implementation Plan — Hunk commands (S39)

Commands over the hunks of change [060](060-diff-hunks.md): go to the
next, previous, first or last hunk, select the hunks under the
selections, and revert them as one undoable edit. Part of the
experiment `git_diff` ([055](055-phase-5-git.md)), so the names start
`exp_git_diff_` and no default key binds them.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#built-in-commands),
[editing-model.md](../../architecture/editing-model.md#jumps-and-marks).

## Scope recap

In scope:

- **Commands** (registry, palette; `exp_` rules of change 043):
  - `exp_git_diff_next_hunk`, `exp_git_diff_prev_hunk`: move each
    selection to the start of the next / previous hunk (count repeats),
    as `goto_next_diagnostic` does, including its select-mode extend
    and its jump list entry; wraps at neither end; no hunk there:
    message `no next change` / `no previous change`.
  - `exp_git_diff_first_hunk`, `exp_git_diff_last_hunk`.
  - `exp_git_diff_select_hunk`: replace each selection by the lines of
    the hunk(s) it touches (whole lines, line break included); a
    deletion selects nothing and keeps the cursor; none touched:
    message `no change here`.
  - `exp_git_diff_revert_hunk`: for every hunk touched by a selection,
    in one transaction: where the hunk has unstaged lines, replace them
    by the index text (discard unstaged work, as `git restore -p`);
    where it is fully staged, replace it by the `HEAD` text (as
    PhpStorm's rollback). Undo brings it back. Selections end on the
    reverted lines. Message `reverted N changes`.
- A hunk's start is its first current line; a deletion's is the line
  after it (the line before at the end of the file).
- Commands fail with `not a git file` when the document has no
  changes model.
- **Docs**: `editing-model.md` (built-in commands, experimental
  commands), `CHANGELOG.md`.

Out of scope:

- Default key bindings (`] g`, `[ g` are the natural ones when the
  experiment is promoted).
- Staging (S42), inline display (S41).

## Sources of truth

- `goto_next_diagnostic` and its tests (`commands.rs`, `navigate.rs`):
  the behaviour copied.
- Helix `goto_next_change`; `git restore -p` semantics.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Revert target | Index for unstaged lines, `HEAD` for a fully staged hunk | Reverting never loses staged work silently; a staged-only hunk still reverts, so the command always does something visible |
| Jump list | As `goto_next_diagnostic` | Same kind of motion |
| Names | `exp_git_diff_<action>` | Experiment rule |
| Version bump | Patch, `0.5.1`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/062-hunk-commands.md` (this file)

Modified:

- `crates/glyph-editor/src/commands.rs`, `git_diff.rs`
- `crates/glyph-editor/tests/git_hunks.rs` (created), `tests/main.rs`,
  `tests/commands.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Commands

1. Navigation, select, revert; registry entries under the experiment.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Text + selections + command → text + selections, for each command:
  several hunks, counts, select mode, multiple selections, deletion
  hunks, end of file, no hunk.
- Revert: unstaged only, staged only, partly staged (only the unstaged
  lines change), several hunks in one undo step.
- With the experiment off the commands are not registered.
- `make ci`.

## Definition of done

- Commands behave as above.
- Version `0.5.1`, `CHANGELOG.md` `## [0.5.1] - <date> (untagged)`
  under **Added**: "**Experimental:** `git_diff` adds commands to go
  to, select and revert changed hunks (`exp_git_diff_next_hunk`, …)."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Revert while a diff result is in flight uses the mapped hunks of
  060; the index and `HEAD` texts are exact, so only the hunk bounds
  can be provisional; covered by a test with an edit just before.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Moves "as `goto_next_diagnostic`, including its select-mode extend" | Each range moves as a motion (`goto_line`, `match_brackets`): block in normal mode, extend in select mode, one jump entry; a count past the last hunk stops there | `goto_next_diagnostic` keeps only the primary, never extends and wraps, so it could not be the model for "each selection" and "no wrap"; maintainer chose the best option |
| First / last hunk with no hunks: unspecified | Message `no changes` | Needed a message |
| Version `0.3.14` | `0.5.1` | The planned number was stale (workspace at `0.4.16`, then `0.5.0` from change 092 in progress) |
| "With the experiment off the commands are not registered" | Registered like every `exp_` command; off they are hidden and `run` returns `ExperimentOff`; tested so | That is the experiment rule of change 043 |
| Code in `commands.rs`, `navigate.rs` | Commands in `git_diff.rs`, its `BUILTIN` chained in `commands.rs` | Next to the hunk model; `goto_next_diagnostic` lives in `diagnostic.rs` |
| Docs: `editing-model.md` | Also `git.md` (Hunk commands) | The hunk model is documented there |
| Message `reverted N changes` | `reverted 1 change` for one | Grammar |

## Status

Planned 2026-11-07. Implemented 2026-11-14 (`0.5.1`, untagged). `make ci`
passes (2029 tests, built together with change 092 in progress).

| Deferred | Why | Where it would go |
|---|---|---|
| Default keys `] g` / `[ g` | Experiment binds no keys | Promotion change |
