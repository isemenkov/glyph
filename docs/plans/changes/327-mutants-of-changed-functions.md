# Change 327 Implementation Plan — Mutation runs test the functions changed since the last run

Change request: the full mutation run of 2026-12-22 did not finish in
24 hours. Make regular runs small enough to finish.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing) and change
[326](326-resume-mutants-after-new-commits.md).

## What happens now

The scope `changed` takes every crate with a changed file.
`glyph-editor` changes in every period and has 80 % of the mutants, so
`changed` is nearly a full run: about 48 h on a `cx43` at the speed of
run 51114372209 (8 772 mutants in 23.8 h).

Counted on 2026-12-24, at `e6c67c3`, of 17 847 mutants:

| Changed since | Mutants in changed functions | Time on a `cx43`, estimated |
|---|---|---|
| `e90d1fe` (2026-12-22, 18 commits) | 932 | about 2.5 h |
| `9c41789` (2026-11-30, the recorded run, with the refactoring 239) | 6 757 | about 18 h |

## Scope recap

- `changed` tests every mutant of each function with a changed line.
- A complete run of it moves `Last run:` to its commit.
- Full runs stay, and are due every 90 days.

Out of scope: the speed of one mutant
([328](328-slow-tests-last-in-mutation-runs.md),
[330](330-research-mutation-run-speed.md)), several servers
([329](329-full-mutation-runs-on-several-servers.md)), starting a run.

## Sources of truth

- cargo-mutants 27.1.0: `--in-diff`, and `--list --json`, which gives
  the lines of each mutant's function.
- `docker/mutants.sh`, `ci/mutants-due.sh`, `mutants.yml`,
  `mutants-due.yml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Unit | The whole function | `--in-diff` alone takes only mutants on changed lines (709 instead of 932): a changed line can alter what the rest of the function does |
| How they are chosen | Read the functions' lines from `--list --json`, write a diff that marks each function with a change as new, give it to `--in-diff` | Tried on `e90d1fe`: it lists exactly the 932. A pattern of names would also match functions of the same name elsewhere |
| Mutants outside functions | Taken when their own line changed | Constants have no function around them |
| Deleted lines | Count as a change of the function they were in | Removing a check is a change |
| What it cannot see | Stated in `testing.md`: a mutant of an unchanged function that is missed because its test, or code it calls, changed | It is what full runs are for |
| Full runs | A second line, `Last full run:`; due after 90 days, with the same approval | Bounds how long such a gap can last |
| Controls | Functions holding excluded mutants are added until at least 10 controls run | A small diff may hold none, and then nothing shows whether the verdicts hold |
| First use | Only after a complete run is recorded | `Last run:` is 2026-11-30, whose kills are mostly void. Finishing run 51114372209 (change 326) gives the first sound base |
| Alternative: smaller crates | Not taken | A large refactoring for the sake of a tool |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `ci/mutants-diff.py` (new): the diff of the changed functions.
- `docker/mutants.sh` (`--changed-since`), `ci/mutants-due.sh` (`due`,
  `summary`, both lines), `ci/test.sh`, `mutants.yml` and
  `mutants-due.yml` (texts), `Makefile` (help).
- `docs/architecture/testing.md`, `docs/architecture/code-map.md` if it
  lists `ci/`, `docs/process.md`, `CLAUDE.md`.
- `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this
  plan.

## Phase A — The diff of changed functions

The script and its tests.

## Phase B — The scope, both lines, when a run is due

## Phase C — Docs, version

## Tests

- `ci/test.sh`, in a small repository: a changed line inside a
  function, a deleted one, a new file, a renamed file, a constant, a
  changed test only, two functions side by side, nothing changed.
- `due`: neither line old, the first, the second, both; no commit.
- Against `e90d1fe`: the mutants listed are those whose function has a
  changed line, compared with a count made another way.
- `make lint`. The full check is left to `CI`.

## Definition of done

- `make mutants ARGS="--changed-since last"` lists only mutants of
  changed functions, and enough controls.
- The rules in `docs/process.md` and `CLAUDE.md` say when each kind of
  run is due.
- `Cargo.toml` at the next patch; a `CHANGELOG.md` section ending in
  `(untagged)`; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Functions inside macros or with attributes may have other lines in
  the listing than in the source. The count made another way shows it.
- The controls' functions add mutants. If they cost over half an hour,
  report it with the numbers.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `ci/mutants-due.sh changed` kept for the crates | Replaced by `since`, which gives the revision; the crates come from the diff | The added controls may lie in crates that did not change |
| Not named | When no function changed, nothing runs and the `Last run:` line to record is printed | Otherwise a change of tests only would stay due for ever |
| Not named | The changed lines are those of the working tree, untracked files included | It is what cargo-mutants lists and mutates |
| `ci/test.sh` on fixtures | It runs `cargo mutants --list` in a small workspace, about 8 s | Shows that `--in-diff` takes the diff as meant, also after a bump of cargo-mutants |
| `Last full run:` not given a value | 2026-11-30 (9c41789) | The recorded run was a full one; most of its `glyph-editor` kills are void, as `testing.md` says |

## Status

Implemented, 0.13.88 (untagged); `CI` pending.

- `ci/test.sh` passes with the new cases (243 checks); `shellcheck`,
  `actionlint`, `zizmor`, `typos`, `lychee` and `make lint` are clean.
- Since `e90d1fe`, now 34 commits back: 1 078 mutants in 152 functions
  and constants, and 7 in 4 functions added to reach 10 controls. The
  count made another way, the functions whose text is not in the old
  file, gives the same 1 078. Since `9c41789`: 6 873, with 41 controls;
  that way gives 6 861 of them and none besides, the other 12 being in
  functions whose text the old file has too.
- `make mutants ARGS="--changed-since last --list"` lists the 6 832 that
  are not controls (cargo-mutants lists none of those) in a minute. The
  path of a run was tried with a stand-in for the run itself.

| Deferred | To |
|---|---|
| Green `CI` | The next push to `master` |
| A real run of the scope | After a complete run is recorded, on approval |
