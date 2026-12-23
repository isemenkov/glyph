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
| Bisect or `Profile` runs of `frames` if the counts do not differ | Neither; two variants of the head built instead, one with loops aligned to 64 bytes, one with `memchr2` in `LineTable` | Equal counts leave no commit to bisect to; `Profile` runs cost money and wait for the maintainer's word |
| Four phases of U2 | Five: the editor taking the new tree is one of its own | It runs on the UI thread, the parse does not |
| `syntax.rs`, `picker.rs`, `large_file.rs` where the cause is in the bench | Not changed | The causes are the allocator's and the machine's state; noted in `render.md` |

## Status

Measured 2026-12-23, 0.13.62 (untagged). The full check is left to `CI`.

Dev container (Core i3-6100T, two cores with two threads each), builds
with the flags of the `Profile` workflow. The machine had other load
during part of the runs; the figures below are from its quiet time
unless they are counts. The server has another CPU, so what was measured
here explains its numbers only where said.

### U1: no commit added work

Per frame of `wheel_wrapped_4k`:

| Commit | Instructions, no wrap | Wrap |
|---|---|---|
| `d674d48` (base) | 2.589 M | 4.667 M |
| `e549292` | 2.587 M | 4.669 M |
| `622f8a8` | 2.595 M | 4.675 M |
| `ee41f44` | 2.593 M | 4.675 M |
| `d8ce936` | 2.595 M | 4.675 M |
| `e90d1fe` (head) | 2.595 M | 4.674 M |

0.2 % more instructions cannot cost 11 % more time, and here base and
head take the same, 260 and 261 µs at their fastest. Ruled out: added
work in any of the commits.

What is left is where code or data lies in memory. The likely place:
`LineTable::new` takes 25 to 29 % of the frame, nearly all in the loop
that looks for a line break byte by byte. Its source and machine code
did not change, but of the six binaries only the head's has it across a
64-byte line. **Not proven:** the build with aligned loops was no
faster here (267 µs), nor is the head slower here. Only a `Profile` run
of such a build on the server could tell.

**Recommendation: leave the 17 µs, replace the loop.** With `memchr2`
the frame takes 40 % fewer instructions (1.539 M) and 168 instead of
261 µs, 36 % less, far more than was lost, and the loop is gone.

### U2: the worker's reparse

| Step, four runs | Fastest | Median |
|---|---|---|
| `Key` | 119–124 µs | 135–138 µs |
| `Highlight` | 52 µs | 67–70 µs |
| `Reparse` (worker) | 7.4–7.7 ms | 8.3–8.9 ms |
| `TakeTree` | 30–33 µs | 49–57 µs |
| `HighlightAgain` | 32–35 µs | 67–72 µs |

The reparse is about 95 % of the sum, so only it can move the sum
twofold. It runs the same 36.3 M instructions each time, without page
faults, and other allocator settings do not change it. The twofold gap
did not show here; which state of the server makes it is open. **Bench
changed:** the steps now have rows of their own, so the next `Profile`
run shows it.

### U3: the benches before it

Five runs of 20 samples each, medians:

| | Alone | After three other benches |
|---|---|---|
| Base | 4.8 µs | 8.0–11.1 µs |
| Head | 4.4–4.6 µs | 7.4–7.7 µs |

Not the number of samples (5 or 1 000 give the same) and not page
faults (none). The head runs 45 000 instructions, the base 48 000. The
finding's reason does not hold as written: the base's confirming runs
executed as few benches as the head's and stayed at 7.1 to 8.5 µs. So
the state the process is in matters, not the count of benches.
**Noise noted.**

### U4: the machine and the binary

- With the other thread of its core busy the median of `json_512k`
  went from 21–24 to 36–38 µs in 14 runs of one binary, in step with
  that thread's load; the fastest sample stayed within 1.3 %.
- On the server the fastest sample moves too: about 9 µs in most runs
  of `d674d48`, never under 17.7 µs in the head's six. std's loop is the
  same machine code in both, at a 64-byte line's start in the base and
  across one in the head. As in U1 this fits but is not proven.

**Noise noted:** not a measure of Glyph's code.

### U5: memory given back to the kernel

| `multi_100m/multi_cursor/10000` | Page faults per run | Median, three runs |
|---|---|---|
| Default | 7 302 | 30.0–32.2 ms |
| Allocator told to keep freed memory | about 0 | 14.2–14.9 ms |

The instructions are the same. The factor is the server's (26.3 against
12.8 ms), which suggests that its slow run gave the memory back and the
others did not; page faults were not counted there. **A finding for a
change of its own:** the editor may pay the same at a key with 10 000
cursors, which was not measured.

| Deferred | Why | Where it would go |
|---|---|---|
| `memchr2` in `LineTable` (U1) | Research only; product code | A change of its own |
| Whether the editor's keys pay for memory given back to the kernel, and the allocator's settings (U5) | Not measured in the editor | A change of its own |
| Proof of the placement effect (U1, U4) | Needs a paid `Profile` run | On the maintainer's word; not needed if the loop is replaced |
