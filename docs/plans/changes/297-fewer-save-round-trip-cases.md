# Change 297 Implementation Plan — Fewer save round-trip cases

The test health check of 2026-12-15 measured
`files::file::tests::read_then_save_round_trips` (crate `glyph`) as
the slowest test: 35.6 s median, 73.4 s at most, over twice the next
one. It runs proptest's default 256 cases, and each case writes a file
and saves it with `save`, which syncs the file and its directory to
disk: the time is disk waits, which grow under load.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#test-health-check).

## Scope recap

- `read_then_save_round_trips` runs 32 cases instead of 256, in its
  own `proptest!` block with `ProptestConfig::with_cases(32)`, so the
  other property tests of the file keep their counts.

Out of scope: a way to skip the disk syncs in tests, other slow tests.

## Sources of truth

- The test health report of 2026-12-15.
- `crates/glyph/src/files/file.rs`: the test, `text()` (0 to 40 pieces
  of ten kinds: ASCII, the three line breaks, combining marks, CJK, a
  ZWJ emoji), `save`.
- Case counts set the same way elsewhere: `with_cases(64)` in
  `glyph-core` `diff.rs`, `glyph-syntax` `edit.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | Fewer cases (32) | The save path does not branch on the text beyond BOM, encoding and line breaks; 32 cases of up to 40 pieces from ten kinds still cover each piece and both BOM choices many times. About 8× faster |
| Not chosen | A test-only switch to skip `sync_all` | Faster still, but the test would no longer run the save path users get |
| Not chosen | Leave it | 35–73 s on the critical path of every run |
| Version | Next patch, untagged | Tooling (tests) |

## Files created / modified

- `crates/glyph/src/files/file.rs` (the test).
- `docs/architecture/testing.md` if it lists case counts;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — The test

Move the test into its own `proptest!` block with the config.

## Tests

- `cargo nextest run -p glyph files::file` in the dev container, its
  time compared with the report; then `make lint`. The full check is
  left to `CI`.

## Definition of done

- The test passes in a few seconds; `CHANGELOG.md` has an internal
  entry; `Cargo.toml` at the next patch, untagged; roadmap row and
  status filled; `CI` green.

## Open risks to watch during implementation

- A failure found only past 32 cases would go unseen; the stored
  regressions in `proptest-regressions/` still run first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.13.30 (untagged). The test took 4.4 s in the dev container
(`cargo nextest run -p glyph files::file`), against the report's
35.6 s median; `make lint` clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
