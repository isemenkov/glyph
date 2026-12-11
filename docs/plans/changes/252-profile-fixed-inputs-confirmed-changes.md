# Change 252 Implementation Plan — Profile runs on fixed inputs, with confirmed changes

Change request: the maintainer asked to analyze the last `Profile` run,
48492638183 (2026-12-10, success, 77 min on the server), and plan the
work that follows from it. Findings:

- **Nothing was compared.** Base `1719303` is head's parent, and the
  two differ in `ci/hetzner.sh`, docs and the version: no Rust source.
  Half of the run profiled the same code again. Docs, tooling and test
  changes are common on `master`, so the parent is often such a commit.
- **Identical code still shows changes.** Of 463 timings, 48 are not
  marked `(noise)` in the summary, 10 of them over 5 %:
  `preview_decode/rust_512k` −50.6 %, `score_cpu_split/2/10000`
  −47.0 %, `preview_rope/json_64k` +39.8 %, `prepare_write_buffer/16`
  −16.0 %, `text_prepare_1080p/scroll_line` +13.9 %. Several of these
  benches have two speeds and flip between them from one process to the
  next (other `preview_decode` sizes differ by 60–70 % between two runs
  of one tree). Two runs of a tree that land on the same speed look
  quiet, and the noise column of change 224 takes them at their word.
- **Bench inputs move with the code.** `syntax`, `typing`, `frames`,
  `symbols`, `text` and `picker` `include_str!` live files of the
  repository. Refactor 239 cut `editor.rs` from 211 245 to 16 044
  bytes. Against run 46418350890 (2026-11-30, `9c41789`),
  `reparse_after_one_char/rust_100m` reads 54 → 499 ms and `rust_1m`
  1.0 → 3.4 ms, while `glyph-syntax` gained only tests in between.
  Checked in the dev container with today's code: the new `editor.rs`
  gives 643 ms, the old one 81 ms. `CHANGELOG.md` (the Markdown
  benches) changes with nearly every version.
- **No product hot spot to act on.** The median ratio of all timings
  against 2026-11-30 is 1.003, so the refactor shows no general
  slowdown. The large shares belong to lavapipe (68 % of `typing`,
  41 % of `text`), to tree-sitter and `nucleo`, and to benches of work
  off the UI thread. `diagnostics_rows` (26 ms for 10 000 diagnostics)
  is what change 225 landed on.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and change
[224](224-profile-same-commit-and-noise.md).

## Scope recap

- Benches read frozen copies in `crates/glyph-bench/fixtures/` instead
  of live files; `ci/test.sh` fails on an `include_str!` of a bench
  that leaves that folder.
- An empty `base` means the commit of the last successful `Profile` run
  on `master`; head's parent when there is none or it is not an
  ancestor of head.
- Base and head with the same compiled code count as one commit: head
  is profiled alone and the summary says why.
- A change that passes the noise check is timed again, in four more
  processes per tree, before the summary calls it a change.
- The summary starts with the confirmed changes, then the full tables.

Out of scope:

- Product code: this run gives no reason to change any.
- What makes `preview_decode` and others have two speeds.
- Numbers already recorded in `docs/architecture/` and old plans.

## Sources of truth

- Runs 48492638183 and 46418350890: logs, `profile` artifacts.
- `.github/workflows/profile.yml`, `docker/bench-profile.sh`,
  `ci/test.sh`, `crates/glyph-bench/benches/`.
- `ci/mutants-due.sh` and `mutants.yml` (`actions: read`) for the form
  of a tested script and for reading earlier runs.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling, not an experiment | No feature or behaviour of Glyph changes |
| Bench inputs | Frozen copies of the files as of `9c41789` | That commit's `editor.rs` is a realistic large file, and later runs stay comparable with the 2026-11-30 one. Generated text would be smaller but would lose real code's mix of nodes and line lengths |
| Fixture size | About 590 KB of text in the repository | `editor.rs` 211 KB, `Cargo.lock` 134 KB, `CHANGELOG.md` 104 KB, the rest 139 KB; only `glyph-bench` embeds them |
| Default base | Last successful `Profile` run's commit; replaces change 224's "head's parent" | The question of a run is "what changed since the last look". The parent answers it for one commit, and this time for one without Rust code. A named base still works, for narrowing a range down |
| Same code | `crates/`, `.cargo/`, `rust-toolchain.toml`, `docker/dev/`, `Cargo.toml` and `Cargo.lock` equal, the version of Glyph's own crates ignored | Every change bumps the version, so a plain diff never matches |
| Confirming | Candidate: over twice the noise (as now) and over 5 %. Its bench functions run four more times per tree, interleaved. Confirmed: every confirming run of one tree is on the same side of every run of the other, and their means differ by over 5 % | A bench with two equally likely speeds passes two runs per tree 1 time in 8, four fresh runs 1 time in 128. Repeating only candidates costs minutes; four rounds of everything would add about 24 |
| 5 % floor | Smaller changes stay in the table, marked `(small)` | On identical code 38 of the 48 unmarked changes are under 5 % |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `crates/glyph-bench/fixtures/`: `text.rs`, `position.rs`,
  `history.rs`, `commands.rs`, `editor.rs`, `render_text.rs`,
  `CHANGELOG.md`, `Cargo.lock`, and a short `README.md` with the commit
  they come from and that they are not to be updated.
