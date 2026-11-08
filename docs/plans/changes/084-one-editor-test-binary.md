# Change 084 Implementation Plan — One glyph-editor test binary

The full mutation run (2026-11-08) is too slow on `glyph-editor`: each
mutant takes about 100–120 s to build, about 2.5 mutants a minute over
five jobs, so its 3866 mutants need about 25 hours. `glyph-editor` has
27 integration test files under `tests/`, and Cargo builds each as its
own test binary that compiles `tests/common` again and links the crate
and its dependencies. Every mutant rebuilds and relinks all 27 binaries,
five jobs at once (load average about 28 on 20 CPUs). Build the
integration tests as one binary so a mutant, `make test` and `make ci`
compile and link once.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) (mutation testing) and
[workspace.md](../../architecture/workspace.md).

## Scope recap

- `crates/glyph-editor`: `autotests = false` and one `[[test]]` target
  whose root `tests/main.rs` declares `mod common;` and one module per
  test file. The files stay at `tests/<name>.rs`, so their paths, the
  `tests/*.proptest-regressions` seeds next to them and every doc
  reference stay valid.
- Each test file drops its own `mod common;` and imports from
  `crate::common`.
- Measure an incremental `cargo nextest run --no-run -p glyph-editor`
  after touching one source file, before and after.
- Out of scope: the test bodies, `glyph-core`, `glyph-render` and
  `glyph-ui` test layouts (see the deferral table), the nextest and
  cargo-mutants settings, `docker/mutants.sh`.

## Sources of truth

- Cargo book, target auto-discovery: `autotests = false` turns off the
  one-binary-per-file discovery; a `[[test]]` with `path` builds that
  root, and its `mod x;` resolves to `tests/x.rs` beside it.
- proptest `FileFailurePersistence::SourceParallel` (the default): the
  seed file sits next to the source file of the test (`file!()`), so
  `tests/commands.rs` keeps `tests/commands.proptest-regressions`.
- nextest runs each test in its own process, so tests sharing one
  binary still do not share process state.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Layout | One `[[test]] name = "editor"`, `path = "tests/main.rs"`, files left in place | One compile and link per build instead of 27. Moving files into `tests/it/` would do the same but break every `tests/<name>.rs` path in `testing.md` and the seed file locations for no gain. |
| Discovery | `autotests = false` | Without it Cargo would still build each `tests/*.rs` as its own binary next to the new one. A new test file then needs a `mod` line in `main.rs`; a test file missing from it is not built, so the Tests step checks the count. |
| `common` | Declared once in `main.rs`, modules use `crate::common` | The helpers compile once; the per-file `#[allow(dead_code)]` goes away (kept on `mod common` only if a helper is unused across all files). |
| Crates covered | `glyph-editor` only | It holds 3866 of the 5262 mutants and 27 of the binaries; `glyph-core`'s 6 binaries built fast in the run. |
| Restarting the mutation run | Full `make mutants` after this lands | `glyph-config` and `glyph-core` took about 30 minutes; one run gives one consistent result. |
| Version | Patch, 0.3.8 → 0.3.9, untagged | Test tooling, no user-visible change; tagged only when asked. |

## Files created / modified

- `crates/glyph-editor/Cargo.toml`: `autotests = false`, `[[test]]`.
- `crates/glyph-editor/tests/main.rs`: new, the module list.
- `crates/glyph-editor/tests/*.rs` (27 files): `mod common;` and its
  attribute removed, `common::` imports through `crate::common`.
- `Cargo.toml`, `Cargo.lock`: version 0.3.9.
- `CHANGELOG.md`: 0.3.9 section.
- `docs/roadmap.md`: row for 084.
- `docs/architecture/testing.md`: one line that `glyph-editor`'s
  integration tests build as one binary rooted at `tests/main.rs` and
  a new file needs a `mod` line there.

## Phase A — Measure, then merge

1. Before any edit: `touch crates/glyph-editor/src/commands.rs`, time
   `cargo nextest run --no-run -p glyph-editor` (after one warm build).
2. Add the target and `tests/main.rs`, fix the imports in the 27 files.
3. Same timing after. If the build is not clearly faster (under half),
   stop and report where the time goes before going on.

## Tests

- `cargo nextest list -p glyph-editor` lists the same number of tests
  as before the change (count taken in step 1).
- The proptest seed files are still read: a property test's seeds run
  (`PROPTEST_VERBOSE=1` on one test shows the persisted cases loaded).
- `make ci`.

## Definition of done

- One `glyph-editor` integration test binary, same test count, build
  time measured before and after, `make ci` green.
- Version 0.3.9 in `Cargo.toml`; `## [0.3.9] - YYYY-MM-DD (untagged)`
  in `CHANGELOG.md` with a Changed line.
- `testing.md` line, roadmap row and this plan's status filled.

## Open risks to watch during implementation

- Name clashes are not possible across modules, but glob imports
  (`use common::*`) inside a module may now shadow differently; fix by
  explicit imports.
- A test relying on `module_path!()` or a test name filter in docs or
  scripts would change: none found by grep; nextest names become
  `glyph-editor::editor search::<test>`.
- The single binary is one big crate: if its own compile time
  dominates, the gain is smaller than expected (the measurement in
  Phase A decides).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Go on only if the build takes under half the time | Kept with a CPU gate: CPU time under 60 % | Measured with `CARGO_INCREMENTAL=0` after touching `src/commands.rs`: wall time 6.6–7.3 s → 8.1 s (one test crate compiles serially), CPU time (user + sys) about 42 s → 24 s; incremental 3.5 s → 1.9 s. The mutation run shares the CPUs between five jobs, so CPU time is what it pays. The maintainer chose to land it on these numbers. |
| The build of 27 binaries makes a mutant take 100–120 s | Not the main cause | `mutants.out/debug.log`: `glyph-editor` mutant builds took 1–29 s for the first 21 minutes of the run, then 80–200 s from about 1270 s on with the code unchanged. Something grows during the run (suspected: incremental artifacts in each job's target dir under the no-swap memory cap, or the package cache lock); unverified. |
| `#[allow(dead_code)]` kept on `mod common` if needed | Dropped | Every helper is used by some module; clippy `-D warnings` passes. |

## Status

Landed; version 0.3.9 (untagged). One `editor` test binary for
`glyph-editor`, 784 tests before and after.

| Deferred | Why | Where it would go |
|---|---|---|
| Find why mutant builds slow from about 20 s to over 100 s during the run | Outside this change's scope; the cause is not yet known | A follow-up change |
| One test binary for `glyph-core`, `glyph-render`, `glyph-ui` | Their builds were not the bottleneck; same change shape if wanted | A follow-up change |
