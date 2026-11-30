# Change 216 Implementation Plan — retry the rust-analyzer rename itself

The `CI` run 46366735284 (commit 84dfcbf, change 215) failed one test
of 3920:

```
FAIL [64.363s] glyph::bin/glyph lsp::tests::rust_analyzer_goes_to_a_definition_renames_and_formats
panicked at crates/glyph/src/lsp/tests.rs:187:13:
timed out waiting for the rename
```

Change [214](214-rust-analyzer-rename-retry.md) retried opening the
rename prompt (`textDocument/prepareRename`) and the format step, but
left the rename request itself (`textDocument/rename`, sent on Enter)
asked once with a 60 s wait. That is the failure mode 214 fixed for
format: a busy rust-analyzer answers `content modified` or an empty
edit, the editor shows it as a message, nothing asks again, and the
wait runs out. 214 missed it; its plan only named the prompt.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md) and change 214.

## Scope recap

In scope:

- The test's rename step goes through `Fixture::retry` as a whole:
  open the prompt (the existing prompt retry), type `2`, press Enter,
  wait up to 5 s for `helper2` in `src/main.rs` or a message; repeat
  until both files hold `helper2` or 120 s pass.
- Every remaining single-shot wait on rust-analyzer in this test is
  checked; the definition, prompt and format steps already retry, the
  `until_within` waits on the server start and on `lib.rs` being
  synced wait on the editor, not on an answer.

Out of scope:

- Editor behaviour: a failed rename stays a message, the user retries
  by hand.
- The other rust-analyzer tests (they passed in both runs); nextest
  retries or test groups (would hide real failures).
- The runner size.

## Sources of truth

- CI run 46366735284 log, `cargo nextest` step.
- `crates/glyph/src/lsp/tests.rs`:
  `rust_analyzer_goes_to_a_definition_renames_and_formats`,
  `Fixture::retry`, `Fixture::until_within`.
- Change 214 plan and its deviations.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a test fix | No behaviour changes |
| Fix | Retry the whole rename (prompt, input, Enter) with `Fixture::retry` until the files change, within 120 s | Waits on the server being ready, as the definition, prompt and format steps do; a retry after a failed answer starts from unchanged files, so the prompt again holds `helper` |
| Instead: longer single wait | No | A failed answer is not retried by the editor; more time does not help |
| Version bump | Next patch, untagged | Test fix (tooling row of the bump table) |

## Files created / modified

- `crates/glyph/src/lsp/tests.rs`: the rename step of the test.
- `docs/roadmap.md`: this row; change 214's row notes its fix was
  incomplete and points here.
- `docs/plans/changes/214-rust-analyzer-rename-retry.md`: status line
  points here (record-only edit).
- `docs/architecture/testing.md`: the real rust-analyzer tests line.
- `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phases

One phase: the retry; the test alone in the container
(`docker compose run --rm dev cargo nextest run -p glyph -E
'test(rust_analyzer)'`), `cargo clippy -p glyph --all-targets`,
`cargo fmt --check`; push on request; the `CI` workflow is the check.

## Tests

- The changed test passes locally alone, with the other rust-analyzer
  tests.
- `CI` green on `master` (also closes the pending CI of 214 and 215).

## Definition of done

- [x] Rename retried until both files hold `helper2` or 120 s pass.
- [x] Root `Cargo.toml` at the next patch; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with `### Fixed` (the
  rust-analyzer rename test retries the rename on slow machines).
- [x] Roadmap rows of 214 and 216 updated; 214's status points here.
- [ ] `CI` green on `master`; incremental cache cleared (cleared).

## Open risks to watch during implementation

- rust-analyzer may stay busy past 120 s on `standard-2` under load;
  then the runner size or test grouping is a new change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Rename step retried | Also `Fixture::retry` fixed: it counts only a non-empty message as an answer | Running a command or a key clears the message to `None`, which passed the old `!= Some("")` check at once: `retry` never waited its 5 s and asked again every 200 ms, dropping the answer in flight. With the rename retried this failed every local run ("no rename") |
| `rust_analyzer_hovers_and_completes` out of scope | Its hover and completion loops use `Fixture::retry` | They asked again on a fixed 0.5–2.5 s timer whether or not an answer came, the same in-flight drop under load |

## Status

Implemented (0.12.5, untagged). The three rust-analyzer tests pass
alone (about 5–7 s each) and in nine whole-crate runs of `glyph` pinned
to two CPUs (`taskset -c 0,1`); `cargo clippy -p glyph --all-targets
-- -D warnings` and `cargo fmt` clean. The full check is left to the
`CI` workflow.

| Deferred | Why | Where it would go |
|---|---|---|
| `a_crash_is_kept_with_what_the_server_wrote_and_its_restart_clears_the_mark` flaky (1 of 9 two-CPU runs): a server exiting before the first write is reported as `crashed (cannot write to the server: Broken pipe (os error 32); exit status: 3)` | The message users see changes, not this test fix | Change [217](217-crash-message-broken-pipe.md) |