- `crates/glyph-bench/benches/`: `syntax.rs`, `typing.rs`, `frames.rs`,
  `symbols.rs`, `text.rs`, `preview/mod.rs` (paths only).
- `ci/profile-refs.sh` (new): resolves base and head, compares their
  code.
- `docker/bench-profile.sh`: `candidates` and `confirm` modes,
  `compare` with the confirmed list.
- `.github/workflows/profile.yml`, `ci/test.sh`, `ci/testdata/`.
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Frozen inputs

Copy the files with `git show 9c41789:<path>`, point the benches at
them, add the `ci/test.sh` check. Bench names and code stay the same.

## Phase B — Base and same code

`ci/profile-refs.sh` prints `head`, `base`, `same` and the reason. The
`up` job reads the last successful run's commit with `gh run list`
(`actions: read`) and passes it on, so the Hetzner runner needs no
token for it. The `profile` job calls the script in place of its inline
step.

## Phase C — Confirmed changes

1. `candidates <base> <head>` prints the bench functions with a
   candidate change, per bench.
2. The workflow runs `confirm <bench> <out-dir> <run> <function>...`
   for them, base and head in turns, into
   `<bench>.confirm.<run>.txt`.
3. `compare` marks each row `(noise)`, `(small)`, `(not confirmed)` or
   leaves it plain when confirmed, and lists the confirmed ones first;
   with none it says "No confirmed changes."

## Tests

- `ci/test.sh`:
  - the fixture check passes on the benches and fails on a live path;
  - `profile-refs.sh` in a temporary repository: last run's commit,
    fallback to the parent, a named base, a version-only difference is
    the same code, a dependency or source difference is not;
  - `candidates`: noise, under 5 %, over 5 %;
  - `compare` with confirming runs: separated, overlapping, missing.
- The new `compare` over both downloaded artifacts: run 48492638183
  leaves only the 10 rows over 5 % as candidates.
- In the dev container: `cargo bench -p glyph-bench --no-run`; `syntax`
  `reparse_after_one_char/rust_100m` back near 81 ms; one `confirm` call
  runs exactly the functions asked for.
- `make lint`. The full check is left to `CI`.
- After the maintainer pushes, and only on their word (it costs server
  time): one default `Profile` dispatch. The same-code path is covered
  by `ci/test.sh`; heads from before this change lack
  `ci/profile-refs.sh`, so run 48492638183 cannot be repeated with it.

## Definition of done

- No bench reads a file that other changes edit, and `CI` enforces it.
- A default dispatch compares with the last profiled commit; trees with
  the same code are profiled once.
- The summary opens with confirmed changes or says there are none.
- `testing.md` describes the flow; `Cargo.toml` at the next patch;
  `CHANGELOG.md` has an `(untagged)` heading with Changed and Fixed
  entries; roadmap row updated.

## Open risks to watch during implementation

- The first default run has a base from before the fixtures, so the
  benches of the changed inputs differ by input. Run it with this
  change's commit as base, or read those benches with that in mind.
- divan's filter matches a path whose exact form (`picker::name` or
  with arguments) was not verified; `confirm` must check that it ran
  something and fail otherwise.
- Confirming must fit the job's limit (110 min at `hours` 2; the last
  run took 77). If a broad change makes most benches candidates, cap
  the confirming time and list the rest as `(not confirmed)`.
- The last run's commit is the dispatched one; a run with another
  `head` input would give the wrong base. The resolved base is shown at
  the top of the summary.
- Fixture `.rs` files must stay out of `cargo fmt` and clippy (no
  module includes them).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `confirm` runs the bench functions with a candidate change | It runs the candidate benchmarks themselves (function and argument) | The table does not tell a module from a function or an argument; divan filters one benchmark exactly, and it costs less |
| Confirmed: runs separated, means over 5 % apart | Also in the direction of the first timings | A slowdown that comes back as a speedup confirms nothing |
| Same code compares `.cargo/` | Only `.cargo/config.toml` | `.cargo/mutants.toml` does not reach a build |
| Fixture named `Cargo.lock` | `cargo-lock.toml` | Dependency scanners would report its frozen versions |
| Confirming capped only if needed | Always: it stops 10 min before the job's timeout, and the summary counts the candidates left | A job cut off by its timeout writes no summary |

## Status

Done 2026-12-11 in 0.13.13 (untagged); `CI` and the first `Profile` run
come after the push.

- `ci/test.sh` passes. Over the artifact of run 48492638183,
  `candidates` lists the 10 changes over 5 % and `compare` marks 38
  `(small)`.
- `reparse_after_one_char/rust_100m`: 84 ms in the dev container (81 ms
  with the old `editor.rs`, 643 ms with the new one). `confirm` ran
  exactly the benchmarks asked for and failed on an unknown one.
- The workflow itself has not run yet: `actionlint` finds nothing in
  it, and its confirm step was run with a stand-in `docker` (order of
  the runs, a failing run, no time left).

| Deferred | Why | Where it would go |
|---|---|---|
| Two-speed benches (`preview_decode`, `score_cpu_split/2`) | Cause unknown; confirming keeps them from reading as changes | A bench change, if they stay in the way |
| `large_file` nanosecond benches at one iteration per sample (from change 224) | Still ±20–78 % noise | A bench change |
| Reparse of a file with very many top-level items (643 ms against 81 ms at 100 MB) | Off the UI thread, 6 ms at 1 MB in the dev container | A syntax change if real files show it |
