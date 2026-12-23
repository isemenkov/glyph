# Change 306 Implementation Plan — Research: profile numbers without a cause

Change request: the maintainer asked for plans to investigate places to
optimize, from the numbers of the `Profile` run 51114309799 (2026-12-22,
`d674d48` → `e90d1fe`). Some numbers moved for no known reason, and some
move between runs of the same code, so a real change could hide in them.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[render.md](../../architecture/render.md#profiling) and change
[252](252-profile-fixed-inputs-confirmed-changes.md).

## Findings to research

| # | Finding | Evidence |
|---|---|---|
| U1 | Scrolling got about 17 µs slower per frame | `wheel_wrapped_4k` without wrapping: 157 µs in every run of the base and of the two `Profile` runs before, 173–175 µs in all six runs of the head; with wrapping about 313 → 330 µs |
| U2 | `highlight_type_char` differs up to 2.3 times between runs of one commit | Head 4.1 and 9.6 ms; the run of 2026-12-10, base, 8.1 and 14.8 ms; 2026-11-30 3.9 ms on both sides |
| U3 | `markdown_edit_one_char` takes 2.4–2.5 µs in the head's four confirming runs and 6.7–6.9 µs in its two full runs | The confirming run executes fewer benches in its process |
| U4 | `preview_decode` differs about twofold between runs | It only calls `std::str::from_utf8`, so no code of Glyph can be the cause |
| U5 | `multi_100m/multi_cursor/10000` 12.8 ms once, 26.3 ms the other time, same commit | The other inputs stay within a few percent |

U1 is small against a 16.7 ms frame. It is worth a cause because each
scrolled frame pays it, and further features could add to it unnoticed.

## Scope recap

- The commit and the code behind U1, and whether it can go.
- For U2 to U5: noise of the server, order of the benches, or a cost that
  depends on state; then a change to the bench, or a note.

Out of scope: any change to product code; new regression limits; the
budgets of `make bench-check`.

## Sources of truth

- `Profile` artifacts of runs 46418350890 and 51114309799 and of the run
  of 2026-12-10.
- `crates/glyph-bench/benches/frames.rs`, `typing.rs`, `syntax.rs`,
  `picker.rs`, `large_file.rs`; `.github/workflows/profile.yml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Finding U1's commit | Instruction counts in the dev container (`perf stat -e instructions:u`) on the base, the head and the suspects `622f8a8`, `e549292`, `ee41f44`, `d8ce936`; bisect if none stands out | The dev machine's times vary more than the 10 % sought (591 µs against 174 µs there); instruction counts vary far less |
| If counts do not differ | `Profile` runs of `frames` alone on chosen commits, each started by the maintainer or on their word | Then the cause is memory or code layout, which only the quiet server shows; the runs cost money |
| U2 | Time the four phases the bench already takes apart as benches of their own, the worker's re-parse apart from the key | The bench adds up UI thread and worker; its phases are missing from the saved text files, so today nobody can tell which one moved |
| U3, U4, U5 | Each bench alone, then after its neighbours, five times | Tells the order of the benches from the server's noise |
| Changing a bench | Allowed here when the cause is in the bench; its history then restarts, and the changelog says so | A number nobody trusts is of no use |
| Experiment | No: research | — |
| Version bump | Next patch, untagged | Tooling (benches) |

## Files created / modified

- `crates/glyph-bench/benches/typing.rs`; `syntax.rs`, `picker.rs`,
  `large_file.rs` only where the cause is in the bench.
- This plan, `docs/architecture/render.md` (how far each number can be
  trusted), `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — U1

Counts, the commit, the function, a recommendation.

## Phase B — U2

The split bench, then which phase moves.

## Phase C — U3 to U5

Alone and in order, a verdict for each.

## Tests

- `cargo clippy -p glyph-bench --all-targets`, each changed bench run
  once, then `make lint`. The full check is left to `CI`.

## Definition of done

- U1 has a commit and a cause, or the list of what was ruled out.
- U2 to U5 each have a verdict: bench changed, noise noted, or a finding
  for a change of its own.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- Checking out old commits needs its own worktree and target directory;
  watch the disk (`df -h /`), and remove both afterwards.
- `perf` needs the `bench-profile` service's permissions.
- U1 may be the sum of several small additions; then the
  recommendation may be to leave it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
