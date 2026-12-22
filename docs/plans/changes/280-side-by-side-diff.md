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
| `C-v` in the status picker: "the same works" | One tracked file opens in the focused view with its base left of it; several files or an untracked one split as before | A new split plus its base would make three columns |
| Fillers from hunks | Also beside rows of inline diagnostics; both views wrap at the narrower width; no code block gaps or tints in a pair | Each would move equal lines apart |
| Cursor moves keep the other view aligned | The other view's cursor also goes to the line beside | Focusing it would otherwise jump back to its old cursor |
| — | `space g d` in a pair turns it into inline changes | Both at once would show the old lines twice |
| — | Sideways scrolling is linked too | Long lines would not stay beside each other |
| Docs in `render.md` | In `ui.md` | The pane's drawing is described there |
| Tints in `glyph-ui` | Filler color derived from the text color, no theme key | Works in every theme without a new key |

## Status

Done in 0.13.51 (untagged). Placing the fillers again after an edit took
at most 2.8 ms (5.6 ms with soft wrap) in a release build on 50,000
lines with 2,000 hunks. The full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Keeping wrapped row counts of a hunk of many thousand lines between edits | With soft wrap, each edit counts such a hunk's rows again, past the wrap cache's 8,192 lines | A later change if it shows in use |
| Keeping the pair in sessions | Generated documents are not kept | A later change if wanted |
