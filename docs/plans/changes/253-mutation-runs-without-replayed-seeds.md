# Change 253 Implementation Plan — Mutation runs whose verdicts hold

Change request: the maintainer asked why mutation runs repeatedly turn
out not to be trustworthy, and for a plan that fixes it. Based on the
raw results of the last two full runs, 46418282178 (2026-11-30) and
48493720635 (2026-12-10), and on experiments in the dev container
(2026-12-11).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing) and changes
[030](030-mutation-run-fixes.md), [219](219-mutants-cost-cap.md),
[221](221-mutants-baseline-gate.md) and
[232](232-mutants-per-test-memory-limit.md).

## Why it keeps happening

A mutant counts as caught when its test run fails, for whatever reason.
That is right only if the same tests, on the same input, in the same
tree, pass without the mutant. Each earlier fix closed one way this
broke:

| Change | What broke it |
|---|---|
| 030 | Workers shared a target dir and tested each other's builds |
| 221 | Healthy tests over the time limit failed the baseline |
| 232 | The kernel could kill another worker's process for memory |
| now | A failing property test left its seed in the worker's tree, where it failed every later mutant |

Nothing enforces the condition, and nothing checks it during a run, so
each break was found by reading logs after a paid run. The baseline does
not help: it runs once, before any worker's tree has been used.

Findings:

- **Three tests void most kills.** Each fails on rare input because of a
  real product bug. proptest then saves the seed in
  `proptest-regressions/`, and cargo-mutants reuses the tree.

  | Test | Void kills 2026-11-30 | 2026-12-10 | Bug |
  |---|---|---|---|
  | `picker::rank` `narrowing_and_threads_rank_as_from_scratch` | 8 547 of 11 593 in `glyph-editor`, with the next row | 3 451 of 5 896 | [254](254-picker-anchors-with-capitals.md) |
  | `line_spans` `kept_lines_equal_a_fresh_query_with_the_edited_tree` | see above | – | [255](255-kept-colors-of-multi-line-nodes.md) |
  | `inject` `lazily_moved_layers_equal_eagerly_moved_ones` | up to 147 of 724 in `glyph-syntax` | not reached | [257](257-layers-an-edit-emptied.md) |

  The third was not known to affect runs until now. It fails for 10 of
  2 000 seeds on today's code, without a mutant.
- **The other kills look sound.** In both runs every caught mutant has a
  failed test in its log. The 20 timeouts of 2026-12-10 are loops.
- **The 2026-12-10 run was cut off** at 7 763 of 15 098 mutants, yet its
  summary says to record it.
- **The next full run will be longer.** A void kill stops the suite
  early. The 2026-11-30 run took 189 vCPU-hours with 74 % of its
  `glyph-editor` kills void. A rough estimate for real verdicts is 220
  to 330. `max-cost` 0.80 buys 256 on `cx53` and 192 on `cx43`, so a cut
  off run has to be expected, and must not be wasted.

## Scope recap

1. **Prevent**: a test cannot write to its worker's tree, and property
   tests use one fixed seed for the whole run.
2. **Prove**: each run also tests mutants known to change nothing. When
   tests "catch" them, the run says its verdicts do not hold.
3. **Report**: a run says whether it is complete and holds. Only then
   does it print the `Last run:` line.
4. **Resume**: a cut-off run goes on where it stopped.

Out of scope:

- The product bugs (254, 255, 257) and the missed mutants (256).
- `CI`, `make test` and `make test-health`: they keep random seeds, which
  is how such bugs are found.
- A new mutation run. It needs its own approval.

## Sources of truth

- `mutants.out` of both runs: `outcomes.json`, `mutants.json`, `log/`.
- proptest 1.12.0 `src/test_runner/config.rs`: `PROPTEST_RNG_SEED` (u64),
  read by `Config::default()` and so by `with_cases`.
- `setpriv(1)` `--landlock-access`, `--landlock-rule`; landlock(7).
- cargo-mutants 27.1.0 `--iterate`, `--shuffle`, `--config`.
- `docker/mutants.sh`, `docker/test-limit.sh`, `ci/mutants-due.sh`,
  `.github/workflows/mutants.yml`, `ci/test.sh`.

Checked in the dev container:

- All 2 396 tests of the pure crates pass with writes allowed only in a
  temporary directory of their own and `/dev`.
- A failing property test under that limit prints "failed to append …
  Permission denied", fails as usual and leaves its regression file
  unchanged.
- The same `PROPTEST_RNG_SEED` fails the same test at the same case each
  time.
