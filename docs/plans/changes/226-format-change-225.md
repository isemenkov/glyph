# Change 226 Implementation Plan — Format the code of change 225

Change request: the `CI` run of `d702a3f` (change 225,
[run 46455072185](https://github.com/isemenkov/glyph/actions/runs/46455072185))
failed on `cargo fmt --all --check`:

```
Diff in /workspace/crates/glyph-core/src/grapheme.rs:573:
Diff in /workspace/crates/glyph-core/src/grapheme.rs:604:
Diff in /workspace/crates/glyph-editor/src/inline_diagnostics.rs:860:
Diff in /workspace/crates/glyph-editor/src/inline_diagnostics.rs:909:
```

Test arrays written on one line, which rustfmt splits. The later steps
(clippy, tests, deny) did not run, so `master` has no green `CI` run
since `9c41789`, and mutation runs (gated on a green `CI` since
[change 221](221-mutants-baseline-gate.md)) cannot start on it.

Listed in [roadmap.md](../../roadmap.md#change-requests). Follows
[change 225](225-inline-diagnostics-placement.md).

## Scope recap

- `cargo fmt --all` in the dev container; whitespace changes only, in
  the two files above.
- Process: the local narrow checks of a Rust change include `make
  lint` (formatting check), so a change is not reported done with code
  `CI` rejects at its first step. The cause here: change 225 ran
  `nextest` and `clippy` only.

Out of scope:

- Any code change in the formatted files beyond what rustfmt writes.

## Sources of truth

- The `CI` log above; `rustfmt.toml` and the toolchain pinned in the dev
  image.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Record | Own change, not a deviation of 225 | 225 is a landed record; this is a Rust code change, so it gets a plan and a bump like any fix |
| Prevention | `docs/process.md` and `CLAUDE.md`: the narrow local checks of a Rust change end with `make lint` | Formatting is `CI`'s first step and costs seconds locally; clippy and tests do not check it |
| Experiment | No: tooling fix | — |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-core/src/grapheme.rs`,
  `crates/glyph-editor/src/inline_diagnostics.rs` (formatting).
- `docs/process.md`, `CLAUDE.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Format

`docker compose run --rm dev cargo fmt --all`; check the diff is
whitespace in the two files only.

## Phase B — Process and record

Process lines, version, changelog, roadmap row.

## Tests

- `make lint` and `cargo nextest run -p glyph-core -p glyph-editor` in
  the dev container.
- Full check left to CI.

## Definition of done

- `cargo fmt --all --check` clean; `make lint` passes.
- `Cargo.toml` at the next patch; `CHANGELOG.md` `(untagged)` heading
  with a Fixed entry ("Code formatting that failed the CI check");
  roadmap row updated.

## Open risks to watch during implementation

- `make lint` may also report clippy findings `CI` never reached; each
  is fixed here if it is in change 225's code, else its own change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Implemented in 0.12.15 (untagged). `cargo fmt --all` changed whitespace
and trailing commas in the two files only; `make lint` passed with no
clippy findings; `cargo nextest run -p glyph-core -p glyph-editor`:
2032 passed. Full check left to CI.

| Deferred | Why | Where it would go |
|---|---|---|
