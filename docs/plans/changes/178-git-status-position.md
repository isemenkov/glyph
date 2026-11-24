# Change 178 Implementation Plan — Git status picker keeps its position

`git_status` (`space g g`) always opens on the first file row. Opening
a file from it closes the picker, so walking the changed files one by
one means scrolling back down to where one was each time. `space .`
puts the position back, but only for the picker closed last: any other
picker in between loses it. This change makes `git_status` open on the
row it was closed on, at the same place in the list, as its folds
already are.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#status-picker) and on
changes [067](067-git-status-picker.md) and
[161](161-git-status-tree.md).

## Scope recap

In scope:

- **Kept.** Closing the status picker, by any way (`ret`, `C-v`,
  `C-s`, `esc`, another picker opening), keeps for its repository root
  the target of the selected row and how many rows below the top of
  the list it was.
- **Put back.** The next `git_status` in that root selects the kept
  row and scrolls so it is the same number of rows from the top, as
  far as the list allows. A root with nothing kept opens on the first
  file row, as today.
- **Gone row.** A kept file no longer listed in its group (committed,
  staged, discarded) selects the nearest folder above it in its group,
  else the group's header, else the first file row. A row folded away
  selects its nearest shown folder.
- **Lifetime.** Kept per root while Glyph runs and through a project
  switch, as the folds. Not saved in the session.
- Docs, changelog, version.

Out of scope:

- Keeping the query or the marks on a new `git_status`; `space .`
  keeps doing that.
- Keeping the position of other pickers.
- Saving it in the session across restarts.
- Changing `space .`, the refresh after a stage, or folds.

## Sources of truth

- `crates/glyph-editor/src/git_status.rs`: `StatusState` (`folds`,
  `leave`), `open_status_picker`, `close_status`,
  `git_status_result` (`StatusFor::Open` arm, `first_file`).
- `crates/glyph-editor/src/git_tree.rs`: `ChangeTree::node_near`,
  `first_file`.
- `crates/glyph-editor/src/picker/mod.rs`: `change_changes` /
  `change_tree` (node to row through `row_near`), `selected`,
  `scroll`, `set_scroll`, `target`.
- `crates/glyph-editor/src/pickers.rs`: `take_picker` (calls
  `close_status` on every close), `open_picker_with` (height set
  before rows arrive).
- `docs/architecture/git.md` § Status picker ("The first file row is
  selected on opening").

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer, 2026-11-24) | A small change to how an existing picker opens, like its folds |
| What is kept | The selected row's `Target::Change` and its offset from the top (`selected - scroll`) (maintainer, 2026-11-24: selection and scroll) | The list looks as it was left. The offset, not the raw scroll, keeps the row on the same screen line when rows above it come or go |
| Not kept | Query and marks | A new opening starts clean; `space .` is the way back to the whole state |
| Where | `StatusState::positions: BTreeMap<PathBuf, Position { target, offset }>`, written in `close_status` beside the folds, kept by `leave` | One place for the per-root memory of the picker; the same lifetime as the folds (maintainer, 2026-11-24) |
| Closed while a query was typed | Kept as well: the selected row's target and its offset in the filtered list | The target exists in the unfiltered tree too (context rows are its folders or header), and the offset is still the screen line |
| Picking the row | `node_near(kept).or_else(first_file)` in the `StatusFor::Open` closure; `change_tree`'s `row_near` covers a folded row | Reuses the fallback the refresh after a stage already uses (maintainer, 2026-11-24: nearest row) |
| Scroll | After the rows are set: `set_scroll(selected.saturating_sub(offset))`, clamped by `show_selected` | The height is known at opening (`open_picker_with`), so the clamp is right on the first frame |
| `space .` | Unchanged: its `Resume` still wins with its own selection and scroll | It already restores more than this |
| Version | Next patch, untagged (maintainer left it to the best choice) | Backwards compatible: no key, command or config changes, and a root opened for the first time still starts on the first file row. Nobody relies on losing the place |

## Files created / modified

Modified:

- `crates/glyph-editor/src/git_status.rs`: `Position`,
  `StatusState::positions`, `leave`, `close_status`, the
  `StatusFor::Open` arm.
- `crates/glyph-editor/tests/git_status.rs`: new tests.
- `docs/architecture/git.md` § Status picker: opening and the kept
  position.
- `CHANGELOG.md`, root `Cargo.toml` version, `Cargo.lock`,
  `docs/roadmap.md`.

## Phase A — Keep and put back

1. `struct Position { target: Target, offset: usize }`;
   `StatusState::positions` keyed by root; `leave` keeps it with the
   folds.
2. `close_status`: with a selected row, insert `Position { target,
   offset: selected - scroll }` for the root; without one (empty
   list), remove the root's entry.
3. `StatusFor::Open`: look up the root's position; select
   `node_near(&target)`, else `first_file()`; then
   `set_scroll(selected.saturating_sub(offset))`.

## Phase B — Docs and check

1. git.md § Status picker: replace "The first file row is selected on
   opening" with the kept position and its fallbacks.
2. Changelog, version, roadmap row; `make ci`.

## Tests

In `crates/glyph-editor/tests/git_status.rs`, with a picker height
small enough to scroll:

- Selecting a file far down, opening it with `ret`, then `git_status`
  and the same status answer: the same row is selected at the same
  offset from the top.
- Closing with `esc`, and closing by opening another picker, keep it
  too.
- The kept file gone from its group: the nearest folder above it is
  selected; its whole folder gone: the group's header; the group gone:
  the first file row.
- The kept row inside a folder folded since: the folder row.
- New rows above the kept one: it stays on the same screen line; near
  the end of the list the scroll is clamped.
- Two repository roots keep their positions apart; a root never opened
  starts on the first file row.
- Closed with a query typed: the next opening has an empty query and
  the row kept selected.
- `space .` still restores query, marks, selection and scroll as
  before.
- Every existing test keeps its assertions; `make ci` green.

## Definition of done

- `space g g` after opening a file from it shows the same row
  selected at the same place in the list.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with a Changed entry.
- git.md updated; roadmap row `done`; `make ci` passes; incremental
  cache cleared.

## Open risks to watch during implementation

- The `Open` read answers after the picker opened; if a newer
  `git_status` replaced it in between, the position must come from the
  state as it is when the answer is taken, not when it was asked.
- A position kept for a status that was empty at its last close would
  point nowhere; removing the entry then keeps the fallback simple.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.11.36 (untagged), 2026-11-24.

| Deferred | Why | Where it would go |
|---|---|---|
| Saving the position in the session | Not asked; the folds are not saved either | A session change keeping both |
