# Change 094 Implementation Plan — Hung formatter test waits for the kill

`format::tests::a_hung_formatter_and_its_child_are_killed` in
`crates/glyph/src/format.rs` failed once in the first `make ci` of
change [093](093-hunk-matching-slides.md) (`child 6191 still runs`)
and once in ten full-suite runs at 40 test threads. It passed alone
five times. The test reads `/proc/<pid>/stat` once, right after
`run` returns `sh timed out`; the group was sent `SIGKILL`, but under
load the kernel may not have finished the child's exit by then, so
its state is still `S` or `R`. The code is right; the test asks too
early.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope: the test polls the child's state every 5 ms until it is
gone or a zombie, failing after a deadline, as the LSP shutdown tests
already do (`glyph/src/lsp/tests.rs`, `alive` and `LIMIT`).

Out of scope: `run`'s kill path, other tests (the stress runs found
no other failure).

## Sources of truth

- The two failures above; the stress run: `cargo nextest run
  --workspace --profile ci --test-threads 40`, ten times, 2026-11-14:
  one failure, this test.
- `lsp/tests.rs` `fn alive` and its wait loop after `shutdown`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | Wait for the exit with a 10 s deadline | `SIGKILL` delivery and exit are asynchronous; a deadline keeps a real leak failing, in bounded time |
| Retries in nextest | No | A retry hides a flake instead of removing it, and would hide real leaks too |
| Version | Patch, `0.5.8`, untagged | Fix (tests) |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph/src/format.rs` | The test waits for the child's exit |
| `Cargo.toml`, `Cargo.lock` | `0.5.8` |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, `0.5.8` section, status |

## Phase A — Wait

1. The wait loop; the test alone, then the stress run (ten full
   suites at 40 threads) without failure.
2. Changelog, version, roadmap, status; `make ci`.

## Tests

- The changed test; the stress run; `make ci`.

## Definition of done

- `make ci` passes; the stress run passes ten times.
- Version `0.5.8`, `CHANGELOG.md` `## [0.5.8] - <date> (untagged)`
  under **Fixed**: "A formatter timeout test no longer fails at random
  under load."
- Roadmap row and plan status filled.

## Open risks to watch during implementation

- None known.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-14. Landed 2026-11-14 as `0.5.8` (untagged): the test
waits up to 10 s for the child's exit; the test alone and ten full
suites at 40 threads passed. The first `make ci` failed once in
`lsp::tests::rust_analyzer_goes_to_a_definition_renames_and_formats`
(`timed out waiting for the format`, disk at 9.2 GiB free); the second
passed.

Nothing deferred.

| Deferred | Why | Where it would go |
|---|---|---|
