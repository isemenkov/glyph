# Change 332 Implementation Plan — The far search test under the slow test limit

`CI` run 51525157912 (`cf207ae`) failed although all 4 282 tests passed:
`ci/slow-tests.sh` stops at a test of a pure crate over 10 s, and
`search::ret_selects_the_same_before_and_after_the_answer` of
`glyph-editor` took 19.7 s. A mutation run gives a test 20 s, so its
baseline could fail too.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md).

## Cause

The test came with change `36791d7` and took 14.2 s in the run before
(51517490566), which failed at another test before this check. It
compares two prompts, four patterns, with and without the worker's
answer, on a text of 4.2 MB. On the maintainer's machine it takes 4.6 s,
4.1 s of it for the pattern `(?s)near.*far`, whose match runs over the
whole text. With `/` each key typed after `near.` searches the text
again.

## Scope recap

The same cases in less time.

Out of scope: the search itself, the limit, the other slow tests.

## Sources of truth

- `crates/glyph-editor/tests/search.rs`, `ci/slow-tests.sh`,
  `.config/nextest.toml` (the `mutants` profile names the test).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Pattern | `((?s)near.*far)` | The regex is invalid until its last char, so it is searched once. The test's subject, `ret` before and after the answer, stays. Measured: 4.6 s → 2.5 s |
| Tests | One per direction over a shared function | About 1.3 s each here, 6 s at the ratio of the failed run; the pattern alone would leave about 11 s |
| Alternative: a higher limit | Not taken | It guards the baseline of mutation runs |
| Alternative: a shorter text | Not possible | It must be longer than what a prompt scans on the UI thread |
| Experiment | No | A test fix |
| Version bump | Next patch, untagged | Test fix |

## Files created / modified

- `crates/glyph-editor/tests/search.rs`.
- `.config/nextest.toml`: the two names for the one.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — The two tests and their names in the profile

## Phase B — Version

## Tests

- Both tests, three times. `make lint`. The full check is left to `CI`.

## Definition of done

- Each takes under 2 s on the maintainer's machine.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `CI`'s times vary: 14.2 s and 19.7 s for the same test.

## Deviations

None.

## Status

Implemented, 0.13.82 (untagged); `CI` pending. Both tests passed in each
of three runs on the maintainer's machine: 1.7 to 2.0 s forward, 1.4 to
1.8 s backward. `make lint` is clean.

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
