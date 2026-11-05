# Change 036 Implementation Plan — Run the rust-analyzer test in CI

A tooling fix to change [034](034-lsp-foundation.md). Its end-to-end
test against a real server,
`glyph::lsp::tests::rust_analyzer_reports_and_clears_a_type_error`, is
`#[ignore = "needs rust-analyzer"]`, so `make ci` never runs it. The
dev image has had `rust-analyzer` and `rust-src` since change 034
(`docker/dev/Dockerfile`), and tests run only there
([process.md](../../process.md)); the test passes in it in about 6 s.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope:

- Drop the `#[ignore]` and the "run by hand" line of its doc comment;
  keep the note on why the fix is saved.
- Docs saying the binary's LSP tests use no real server.

Out of scope: more real-server tests; running it on the host (cargo
runs only in the container).

## Sources of truth

- `crates/glyph/src/lsp/tests.rs` (the test),
  `docker/dev/Dockerfile` (the components).
- [process.md](../../process.md): build and test only in the dev
  container.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Ignore | Removed; the test runs in every `make ci` | Its one precondition always holds where tests run; an ignored check catches nothing |
| Missing server | The test fails, as now when run by hand | A dev image without `rust-analyzer` is a broken image `make ci` should report, not hide |
| Mutation runs | Unchanged | `make mutants` covers the pure crates only, not `glyph` |
| Version | Patch, 0.1.31, untagged | Tooling |

## Files created / modified

Created: this file.

Modified: `crates/glyph/src/lsp/tests.rs`, `Cargo.toml` (version),
`Cargo.lock`, `CHANGELOG.md`, `docs/architecture/testing.md` (the
`glyph` row: the real-server test), `docs/architecture/lsp.md`
(Tests), `docs/roadmap.md`.

## Phases

1. Drop the attribute, adjust the doc comment.
2. Docs, version, changelog.

## Tests

- `make ci` runs the test and passes; the test count rises by one and
  none is skipped.

## Definition of done

- `make ci` passes in the dev container with no skipped test.
- `[workspace.package] version` 0.1.31; `## [0.1.31] - 2026-11-05
  (untagged)` in `CHANGELOG.md` with the Changed entry.
- testing.md, lsp.md, roadmap row and this plan's status filled.
- Incremental cache cleared.

## Open risks to watch during implementation

- Flakiness: rust-analyzer's startup and `cargo check` under a loaded
  machine. The test's own timeouts decide; if `make ci` shows it
  flaky, stop and report rather than raise them silently.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | — | None |

## Status

Landed; version 0.1.31 (untagged).

- All phases in. `make ci`: 998 tests, 998 passed, 0 skipped; the
  rust-analyzer test took 1.4 s with a warm cache. fmt, clippy, doc
  tests and `cargo deny` pass (its duplicate warnings are the known
  ones).

| Deferred | To |
|---|---|
| More tests against real servers | later LSP changes |
