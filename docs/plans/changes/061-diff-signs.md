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
| Version `0.3.13` | `0.4.15` | Changes 057 to 060 landed first at 0.4.11 to 0.4.14; one step up from there |
| Scrollbar: one tick per hunk at its position | A hunk ticks every pixel row its lines fall on; touching ticks of one kind merge into one quad as before | A long hunk shows its extent, as VS Code's overview ruler; a diagnostic or hit inside it still wins its own row |
| `TickCache` keyed by the changes' version | Keyed by `Document::git_changes_serial()`, raised whenever a diff result replaces or drops the changes, and only with the experiment on | A result after a base change (a commit, staging) can carry the same document version with other hunks; edits already raise the document version in the key |
| Accessor for a view's visible hunks | `Changes::hunks_in(lines)` (hunks on the lines, deletions on either boundary) and `Document::git_changes_serial`; `HunkKind` derives `Ord` for the tick order | `Document::git_changes` existed since 060 |
| Theme keys in `glyph-config/src/theme.rs` | Also `config.rs` (`Colors`, `UserColors`), the built-in `catppuccin-mocha.toml`, the binary's theme mapping in `app.rs` (its field test now builds the lane colors with `map` to stay under the function length lint) | Where every color key lives |
| Deleted mark "3 px × 8 px" | 3 px wide, 8 px tall, in the diff column | Width × height, as the 3 px bars; fits the 4 px column |
| Tests | Also `Changes::hunks_in` boundaries, the serial in the stale-result test, the cache rebuilt on a new serial, the diff column hit as gutter; `git.md` names the accessors | Open risk of hit testing; the new accessors |

## Status

Planned 2026-11-07. Implemented 2026-11-13: with `git_diff` on, a 4 px
diff column after the numbers (after the sign cell with numbers off)
with bars for added and changed lines, a 3 × 8 px bar on a deletion's
boundary, filled unstaged, half alpha partly staged, outlined staged;
scrollbar ticks per hunk after diagnostics and hits; theme keys
`diff-added`, `diff-changed`, `diff-deleted`. Clicks on the column
select the line (`Hit::Gutter`). With the experiment off the existing
snapshots are unchanged. Version 0.4.15, untagged. `make ci` passes
(2015 tests).

| Deferred | Why | Where it would go |
|---|---|---|
| Click on a mark | Behaviour to decide with inline changes | Change 065 or later |
