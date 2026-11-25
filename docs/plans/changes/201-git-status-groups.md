# Change 201 Implementation Plan — Git status groups that stand apart

The git status picker (`space g g`) has a header row per group
(`Conflicts`, `Staged`, `Changes`, `Untracked`), but a header is drawn
like any other row, so the list reads as one list and it is hard to see
where a group starts or which group a row is in. The maintainer asked
for groups that are easy to tell apart and to work with: header rows
drawn as section bars, the current group's header pinned at the top
while scrolled into it, keys to jump between groups, and the group
actions shown when a header is selected.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#status-picker) (status
picker), [ui.md](../../architecture/ui.md#picker) (picker rows, inline
columns, icons, theme),
[editing-model.md](../../architecture/editing-model.md#pickers) (picker
state, tree, context rows), changes
[067](067-git-status-picker.md), [161](161-git-status-tree.md),
[158](158-picker-box-style.md), [160](160-file-type-icons.md).

## Scope recap

In scope:

- **Section bars**: a header row is drawn as a band: a `RoundBox`
  across the row inside the picker's inset box (radius 4, 1 px in from
  each side) in a new theme color `picker-group`, under the selection
  color when selected. On it the group's icon (with icons on), its name
  in the group's color and its file count dim. Colors: `Conflicts`
  `diff-deleted`, `Staged` `diff-added`, `Changes` `diff-changed`,
  `Untracked` the status text color. Icons (codicons from the bundled
  font, looked up in it when implemented): `Conflicts` `cod-warning`,
  `Staged` `cod-check`, `Changes` `cod-edit`, `Untracked`
  `cod-question`; with icons off the name alone. Each header row but
  the first shown has a 1 px line in `separator` across its top edge,
  so groups read as sections. A header drawn as dim context (a query)
  keeps the band, its name dim.
- **Sticky header**: while the first row shown is not a header and
  belongs to a group whose header is scrolled above, that header is
  drawn pinned in the first row slot, over the row there (band, icon,
  name, count, a 1 px `separator` line under it). Scrolling keeps the
  selected row out from under the pinned header (the scroll treats the
  first slot as taken while a header is pinned). A click on the pinned
  header selects that header row, as a click on any row selects it
  (`Hit::Picker { row }` maps to the header's index). It shows with a
  query too (the dim context header of the group).
- **Jump between groups**: `A-j` / `A-k` in the git status picker move
  the selection to the next / previous group, wrapping as row moves
  do. Without a query the selection lands on the group's header row (so
  `A-s` / `A-u` act on the group); with a query, on the group's first
  matching file (headers are context rows there). The header lands at
  the top of the list when the group fits under it, else as close as
  the list allows. In the hint row as `A-j/A-k group`.
- **Group actions in the hints**: the hint row depends on the selected
  row (`Picker::hints()` instead of `PickerKind::hints()` for drawing).
  On a header with no rows marked it shows only what applies to the
  group: `Staged` `ret fold  A-u unstage all`, `Changes` and
  `Untracked` `ret fold  A-s stage all`, `Conflicts` `ret fold  A-s
  mark all resolved`, then `A-j/A-k group  A-p preview`. Other rows keep
  today's hints with `A-j/A-k group` added. The keys do what they do
  today; only the hint text changes.
- **Theme**: `picker-group` color key (`[colors]`, theme `[ui]`),
  default a step lighter than `picker-background` in `dark`
  (`#33353a`, checked against selection and current line when
  implemented); `Theme::picker_group`.
- **Docs**: `git.md` (status picker), `ui.md` (picker rows, sticky
  header, theme), `config.md` (color key), `keymap.md`, `CHANGELOG.md`.

Out of scope:

- Spacer rows between groups (they would cost rows and break row
  indices of marks and hits); the band and top line stand for them.
- Sticky headers in other tree pickers (the symbol outline): its
  parents are not groups; can follow if wanted.
- Folder rows as bars, per-folder counts or letters.
- New staging behaviour: `A-s` / `A-u` keep 161's meaning on every row.
- Drawn tree guides instead of text: change
  [202](202-drawn-tree-guides.md).

## Sources of truth

- `crates/glyph-editor/src/git_tree.rs` (`ChangeGroup`, header rows,
  `ChangeTree`), `crates/glyph-editor/src/picker/` (`mod.rs` selection
  and scroll, `action.rs` actions and hints, `tree.rs`, `item.rs` cell
  styles).
- `crates/glyph-ui/src/picker.rs` (rows, hint row, highlights),
  `rounded.rs`, `icons.rs`, `theme.rs`, `hit.rs`.
- `crates/glyph-config/src/config.rs` and `themes/dark.toml` (color
  keys and their layering).
- VS Code Source Control (group headers with counts and actions,
  sticky scroll of tree parents).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| What makes groups stand apart | Band, colored name with icon, count, top line, sticky header, jump keys, row-aware hints | Maintainer picked all four |
