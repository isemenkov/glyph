# Change 232 Implementation Plan — A memory limit per test process in mutation runs

In the full mutation run of 2026-11-30 (run 46418282178), the
container's memory limit (27.5 GiB, `MUTANTS_MEM_PERCENT`) killed 20
processes. The artifact's logs show who they were: two tests each of 10
mutants that make a loop run forever while it allocates. Examples are
`Framer::next` in `glyph-lsp` and `Framer::next_packet` in
`glyph-remote` returning `Some` forever, `History::path` `>` → `<`,
`LineSpans::query` `+=` → `*=`, `Tree::show_all` `+` → `*`, and
`Base::over` `*` → `/`. Each runaway test grew for 6–16 s until the
whole container was out of memory, and the kernel then killed it.

This time the kernel picked the runaway test each time, so every
outcome was right ("caught"). But the cgroup is shared by all workers.
When it is full, the kernel may kill another worker's `rustc`, linker or
test instead, and that worker's mutant is then reported caught or
unviable without having been tested. Meanwhile every worker stalls
under memory pressure. This change gives each test process its own
memory limit, well under the container's. A runaway test then fails on
its own allocation within a second, and the rest of the run is not
affected.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing), change
[030](030-mutation-run-fixes.md) (the container limit) and change
[221](221-mutants-baseline-gate.md) (the per-test time limit).

## Scope recap

- In scope: a limit on the data memory of each test process that
  `cargo mutants` starts through nextest, applied only by
  `docker/mutants.sh`. Also a measurement of the largest test process
  without mutations, to set that limit, and the docs.
- Out of scope: limits for `make test`, `make ci` or `CI` (no runaway
  code there). Also out: limits for `rustc` and the linker, the
  container limit itself, and the missed mutants (changes 227–231).

## Sources of truth

- The run's `mutants.out/log/*.log`: `SIGKILL` lines of the 10 mutants.
- Cargo reference: `target.<triple>.runner` /
  `CARGO_TARGET_<TRIPLE>_RUNNER` wraps the running of test and bench
  binaries only, not build scripts or `rustc`. nextest honours it.
