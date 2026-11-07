# Change 061 Implementation Plan — Diff signs in the gutter (S38)

Draw the hunks of change [060](060-diff-hunks.md) in the gutter, as
Zed and VS Code do: a thin colored bar beside added and changed lines,
a small marker between lines where lines were deleted, filled for
unstaged changes and hollow for staged ones; and ticks on the
scrollbar. Part of the experiment `git_diff`
([055](055-phase-5-git.md)).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#gutter) (gutter,
scrollbar), [config.md](../../architecture/config.md#colors).

## Scope recap

In scope:

- **Column**: with `git_diff` on, the gutter gains a diff column after
  the number column, before the gap (the place `ui.md` already names):
  4 px wide, so the text moves right by 4 px only when the experiment
  is on. With `line-numbers = "off"` it follows the sign cell.
- **Marks**, drawn as quads in the layer's `under` group:
  - Added: a 3 px bar over the line's height in `diff-added`;
  - Changed: the same in `diff-changed`;
  - Deleted: a 3 px × 8 px bar centred on the boundary between the
    lines around the deletion (at the top of the first line, or the
    bottom of the last) in `diff-deleted`;
  - Staged: the same shape as a 1 px outline, no fill; Partly: the
    fill at 50 % alpha.
  
  One mark per line run of a hunk; rows out of view draw nothing.
- **Scrollbar ticks**: one per hunk at its position, in its color,
  after diagnostics and search hits in importance (a pixel row with a
  diagnostic or hit shows that); built with the existing `TickCache`
  keyed by the changes' version too.
- **Theme keys** (Catppuccin Mocha): `diff-added` green `#a6e3a1`,
  `diff-changed` blue `#89b4fa`, `diff-deleted` red `#f38ba8`; in the
  `config.md` colors table. S41 uses them too.
- **Docs**: `ui.md` (gutter, scrollbar), `config.md`, `CHANGELOG.md`.

Out of scope:

- Clicking a mark (S41 may add: show changes).
- Diff signs in the sign cell: the sign cell stays diagnostics and
  marks.

## Sources of truth

- `crates/glyph-ui/src/gutter.rs`, `scrollbar.rs` (`TickCache`),
  `panes.rs`; change 046's layout rules.
- Zed and VS Code gutter bars; Zed's hollow staged hunks.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Column | Own 4 px column after the numbers | A bar does not fight diagnostics and marks for the one sign cell; 4 px moves the text little; place already reserved in `ui.md` |
| Shapes | Quads, not the shape pipeline | Bars and outlines are rectangles; no dependency on 057's order |
| Staged look | Outline; partly: half alpha | Zed's convention; still visible, clearly "done" |
| Colors | Green, blue, red | Catppuccin's diff convention; blue for changed reads apart from the yellow warning sign |
| Experiment | Part of `git_diff`; off, no column at all | 055 |
| Version bump | Patch, `0.3.13`, untagged | Experiment work |

## Files created / modified

Created:

- `docs/plans/changes/061-diff-signs.md` (this file)

Modified:

- `crates/glyph-ui/src/gutter.rs`, `scrollbar.rs`, `panes.rs`,
  `theme.rs`
- `crates/glyph-config/src/theme.rs` (keys)
- `crates/glyph-editor/src/` accessor for a view's visible hunks
- scene snapshots in `crates/glyph-ui/tests/`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Gutter

1. Column width with the experiment, marks per kind and stage.
2. Theme keys.

## Phase B — Scrollbar and docs

1. Ticks in the cache.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Scene snapshots: added, changed, deleted at top, middle and end;
  staged and partly; with `line-numbers = "off"`; experiment off has
  the old layout (existing snapshots unchanged).
- Scrollbar ticks order against diagnostics and hits.
- Theme keys parse, defaults as listed.
- `make ci`.

## Definition of done

- Marks and ticks as above; with the experiment off nothing changes.
- Version `0.3.13`, `CHANGELOG.md` `## [0.3.13] - <date> (untagged)`
  under **Added**: "**Experimental:** `git_diff` shows added, changed
  and deleted lines in the gutter and on the scrollbar, hollow when
  staged; colors `diff-added`, `diff-changed`, `diff-deleted`."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Hit testing of the gutter (`Hit::Gutter`) counts the new column as
  gutter; check that clicks there still select the line.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-07.

| Deferred | Why | Where it would go |
|---|---|---|
| Click on a mark | Behaviour to decide with inline changes | Change 065 or later |
