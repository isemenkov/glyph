# Change 065 Implementation Plan — Inline changes (S41b)

Show the changes of a file inside the editor, as Zed does: above each
changed or deleted region, the old lines as read-only rows (virtual
rows of change [064](064-virtual-rows.md)) on a red background, the
current lines of the hunk on a green background, and the changed words
marked stronger on both. One command, `exp_git_diff_toggle`, shows or
hides this for the whole focused view; the gutter signs of change
[061](061-diff-signs.md) stay either way. Part of the experiment
`git_diff` ([055](055-phase-5-git.md)); second half of S41.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [060](060-diff-hunks.md), [061](061-diff-signs.md),
[064](064-virtual-rows.md), [syntax.md](../../architecture/syntax.md).

## Scope recap

In scope:

- **Toggle** `exp_git_diff_toggle`: per view, off when a view opens;
  flips showing the changes of the view's document; message `changes
  shown` / `changes hidden`; `not a git file` without a changes model.
  The state is per view and not kept in sessions.
- **Provider**: with the toggle on, the view's blocks (064) are, for
  each hunk of 060 with `base` lines (Changed and Deleted), a block
  above the hunk's first current line (a deletion: above the line after
  it) holding the `HEAD` lines of the hunk. Rows show the old text with
  its line break removed, and a `-` in the diff column.
- **Colors**:
  - old rows: background `diff-deleted-background` (red at 15 %),
    text highlighted by the document's language (old text parsed on a
    worker with the document's grammar, cached per base generation;
    plain text while the parse runs or past the highlight line limit);
  - current lines of Added and Changed hunks: background
    `diff-added-background` (green at 12 %) across the text area;
  - changed words: for a Changed hunk with the same number of old and
    new lines up to 50 lines (`WORD_DIFF_LINES`), each old line against
    its new line by `similar`'s word diff (`TextDiff::from_words` on
    chars, `similar` already present); changed spans get
    `diff-deleted-word` (red at 35 %) on old rows and
    `diff-added-word` (green at 30 %) on new lines. Other hunks get no
    word marks.
  - staged hunks draw their backgrounds at half alpha, matching the
    hollow sign.
- **Through edits**: blocks follow 060's mapped hunks; old text stays
  the `HEAD` text; word marks are dropped for a hunk an edit touched
  until the next result.
- **Theme keys** above, in `config.md`'s colors table, defaults from
  Catppuccin Mocha red `#f38ba8` and green `#a6e3a1` at the alphas
  given.
- **Docs**: `editing-model.md` (experimental commands), `ui.md` (pane
  backgrounds, virtual rows of the diff), `config.md`, `git.md`,
  `CHANGELOG.md`.

Out of scope:

- Per-hunk show and hide (deferred in 055 by the maintainer's choice).
- A review of all files (open item of 055).
- Editing the old rows (they are not text).
- Clicking a gutter sign to toggle.

## Sources of truth

- Zed's expanded diff hunks (deleted rows above, backgrounds, word
  highlights); `similar` word diff.
- Changes 060, 061, 064; `glyph-syntax` highlighting (change 032).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Granularity | One toggle for the whole view | Maintainer's choice |
| Old text above the new | Yes | Reading order old then new, as unified diffs and Zed |
| Syntax highlight of old rows | Yes, parsed on a worker | Old code reads as code; plain red text is hard to read |
| Word diff | Only for equal-length Changed hunks up to 50 lines | Pairs lines reliably; beyond that, pairing guesses and the marks mislead |
| Experiment | Part of `git_diff`, command `exp_git_diff_toggle` | 055 |
| Version bump | Patch, `0.3.17`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/065-inline-changes.md` (this file)

Modified:

- `crates/glyph-editor/src/git_diff.rs` (provider, word diff, toggle),
  `commands.rs`, `view.rs`
- `crates/glyph-syntax` caller for the old text parse (no change to the
  crate expected)
- `crates/glyph-ui/src/pane.rs` (line backgrounds, word spans),
  `gutter.rs` (`-` on old rows)
- `crates/glyph-config/src/theme.rs`
- `crates/glyph/src/app.rs`, `parse.rs` (old text parse job)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `ui.md`, `config.md`,
  `git.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Provider and toggle

1. Blocks from hunks; toggle command.
2. Old-text parse job and highlighting of the rows.

## Phase B — Colors and words

1. Line backgrounds, word diff, staged alpha; theme keys.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Provider: blocks for changed, deleted at start, middle, end; added
  hunks get none; toggle off gives none.
- Word diff: pairs, unequal hunks get no marks, a line over the limit.
- Scene snapshots: changed hunk with words, deletion, added lines,
  staged hunk, highlighted old rows, toggle off.
- Typing inside a shown hunk: block stays, word marks drop, result
  restores them.
- `make ci`.

## Definition of done

- `exp_git_diff_toggle` shows and hides changes as above.
- Version `0.3.17`, `CHANGELOG.md` `## [0.3.17] - <date> (untagged)`
  under **Added**: "**Experimental:** `exp_git_diff_toggle` shows the
  file's changes inline: old lines above the new, changed words
  marked."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Parsing the old text costs a second parse per file; for large files
  it follows the whole-file limit and highlight line limit as the
  document does.
- Many hunks shown at once in a file with thousands of changes: the
  row map bench of 064 covers 10 000 blocks.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-07.

| Deferred | Why | Where it would go |
|---|---|---|
| Per-hunk toggle | Maintainer chose one toggle | Later change if asked |
| Click on a sign to toggle | Not asked for | Later change if asked |