- `setrlimit(2)`: since Linux 4.7, `RLIMIT_DATA` covers the heap and
  private writable mappings. Address space that is reserved but not
  writable (thread stacks' guard areas, malloc arena reservations) does
  not count, unlike `RLIMIT_AS`. When the Rust allocator fails it aborts
  with "memory allocation of N bytes failed" (SIGABRT), which nextest
  reports as a failure.
- nextest docs: wrapper scripts (`[scripts.wrapper]`) are still
  experimental in 0.9.150 (`experimental = ["wrapper-scripts"]`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| How to limit one test process | `docker/mutants.sh` sets `CARGO_TARGET_<host triple>_RUNNER` to a new script, `docker/test-limit.sh`. The script runs `prlimit --data=<bytes> -- "$@"`, falling back to `ulimit -d` when `prlimit` is missing. | The runner covers exactly the test binaries, and it is stable Cargo. A nextest wrapper script would do the same but is experimental (its config syntax already changed in 0.9.123). Limiting the whole worker would also limit `rustc`. |
| Which limit | `RLIMIT_DATA` | `RLIMIT_AS` counts reserved address space: glibc reserves 64 MiB per thread arena, and tree-sitter and the threaded tests use many threads, so a low `RLIMIT_AS` would fail healthy tests. `RLIMIT_DATA` counts the memory the runaway loops actually write. |
| The limit's value | The largest data size of a test process in a baseline run (`MUTANTS_TEST_MEM` measured in Phase A), times 2, rounded up to a whole GiB, at least 2 GiB. It can be overridden with `MUTANTS_TEST_MEM` in the environment. Written down in `testing.md` with the date of the measurement. | This is how the worker numbers were set (measured peak plus a margin). A healthy test must never hit the limit, or the baseline fails and the run tests nothing. |
| Where the triple comes from | `rustc -vV` (`host:` line), upper-cased with `-` turned into `_` | Hetzner servers may be x86-64 or ARM. |
| An existing runner | The script refuses to run when `CARGO_TARGET_<TRIPLE>_RUNNER` is already set | Wrapping a runner the script doesn't know would hide it. Today none is set. |
| Message after the run | Keep "the memory limit killed N processes". Add one line when any test aborted on the per-test limit: "N tests ran out of their M GiB; their mutants count as caught". | The maintainer still learns about both. A container kill after this change points to `rustc` or the linker, not to tests. |
| Version | Next patch, untagged | Tooling. |

## Files created / modified

- `docker/test-limit.sh` (new): runs `"$@"` under the data limit.
- `docker/mutants.sh`: computes the limit, sets the runner, prints the
  limit at the start and the per-test kills at the end.
- `docker/dev/Dockerfile`, only if `prlimit` (util-linux) is missing
  from the image.
- `docs/architecture/testing.md` (Mutation testing: the per-test limit,
  its value, how it was measured, how to override it) and
  `docs/process.md` (Mutation testing: "memory capped at 90 % of the
  host's, and each test process at …").
- `Cargo.toml`, `Cargo.lock`: next patch. `CHANGELOG.md`: a Changed
  line. `docs/roadmap.md`: row 232.

## Phase A — Measure

Run the baseline only (`make mutants ARGS="--baseline-only"`, or the
crates' tests under the `mutants` profile), with the runner script in a
mode that only records data. In that mode it runs
`/usr/bin/time -f %M` around each test binary and appends the peak RSS
to a file. RSS is an upper bound for the private data that
`RLIMIT_DATA` counts. Take the largest value and set the limit from it.
This is a local run in the dev container, not a mutation run.

## Phase B — Limit

`docker/test-limit.sh` and the changes to `mutants.sh`. Check it with a
throwaway test that allocates in a loop: it must abort under the limit
in under a second, and the full baseline must still pass under the
limit. Then apply one of the 10 runaway mutants by hand (the
`glyph-remote` `next_packet` patch from the run's `diff/`) and run
`make mutants ARGS="-p glyph-remote -f crates/glyph-remote/src/framer.rs"`.
This is a small local run and needs the maintainer's approval like
every mutation run. The mutant must show as caught, and the container
must report no kill.

## Phase C — Docs, version

`testing.md`, `process.md`, changelog, version.

## Tests

- The throwaway allocation test aborts under the limit (checked by
  hand, not committed).
- The baseline of every pure crate passes under the limit.
- `make lint`. `CI` runs `shellcheck` on `docker/*.sh`, the new script
  included, and is left as the full check.

## Definition of done

- A mutation run prints the per-test limit at its start. A runaway
  mutant fails on that limit and the container reports no kill.
- `testing.md` and `process.md` describe the limit and its measurement.
- Next patch in `Cargo.toml`; an untagged `CHANGELOG.md` section;
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A healthy test close to the limit makes the baseline flaky. The
  factor of 2 and the measurement guard against that. If a test needs
  more, raise the limit rather than drop the test.
- `prlimit` is in util-linux. If the image lacks it, `ulimit -d` in
  `sh` takes KiB, not bytes.
- tree-sitter's C allocations go through `malloc` and count against the
  same limit. When `malloc` returns NULL, tree-sitter aborts, which is
  also a failure.
- cargo-mutants may set its own runner in a later version. The refusal
  decision catches that.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A measures with `/usr/bin/time -f %M` | The runner's measure mode runs the test from `python3` and records `ru_maxrss` of `os.wait4`, the same peak RSS | The dev image has no `time` package; `python3` is already in it |
| `make mutants ARGS="--baseline-only"` for the measurement | The pure crates' tests under nextest's `mutants` profile in the dev container, with the runner in measure mode; `testing.md` gives the steps | cargo-mutants 27.1 has no baseline-only run (`--baseline` is `run` or `skip`), and a measuring mutation run would count the mutants' tests too |
| `MUTANTS_TEST_MEM` in the environment overrides the limit | The `Makefile` also passes it into the `mutants` service (`-e MUTANTS_TEST_MEM`) | `docker compose run` does not pass the host's environment on its own |
| The throwaway allocating test aborts under the limit in under a second | It aborts with "memory allocation of 67108864 bytes failed" after 4.3 s (debug build filling 64 MiB vectors up to 2 GiB) | Writing 2 GiB takes that long in a debug build; the point stands: the test stops at 2 GiB on its own instead of growing for 6–16 s to the container's 27.5 GiB |
| Nothing for tests still running when one fails | The `mutants` profile in `.config/nextest.toml` sets `fail-fast = { max-fail = 1, terminate = "immediate" }` | In the check run `next_packet` `+=` → `*=` failed `read_packets_leave_the_buffer` in 0.02 s, but nextest waited for `any_split_gives_the_same_packets`, which leaks 26-byte packets and reached 2 GiB only after cargo-mutants' 20 s timeout: a caught mutant became a timeout (before this change the container's kill ended it sooner). With immediate termination the hand-applied mutant fails in 0.03 s and the running tests get SIGTERM; it also shortens every caught mutant whose other tests are slow |
| Apply the `next_packet` mutant by hand, then run `framer.rs`'s mutants | The run over `framer.rs`, which generates that mutant itself; the hand-applied `*=` mutant only checked the immediate termination, with nextest alone | A hand-applied mutant would fail the run's baseline |

## Status

Done in 0.12.23 (untagged). The largest test without mutations peaked
at 568 MiB (`glyph-editor`
`labels::a_document_without_whole_file_features_still_labels`), so the
limit is 2 GiB; all 2565 tests of the pure crates pass under it. The
run over `glyph-remote`'s `framer.rs` (46 mutants) had no container
kill, and 9 runaway mutants aborted on the limit and were caught; the
one timeout it showed led to the immediate termination above.
`shellcheck` and `make deny` pass; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| The same limit for `make test` and `CI` | No runaway code there; a limit would only risk failing healthy tests | A change, if a leak ever hangs `CI` |
