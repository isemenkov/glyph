# Change 004 Implementation Plan — Selections and transactions

Step S04 of the [implementation plan](../../implementation-plan.md#text-core):
add to `glyph-core` a `Selection` (a non-empty list of ranges with one
primary), a `ChangeSet` of retain / delete / insert operations covering
the whole document that can be applied, composed, inverted and used to
map positions, and a `Transaction` pairing a change set with the
selection after it. Property tests check every operation against a
`String` reference model.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#transactions),
[editing-model.md](../../architecture/editing-model.md),
[testing.md](../../architecture/testing.md).

## Scope recap

In scope:

- `glyph-core::selection`: `Range`, `Selection`, `SelectionError`.
- `glyph-core::change`: `Edit`, `ChangeSet`, `Operation`, `Assoc`,
  `ChangeError`; build from sorted edits, apply to a `Rope`, compose,
  invert, map one position, many positions and a whole selection.
- `glyph-core::transaction`: `Transaction` (change set plus optional
  selection), built from edits or from one edit per selection range,
  applied to a `Rope`.
- Unit tests for the named edge cases; property tests against a
  `String` model, reusing `tests/common`.
- `core.md`, `testing.md` updated.

Out of scope:

- Adding, removing, rotating, splitting selections; select mode: S17.
- Grapheme snapping of selections and the "every selection on a
  boundary" property: S07 / S17 (commands produce selections; the core
  type does not know the text).
- How a block cursor is drawn and whether normal mode keeps ranges at
  least one grapheme wide: S07 / S10.
- Undo tree, grouping, composing transactions with their selections,
  restoring the selection on undo: S05.
- Conversion of a change set into Tree-sitter `InputEdit` (S20) or LSP
  `didChange` content changes (S22).
- Marks and diagnostics storage: S28 / S22; they use the mapping from
  here.
- A rope-rebuild path for edits at thousands of cursors: K1 measures
  first.

## Sources of truth

