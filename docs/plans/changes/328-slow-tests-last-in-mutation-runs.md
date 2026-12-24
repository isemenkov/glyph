# Change 328 Implementation Plan — Mutation runs start the slowest tests last

Change request: from the analysis of the mutation run of 2026-12-22:
make each mutant take less time without testing less.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## What happens now

A mutant's tests stop at the first failure. In run 51114372209 the
caught mutants of `glyph-editor` still ran 11.8 s of tests on average,
19 of the 28 hours spent in tests: 17 of its 2 187 tests take over a
second, together 36 % of the test time, and some start early and hold
the four threads.

Simulated on 3 000 caught mutants of that run, with its own test times
(the present order gives 11.5 s, so the model fits):

| Order | Tests until the first failure | All tests |
|---|---|---|
| As now | 11.5 s | 37.3 s |
| The 17 tests over a second last | 6.5 s | 40.0 s |
| Shortest first | 4.8 s | 39.8 s |
| Best at catching first (484 tests) | 2.8 s | 38.8 s |

## Scope recap

The nextest profile `mutants` starts the 17 tests last. The same tests
run with the same limits.

Out of scope: `CI` and `make test` order, the number of cases of the
property tests, the time limit.

## Sources of truth

- `log/` and `outcomes.json` of run 51114372209.
- nextest 0.9.150: `priority` in `[[profile.<name>.overrides]]`.
- `ci/slow-tests.sh`, which refuses overrides in this profile.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Order | The tests over a second last | Most of the gain for 17 names |
| Alternative: best at catching first | Not taken | Twice the gain, but 484 names that every new test and every rename makes staler |
| Alternative: fewer property test cases | Not taken | More mutants would be missed: a weaker answer, not a faster one |
| The list | In `.config/nextest.toml`; `ci/slow-tests.sh` fails when a listed test is not in the report | A renamed test would otherwise drop out unnoticed |
| `ci/slow-tests.sh` | Takes overrides that set only `priority`, still refuses the others | It guards the time limit, which `priority` leaves alone |
| New slow tests | `make test-health` already lists the slowest; adding them is a config change | No check that fails for speed |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `.config/nextest.toml`, `ci/slow-tests.sh`, `ci/test.sh`.
- `docs/architecture/testing.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — The list and the check

The tests, all in `glyph-editor`:

| Test | Seconds |
|---|---|
| `keys::random_keys_keep_the_pending_input_valid` (integration) | 6.2 |
| `picker::rank::tests::narrowing_and_threads_rank_as_from_scratch` | 6.2 |
| `code_block::tests::kept_scan_states_find_the_blocks_of_an_unbounded_scan` | 6.1 |
| `code_blocks::kept_edges_match_fresh_ones_with_a_tree` (integration) | 4.8 |
| `commands::typing_pairs_keeps_cursors_gaps` (integration) | 4.3 |
| `commands::commands_keep_the_cursor_model` (integration) | 3.9 |
| `commands::typing_pairs_follows_the_rules` (integration) | 3.7 |
| `code_blocks::kept_edges_match_fresh_ones_by_indentation` (integration) | 2.8 |
| `rows::tests::rows_from_a_line_table_equal_those_from_the_rope_across_chunks` | 2.8 |
| `search::tests::reads_match_mapping_every_edit` | 1.8 |
| `symbols::cancelling_the_outline_leaves_the_selection_as_it_was` (integration) | 1.6 |
| `mouse::a_scrolled_view_shows_its_primary_cursor` (integration) | 1.6 |
| `code_blocks::the_cursor_and_its_scroll_off_fit_the_view_with_gaps` (integration) | 1.5 |
| `move_text::vertical_moves_permute_lines_and_undo_restores` (integration) | 1.5 |
| `scroll::primary_cursor_stays_visible` (integration) | 1.5 |
| `editor::views_follow_a_string_model` (integration) | 1.3 |
| `editor::undo_to_the_root_restores_the_text` (integration) | 1.3 |

## Phase B — Docs, version

## Tests

- `ci/test.sh`: an override with only `priority`, one with a time limit
  as well, a listed test missing from the report.
- `cargo nextest run -p glyph-editor --profile mutants` in the dev
  container: the 17 tests start after all others, and all pass.
- `make lint`. The full check is left to `CI`.
- The next approved mutation run: the mean test time of caught mutants
  goes into the status.

## Definition of done

- The 17 tests start last under the `mutants` profile and nowhere else.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Missed mutants run all tests and take about 3 s longer, as the slow
  ones no longer overlap with the rest. Included in the estimate: a
  full run goes from about 48 h to about 41 h on a `cx43`.
- The simulation knows only the failures a run saw before it stopped,
  so the real gain is this or more.
- A run resumed on an older commit uses that commit's order.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| 17 tests | 19: also `search::ret_selects_the_same_before_and_after_the_answer` (7.9 s) and `search::a_pattern_that_matches_empty_too_often_stops` (4.8 s), both integration | Newer than the measured run and over a second, which is the rule for the list |
| All tests pass under the profile | `lsp::semantic::tests::moved_tokens_equal_those_moved_in_full` times out | Added by c9a69c3 after the measured run; takes 15 to 20 s alone on the maintainer's machine, with a limit of 20 s. Not listed: it needs a fix, in a change of its own |

## Status

Implemented, 0.13.76 (untagged); `CI` pending.

- `ci/test.sh` passes in the dev container with the new cases (214
  checks); `make lint`'s checks, `shellcheck` and `taplo` are clean.
- `cargo nextest run -p glyph-editor --profile mutants
  --no-fail-fast`: the 19 listed tests are the last to start of 2 224;
  2 223 pass, one times out (see Deviations).

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
| The semantic token test that is slow on the maintainer's machine, where it fails the baseline of a local `make mutants`; in `CI` run 51517490566 it took 1.7 s | A change of its own, before the next local mutation run |
| Mean test time of caught mutants | The next approved mutation run that tests this order |
