# Change 214 Implementation Plan — rust-analyzer rename test on slow runners

The first `CI` run on Ubicloud (change [213](213-cloud-ci.md), run
46269922013, `ubicloud-standard-2`) failed one test of 3920:

```
FAIL [34.288s] glyph::bin/glyph lsp::tests::rust_analyzer_goes_to_a_definition_renames_and_formats
panicked at crates/glyph/src/lsp/tests.rs:168:13:
timed out waiting for the prompt
```

The test asks rust-analyzer for a definition in a loop for up to
120 s, as the server answers nothing useful until it has indexed the
crate and `std`. The rename step that follows is asked once: if
`textDocument/prepareRename` comes back as a failure (`content
modified`, the server still busy) or `null`, the editor shows the
failure or "cannot rename here" (`prepare_rename_result_here` in
`crates/glyph-editor/src/workspace_edit.rs`) and never opens the
prompt, so the test waits its 30 s and fails. On 2 vCPUs, with the
rest of the suite running beside it, rust-analyzer is still busy after
the definition answer; locally it was not.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md) and change 213.

## Scope recap

In scope:

- The test asks for the rename the way it asks for the definition:
  clear the message, run `rename_symbol`, wait up to 5 s for the
  prompt or a message, retry until the prompt opens or 120 s pass.
- The same retry for the format step after it if it has the same
  single-shot wait (checked during implementation; changed only if
  so).

Out of scope:

- Editor behaviour: a busy server's failure stays a message; the user
  retries by hand, as today.
- Other rust-analyzer tests (they passed); nextest test groups or
  retries (a retry would hide real failures of the other 3919 tests).
- The runner size (change 213 keeps `standard-2`).

## Sources of truth

- `crates/glyph/src/lsp/tests.rs`: `rust_analyzer_goes_to_a_definition_renames_and_formats`, `Fixture::wait`, `until_within`.
- `crates/glyph-editor/src/workspace_edit.rs`: `prepare_rename_result_here`.
- CI run 46269922013 log.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a test fix | No behaviour changes |
| Fix | Retry `rename_symbol` until the prompt opens, within 120 s, as the definition step does | Waits on the server being ready rather than on a fixed time; passes as soon as it is |
| Instead: a longer single wait | No | A failed prepareRename never opens the prompt, however long the wait |
| Instead: nextest retries for the test | No | Retries hide flakiness everywhere they apply; the cause is known |
| Version bump | Next patch, untagged | Test fix |

## Files created / modified

- `crates/glyph/src/lsp/tests.rs`: the rename (and, if needed, format)
  step of the test.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phases

One phase: the retry loop; the test run alone in the container
(`docker compose run --rm dev cargo nextest run -p glyph -E
'test(rust_analyzer_goes_to)'`); push; the `CI` workflow is the check.

## Tests

- The changed test passes locally alone.
- `CI` green on `master`.

## Definition of done

- [x] Rename retried until the prompt opens or 120 s pass.
- [x] Root `Cargo.toml` at the next patch; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with `### Fixed` (the
  rust-analyzer rename test waits for the server on slow machines).
- [x] Roadmap row updated.
- [ ] `CI` green on `master`; incremental cache cleared.

## Open risks to watch during implementation

- Other rust-analyzer steps may fail the same way on a later run;
  each gets the same retry in this change if found before it lands.
- rust-analyzer may stay busy past 120 s on `standard-2` under load;
  then the runner size or test grouping is a new change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Format step retried if single-shot | Retried: it ran `format` once and waited 60 s | Same failure mode as the rename (a `content modified` answer after the edit just applied) |
| Retry loops written in the test | One `Fixture::retry` helper used by the definition, rename and format steps | Three copies of the loop pushed the test over clippy's `too_many_lines`; one helper instead of an `allow` |

## Status

Implemented (0.12.4, untagged); incomplete, finished by change
[216](216-rust-analyzer-rename-submit-retry.md): the rename request
stayed asked once and `retry` did not wait. The test passes alone in the dev
container (with the other two rust-analyzer tests); `cargo clippy -p
glyph --all-targets` and `cargo fmt` clean. The full check is left to
the `CI` workflow on the next push to `master`.

| Deferred | Why | Where it would go |
|---|---|---|
