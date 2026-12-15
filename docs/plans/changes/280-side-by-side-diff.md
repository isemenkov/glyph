# Change 280 Implementation Plan — Side-by-side diff

`space g D` opens the focused document's base (HEAD, or the index when
the view shows the index) as a read-only view to the left of it, with
the two scrolled together, changed lines tinted and filler rows so
that equal lines stay side by side.

Deferred in changes [009](009-phase-5-vcs-basics.md) and
[200](200-git-log-commit-files.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md) (base text, hunks), the virtual
rows of change [064](064-virtual-rows.md) and splits.

## Scope recap

- `git_diff_split` (`space g D`): a vertical split; the left view
  shows a read-only document of the base text with the same language;
  the hunks place filler rows on the shorter side so each hunk starts
  on the same row; removed lines tinted on the left, added on the
  right, changed words marked as inline changes are.
- Scrolling, `] g` / `[ g` and cursor moves in either view keep the
  other aligned on the hunk map. Edits on the right update the left's
  fillers when the hunks update.
- Pressed again, or closing either view, closes the pair. The same
  works from the git status picker's preview with `C-v`.

Out of scope: editing the base side, three-way views, diffs between two
arbitrary revisions.

## Sources of truth

- `crates/glyph-core/src/diff.rs` (hunks),
  `crates/glyph-editor/src/rows.rs` (virtual rows),
  `layout.rs`.
- VS Code and Zed side-by-side diff for alignment rules.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `space g D` | Free; Shift is the stronger form of `space g d` (inline diff toggle) |
| Alignment | Filler rows from the existing hunk map | The virtual-row mechanism already exists |
| Base | The view's diff base (HEAD or index) | Matches the signs the user sees |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/git/diff_split.rs` (new: pair, scroll
  link), `src/rows.rs` (fillers), `src/editor/views.rs`,
  `src/commands.rs`; `crates/glyph-ui/src/` tints;
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/git.md`, `editing-model.md`,
  `render.md`, `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Pair and fillers

The read-only base document, the split, filler rows from hunks.

## Phase B — Linked scrolling

Scroll and cursor links, `] g` across both, updates after edits.

## Phase C — Picker entry

`C-v` from the status picker preview.

## Tests

- Fillers for added, removed and changed hunks; equal lines on the same
  row.
- Scrolling one side scrolls the other; an edit adding a line moves the
  fillers.
- Closing one view closes the pair; the base view refuses edits.
- Scene snapshots of both sides.
- `cargo nextest run -p glyph-editor -p glyph-ui -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `space g D` shows aligned sides as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Soft wrap gives the two sides different row counts per line; fillers
  must count rows, not lines.
- Large files with many hunks: filler rebuild per hunk update must stay
  inside the frame budget.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
