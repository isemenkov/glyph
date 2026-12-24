# Change 005 Implementation Plan — Undo tree

Step S05 of the [implementation plan](../../implementation-plan.md#text-core):
add to `glyph-core` a branching undo `History`. Each revision stores a
change set, its inverse and the selections before and after it. Undo
applies the inverse and restores the selection before; redo re-applies
the change; an edit after undo starts a new branch and older branches
stay reachable. Consecutive edits are grouped into one revision until
the group is sealed (mode change, save), the cursor moves between
edits, or a pause passes. Property tests check every sequence of
edits, undos, redos and jumps against a model that keeps the text of
every revision.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#history),
[editing-model.md](../../architecture/editing-model.md),
[testing.md](../../architecture/testing.md), change
[004](004-selections-and-transactions.md).

## Scope recap

In scope:

- `glyph-core::history`: `History`, `Revision` id, `HistoryError`.
- Recording a transaction (inverse computed from the rope before it is
  applied), grouping by seal, cursor move and pause.
- `undo`, `redo`, `jump_to(revision)`, `earlier(n)`, `later(n)`,
  `revision_at(Instant)`; each move applies to a `Rope` and returns the
  applied `Transaction`.
- Read access for the document layer: `current()`, `at_root()`,
  `can_undo()`, `can_redo()`.
- Unit tests for branching and grouping; property tests against a
  per-revision text model.
- `core.md`, `testing.md` updated.

Out of scope:

- `Document`, modified flag, saved revision, commands `u` / `U` and
  their keys: S06 / S07 / S13 (they use `current()` and `seal()`).
- Config key for the pause length: S08 (a constructor argument here).
- Commands for time-based navigation (`:earlier 10m`) and an
  undo-tree view: phase 3 or later, if asked for. The data and the
  lookup they need land here.
- Limiting history size or memory, persisting history across sessions:
  deferred (see Status).
- Restoring marks or diagnostics on undo: they map through the applied
  transaction like any other edit (S22, S28).

## Sources of truth

- [core.md "History"](../../architecture/core.md#history): a tree, not
  a stack; each node stores the transaction and its inverse; undo
  applies the inverse, redo re-applies; inserts grouped until mode
  change, cursor move or pause. The research's "DAG" and "redo applies
  the inverse" are already corrected there.
- [core.md "Transactions"](../../architecture/core.md#transactions):
  `compose`, `invert(original)`, `Selection::map`; "restoring the
  selection is the history's job".
- Helix `helix-core/src/history.rs` (MPL-2.0) and Vim `undo.c`
  (`g-` / `g+`, `:undolist`): read for the arena-of-revisions layout,
  the lowest-common-ancestor walk and chronological navigation only,
  nothing copied.
- No new dependency: std (`std::time::{Duration, Instant}`) and the
  existing `ropey`, `proptest`.

## Decisions

### Storage

| Decision | Proposal | Why |
|---|---|---|
| Layout | Arena `Vec<RevisionNode>`; node 0 is the root (empty change set, no parent). Node: `parent`, `depth`, `last_child: Option`, `changes`, `inverse`, `selection_before`, `selection_after`, `created: Instant` (time of its last merged edit). `current: usize`. Nodes are never removed, so a `Revision` stays valid for the life of the history | Indices instead of pointers or `Rc`; std only; ids are creation order, which `earlier` / `later` use |
| Revision id | `Revision(usize)` newtype, `Copy`, `Eq`, `Ord`; `History::current() -> Revision` | The document layer stores the saved revision (S13) and compares; a newtype keeps it from mixing with char indices |
| Root text length | `History::new(len)` keeps `len` on the root so the first record can check the rope length | Records against the wrong rope are caught at once |
| Pause | `History::new(len)` uses `DEFAULT_PAUSE` = 1 s; `History::with_pause(len, Duration)` for config (S08); `Duration::ZERO` turns time grouping off | Long enough that continuous typing stays one step, short enough that a stop to think starts a new one. Grouping does not depend on it alone: seals and cursor moves split steps too, so the exact value matters little. Pure crate holds no config |

### Recording and grouping

| Decision | Proposal | Why |
|---|---|---|
| Entry point | `History::apply(&mut self, tx: &Transaction, selection_before: &Selection, rope: &mut Rope, now: Instant) -> Result<(), HistoryError>`: checks `selection_before.is_within(len_before)`, inverts against `rope` before the edit, applies, records. Rope and history unchanged on error | The inverse needs the text before the edit; doing both in one call keeps rope and history from diverging. A bad `selection_before` would only surface at undo time, so it is rejected here |
| Several views | The stored selections are those of the view that made the edit; other views on the document map theirs through the transaction `apply` and every move return (S06) | One history per document, selections per view (editing-model.md); undo puts the cursor where the edit was made, as in Helix and Vim |
| Selection after | `tx.selection()` if set, else `selection_before.map(tx.changes())` | Redo must restore a selection; `None` in a transaction means "map the old one" (004) |
| Identity change sets | Not recorded; the call still applies the selection check and returns `Ok` | Selection-only transactions would fill the tree with empty steps |
| Clock | `now: Instant` passed in by the caller; the core never reads the clock | Pure crate; tests build instants as `base + Duration` |
| Grouping rule | A record merges into the current revision when all hold: the group is open (not sealed), the current revision is a leaf created by the last record, `now - last_record < pause`, and `selection_before` equals the current revision's `selection_after`. Otherwise a new revision | The last condition is "cursor move": any selection change between edits shows up as a mismatch, so the editor does not have to report moves |
| Merge | `changes = old.compose(new)`, `inverse = new_inv.compose(old_inv)`, `selection_before` kept, `selection_after` replaced | `(a·b)⁻¹ = b⁻¹·a⁻¹`; both composes are linear and need no copy of the old text |
| What merges | Any edit, not only inserts. The caller decides what one step is: it seals after every normal- and select-mode command, on mode change and on save, so only insert-mode edits ever merge. `seal()` is public. `core.md` "inserts are merged" is reworded to this | The core does not know modes. Inserts only would split typing at every backspace or newline, which neither Vim nor Helix does; one insert session is one step there. Keeping the rule in the caller keeps the core free of mode knowledge |
| Sealing | `seal()` closes the open group; `undo`, `redo` and jumps seal too | A save (S13) or mode change calls `seal()` so the saved revision is never changed in place afterwards |

### Navigation

| Decision | Proposal | Why |
|---|---|---|
| Undo | `undo(&mut self, rope) -> Result<Option<Transaction>, HistoryError>`: `None` at the root; else applies `inverse` with `selection_before`, moves to the parent, sets the parent's `last_child` to the node left | Returning the applied transaction lets the document layer update syntax and LSP (S20, S22) without recomputing it |
| Redo | `redo(&mut self, rope)`: follows `last_child`, `None` at a leaf; applies `changes` with `selection_after` | Redo returns to the branch last undone from, or the newest branch after an edit; `last_child` is set on both |
| Jump | `jump_to(&mut self, Revision, rope)`: path through the lowest common ancestor (walk up from the deeper node by depth, stored per node), inverses up and changes down composed into one change set. Selection: the target's `selection_after` when the path goes down, else the `selection_before` of the last node undone, so a jump up behaves like repeated undo. `last_child` updated along the way down. Unknown revision: `HistoryError::UnknownRevision`; `jump_to(current)` returns `None` | Makes every branch reachable; one composed change set means one syntax / LSP update per jump |
| Chronological | `earlier(n)` / `later(n)`: `jump_to(current - n)` / `jump_to(current + n)`, clamped to `0..len` | Vim's `g-` / `g+`: walks all branches in creation order with the same primitive |
| By time | `revision_at(Instant) -> Revision`: the newest revision with `created <= t` (binary search over nodes 1..: only the newest node ever merges, so `created` grows with the id); the root if none | Cheap now since `created` is stored for the pause anyway; a later `:earlier 10m` is then a command only |
| Invariants | Path composes cannot fail (lengths match by construction); a failure is returned as `HistoryError::Change`, never a panic, with a `debug_assert!` | Workspace lints forbid `unwrap`/`expect` in library code; the error path is unreachable in tests and is excluded from mutants with that reason if it survives |
| Errors | Every `History` method returns `HistoryError { Change(ChangeError), UnknownRevision { revision, len } }`; `Change` wraps the first failing apply (wrong rope length, selection out of bounds), rope and history unchanged. `Display`, `Error::source` | An unknown revision is not a change-set error, so `ChangeError` gains no variant; same style as 004, no `thiserror` |
| Version bump | Patch, `0.1.4` → `0.1.5`, untagged | New backwards-compatible code before 1.0; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-core/src/history.rs`
- `crates/glyph-core/tests/history.rs`
- `docs/plans/changes/005-undo-tree.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.5`; `Cargo.lock`.
- `crates/glyph-core/src/lib.rs`: module and re-exports.
- `crates/glyph-core/tests/common/mod.rs`: strategy for a sequence of
  history operations (edit, undo, redo, jump, seal, pause).
- `docs/architecture/core.md`: "History" section (layout, grouping
  rule, navigation, seal on save and mode change).
- `docs/architecture/testing.md`: `glyph-core` row (history property
  test).
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.5` section.

## Phase A — Tree and navigation

1. `Revision`, `History::new` / `with_pause`, `apply` without grouping
   (every record a new revision), `undo`, `redo`, `current`,
   `can_undo` / `can_redo`; version `0.1.5`; `lib.rs`.
2. Unit tests for linear undo / redo and branching. `make test`.

## Phase B — Grouping

1. Open group, `seal`, pause and selection checks, merge by compose.
2. Unit tests for every grouping condition. `make test`.

## Phase C — Jumps

1. `jump_to` via the common ancestor, `earlier`, `later`, error for an
   unknown revision.
2. Unit tests; operation strategy in `tests/common`; property tests.
   `make test`.

## Phase D — Docs and checks

1. `core.md`, `testing.md`; `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci`.
3. Diff mutation run (new module in a pure crate), after approval;
   missed mutants get tests here.
4. Clear the incremental cache.

## Tests

Unit tests (`#[cfg(test)]` in `history.rs`):

- New history: `undo` and `redo` return `None`, rope unchanged.
- Edit, undo, redo: text and selection after each step; undo restores
  `selection_before`, redo `selection_after`.
- Branching: edit A, edit B, undo, edit C; `redo` from A goes to C;
  `jump_to(B)` gives B's text; then `undo` and `redo` go back to B
  (`last_child` follows the jump).
- Grouping: three inserts at a moving cursor within the pause are one
  revision, one undo removes all three; a pause of exactly `pause`
  starts a new one, one just under it does not; a selection change
  between edits starts a new one; `seal()` starts a new one; an edit
  after `undo` never merges into the parent.
- A merged group's inverse restores the text before the group
  (insert, backspace, insert).
- Identity transaction: not recorded, `current()` unchanged.
- Transaction without a selection: `selection_after` is the mapped
  `selection_before`.
- Rope of the wrong length: `apply`, `undo`, `redo`, `jump_to` error,
  rope and `current()` unchanged.
- `earlier` / `later` clamp at the root and the newest revision and
  visit branches in creation order.
- `jump_to` an unknown revision errors; `jump_to(current)` returns
  `None`; a jump up to an ancestor restores the `selection_before` of
  the last node undone, a jump across branches the target's
  `selection_after`.
- `selection_before` past the rope length: `apply` errors, nothing
  recorded.
- `with_pause(len, Duration::ZERO)`: no edit merges by time.
- `revision_at`: before the first edit gives the root, between two
  revisions the older, after a merge the merged revision's last time.
- `Display` of every `HistoryError` variant names its numbers;
  `source()` of `Change` is the inner error.

Property tests (`proptest`, `crates/glyph-core/tests/history.rs`):

- Model: `Vec<String>` text per revision id plus the current id. For a
  random sequence of edits (via the 004 edit strategy), undos, redos,
  jumps, seals and pauses: after every step the rope equals the
  model's text for `current()`; a merged edit replaces the model text
  of the current id.
- Undo until `None` gives back the original text from any state.
- Each returned transaction, applied to a copy of the rope before the
  step, gives the rope after it (what S20 / S22 rely on).
- Every returned selection is within the new text length.
- `jump_to(r)` from any state gives the same text as reaching `r` by
  undo and redo steps.

Checks:

- `make ci` passes (`df -h /` first).
- Diff mutation run after approval
  (`git diff master > mutants.diff`,
  `make mutants ARGS="--in-diff mutants.diff"`).
- Failing proptest cases go to `proptest-regressions/` and are
  committed.

## Definition of done

- `glyph-core` exposes `History`, `Revision`, `HistoryError`; no
  panics on bad input.
- All listed unit and property tests pass; diff mutation run has no
  missed mutants (or each is excluded with a reason).
- `core.md`, `testing.md` updated.
- Root `Cargo.toml` version `0.1.5`; `CHANGELOG.md` has
  `## [0.1.5] - <date> (untagged)` with an `Added` entry for the undo
  tree.
- `make ci` green; `cargo deny` passes; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- `core.md` says "inserts are merged"; this plan merges any edit and
  leaves "which edits form a step" to the caller through `seal()`.
  Approval of this plan approves rewording `core.md` to match.
- Pause default 1 s: Vim and Helix do not group by time, Emacs groups
  about 20 chars; seals and cursor moves split most steps anyway. Tune
  when S07 is usable, config key in S08.
- Merging changes the current revision in place. If the document layer
  forgets to `seal()` on save, the saved revision changes after the
  save and the modified flag is wrong. `core.md` states the rule; S13
  tests it.
- Compose cost grows with the op count of a long group (many cursors,
  long insert session): linear per keystroke. Watch in K1.
- Memory grows without bound: every revision keeps its inserted and
  deleted text. Fine for phase 1; a limit is in the deferral table.
- 003 and 004 still wait for their diff mutation runs, and `Last run:`
  is `never`; a full run covers all three. The maintainer skipped
  mutation testing this session: if this change is implemented this
  session, its diff run is deferred and the row stays `implemented,
  mutation run pending`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Revision` with `current()` only | Also `Revision::new`, `index`, `ROOT`, `Display`; `History::revision_count()` | `jump_to` takes any id, `UnknownRevision` needs one that does not exist, and clamping and tests need the count |
| `last_child` updated along the way down on a jump | Updated along the way up as well, then down | A jump up then behaves like repeated undo for a later redo; down overwrites the common ancestor's entry |
| Property test: `jump_to(r)` equals reaching `r` by undo and redo | `jump_to(r)` from the final state equals the model text of `r`, which every undo, redo and jump step is checked against | Parent links are not public, so a literal undo/redo walk to `r` would need tree access the API does not give |
| `edits(len)` strategy reused | Split into `edit_steps()` seeds and `edits_from(len, steps)`; `edits(len)` built on them | History edits need the text length at the step, known only while running |

## Status

Planned 2026-11-02. Implemented 2026-11-02: `History`, `Revision`,
`HistoryError` in `glyph-core`, 20 unit tests, 3 property tests,
`make ci` green. Diff mutation run not yet approved; row stays
`implemented, mutation run pending`.

| Deferred | Why | Where it would go |
|---|---|---|
| History size / memory limit | Not needed for phase 1 | Own change after K1 or when a large-file benchmark asks for it |
| Persistent undo across sessions | Not in scope tiers | The phase 3 sessions step, if asked for |
| `:earlier 10m` command, undo-tree view | Commands and UI; `revision_at` lands here | Phase 3 polish, if asked for |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
