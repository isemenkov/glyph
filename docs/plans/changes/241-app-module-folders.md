# Change 241 Implementation Plan — module folders in `glyph`

Phase B of the refactor program in change
[239](239-refactor-program.md#phase-b--module-folders-in-glyph): group
the flat `glyph/src` (57 files) into `git/` and `files/` folders and
move `app.rs`'s inline tests out. Pure moves: no behaviour, config,
command, keybinding, message or format changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md#crates),
[concurrency.md](../../architecture/concurrency.md) and change
[240](240-editor-module-folders.md) (same rules for names and parents).

## Scope recap

In scope:

- `git mv` of 18 files into two folders; `mod` lines in `main.rs` and
  parents; `crate::old::` paths across `glyph/src` and its tests.
- `app.rs` inline tests (`#[cfg(test)]` at line 4 740, 25 tests) →
  `app/tests.rs`.
- Doc paths in `docs/architecture/` naming a moved `glyph` file (two
  lines at 14b9f8e; `git.md` names `git_*.rs` without a crate in places:
  each is read and pointed at the right crate's new path).
- Version bump and changelog.

Out of scope:

- Changes inside moved files beyond path lines.
- Splitting `app.rs` or `lsp.rs` (phases E, F).
- Other `glyph/src` files (`find`, `grep`, `words`, `format`, …): no
  family of more than one file found beyond the two below.

## Sources of truth

- Tree at 14b9f8e: none of the 18 files has a folder; none uses
  `pub(super)`; each has one `super::` in its inline `mod tests`.
- `glyph` is a binary crate: no public API, `unreachable_pub` does not
  apply to its private modules.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| `git/` | `git.rs` (2 735 lines, parent, keeps its code) with `branch`, `commit`, `commit_files`, `conflict`, `diff`, `log`, `reword`, `status`, `sync` (prefix dropped) | Same naming rule as 240; `glyph::git::log` mirrors `glyph_editor::git::log` |
| `files/` | New `files.rs` with `mod` lines only; children `disk`, `file`, `file_op`, `list_dir`, `walk`, `watch`, `trash`, `preview` (names kept) | No shared prefix to drop; workers that touch the local file system |
| `app.rs` tests | `#[cfg(test)] mod tests;`, body in `app/tests.rs` beside `app/ssh.rs` | Convention of `lsp.rs`, `recovery.rs` |
| Mutants | Update `exclude_re` patterns naming a renamed `glyph` file | Excluded mutants stay excluded |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: `glyph` sources grouped into `git` and `files` folders." | Program definition of done |

## Files created / modified

- Moved: 18 files; created `crates/glyph/src/files.rs`,
  `crates/glyph/src/app/tests.rs`.
- Modified: `main.rs`, `git.rs`, `app.rs` and `use` lines across
  `glyph/src`; `.cargo/mutants.toml`; affected
  `docs/architecture/*.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — moves

`git mv`, parents, paths. `cargo check -p glyph --all-targets`.

## Phase B — tests, docs, version

Move `app.rs` tests; doc paths, `exclude_re`, version, changelog,
roadmap rows (241, 239).

## Tests

No test added or edited except `use` paths. Locally:
`cargo nextest run -p glyph`, `ci/test.sh`, `make lint`; full check
left to `CI`.

## Definition of done

- 18 files in `git/` and `files/`, history follows.
- `app.rs` has no inline tests.
- No new warnings; tests pass unchanged; doc paths resolve.
- Version next patch, changelog line, roadmap rows updated.

## Open risks to watch during implementation

- `git.rs` here also names `glyph_editor::git` items: after 240 both
  crates have a `git` module; imports must stay unambiguous
  (`crate::git` vs `glyph_editor::git`).
- Keep moved files' edits to path lines so `--follow` works.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Update `exclude_re` patterns naming a renamed `glyph` file | `.cargo/mutants.toml` unchanged | It has no pattern naming a `glyph` file |
| Path lines only | `git.rs` imports the logger as `::log::{debug, warn}` | The new child `git::log` makes a bare `log` ambiguous there |
| Path lines only | `trash.rs` tests run their inner tests as `files::trash::tests::…` | They start the test binary with `--exact`, which needs the full module path |

## Status

done (0.13.4, untagged). `cargo nextest run -p glyph` (645 passed), `ci/test.sh` and `make lint` pass locally; full check left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