- `--iterate` skips the caught and unviable mutants of an earlier
  `mutants.out` and tests missed and untested ones. Tried on a small
  throwaway crate. Its `mutants.json` then lists only the rest.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling, not an experiment | No feature or behaviour of Glyph changes |
| Isolation | `docker/test-limit.sh` starts each test with Landlock through `setpriv`: it may write only to its own new `TMPDIR` and `/dev` | Covers any file a test could leave, not only proptest's. Needs no privileges and is in the image already |
| Landlock missing | `docker/mutants.sh` tries a forbidden write before the run and refuses to start if it succeeds | A silent fallback would bring the problem back |
| Seed | `PROPTEST_RNG_SEED` from the first 8 hex digits of `HEAD`, printed; `MUTANTS_SEED=<n>` overrides it | Baseline and mutants run the same cases, so input that fails without a mutant stops the run at the baseline. A constant would try the same cases in every run |
| Committed regression files | Still read | They are the same for every mutant now, and catch some. This replaces the earlier draft's `PROPTEST_DISABLE_FAILURE_PERSISTENCE=1`, which would have dropped them |
| Controls | The 100 mutants excluded as equivalent in `.cargo/mutants.toml` run too. Each must be missed | They are known to pass the suite, so one caught means a false kill or a wrong exclusion. `glyph-syntax` has 50, `glyph-editor` 29, `glyph-core` 17, `glyph-remote` 3, `glyph-lsp` 1, `glyph-config` none |
| Reading the controls | Per crate. None caught: holds. Up to 2 caught: named, to check their exclusion. 3 or more and over 10 %: the crate's verdicts do not hold | With over half the kills void, as in both runs, 3 or more of 29 are caught practically for certain. A single wrong exclusion must not void a run |
| Order | `--shuffle` | Most `glyph-editor` controls (21 of 29) sit in `breadcrumbs.rs` and `code_block.rs`, before the first void kill of 2026-12-10. Shuffled, they cover the whole run |
| Second check | Warn about a test that alone catches 5 % or more of a crate's kills in 4 or more files | Over both runs this names exactly the three bad tests. The earlier draft's "over 15 files" misses the one in `glyph-syntax` (5 files) |
| Complete | Every mutant of `cargo mutants --list` has a verdict, in this run or the one it resumes | `mutants.json` of a resumed run is not the whole list |
| Cut-off run | New workflow input `resume: <run id>`: loads that run's artifact and passes `--iterate`. Refused when its commit or seed differs, its controls failed, or it predates this change | Keeps the cost cap per run. Replaces the earlier draft's minimum server size, which would have let through a `cx43` that cannot finish |
| Alternative: test each caught mutant twice | Not taken | Doubles the cost, and a spoiled tree gives the same wrong answer twice |
| Alternative: a fresh tree per mutant | Not taken | A full build each, about a minute instead of 6 s |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `docker/test-limit.sh`: own `TMPDIR`, Landlock.
- `docker/mutants.sh`: the isolation check, seed, shuffle, a config
  without the equivalent exclusions, the control and full mutant lists
  and `run.json` (commit, seed, scope) saved with the results.
- `.cargo/mutants.toml`: a marker line between the exclusions that are
  controls and the `Debug` one, which is not.
- `Makefile`: passes `MUTANTS_SEED`.
- `ci/mutants-due.sh`: `summary` with the verdict on the run, controls,
  untested mutants per crate, the lone-test warning and the record line.
- `.github/workflows/mutants.yml`: `resume`; the record line moves into
  the script.
- `ci/test.sh`, `ci/testdata/mutants/`.
- `docs/architecture/testing.md`, `docs/process.md`, `CLAUDE.md` (record
  only a run that is complete and holds), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Isolation and seed

`test-limit.sh`, the check before the run, `PROPTEST_RNG_SEED`. Check
that every proptest config of the pure crates comes from
`Config::default()` or `with_cases`.

## Phase B — Controls

