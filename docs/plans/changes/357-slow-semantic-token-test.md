# Change 357 Implementation Plan — A test close to the mutation time limit

Change request: from the analysis of the mutation run of 2026-12-27:
one test takes three quarters of the time a mutation run gives a test.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## What happens now

`lsp::semantic::tests::moved_tokens_equal_those_moved_in_full` of
`glyph-editor`, without mutations:

| Where | Seconds |
|---|---|
| Mutation runs on the server (52148397516, four of its six baselines) | 14.5 to 15.5 |
| Maintainer's machine, built with `-p glyph-editor`, six runs with and without a fixed seed | 16.4 to 19.0 |
| The same with 64 cases instead of 256 | 4.8 |
| `CI` (51596126713), built with `--workspace` | 2.1 |

- The limit is 20 s. A test over it fails the tests without mutations,
  and then no mutant is tested. Change
  [328](328-slow-tests-last-in-mutation-runs.md) saw it time out once.
- The next slowest test takes 4.7 s on the server and 4.7 s in `CI`.
- `ci/slow-tests.sh` fails from 10 s on, but reads the times of `CI`,
  where this test is about seven times faster.
- The seed is not the reason: other seeds take as long. Why `CI` is
  faster is not known. The builds differ in the crates built and so in
  features of shared dependencies (`smallvec`, `memchr`).

## Scope recap

- The test takes under 5 s in a mutation run and still finds what it
  finds today.
- A slow test is seen where it matters, in the mutation run.

Out of scope: the time limit, other tests, the code under test unless
phase A finds a fault in it.

## Sources of truth

- `crates/glyph-editor/src/lsp/semantic.rs`: the test, its `piece()` and
  `moved_in_full`; `SemanticState::edited`; `LineBlocks`.
- `docker/mutants.sh`, `ci/slow-tests.sh`, `.config/nextest.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| First step | Find where the time goes and why `CI` is faster | A fix without the cause may hide slow code that users run |
| Making it faster | Fewer tokens far from the edits, cheaper expected rows; texts still span several blocks of lines | Every char is a token now, also in runs of up to 699 lines, and each is mapped alone |
| Alternative: fewer cases | Only if the above is not enough | 64 cases take 4.8 s, but find less |
| Alternative: a longer limit | Not taken | Every mutant that hangs would take longer |
| Seeing slow tests | `docker/mutants.sh` names the tests of the baseline that took over half the limit | `CI` times do not stand for mutation runs. A line, not a failure: the run is still valid |
| `priority` list | The test is added if it stays over a second | Rule of change 328 |
| Experiment | No | Tests and tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `crates/glyph-editor/src/lsp/semantic.rs` (tests).
- `docker/mutants.sh`, `ci/slow-tests.sh`, `ci/test.sh`,
  `.config/nextest.toml`.
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The cause

The test timed in both builds on one machine, then a profile of the slow
one. A fault in code users run is reported before phase B, with a
proposal.

## Phase B — The test

## Phase C — Slow tests named by the mutation run

## Tests

- The mutants of `SemanticState::edited`, `touched_lines`,
  `replaced_lines` and `LineBlocks` that only this test catches are
  still caught: found from the failed tests of the full run of
  2026-12-24, then each applied by hand. A mutation run would need its
  own approval.
- `ci/test.sh`: a baseline log with a test over half the limit names it,
  one without names none.
- `docker compose run --rm dev cargo nextest run --profile mutants -p
  glyph-editor`, `ci/test.sh`, then `make lint`. The full check is left
  to `CI`.

## Definition of done

- The test takes under 5 s, built with `-p glyph-editor` on the
  maintainer's machine; the cause is written down here.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The raw data of the full run of 2026-12-24 expires on 2026-12-28
  (08:36 and 10:12 UTC). Without it, all mutants of these functions are
  tried by hand.
- Smaller texts may no longer cross a block of lines: a case checks that
  they do.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A profile of the slow build | Timers around the parts of the test | `perf` is not permitted in the dev container; the timers name the parts |
| Fewer tokens far from the edits | All tokens and texts kept; the test reads the bounds of every line in one pass over the text and builds its first tokens from them | The rope lookups were the cost, not the tokens. The test finds as much as before, and no longer shares `content_end` with the code it checks |
| The slow tests of the baseline are named | Also those slow by their median over the mutants no test caught | The baseline of a full run is built with `glyph-core`, so it is fast: 2.9 s there, 16 to 17 s with the mutants |

## Status

Implemented 2026-12-28, 0.13.106 (untagged).

The cause: `glyph-core` and `glyph-syntax` turn on `ropey`'s
`small_chunks` (9-byte chunks) for their tests, and cargo then builds one
`ropey` for all. With `-p glyph-editor` alone the chunks are the normal
~1 KB, and each lookup of a line or char scans one. The parts of the test
over its 256 cases, in seconds, with timers, on the maintainer's machine:

| Part | `-p glyph-editor` | With `-p glyph-core` too |
|---|---|---|
| Expected rows (`moved_in_full`) | 17.8 | 2.9 |
| First tokens (`SemanticState::set`) | 10.0 | 1.3 |
| `SemanticState::edited`, the code under test | 0.06 | 0.04 |
| Everything else | 0.7 | 0.8 |

- The test takes 1.0 to 1.1 s built with `-p glyph-editor`, 17.8 s
  before. It is on the `priority` list.
- In the full run of 2026-12-24 it took up to 19.7 s of its 20 s beside
  mutants. The new report, run on the logs of one part of that run,
  names this test and no other.
- Two mutants were caught by this test alone in that run (`>` with `==`
  and with `>=` before `content_end` in `SemanticState::edited`). Both,
  and two others of that function, were applied by hand and are caught.
- All 2819 tests of `glyph-editor` pass under the `mutants` profile, there
  1.5 s for this one; `ci/test.sh` passes; `make lint` is clean. The full
  check is left to `CI`, not run yet: nothing is pushed.

No fault in code users run. `SemanticState::set` runs on each answer of
the language server and takes time in proportion to the lines: optimized,
with five tokens a line, 1.2 ms for 1,000 lines, 14 ms for 10,000 and
72 ms for 50,000.

| Deferred | Why | Where it would go |
|---|---|---|
| Fewer rope lookups in `SemanticState::set` | Works as intended; out of scope | A change of its own, if wanted |
