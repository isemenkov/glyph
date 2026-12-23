# Change 315 Implementation Plan — The reference search takes a bound inside a character

Change request: fix the flaky test
`search::tests::searches_find_what_whole_scans_find`.

Listed in [roadmap.md](../../roadmap.md#change-requests). Follows change
[312](312-searches-read-text-once.md), whose tests hold the reference
search, and the deferral in [299](299-security-checks.md).

## Scope recap

The property test panics with `attempt to subtract with overflow` on
some random cases: 5 of 14 runs on 2026-12-23. It can fail `CI` and
`make pkg` on any commit.

Out of scope: the editor's searches, which are right here.

## Sources of truth

- `crates/glyph-core/src/search.rs`: `find_prev_in`, and `whole_prev` and
  `whole_next` in its tests.
- [core.md](../../architecture/core.md#search).

## Cause

`whole_prev` scans back `bound` bytes from `end` and rounds the start
down to a character. When that start lies inside the text's first
character (`é` is two bytes), it becomes 0 although `bound < end`. The
test then takes the text as read to its start and computes `bound - end`
for the scan after wrapping, below zero.

`find_prev_in` uses `bound.saturating_sub(end)`: nothing is left to scan
after wrapping. `whole_next` cannot underflow: it wraps only when
`start + bound` reached the text's end.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | `bound.saturating_sub(end)` in `whole_prev` | The budget is spent, so 0 is the right rest, and it is the rule of the search it checks. Leaving such cases out of the generator would stop testing them |
| Fixed test | Every `from` and `bound` over a short text starting with `é`, against `whole_prev` | Fails every time without the fix, not one run in three |
| Saved seeds | None added | The fixed test covers the case by name |
| Experiment | No | A test fix |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-core/src/search.rs` (tests only).
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — The test, then the fix

Add the fixed test and see it panic, then change `whole_prev`.

## Tests

- `a_bound_ending_in_the_first_char_leaves_nothing_to_wrap`: fails before
  the fix, passes after.
- `searches_find_what_whole_scans_find` 30 times with random seeds
  (10 000 cases each).
- The other tests of `glyph-core`; `make lint`. The full check is left to
  `CI`.

## Definition of done

- 30 of 30 runs of the property test pass, and no seed is saved.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- With the panic gone the test may reach a real difference between the
  searches on these cases. That is a bug of its own: stop and report it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done, 0.13.73 (untagged). The fixed test panicked before the fix and
passes after; the property test passed 30 of 30 runs with random seeds,
no seed was saved, and no difference between the searches showed up. All
217 tests of `glyph-core` pass; `make lint` is clean. The full check is
left to `CI`.

Nothing deferred.