The run's config, the control list (the difference of two `cargo mutants
--list` calls), `--shuffle`.

## Phase C — Summary

The summary starts with one line: "Holds and complete", "Holds,
incomplete: N of M tested, resume with …" or "Does not hold: …".
Controls are left out of the missed list and the counts.

## Phase D — Resume

## Phase E — Proof

1. By hand, in the dev container, on one small file of `glyph-config`
   with a temporary test that fails every later run once it has written a
   file to the tree: without Landlock later mutants are falsely caught;
   with it none is.
2. The controls alone: the 100 mutants, roughly 15 to 30 minutes
   locally. It shows that all exclusions are right before a paid run
   relies on them. **This is a mutation run and starts only on the
   maintainer's word.**

## Tests

- `ci/test.sh`, `summary`: complete; incomplete; resumed and complete;
  0, 2 and 3 controls caught; no controls in scope; lone test at 5 % in
  4 files (warning), in 3 files and at 4 % (none). The record line
  appears only for a complete run that holds.
- `ci/test.sh`: the run's config keeps the `Debug` exclusion and drops
  the rest; `resume` refuses another commit, another seed and an
  artifact without `run.json`.
- The lone-test rule over both downloaded artifacts names the three
  tests above and no other.
- Phase E step 1. `make lint`. The full check is left to `CI`.

## Definition of done

- A test cannot change what later mutants are tested against.
- A run states whether its verdicts hold, and is recorded only when they
  do and it is complete.
- A cut-off run can be resumed.
- `testing.md` describes all of this and says that most `glyph-editor`
  kills of 2026-11-30 and up to 147 in `glyph-syntax` are void. `Last
  run:` stays at 2026-11-30.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A seed that finds a product bug stops the run at the baseline. That is
  wanted, but costs a started server hour. Land 254, 255 and 257 first.
- Timing is not covered by isolation or seed: a test may still fail
  under load. Controls and the lone-test warning show it only when it is
  frequent; a rare one voids single verdicts, not a run.
- An exclusion may have become wrong since the code moved, as some match
  by line or column. Phase E step 2 finds these.
- `--shuffle` may rebuild more between crates. Compare the build times
  with the 6.1 s per `glyph-editor` mutant of 2026-12-10.
- The server's kernel must offer Landlock to containers. If not, the
  check stops the run at its start.
- More missed mutants will show up, possibly hundreds. That is the true
  state, not a regression.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A test may write to its `TMPDIR` and `/dev` | Its `TMPDIR` and `/dev/null` | `/dev` holds `/dev/shm`, which all workers share. All 2 413 tests pass with `/dev/null` alone |
| A new `TMPDIR` per test | One directory per crate, worker and nextest slot, emptied before each test | A killed test cannot clean up, and a new directory each time would leave them by the thousand |
| 100 controls, `glyph-syntax` 50 | 97, `glyph-syntax` 47 | Changes 255 and 257 rewrote some of that code |
| – | Removed the exclusion of `&&` in `highlights` | It matched nothing since change 255 moved that code into `overlap`, whose second use is not covered by the reason given |
| – | Removed the exclusion of `*` with `/` in `COMPARED_LINES` (`code_block.rs`), which leaves 96 controls, 28 in `glyph-editor` | Phase E step 2 showed that it is not equivalent: `a_new_tree_drops_only_the_chunks_its_changes_meet` catches it |
| `resume` checked when the run starts | Also in the first job, before a server is created | A refused resume costs nothing |
| Refused on another commit, seed, failed controls or an old artifact | Also when the list of mutants differs | Another scope on the same commit would mix two runs |
| – | `docker/mutants.sh` exits 0 when only controls were missed and 1 when the run does not hold | Controls are always missed, so every run would have ended as "some mutants were missed" |

## Status

Done 2026-12-11 in 0.13.17 (untagged); `CI` comes after the push, and
the `resume` input of the workflow is first used by a real cut-off run.
Next: 256, then a full run on request.

- All 2 413 tests of the pure crates pass isolated and with a fixed seed.
- Phase E step 1, in a clone in the container, 26 mutants of a temporary
  module, 6 of them controls, and a test that leaves a file: isolated, 5
  caught, no control among them, "Holds and complete". Without
  isolation, 25 caught, all 6 controls among them, "Does not hold", and
  resuming was refused. With the check in place the script refused to
  start without isolation.
- Phase E step 2, approved by the maintainer: the 97 controls alone, 30
  minutes locally with one job. 96 missed, 1 caught: a wrong exclusion,
  not a false kill (see `Deviations`). "Holds and complete".
- Cut off by a kill and again by an interrupt, the same run went on with
  `--iterate` to "Holds and complete" with the same counts. Another
  seed, commit and file were refused.
- On the artifacts of both full runs the summary names exactly the three
  tests above.
- `ci/test.sh`: 136 passed; `shellcheck` and `make lint` are clean.

| Deferred | Why | Where it would go |
|---|---|---|
| A new full run | Runs start only on the maintainer's word; needs this change | `Mutants`, scope `full` |
| More controls for `glyph-config` (none), `glyph-lsp` (1) and `glyph-remote` (3) | Too few to void a run there; isolation and seed still cover them, and no test of theirs was suspicious in either run | `.cargo/mutants.toml`, when one turns up |
