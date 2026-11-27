# Change 208 Implementation Plan — Inline changes kept per document in a view

The maintainer reports that after opening a modified file from the git
status picker, which shows the file's changes inline, going to a
declaration and jumping back leaves only the current text: the old
(removed) lines are gone, though nothing was committed. The cause is
`Editor::put`: a view switching to another document is rebuilt from
`View::new`, which keeps the size, focus stamp and jump list but drops
`changes_shown`. Going to a declaration in another file and jumping
back both switch the document, so the setting is lost on the way out
and stays off on the way back. Jumps inside the file do not switch it
and are not affected.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#inline-changes) (Inline
changes), change [065](065-inline-changes.md) and the status picker's
opening rule in [git.md](../../architecture/git.md).

## Scope recap

In scope:

- **Per document in a view**: a view remembers, for each document it
  showed, whether that document's changes are shown. Switching the
  view to another document keeps the set; switching back shows the
  changes again if they were shown when it left, by any way back
  (jump list, buffer picker, opening the file, the tab bar, closing
  the document shown).
- **Toggle**: `git_diff_toggle` flips the setting for the view's
  current document only.
- **Status picker**: opening a file from it turns the setting on for
  that document in the view it lands in, as today.
- **Closed documents**: a removed document leaves every view's set.
- **Docs**: `git.md` (Inline changes: "per view and document in it"),
  `CHANGELOG.md`.

Out of scope:

- Keeping the setting in sessions (not kept today).
- A new split or window copying the setting from the view it came
  from (both start with it off, as today).
- Keeping the setting across closing and reopening a file: a reopened
  file is a new document and starts with it off, as a view opening
  does today.

## Sources of truth

- `crates/glyph-editor/src/editor.rs`: `Editor::put` (the rebuild),
  `Editor::show`, `Editor::go_to_spot`, `Editor::remove_document`.
- `crates/glyph-editor/src/git_diff.rs`: `Editor::toggle_changes`,
  `Editor::sync_change_blocks`.
- `crates/glyph-editor/src/git_status.rs`: `show_status_changes`.
- `crates/glyph-editor/src/view.rs`: `View::changes_shown`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | A fix of existing behaviour |
| Where the setting lives | `View::changes_shown: BTreeSet<DocumentId>`, the documents the view shows changes for; `View::changes_shown()` stays and answers for the current document | Coming back to a file shows what it showed; a file the view goes to keeps its own setting, so going to a declaration in another modified file does not show its old lines unasked; the state stays per view as `git.md` says, so two views of one file still differ |
| Carry the bool across `put` instead | No | Every file the view went to would show its old lines, unasked |
| Re-enable on jump back only | No | Misses the other ways back (buffer picker, opening the file, tabs) |
| On the document instead of the view | No | Two views of one document would no longer differ, against the per-view rule |
| Carried by `put` | Taken over like the jump list | `put` is the one place a view changes document |
| Closed documents | Removed from every view's set in `remove_document` | Ids are not reused today, but a set that only grows is state nobody can see |
| Splits and new windows | Start empty, as today | Not part of the fault; copying is a separate behaviour change |
| Public API | `View::changes_shown()` unchanged | The UI (`pane.rs`, `gutter.rs`) and tests keep reading it |
| Version bump | Next patch, untagged | Fix; no key, command or default users rely on changes |

## Files created / modified

- `crates/glyph-editor/src/view.rs`: the field becomes a set,
  `changes_shown()` checks the current document.
- `crates/glyph-editor/src/editor.rs`: `put` takes the set over;
  `remove_document` drops the document from every view's set.
- `crates/glyph-editor/src/git_diff.rs`: `toggle_changes` flips the
  current document; `sync_change_blocks` filters by the current
  document.
- `crates/glyph-editor/src/git_status.rs`: `show_status_changes`
  inserts the document.
- `crates/glyph-editor/tests/git_inline.rs`,
  `crates/glyph-editor/tests/git_status.rs`: new tests.
- `docs/architecture/git.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — The setting per document

- `View::changes_shown` becomes `BTreeSet<DocumentId>`; `View::new`
  starts it empty; `changes_shown()` is `contains(&self.document)`.
- `put` moves the set into the rebuilt view.
- `toggle_changes` inserts or removes the current document and
  returns whether it is in the set.
- `sync_change_blocks` picks views whose current document is in their
  set (or that still have a `changes_key`, to clear them).
- `show_status_changes` inserts the document.
- `remove_document` removes the id from every view's set.

## Phase B — Tests and docs

- Tests below; `git.md` Inline changes updated; changelog, version.

## Tests

- `git_inline.rs`: changes shown, the view switches to another
  document and back by `go_to_spot` (jump back): the blocks are back
  and `changes_shown()` is true.
- `git_inline.rs`: changes shown in document A, the view goes to
  modified document B: B shows no blocks, `changes_shown()` is false.
- `git_inline.rs`: toggling in B leaves A's setting as it was when the
  view returns to A.
- `git_inline.rs`: a closed document leaves the set (reopened file
  starts with changes hidden).
- `git_status.rs`: a file opened from the status picker, the view
  goes to another file and back: changes still shown.
- Existing tests (`a_view_opened_on_the_document_does_not_show_them`,
  `toggling_again_hides_the_changes`,
  `opening_shows_the_changes_in_the_view`) still pass unchanged.

## Definition of done

- The fault is gone: the old lines come back after a jump to another
  file and back.
- Tests above pass; `make ci` passes.
- `git.md` says the state is per view and per document shown in it.
- Version raised one patch step in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with a Fixed entry; roadmap row
  shows the version and `done`.

## Open risks to watch during implementation

- Other places that rebuild a view with `View::new` while keeping its
  place (session restore, `fill_restored`) may need the set too; check
  each caller of `View::new` with `..`.
- `changes_key` and the per-document block cache must rebuild for the
  document switched back to; `put` already resets `changes_key`, so
  `sync_change_blocks` should build them on the next `take_requests`.
- The `HEAD` parse request (`Request::ParseHead`) must be asked again
  for a document switched back to if its tree was dropped.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | None | — |

## Status

Done in 0.11.58 (untagged). Every phase landed; the tests above pass
and `make ci` passes. Session restore, splits and new windows start
with an empty set, as planned.

| Deferred | Why | Where it would go |
|---|---|---|
| Copying the setting into a new split or window | Behaviour change outside the fault | A change of its own if wanted |