- [core.md "Transactions"](../../architecture/core.md#transactions):
  retain / delete / insert covering the whole document, one change set
  per multi-selection edit, compose, invert against the original,
  mapping selections, marks and diagnostics.
- [editing-model.md](../../architecture/editing-model.md): non-empty
  list of ranges with one primary; commands return a transaction plus
  new selections.
- Operational-transform change sets as in CodeMirror 6 `ChangeSet`
  (`mapPos`, `MapMode`) and Helix `helix-core/src/transaction.rs`,
  `selection.rs` (MPL-2.0): read for the op model, the compose walk and
  mapping rules only, nothing copied.
- `ropey` 1.6.1 docs: `Rope::insert`, `Rope::remove`,
  `RopeSlice::slice`, `chars`.
- [Editor state ownership across crates](../../research/Editor%20state%20ownership%20across%20crates.md),
  [Text positions, layout and fonts](../../research/Text%20positions,%20layout%20and%20fonts%20for%20a%20code%20editor.md)
  (unverified input).
- No new dependency: std and the existing `ropey`, `proptest`.

## Decisions

### Selection

| Decision | Proposal | Why |
|---|---|---|
| Index unit | Char indices (`usize`) everywhere, as in `position` | One storage unit across the core |
| `Range` | `Range { anchor, head }`, gap indices (between chars), may be empty; `from()` / `to()` (min / max), `len()`, `is_empty()`, `direction()`, `contains(pos)` | Core stays neutral on cursor shape; an empty range is a plain cursor. Block-cursor rules belong to commands (S07) |
| Storage | `Vec<Range>` plus `primary: usize`; private fields, non-empty by construction; `ranges()`, `primary()`, `primary_index()`, `len()`, `iter()` | Std only; `smallvec` is not worth a dependency for a list usually of one |
| Constructors | `Selection::point(pos)`, `Selection::single(anchor, head)`, `Selection::new(ranges, primary) -> Result<_, SelectionError>` (`Empty`, `PrimaryOutOfRange { index, len }`); `transform(f)` maps every range and renormalizes | Bad input is an error, never a panic, as in `position` |
| Normal form | Ranges sorted by `from`. Two ranges merge when they overlap (`a.from < b.to && b.from < a.to`), when one is empty and strictly inside the other, or when both are empty at one point. Touching ranges (`a.to == b.from`) stay separate, also a cursor at the edge of a range. A merged range spans both, takes the direction of the input with the larger `to`, and becomes the primary if either was. Enforced after every constructor, `transform` and `map` | One canonical form makes `==` meaningful in tests. Touching ranges stay apart so one range per line survives (`x` on adjacent lines) |
| Bounds | `Selection` does not know the text; `is_within(len)` checks it; `Transaction::apply` errors on a selection past the new length | Keeps `Selection` a plain value type; the check sits where the text is known |

### Change sets

| Decision | Proposal | Why |
|---|---|---|
| Op storage | Private `Op::{Retain(usize), Delete(usize), Insert { text: String, chars: usize }}`; public read-only view `ops() -> impl Iterator<Item = Operation<'_>>` with `Operation::{Retain(usize), Delete(usize), Insert(&str)}` | Char count of an insert is cached once: `compose`, `map_pos` and `apply` never recount pasted text. The private type keeps the cache from going stale |
| `ChangeSet` fields | `ops`, `len_before`, `len_after` (chars), private; `len_before()`, `len_after()`, `is_identity()`, `ChangeSet::identity(len)` | Lengths let apply and compose check fit in O(1); identity is the neutral element S05 grouping and selection-only transactions need |
| Canonical form | No zero-length ops; neighbouring ops of one kind merged; at one position all inserts come before a delete; trailing `Retain` kept so the ops cover `len_before`. One private builder (`retain`, `delete`, `insert`) enforces it and is the only way `from_edits`, `compose` and `invert` emit ops | Equal op sequences for equal edit lists; one place to get it right instead of three |
| Building | `Edit { from, to, text: Option<String> }`; `ChangeSet::from_edits(len, edits)`: edits sorted by `from`, not overlapping; inserts at one point are applied in order; an insert at `p` next to a delete starting or ending at `p` is allowed. Unsorted, overlapping or out-of-range edits give `ChangeError` | Commands produce one edit per range in selection order; validating here keeps `apply` total. A named struct reads better at call sites than a tuple |
| Apply | `apply(&self, rope: &mut Rope) -> Result<(), ChangeError>`; `LengthMismatch` if `rope.len_chars() != len_before`, rope left unchanged; ops walked front to back, one `remove` / `insert` per op | Applying to the wrong document version is the bug to catch; O(k log n) for k ops |
| Compose | `a.compose(&b) -> Result<ChangeSet, ChangeError>`, `LengthMismatch` unless `a.len_after == b.len_before`; one linear walk over both op lists, splitting `Retain`, `Delete` and `Insert` (at a char offset) as needed | Merges keystrokes into one undo step (S05); linear in the op count |
| Invert | `invert(&self, original: RopeSlice) -> Result<ChangeSet, ChangeError>`; deleted text copied out of `original`, inserts become deletes; `LengthMismatch` if `original` is not `len_before` long | The change set alone does not hold deleted text |
| Mapping rule | A delete with the inserts next to it is one replaced span `[from, to]` (endpoints included). A position in it maps to the start of its inserted text with `Assoc::Before`, to the end with `Assoc::After`. A pure insert at `p` is the span `[p, p]`. Positions past `len_before` clamp to `len_after` | Total and monotonic for each `Assoc`. Treating delete plus insert as one span makes a replace map the same as a delete followed by an insert at that point, so a mark mapped per keystroke and one mapped per undo group agree in the common cases. Exact agreement for every position is impossible with any per-position rule: `a` inserts `ab` at 2, `b` deletes chars 1..3; position 1 with `After` maps to 1 through `a` then `b`, to 2 through `a.compose(&b)`. That case is a unit test that pins the behaviour |
| Mapping API | `map_pos(pos, Assoc) -> usize`; `map_positions(&self, &mut [(usize, Assoc)])` maps all in place in one walk over the ops after sorting indices by position | Marks and diagnostics (S22, S28) map many positions per edit; O(ops + p log p) instead of O(ops × p) |
| Mapping a selection | `Selection::map(&self, &ChangeSet) -> Selection`, through `map_positions`. Empty range: both ends `After` (text typed at a cursor goes before it). Non-empty range: `from` with `After`, `to` with `Before`, so text inserted at its edges stays outside; if both ends fall in one replaced span (the range was replaced as a whole), `from` with `Before` and `to` with `After` so the range covers the new text, or becomes a cursor when nothing was inserted. Direction kept; result normalized | Matches insert mode at each cursor, and a view whose selection is replaced from another view keeps a sensible range instead of an inverted one |

### Transactions and errors

| Decision | Proposal | Why |
|---|---|---|
| `Transaction` | `Transaction { changes: ChangeSet, selection: Option<Selection> }`; `new(changes)`, `with_selection(sel)`, `changes()`, `selection()`, `apply(&mut Rope) -> Result<(), ChangeError>` (checks the selection against `len_after` before touching the rope) | Matches `core.md`; `None` means "map the old selection", which the caller does (S06). Checking first keeps the rope unchanged on error |
| Edits per selection | `Transaction::change_by_selection(len, &Selection, f)` with `f(&Range) -> Edit`; edits built in range order; overlapping results give `EditsOverlap` | Every multi-cursor command (S07) has this shape; one change set per edit as `core.md` requires |
| Errors | `ChangeError` (`LengthMismatch { expected, actual }`, `EditOutOfBounds { from, to, len }`, `EditsOverlap { at }`, `SelectionOutOfBounds { pos, len }`) and `SelectionError`, both with `Display` stating the numbers and `std::error::Error` | Same style as `PositionError`; no `thiserror` |
| Selection restore on undo | Not a change-set property: the inverse restores text only; S05 stores the selection before each transaction. `testing.md` row reworded in this change (approval asked, see Open risks) | Deleting the text under a range collapses it; no inverse can bring it back |
| Property test model | `String` with the same edits applied by byte offsets from `common::char_byte_offsets` | Independent of `ropey`; the existing text strategy gives small chunks and every Unicode class |
| Version bump | Patch, `0.1.3` → `0.1.4`, untagged | New backwards-compatible code before 1.0; maintainer has not asked for a tag |

## Files created / modified

Created:

- `crates/glyph-core/src/selection.rs`
- `crates/glyph-core/src/change.rs`
- `crates/glyph-core/src/transaction.rs`
- `crates/glyph-core/tests/selection.rs`, `crates/glyph-core/tests/change.rs`
- `docs/plans/changes/004-selections-and-transactions.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.4`; `Cargo.lock`.
- `crates/glyph-core/src/lib.rs`: modules and re-exports.
- `crates/glyph-core/tests/common/mod.rs`: strategies for sorted,
  non-overlapping edits over a generated text and for two change sets
  in sequence; model apply.
- `docs/architecture/core.md`: "Selections" section (range, normal
  form); "Transactions" gets op order, mapping rule, selection mapping.
- `docs/architecture/testing.md`: `glyph-core` row.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.4` section.

## Phase A — Selection

1. `Range`, `Selection`, `SelectionError`, normalization, `transform`,
   `is_within`; version `0.1.4`; `lib.rs` modules.
2. Unit tests for normal form and primary tracking. `make test`.

## Phase B — Change sets

1. Private builder, `Op`, `Operation`, `Edit`, `ChangeSet`,
   `ChangeError`, `identity`, `from_edits`, `apply`.
2. `compose`, `invert`.
3. `Assoc`, `map_pos`, `map_positions`, `Selection::map`.
4. Unit tests; edit strategies in `tests/common`; property tests.
   `make test`.

## Phase C — Transactions

1. `Transaction`, `change_by_selection`, `apply` with the selection
   check.
2. Unit tests. `make test`.

## Phase D — Docs and checks

1. `core.md`, `testing.md`; `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci`.
3. Diff mutation run (after approval); missed mutants get tests here.
4. Clear the incremental cache.

## Tests

Unit tests in `glyph-core` (`#[cfg(test)]`):

- Selection: `new(vec![])` and a primary past the end are errors;
  overlapping ranges merge and the primary follows; a cursor strictly
  inside a range merges, one at its edge does not; two cursors at one
  point merge; touching ranges `0..2`, `2..4` stay two; unsorted input
  comes out sorted; direction of a merged range; `is_within`.
- `from_edits`: unsorted, overlapping and out-of-range edits give the
  matching `ChangeError`; two inserts at one point keep their order;
  canonical ops (no zero-length, merged neighbours, insert before
  delete); `identity(len)` is `is_identity()`, a non-empty edit is not.
- `apply` on a rope of the wrong length errors and leaves it unchanged.
- `compose`: mismatched lengths error; insert then delete of the same
  text composes to identity; `identity` is neutral on both sides.
- `invert` of insert, delete and replace on multi-byte text (`𝄞`,
  `e` + U+0301, `\r\n`); wrong-length original errors.
- `map_pos`: pure insert with `Before` / `After`; position at the
  start, inside and at the end of a replaced span with both `Assoc`;
  pure delete; position at the end; position past `len_before`.
- The compose counterexample from Decisions maps as documented
  (sequential 1, composed 2).
- `map_positions` gives the same results as `map_pos` for unsorted
  input with mixed `Assoc`.
- `Selection::map`: cursor before, at and after an insert; range with
  text inserted at both edges keeps its size; range replaced as a whole
  covers the new text; range fully deleted becomes a cursor; two ranges
  collapsed onto one point merge; direction kept.
- `Transaction`: two cursors typing `x` gives `x` before each and both
  cursors after it; `change_by_selection` deleting each range; a
  selection out of bounds errors and leaves the rope unchanged.
- `Display` of every `ChangeError` and `SelectionError` variant names
  its numbers (also kills `Display` mutants).

Property tests (`proptest`, `crates/glyph-core/tests/`):

- `from_edits(..).apply(rope)` equals the `String` model with the same
  edits; `len_after` equals the model's char count.
- Apply then apply the inverse gives back the original text.
- `a.compose(&b)` applied equals `a` then `b` applied; the result is
  canonical (no zero-length or unmerged ops, insert before delete).
- `a.compose(&b).invert(..)` applied to the result of both gives back
  the original text.
- `map_pos` is monotonic in `pos` for each `Assoc`, stays in
  `0..=len_after`, and `map_pos(p, Before) <= map_pos(p, After)`.
- Mapping through `a.compose(&b)` equals mapping through `a` then `b`
  for every position outside the replaced spans of `a.compose(&b)`
  (endpoints included), both `Assoc`.
- `map_positions` agrees with `map_pos` on every input.
- `Selection::map` output is normalized, within `len_after`, non-empty,
  and its primary index is valid.

Checks:

- `make ci` passes (`df -h /` first).
- Diff mutation run: this change adds modules to a pure crate
  (`git diff master > mutants.diff`,
  `make mutants ARGS="--in-diff mutants.diff"`), after approval.
- Failing proptest cases go to `proptest-regressions/` and are
  committed.

## Definition of done

- `glyph-core` exposes `Range`, `Selection`, `Edit`, `ChangeSet`,
  `Operation`, `Assoc`, `Transaction` and their errors; no panics on
  bad input.
- All listed unit and property tests pass; diff mutation run has no
  missed mutants (or each is excluded with a reason).
- `core.md`, `testing.md` updated.
- Root `Cargo.toml` version `0.1.4`; `CHANGELOG.md` has
  `## [0.1.4] - <date> (untagged)` with an `Added` entry for
  selections and transactions.
- `make ci` green; `cargo deny` passes; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- `testing.md` says "apply then invert restores text and selections".
  A change set cannot restore a selection (see Decisions). This change
  tests text restore only and rewords the row; restoring the selection
  moves to S05. Needs the maintainer's yes with plan approval.
- Map-through-compose holds only outside replaced spans (counterexample
  in Decisions). If the property fails outside them too, stop and ask
  before weakening it; record the outcome under Deviations. S05 maps
  marks per stored transaction, so it does not depend on this.
- The canonical form does not make equal effects give equal ops
  (deleting `a` and inserting `a` differs from retaining it). Tests
  compare applied text, not ops, wherever effects are compared.
- `Rope::remove` / `insert` per op is O(k log n); a paste into
  thousands of cursors may need a rebuild path. Measure in K1.
- Proptest run time under `make mutants`: two generated texts plus
  edit lists per case; keep sizes bounded and the default 256 cases,
  check the `mutants` nextest profile timeout.
- 003 is still `implemented, mutation run pending`, and `Last run:` in
  `testing.md` is `never` while `glyph-core` has code, so a full
  mutation run is due; it covers 003's postponed diff run too.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Range::direction()` | Returns a new public `Direction { Forward, Backward }`; `Forward` for an empty range | The plan named the method, not its type |
| `Edit { from, to, text }` | Also `Edit::insert`, `Edit::delete`, `Edit::replace` | Call sites and tests read better than struct literals |
| `Selection` accessors as listed | Also `is_empty()` (always false) and `IntoIterator for &Selection` | Clippy `len_without_is_empty`; `for range in &selection` at call sites |
| Merged range takes the direction of the input with the larger `to` | On equal `to`, the range earlier in sort order (`from`, `to`, `anchor`) keeps its direction | The plan left ties open; the sort key makes the result independent of input order |
| Unsorted edits give a `ChangeError` | `EditsOverlap { at }` for both unsorted and overlapping edits | One condition (an edit starting before the previous end) covers both |
| Diff mutation run (Phase D step 3) | Not run | Maintainer skipped mutation testing for this session |
| `proptest-regressions/` committed | None exist | No property test has failed; map-through-compose holds outside replaced spans as planned |

## Status

Implemented 2026-11-02, version 0.1.4 (untagged). `make ci` green
(103 tests), `cargo deny` clean. `testing.md` row reworded as planned
(text restore only; the selection is restored by S05). Not landed: the
diff mutation run was skipped by the maintainer.

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over this change | Skipped by the maintainer this session | This change, before the row is marked `landed`; a full run (due, `Last run: never`) covers it and 003 |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
