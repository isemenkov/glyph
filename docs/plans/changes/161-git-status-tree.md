# Change 161 Implementation Plan — Git status as a tree

The git status picker lists the changed files flat, one row per file
with its path relative to the root. The maintainer asked for the changed
files as a tree, with folders and file icons like the explorer, instead
of the plain list.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#status-picker) (status
picker), [ui.md](../../architecture/ui.md#picker) (picker rows, inline
columns, fold markers, icons), [editing-model.md](../../architecture/editing-model.md)
(the symbol outline's tree, folds and context rows).

## Scope recap

In scope:

- Status picker rows as one tree per group, VS Code style: a header
  row per non-empty group, `Conflicts`, `Staged`, `Changes`,
  `Untracked`, each with its count, then that group's files under their
  folders. A file with staged and unstaged changes (`MM`) has a row in
  `Staged` (index letter, `--cached` preview) and one in `Changes` (work
  tree letter, work tree preview).
- Rows: guides `│ ` `├╴` `└╴`, fold marker, icon and name inline (the
  outline's layout); then a dim detail column (a rename's old path) and
  the row's change letter right-aligned in its color. Folder rows show
  `cod-folder` in `explorer-dir`, file rows their `FileIcon` (change
  160).
- Compact folders: a folder whose only child is one folder is shown as
  one row, `crates/glyph-editor/src`.
- Folds: `A-h` / `A-l` / `A-H` / `A-L` as in the outline; `ret` on a
  folder or header row toggles its fold. Folds are kept per repository
  root by group and folder path while Glyph runs, so a refresh after a
  stage, `space .` and the next opening keep them. Everything starts
  unfolded.
- Folder and header rows act on the files under them: `A-s` / `A-u` on
  them, or marked, stage or unstage every file below; `ret`, `C-v`,
  `C-s` with folder rows marked open the files below with the other
  marked files.
- Query: empty, the tree with folds. Otherwise every file whose path
  relative to the root matches (`nucleo`, as today's `path` column),
  with its folders and group header as dim context rows, in tree order,
  folds ignored; selection on the best match, moving skips context rows
  (the outline's rules). `%path:` keeps working.
- The tree machinery the outline has (flattened nodes with parent,
  depth and subtree end, folds, rows shown, context rows, guides, best
  match) moves to a shared `picker::tree` module used by the outline
  and the status tree, so both behave the same.

Out of scope:

- The explorer itself stays one directory at a time.
- A switch back to the flat list (a config key or toggle key); the tree
  replaces it.
- Per-folder letters or aggregated counts on folder rows.
- `:git-add` / `:git-unstage` by glob: unchanged.
- Diff of a whole folder in the preview: folder and header rows show no
  preview.

## Sources of truth

- `crates/glyph-editor/src/symbols.rs`: `Outline` (`items`, guides,
  `fold`, `unfold`, `fold_all`, `refresh`, `row_near`, `is_context`,
  `best`), the code the shared tree is cut from.
- `crates/glyph-editor/src/picker/mod.rs`: `with_outline`,
  `change_outline`, `skip_context`, `fold_key`.
- `crates/glyph-editor/src/git_status.rs`: groups, letters, `by_path`,
  staging.
- VS Code Source Control's tree view mode: groups as roots, compact
  folders, a file in both Staged and Changes.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (asked: core) | Maintainer's answer |
| Groups | One tree per group under header rows (asked) | Maintainer's answer; keeps the conflicted-first order and makes staged vs unstaged visible at a glance |
| `MM` file | A row in `Staged` and one in `Changes`, each with its own letter and preview | Each row then has one letter and one diff; matches the group it is under |
| Row targets | New `Target::Change { group, path, dir }`, `path` absolute; a header's `path` is the root with `dir = true` | Two rows of one file need distinct targets so selection and marks keep by target across refreshes; folder rows need a target to stage and fold |
| Actions on an `MM` row | `A-s` on either row stages the file, `A-u` on either unstages it | Same file; staging is per file in git, the group only says which diff is shown |
| Folder rows (asked: "make the best") | Fold, stage / unstage all files below, compact single-folder chains | All three: folding keeps big change sets readable, folder staging is the main use of a tree, compacting avoids deep empty nesting |
| `ret` on a folder or header row | Toggles its fold | A folder has nothing to open; the explorer's `ret` enters a directory, the closest meaning in a tree |
| Folder icon with `icons = false` | Fold marker only, no `▸` folder mark | `▾ ▸ src` would show two markers; the fold marker already says folder |
| Query (asked) | Matches with dim ancestor context rows, the outline's rules | Maintainer's answer |
| What a query matches | A file's whole path relative to the root; highlight on the name cell for matched chars inside the name | Typing a folder name must find its files, as the flat list did |
| Fold memory | Per root, by `(group, folder path)`, while Glyph runs | As the outline's per-document folds; survives the refresh after each stage |
| Shared tree | Extract `picker::tree` from `Outline`; `Picker`'s `outline` field becomes a tree field over both | One implementation of guides, folds, context rows and skip rules instead of two copies drifting |
| Preview of folder and header rows | None (empty pane) | A folder diff is out of scope |
| Version bump | Next patch, untagged | New picker layout, backwards compatible: same command, keys and config; the flat list was a view, not an interface users configure (CLAUDE.md table: feature before 1.0) |

## Files created / modified

Created:

- `crates/glyph-editor/src/picker/tree.rs`: the shared tree (nodes,
  folds, rows shown, query, guides, context rows, best match).
- `crates/glyph-editor/src/git_tree.rs`: building the per-group change
  tree from the status rows, compacting folders, its items and fold
  memory per root.

Modified:

- `crates/glyph-editor/src/symbols.rs`: `Outline` on top of
  `picker::tree`.
- `crates/glyph-editor/src/picker/mod.rs`: the tree field for both
  kinds, `change_tree`, fold keys, `ret` on a folder row,
  `GIT_STATUS` columns (inline guides, fold, icon, name; detail; letter
  right-aligned).
- `crates/glyph-editor/src/picker/item.rs`: `Target::Change`.
- `crates/glyph-editor/src/picker/action.rs`: hints for the fold keys
  on the status picker.
- `crates/glyph-editor/src/git_status.rs`: rows through the tree; stage,
  unstage, open and preview resolving `Target::Change` (folders to
  their files); resume and refresh keeping folds, marks and selection.
- `crates/glyph-editor/src/pickers.rs`: resume of the status picker
  by `Target::Change`.
- `crates/glyph-editor/src/lib.rs`: the module.
- `crates/glyph-ui/src/picker.rs`: header row style (group name in
  the text color, its count dim), drawing tests.
- `crates/glyph-editor/tests/git_status.rs`: tests below.
- `docs/architecture/git.md`, `docs/architecture/ui.md`,
  `docs/architecture/editing-model.md` (outline now on the shared tree),
  `CHANGELOG.md`, `Cargo.toml` / `Cargo.lock` (version),
  `docs/roadmap.md`.

## Phase A — Shared tree

Cut `picker::tree` out of `Outline`: nodes with parent, depth and
subtree end, folds, the rows shown for a query, context rows, guides,
best match, `row_near`. `Outline` keeps symbols, kinds and its kind
filter on top. `Picker` holds the tree for either kind. Outline tests
pass unchanged.

## Phase B — Change tree

`git_tree.rs`: from the status rows, per group, a header node, folder
nodes (compacted), file nodes; `MM` in two groups. Items: guides,
fold, icon, name inline; detail; letter. Folds per root by `(group,
folder)`. Unit tests on shape, order, compacting, letters.

## Phase C — Picker behaviour

`Target::Change`; fold keys and `ret` on folders; query over paths with
context rows; stage, unstage and open resolving folder and header rows
to their files; preview per row's group; refresh and resume keeping
folds, marks and selection by target. Integration tests.

## Phase D — Drawing and docs

Header row and letter column in `glyph-ui`, `icons = false` look,
drawing tests. Docs, changelog, version, `make ci`.

## Tests

- Tree shape: groups in order conflicted, staged, changes, untracked,
  empty groups absent, counts on headers; folders before files, each by
  name; `MM` in two groups with their letters.
- Compacting: `a/b/c/x.rs` and `a/b/c/y.rs` give one `a/b/c` row; a
  folder with a file and a subfolder is not compacted.
- Guides match the outline's for the same shape (shared code).
- Folds: `A-h` on a file folds its folder and selects it; `A-H` / `A-L`;
  `ret` on a folder toggles; folds survive a stage refresh and `space .`.
- Query: `glyph-editor` matches every file under that folder, its
  folders dim context, selection on best match, moving skips context.
- Staging: `A-s` on a folder row sends every file under it in that
  group; `A-u` on the `Staged` header unstages every staged file;
  marked folder plus marked file sends the union once.
- Open: marked folder opens its files as tabs; a deleted file still
  says `deleted in the work tree`.
- Preview: `Staged` row of `MM` asks `--cached`, its `Changes` row the
  work tree; folder row asks nothing.
- Rename row: placed under the new path, old path in the detail.
- Outline: existing tests pass on the shared tree.
- UI: row cells drawn as guides, fold, icon, name, detail, right-aligned
  letter; `icons = false` folder row has no second marker.

## Definition of done

- Phases A–D done; status picker shows the per-group tree as above.
- `make ci` green.
- Version raised one patch step in `Cargo.toml`, `## [x.y.z] -
  YYYY-MM-DD (untagged)` on top of `CHANGELOG.md` under Changed.
- `git.md`, `ui.md`, `editing-model.md` updated; roadmap row done with
  the version.

## Open risks to watch during implementation

- Extracting the tree may change the outline's behaviour in edge cases
  (selection after a fold, context skip); keep its tests unchanged.
- Marks are kept by index today in parts of `Picker`; rows rebuilt on
  every fold must keep marks by target.
- Big change sets (thousands of files): building the tree per query
  must stay cheap; measure with a few thousand entries.
- `A-a A-s` "every row shown" now includes header rows; the union of
  files must not send a file twice.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The row's change letter | A conflicted row shows both letters (`UU`, `AA`, `DU`); the letter column is up to two cells | One letter would hide which side added or deleted the file |
| Header row style in `glyph-ui` (group name in the text color, count dim) | The count is drawn in the folded-mark cell with `CellStyle::Dim` / `Folded`; no new cell style | Same look with the existing styles; a folded header reads `▸ Staged 3 …` |
| Icon inline as in the outline | New `Column::inline_icon` (`INLINE_ICON` = 2 cells counted in the next column) and a space after the icon drawn in `glyph-ui`'s `row_text` with icons on | An empty icon text with icons off (no `▸` for folders) would make the name column too narrow with icons on |
| Preview per row's group | The preview cache and the asked preview are keyed by path and diff kind (`None`, staged, work tree) in `picker/preview.rs` and `pickers.rs` | Keyed by path alone the `Staged` and `Changes` rows of one file, or a `D?` file's diff and file preview, shared one entry |
| `ret` on a folder toggles its fold | Done in `picker_action` (`Picker::toggle_selected_fold`), so a double click folds too; only with no rows marked | With marks `ret` opens the marked rows, as planned |
| `A-a` marks every row shown | Context rows are not marked | A marked context folder would stage every file under it, not only the matches |
| Folds kept per root while Glyph runs | Kept through a project switch too (`StatusState::leave` keeps them) | They are keyed by root, so another project's stay apart |
| — | `Picker::is_stale` of a tree picker is its `walking` alone | A tree picker resumed with a query kept `…` forever (the outline too); found while testing resume |
| Measure a few thousand entries | 5 000 entries (6 911 rows): building 33 ms per status read, a query 6 ms (release) | Within a key press; no change needed |

## Status

Done in 0.11.2 (untagged). Phases A–D landed; `make ci` green.

| Deferred | Why | Where |
|---|---|---|
| Toggle between tree and flat list | Not asked; the tree replaces the list | A later picker change if wanted |
| Folder diff preview | Out of scope | A later git change |
