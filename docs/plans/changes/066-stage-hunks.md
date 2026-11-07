# Change 066 Implementation Plan — Stage and unstage hunks (S42)

Stage or unstage the hunks under the selections, as Zed does: the
index gets the editor's current lines of those hunks (stage) or the
`HEAD` lines back (unstage), and the signs and inline rows turn hollow
or filled. The first write to the repository. Part of the experiment
`git_diff` ([055](055-phase-5-git.md)).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [056](056-git-backend.md), [060](060-diff-hunks.md),
[062](062-hunk-commands.md).

## Scope recap

In scope:

- **Commands** `exp_git_diff_stage_hunk`, `exp_git_diff_unstage_hunk`:
  for every hunk touched by a selection. Message `staged N changes` /
  `unstaged N changes`; nothing touched: `no change here`; nothing to
  do (already staged / not staged): `nothing to stage` / `nothing to
  unstage`.
- **New index text** built in `glyph-editor` (pure) from the base
  texts and the current text:
  - stage: the index text with each touched `unstaged` hunk (060)
    replaced by its current lines;
  - unstage: the index text with each touched region where the index
    differs from `HEAD` replaced by the `HEAD` lines (diff(HEAD, index)
    computed with the same `diff::lines`).
  
  Stages what the editor shows, saved or not, as Zed does; the file on
  disk is not written.
- **Write** (binary, `glyph-git` args), one blocking job per document:
  1. `git ls-files -s -z -- <path>`: the index entry's mode and object
     id; if the id differs from the one the base was read with (056
     keeps it), stop with `index changed, try again` and refresh.
  2. `git hash-object -w --stdin --path=<path>` with the new text
     (encoded as the document: BOM, line breaks as in the text), so
     clean filters and `text`/`eol` attributes apply as `git add`
     would.
  3. `git update-index --cacheinfo <mode>,<id>,<path>`; a new file
     (no index entry, stage of an Added hunk) uses mode `100644`, or
     `100755` when the file on disk is executable.
  4. Refresh the base (056), which recomputes the hunks (060).
  
  These calls take `index.lock` as any `git add` does; a held lock
  fails with git's message as `cannot stage: <first stderr line>`.
  `GIT_OPTIONAL_LOCKS=0` is not set for them (it applies to reads).
- **Unstage of a new file's last hunk** (index text equal to nothing
  in `HEAD`): `git rm --cached -- <path>` instead, as `git restore
  --staged` does for a new file.
- **Docs**: `editing-model.md` (experimental commands), `git.md`
  (writes, lock), `CHANGELOG.md`.

Out of scope:

- Staging whole files, commit, discard of files, push / pull (open
  items of 055).
- Conflicted files: commands refuse with `cannot stage a conflicted
  file`.

## Sources of truth

- `git-hash-object(1)` (`--path`, `--stdin`, `-w`),
  `git-update-index(1)` (`--cacheinfo`), `git-ls-files(1)` (`-s`),
  `git-rm(1)` (`--cached`).
- Zed's hunk staging (writes the index entry, not a patch); changes
  056, 060, 062.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Mechanism | Write the new index blob and point the index at it | Exact: no patch context to drift, no `git apply` fuzz or whitespace errors; one blob for any number of hunks; this replaces 055's first idea of `git apply --cached` |
| Guard | Compare the index object id read with the base | A `git add` from a terminal since the last refresh would otherwise be overwritten |
| Unsaved text | Staged as shown | Zed's behaviour; what the user sees is what gets staged; disk stays untouched |
| Experiment | Part of `git_diff` | 055 |
| Version bump | Patch, `0.3.18`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/066-stage-hunks.md` (this file)

Modified:

- `crates/glyph-git/src/` (`ls-files`, `hash-object`, `update-index`,
  `rm` args and parse)
- `crates/glyph-editor/src/git_diff.rs`, `commands.rs`, `request.rs`
- `crates/glyph/src/git.rs`, `app.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `git.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Pure parts

1. New index text for stage and unstage; `glyph-git` args and parsers.

## Phase B — Write job

1. Guard, hash, update, new-file and remove cases, refresh.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Pure: stage one of two hunks, both, a deletion, an added file;
  unstage partly staged hunks; property: staging every hunk gives an
  index text equal to the current text, unstaging every hunk gives the
  `HEAD` text.
- Binary in a temporary repository: stage one hunk, `git diff
  --cached` shows exactly it; unstage it, `git diff --cached` empty;
  CRLF file with `core.autocrlf=true` stages LF in the blob; index
  changed from outside is refused; held `index.lock` gives the message;
  new file staged and unstaged; executable bit kept.
- `make ci`.

## Definition of done

- Staging and unstaging hunks change the index exactly as shown; signs
  and inline rows update after.
- Version `0.3.18`, `CHANGELOG.md` `## [0.3.18] - <date> (untagged)`
  under **Added**: "**Experimental:** `exp_git_diff_stage_hunk` and
  `exp_git_diff_unstage_hunk` stage and unstage the changes under the
  selections."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- A clean filter that rewrites more than line endings (for example a
  formatter in `.gitattributes`) makes the staged blob differ from the
  shown text; the refresh then shows the difference as unstaged, which
  is correct.
- Submodule paths are not files; documents in a submodule use the
  submodule's repository (056), so its index is the one written.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-07.

| Deferred | Why | Where it would go |
|---|---|---|
| Whole-file stage, commit, discard | Panels discussion open | Open items of 055 |
