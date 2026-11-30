# Change 217 Implementation Plan — a crashed server's message names its exit, not the broken pipe

Found while checking change [216](216-rust-analyzer-rename-submit-retry.md):
in 1 of 9 runs of the `glyph` crate pinned to two CPUs,
`lsp::tests::messages::a_crash_is_kept_with_what_the_server_wrote_and_its_restart_clears_the_mark`
failed:

```
panicked at crates/glyph/src/lsp/tests/messages.rs:285:5:
  left: Some("server.sh crashed (cannot write to the server: Broken pipe (os error 32); exit status: 3), starting again in 1 s")
 right: Some("server.sh crashed (exit status: 3), starting again in 1 s")
```

The test's server exits with status 3 before reading anything. In
`Instance::talk` (`crates/glyph/src/lsp.rs`) the editor writes
`initialize` to the server's stdin; whether that write lands before
the exit or after it is a race. After it, the write fails with
`EPIPE`, `talk` returns `Err("cannot write to the server: …")`, and
`Instance::serve` joins it with the exit status:
`format!("{err}; {status}")`. Before it, the write lands, stdout ends,
`talk` returns `Ok(false)` and the reason is the status alone.

So the same crash reads two ways, and users see the broken pipe in
front of the actual cause. A broken pipe means the server's end is
closed; when the server has also exited, the exit is what happened and
the pipe follows from it.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (crash and backoff,
server messages) and change
[034](034-lsp-foundation.md).

## Scope recap

In scope:

- When a write to the server fails with a broken pipe and the server
  has exited (`child.status()` answered within `EXIT_WAIT`), the
  crash reason is the exit status alone: `crashed (exit status: 3)`.
  The same for the said message, the kept message and the log line,
  which all take this reason.
- Other write errors, and a broken pipe from a server still running
  after `EXIT_WAIT` (it closed its stdin but did not exit), keep the
  write error: `crashed (cannot write to the server: Broken pipe (os
  error 32); did not exit)`.
- A unit test of the reason for each case, without a race: write
  failed with broken pipe + exited, broken pipe + did not exit, other
  write error + exited, output ended + exited.

Out of scope:

- The backoff, the crash count and the stderr tail: unchanged.
- Write errors while the server keeps running after other failures.
- Other tests found flaky later: each its own change.

## Sources of truth

- `crates/glyph/src/lsp.rs`: `Instance::talk` (the `write_all` /
  `flush` `map_err`), `Instance::serve` (the `reason` match),
  `Lsp::ended`.
- `crates/glyph/src/lsp/tests/messages.rs`: the failing test.
- `docs/architecture/lsp.md`, "Said" and "Kept".
- POSIX `write(2)`: `EPIPE` when the reading end is closed.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a fix of a message | The message users see on a crash is made consistent; nothing new to try |
| Where | `talk` returns its write failure as a value that keeps the `io::ErrorKind` (an enum `Broke { Write(io::Error), … }` or `Err(io::Error)` for the write only), and `serve` builds the reason from it and the exit status in one function, `crash_reason` | The kind is lost once the error is a `String`; one pure function makes every case testable without a racing process |
| Which errors drop | `ErrorKind::BrokenPipe` only, only with an exit status | That is the "server is gone" case; a write error to a live server, or any other kind, is information users need |
| Instead: test accepts either message | No | Hides a real inconsistency users see |
| Instead: wait for the exit before reporting a write error | No | Same result for this case, but slower for every crash and still loses the kind for other errors |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph/src/lsp.rs`: the write error kept as `io::Error` in
  `talk`, `crash_reason` used by `serve`.
- `crates/glyph/src/lsp/tests.rs` (or the module's unit tests beside
  `serve`): the `crash_reason` cases.
- `docs/architecture/lsp.md`: "Said" names that a broken pipe to a
  server that exited is reported as its exit.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phases

One phase: the reason function, its use, the tests;
`docker compose run --rm dev cargo nextest run -p glyph -E
'test(crash)'`; the `glyph` crate pinned to two CPUs a few times
(`taskset -c 0,1 cargo nextest run -p glyph`, after `cargo build -p
glyph-db`); `cargo clippy -p glyph --all-targets -- -D warnings`;
push on request; the `CI` workflow is the check.

## Tests

- `crash_reason`: the four cases of the scope.
- The existing crash test passes alone and in the two-CPU runs (it
  now passes whichever way the race goes).
- `CI` green on `master`.

## Definition of done

- [x] A broken pipe to a server that exited reads as its exit status
  in the said, kept and logged messages.
- [x] Other write errors and a server that did not exit keep the
  write error.
- [x] `crash_reason` tests.
- [x] `lsp.md` updated.
- [x] Root `Cargo.toml` at the next patch; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with `### Fixed` (a language
  server that exits at start is reported by its exit status, without
  a broken pipe error before it).
- [x] Roadmap row updated; 216's deferral row points here.
- [x] `CI` green on `master`; incremental cache cleared.

## Open risks to watch during implementation

- The flush after a successful `write_all` may fail the same way;
  both go through the same error value.
- Other tests may assert `cannot write to the server`; they are
  checked and kept true to their case.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| "Has exited": `child.status()` answered within `EXIT_WAIT` | Answered with a status (`Ok`); an error from the wait keeps the write error | An error from the wait does not show the server exited, so the broken pipe is still the known fact |
| `talk` keeps the kind (enum or `io::Error`) | `talk` returns `io::Result<bool>`; `crash_reason(Option<&io::Error>, Option<io::Result<ExitStatus>>)` | The write is its only error, so no enum is needed |
| Unit tests beside `serve` or in `lsp/tests.rs` | `a_broken_pipe_to_a_server_that_exited_reads_as_its_exit` in `lsp/tests.rs`, the four cases plus no write error and no exit | One place with the other crash tests |

## Status

Implemented in 0.12.6 (untagged); `CI` green on `master` (run 46376786552). Checked
locally: `cargo nextest run -p glyph -E 'test(crash) | test(broken_pipe)'`
(7 passed), the `glyph` crate pinned to two CPUs 11 times (the crash
test passed every time), `cargo clippy -p glyph --all-targets -D
warnings`, `cargo fmt`.

| Deferred | Why | Where it would go |
|---|---|---|
| `two_servers_asked_show_as_one_naming_the_one_still_out` failed once in 11 two-CPU runs of the crate (0.038 s, no panic text captured); 46 more runs did not repeat it | No crash in that test; not this change's code path | Its own change |