| Band color | New `picker-group` key | A header needs a fill unlike selection, current line and the picker's own; a key lets themes set it |
| Group colors | The diff colors by meaning, untracked dim | Same colors the change letters already use, so a group and its letters match |
| Sticky header place | Drawn in the first row slot, scroll keeps the selection below it | Never hides the selected row; no extra row taken when the group's header is in view |
| Jump keys | `A-j` / `A-k` | Free in pickers; beside `A-h` / `A-l` that fold in the same picker |
| Jump target | Header without a query, first match with one | Header makes `A-s` / `A-u` act on the group; with a query headers are context rows the selection skips |
| Hints by row | `Picker::hints()` from the selected row | Shows the action that applies to the group instead of both; `PickerKind::hints()` stays for kinds without row hints |
| Spacer rows | No | Cost rows, break row indices |
| Version bump | Next patch, untagged | Backwards compatible feature before 1.0; no key or default users rely on changes |

## Files created / modified

Created:

- `docs/plans/changes/201-git-status-groups.md` (this file)

Modified:

- `crates/glyph-editor/src/git_tree.rs` (header cell style with its
  group, group starts), `picker/mod.rs` (jump, sticky header index,
  scroll with a pinned slot), `picker/action.rs` (`A-j` / `A-k`,
  `Picker::hints`), `picker/item.rs` (`CellStyle::Group`)
- `crates/glyph-ui/src/picker.rs` (band, top line, sticky header, row
  hints), `icons.rs` (`Icon::Group`), `theme.rs` (`picker_group`),
  `hit.rs` (pinned header row)
- `crates/glyph-config/src/config.rs`, `themes/dark.toml`
- `crates/glyph/src/app.rs` (theme conversion)
- `crates/glyph-editor/tests/git_status.rs`, `crates/glyph-ui/tests/`
  snapshots
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/git.md`, `ui.md`, `config.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Editor state

1. `CellStyle::Group(ChangeGroup)` on header name cells; group start
   indices on `ChangeTree`.
2. `A-j` / `A-k`: next / previous group, with and without a query,
   wrapping; scroll placing the header at the top.
3. Sticky header: the pinned header for the current scroll, scroll and
   selection keeping clear of the pinned slot.
4. `Picker::hints()` by selected row and marks.

## Phase B — Drawing

1. `picker-group` key through config, theme file, conversion and
   `Theme`.
2. Band, icon, colored name, count, top line; sticky header drawing and
   hit mapping.

## Phase C — Docs

1. Docs, keymap, changelog, version, roadmap, plan status.

## Tests

- Editor tests: jump forward, back and wrapping, with folds, with a
  query (first match), one group only; pinned header for scroll
  offsets at, inside and past a group; selection never under the pinned
  slot when moving up into it, paging and jumping; hints on each header
  kind, on a file row, with rows marked.
- Config tests: `picker-group` parsed, layered over the theme, listed
  in the unknown-key message.
- UI tests: header row cells and colors with icons on and off; hit on
  the pinned header gives the header's index.
- Scene snapshots: status picker with three groups (bands, top lines),
  scrolled into a group (sticky header), a header selected (hint row).
- `make ci`.

## Definition of done

- Groups drawn, pinned, jumped and hinted as above.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)`: **Added** "Git status groups drawn
  as section bars with their icon, color and count; the group scrolled
  into stays pinned at the top; `A-j` / `A-k` jump between groups; a
  selected group header shows the actions that apply to it." and
  "`picker-group` color key."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- The sticky header and the scroll offset: `pagedown` / `pageup` and
  the opening position (161's kept offset) count rows from the top;
  check they still land the kept row where it was with a pinned slot.
- Codicon code points for the group icons: check them in the bundled
  font, else pick the nearest glyph it has.
- `picker-group` against `selection` and `current-line` in `dark`:
  a selected header must still read as selected.
- Row-aware hints are cut at the right like today's; the longest
  (`Conflicts`) must fit in the 80 % box at common widths.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `CellStyle::Group(ChangeGroup)` on the header name | `CellStyle::Group { group, dim }` on the name and `CellStyle::GroupIcon(group)` on the icon cell | A context header keeps its band with a dim name, so the style carries `dim`; the icon cell needs its own style to draw the codicon with a space after it |
| Group start indices on `ChangeTree` | `ChangeTree::is_header` and `Picker::is_group_header`, the starts found from the rows shown | The rows change with every fold and query; indices kept on the tree would go stale |
| Pinned header hit mapped in `hit.rs` | `Picker::row_in_slot`, used by `Editor::click_picker`; `Hit::Picker { row }` stays the slot | The editor owns scroll and the pinned header, so the mapping is tested there with no frame; the UI test of it is an editor test |
| — | `glyph-git` as a dev-dependency of `glyph-ui` (workspace crate) | The scene tests build a `Status` to answer `git_status` |
| — | 161's kept-row test expects the row one slot lower after `up up` | Moving up into the first slot under a pinned header scrolls one more row so the selection stays visible |
| — | `editing-model.md` key tables list `A-j` / `A-k` | Its picker key tables are where kind keys are listed |

Risks checked: the codicons `cod-warning` U+EA6C, `cod-check`
U+EAB2, `cod-edit` U+EA73, `cod-question` U+EB32 shape from the bundled
icon face in one cell (`every_icon_shapes_from_the_icon_face_in_one_cell`);
the selection is drawn over the band, so a selected header shows the
selection color; the longest group hint (`Conflicts`, 61 cells) fits
the box from a 780 px wide window at 10 px cells; paging, the wheel, the
opening position and jumps keep the selection out of the pinned slot
(editor tests).

## Status

Planned 2026-11-25. Done 2026-11-25, 0.11.48 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
