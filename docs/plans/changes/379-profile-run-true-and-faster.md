# Change 379 Implementation Plan — Profile runs with whole stacks, in less time

Change request: read the last `Profile` run, then fix and speed up the
job. Its timings hold. Most of its flamegraphs do not, and about a
third of its 102 minutes goes into building.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#cloud-runs) and changes
[252](252-profile-fixed-inputs-confirmed-changes.md) and
[335](335-profile-runs-confirm-first.md).

## What the run says

[53019444568](https://github.com/isemenkov/glyph/actions/runs/53019444568)
on 2026-12-31, all benches, base `87bad1f`, head `2e82b97`: green, 31
confirmed changes. What they are is in change
[380](380-prompt-search-literals-once.md).

**Stacks are cut off.** perf copies 8 KiB of the stack per sample and
unwinds it later. Benches that hold an `Editor` on the stack go deeper,
so their stacks end somewhere in the middle and the flamegraph starts
there. In `search`, `frames`, `typing`, `panels`, `symbols`, `grep`,
`labels` and `virtual_rows` next to nothing starts at `_start`, and the
same prompt benches weigh 257 G cycles in base and 16 G in head. The
differential flamegraphs compare such halves. The tables of hot functions
count the innermost function alone and hold.

Measured locally on two prompt benches, about 2000 samples each:

| Stacks by | Whole | `perf.data` | Collapsing |
|---|---|---|---|
| dwarf, 8 KiB (today) | 0 % | 17 MB | 14.2 s |
| dwarf, 64 KiB (perf's most) | 43 % | 133 MB | 14.2 s |
| frame pointers | 82 % | 0.5 MB | 0.3 s |

**Where the time goes.**

| Step | Time | Of it |
|---|---|---|
| Time base and head | 54 min 12 s | 30 min building, 24 min running |
| Confirm | 3 min 32 s | |
| Record head | 27 min 43 s | mostly `search`, `frames`, `syntax`, `typing`, `server_keys`, `large_file`, over 3 min each |
| Record base, 5 benches | 10 min 33 s | |
| Budgets | 4 min 13 s | 4 min 7 s building everything again |

The budgets run `cargo bench` without the flags of the other steps, so
cargo builds all crates once more for a bench that takes seconds. And each
bench is built alone, right before it is timed, on 4 CPUs.

## Scope recap

1. Whole stacks: frame pointers instead of copies of the stack.
2. The budgets use the `typing` binary that is there.
3. All benches of a tree are built in one go, before the timings.
4. `testing.md` says that a confirmed change can come from where the
   compiler put the code.

Out of scope: fewer benches, samples or confirming runs; a larger server;
`make profile`, which records the editor itself; the product.

## Sources of truth

- The run's log and artifact.
- `docker/bench-profile.sh`, `.github/workflows/profile.yml`,
  `ci/test.sh`.
- `perf-record(1)`: `--call-graph`, its 65528 bytes at most.
- `cc` 1.11.2, `src/flags.rs`: takes `force-frame-pointers` over from
  `RUSTFLAGS` for C code, as tree-sitter's.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Stacks | `-Cforce-frame-pointers=yes` in `build`, `perf record --call-graph fp` | The only way measured that gives most stacks whole, and about 45 times faster to collapse |
| Alternative: dwarf with 64 KiB | Not taken | Under half of the stacks whole, eight times the data |
| Timed binaries have frame pointers too | Yes, one build for timing and recording | A second build per tree costs more than it gives. They cost 1 to 2 % (`search`, fastest of two runs each), in base and head alike. Against runs before this change numbers shift by that much |
| What stays cut | Samples in libc, which has no frame pointers: 18 % in the measurement | Their own function is still right. An own libc is not worth it |
| Budgets | `bench-profile.sh budget-run`: `build typing`, then the binary with `GLYPH_BENCH_BUDGET=1` and `full_`. `make bench-check` stays without the flags | 4 min less. The budgets only inform in the cloud; on the maintainer's machine they are judged on the plain build |
| Building | `bench-profile.sh build-all`: one `cargo bench --no-run --keep-going` with every listed bench, a step of its own before the timings | Cargo then builds benches side by side. Never while something is timed |
| A base bench that does not build | The step warns; `timings` tries it again and warns as today | One broken bench must not cost the others |
| `-j` | Cargo's default, 4; phase B watches memory | Linking with thin LTO side by side needs more of it |
| Code layout | A note in `testing.md` and in the summary under "Confirmed changes" | `word_candidates_50000/zq` is confirmed 75 % slower with its code unchanged and both commits equal on another CPU. More runs cannot tell: the binary is the same each time |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling |

## Files created / modified

- `docker/bench-profile.sh`: flags, `record`, `build-all`, `budget-run`,
  the note in the summary, usage.
- `.github/workflows/profile.yml`: the build step, the budget step.
- `ci/test.sh`: the cases below.
- `docs/architecture/testing.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — Whole stacks

Flags and `record`. Check locally with `search`, `frames`, `typing` and
`syntax` (C code) that most stacks start at `_start`,
`__libc_start_call_main` or a thread's start, and that the threads of
lavapipe do not break the collapsing.

## Phase B — One build

`build-all`, called for base and head. Time it locally against the builds
one by one, on 4 CPUs, with the peak of memory. Kept only if it is faster
and stays under 12 GiB; else the numbers go into the status and the step
is left out.

## Phase C — Budgets and the note

`budget-run`, the workflow step, the note and the docs.

## Tests

- `ci/test.sh`: `build` and `build-all` pass the same flags (a `cargo` in
  `PATH` that prints its arguments), `build-all` names every listed bench
  and goes on after a failed one, the summary has the note when it has
  confirmed changes and not otherwise.
- `actionlint`, `zizmor` and `shellcheck` as `CI` runs them.
- Locally `ci/test.sh` and `make lint`; the full check is left to `CI`.

## Definition of done

- Phase A's check holds, its shares are in the status.
- A `Profile` run with one bench (`search`), then one with all. Both cost
  money and start only when the maintainer says so. The second is at
  least 15 minutes shorter than 102; its steps are in the status.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled; `CI` green.

## Open risks to watch during implementation

- 15 minutes is a floor by the parts that are sure or measured (4 min of
  budgets, most of the collapsing); what one build saves is not measured.
- New flags build every dependency again in the local target volume once
  (about 1.3 GB).
- The first run compares with a base built by head's script, so with the
  same flags. Flamegraphs of earlier runs do not compare with new ones.
- JIT code of lavapipe has no frame pointers; `typing` and `text` keep
  cut stacks there.

## Deviations

None yet.

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| `first_parse/rust_100m`: five samples of 11 s, in each of four runs and again with perf | Fewer samples make the one number of a 100 MB parse weaker | A change of its own, if runs are still too long |
| `make profile` with frame pointers | It records the release build with its own flags and budgets | A change of its own |
| Hot paths of the product (`SipHash` in `frames`, 2.2 %) | Who calls them is what the cut stacks hide | The first run after this change |
