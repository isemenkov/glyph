# Change 209 Implementation Plan — Inline changes against the index from the status picker's Changes rows

The maintainer reports that a file the git status picker previews with
removed and added lines shows only added lines once opened. The file
is `AM`: added to the index, then edited again. The picker's `Changes`
rows preview the work tree against the index (`status_preview`), but
the inline changes of the opened view always compare with `HEAD`
(`Changes::compute`, `sync_change_blocks`). The file is not at `HEAD`,
so it is one added hunk and has no old lines to show. The same gap
shows for any file with staged changes: the preview shows what is not
staged yet, the opened file shows staged and unstaged together.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#inline-changes) (Inline
changes), changes [065](065-inline-changes.md) and
[208](208-inline-changes-per-document.md).

## Scope recap

In scope:

- **Base per document in a view**: a view shows a document's inline
  changes against `HEAD` or against the index. 208's set of documents
  becomes a map from document to that base.
- **Status picker**: opening a file from a `Changes` row shows its
  changes against the index; from `Staged` or `Conflicts`, against
  `HEAD`, as today. Several rows opened at once each take their own
  row's base; a folder row gives its group's base to every file in it.
- **Toggle**: `git_diff_toggle` hides the changes, or shows them
  against `HEAD`, as its description says. A document shown against
  the index is hidden by it; toggling again shows it against `HEAD`.
- **What follows the base**: the old rows above each hunk (index lines
  instead of `HEAD` lines), the new lines' backgrounds and changed
  words in the pane, the deleted marks the gutter draws at old rows,
  and the highlighting of the old rows (the index text parsed like
  the `HEAD` text).
- **No staged changes**: index and `HEAD` the same blob, both bases
  show the same rows.
- **Docs**: `git.md` (Inline changes), `CHANGELOG.md`.

Out of scope:

- The gutter's change signs: they stay against `HEAD` with their
  staged / partly / unstaged styles, which is what they are for.
- Hunk commands (`]g`, `[g`, select, revert, stage, unstage): they
  keep working on the hunks against `HEAD`.
- A command or key to switch a shown document to the index without the
  picker.
- A label saying which base the view shows.

## Sources of truth

- `crates/glyph-editor/src/git_diff.rs`: `Changes::compute`,
  `Changes::map`, `change_blocks`, `old_rows`, `OldRows`,
  `Editor::toggle_changes`, `Editor::sync_change_blocks`,
  `queue_head_parse`, `head_parse_result`.
- `crates/glyph-editor/src/git_status.rs`: `status_preview`,
  `open_status_rows`, `show_changes_on_open`, `show_status_changes`.
- `crates/glyph-editor/src/view.rs`: `View::changes_shown`.
- `crates/glyph-editor/src/request.rs`: `Request::ParseHead`.
- `crates/glyph/src/parse.rs`: the parse queue keyed by document and
  `head`.
- `crates/glyph-ui/src/pane.rs` (`changes`), `crates/glyph-ui/src/gutter.rs`
  (`diff_marks`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Fixes the mismatch between the picker and the opened file; no new command or key |
| Which base the picker opens with | The row's group: `Changes` → index, `Staged` and `Conflicts` → `HEAD` | The opened file shows what the row previewed; a `Changes` row is about what is not staged yet |
| Instead: always `HEAD` (as today) | No | A new file staged then edited shows nothing as changed, and a file with staged changes shows more than the row said |
| Instead: both layers at once (index lines above unstaged hunks, `HEAD` lines above staged ones) | No | Two kinds of old rows on one hunk are hard to read, and it needs the most code; one base at a time matches the picker |
| Where the base lives | `View::changes_shown: BTreeMap<DocumentId, ChangesBase>`, `ChangesBase::{Head, Index}`; `View::changes_shown()` stays, `View::changes_base() -> Option<ChangesBase>` added | Per view and document, as 208 made it; two views of one file can differ |
| Toggle | Removes the document if shown (either base), else inserts `Head` | The toggle keeps one meaning; showing against the index stays the picker's |
| Hunks against the index | `Changes::unstaged` becomes `Vec<Hunk>` (stage `Unstaged`, words against the index text); when index and `HEAD` are the same blob it is `hunks` | Old rows, backgrounds and words need full hunks; one list instead of a second copy beside `LineHunk`s |
| Moving them through edits | `Changes::map` moves `unstaged` the way it moves `hunks`, an edit dropping words | Same rule as today's hunks |
| `Changes::shown(base)` | Returns `hunks` or `unstaged`; `shown_in(base, lines)` like `hunks_in` | The pane and gutter ask once, by the view's base |
| Old rows cache | `OldRows` keyed also by the base; `ChangesKey` gains the base | Two views of one document on different bases must not share rows |
| Highlighting index rows | `Request::ParseHead` becomes `Request::ParseBase { side: BaseSide, .. }`, `head_syntax` / `head_serial` one per side; the binary's queue key `(document, side)` | Index rows get syntax colors like `HEAD` rows; one queue rule for both sides |
| Conflicts | `Conflicts` rows open against `HEAD`; a document without an index side shown against the index shows no old rows | A conflict has no index text; today's conflict view is unchanged |
| Version bump | Next patch, untagged | Fix: no key, command or config changes; only rows opened from `Changes` look different |

## Files created / modified

- `crates/glyph-editor/src/view.rs`: map instead of set,
  `changes_base()`.
- `crates/glyph-editor/src/git_diff.rs`: `ChangesBase`, `BaseSide`,
  `Changes::unstaged` as hunks, `shown` / `shown_in`, `map`, blocks by
  base, per-side parse and syntax, toggle.
- `crates/glyph-editor/src/git.rs`: per-side syntax fields.
- `crates/glyph-editor/src/git_status.rs`: paths opened with their
  group's base; `show_changes` as a map.
- `crates/glyph-editor/src/editor.rs`: `put` and `remove_document`
  with the map.
- `crates/glyph-editor/src/request.rs`: `ParseBase`.
- `crates/glyph/src/parse.rs`, `crates/glyph/src/activity.rs` and the
  binary's request dispatch: `ParseBase`.
- `crates/glyph-ui/src/pane.rs`, `crates/glyph-ui/src/gutter.rs`,
  `crates/glyph-ui/src/scrollbar.rs`, `crates/glyph-ui/tests/common/mod.rs`:
  hunks by base, the renamed request.
- `crates/glyph-editor/tests/git_inline.rs`,
  `crates/glyph-editor/tests/git_status.rs`, `git_diff.rs` unit tests.
- `docs/architecture/git.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Hunks against the index

- `unstaged: Vec<Hunk>` with words against the index text; the
  staging logic (`Blocks`, `reverts`, `stage_text`, `unstage_text`)
  reads their line ranges as before.
- `map` moves them like `hunks`.
- `shown(base)`, `shown_in(base, lines)`.

## Phase B — The base per view

- `ChangesBase`, the map in `View`, `changes_base()`, `put`,
  `remove_document`, toggle.
- `show_changes` map; `open_status_rows` gives each path its row
  group's base; `show_status_changes` inserts it.

## Phase C — Rows, parse, drawing

- `sync_change_blocks` builds blocks from `shown(base)` and the base's
  text; the cache and key include the base.
- `ParseBase` per side, asked for the side a showing view needs.
- Pane backgrounds and words, gutter old marks by the view's base.

## Phase D — Tests and docs

- Tests below; `git.md`; changelog, version.

## Tests

- `git_diff.rs` unit: a file not at `HEAD`, staged, then edited: its
  `unstaged` hunks are the edits against the index, with words where a
  line changed; with index equal to `HEAD`, `unstaged == hunks`.
- `git_diff.rs` unit: an edit inside an unstaged hunk keeps it and
  drops its words; one next to two joins them.
- `git_status.rs`: an `AM` file opened from its `Changes` row shows
  blocks of index lines and `changes_base() == Some(Index)`; from a
  `Staged` row, `Head`.
- `git_status.rs`: a folder `Changes` row opened in splits: every
  view against the index.
- `git_inline.rs`: toggle on a document shown against the index hides
  it; toggling again shows it against `HEAD`.
- `git_inline.rs`: two views of one document on different bases have
  their own blocks.
- `git_inline.rs`: the index text is parsed once per generation when a
  view shows the index; old rows get syntax roles after the result.
- Existing inline and status tests pass with `ParseHead` renamed.

## Definition of done

- An `AM` file opened from its `Changes` row shows the removed lines
  its preview showed.
- Tests above pass; `make ci` passes.
- `git.md` Inline changes says which base the picker and the toggle
  use.
- Version raised one patch step in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with a Fixed entry; roadmap row
  shows the version and `done`.

## Open risks to watch during implementation

- Words for `unstaged` cost a second word diff when the index differs
  from `HEAD`; both share `DIFF_DEADLINE`, so a slow file may get
  words on one list only.
- A view against the index draws no row for a hunk that is staged
  only, while the gutter still signs it (outlined). The outline is
  what tells it apart; check it reads clearly.
- Staging from a view against the index moves the index, so the base
  generation moves and blocks rebuild; check no flicker of stale rows.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Request::ParseBase { side: BaseSide, .. }`, an enum beside `ChangesBase` | `side: ChangesBase`; the binary's queue key `(document, Option<ChangesBase>)` | The two enums would have the same two values; one type keeps the view's base and the parsed side from drifting apart |
| `OldRows` keyed also by the base | One `OldSide` (syntax, its serial, the old rows cache) per base in `GitState::old` | Two views of one document on different bases keep their own cache instead of rebuilding each other's |
| `Untracked` rows not named | Open against `HEAD`, as before | An untracked file has no base, so either shows nothing; `HEAD` keeps today's behaviour |
| — | Gutter draws the old bars of the base's hunks first, then the `HEAD` signs; a deletion's sign gives way to a bar on its line | The bars and signs come from two lists now; three scene snapshots changed only in quad order |

## Status

Done in 0.11.59 (untagged). Every phase landed; the tests above pass
and `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Hunk commands following the view's base | Separate behaviour change | A change of its own if wanted |
| A command to show a document against the index without the picker | New command, outside the fault | A change of its own if wanted |
