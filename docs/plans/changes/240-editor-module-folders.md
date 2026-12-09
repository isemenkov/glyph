# Change 240 Implementation Plan — module folders in `glyph-editor`

Phase A of the refactor program in change
[239](239-refactor-program.md#phase-a--module-folders-in-glyph-editor):
group the flat `glyph-editor/src` (87 files) into feature folders so a
reader finds a feature's files by folder, not by prefix. Pure moves:
no behaviour, config, command, keybinding, message or format changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md#crates) and
[git.md](../../architecture/git.md).

## Scope recap

In scope:

- `git mv` of 40 files into four folders, `mod` declarations and `use`
  paths updated in `glyph-editor`, its tests and benches, and every
  crate that names a moved module by path (`glyph`, `glyph-ui`,
  `glyph-bench`; 30 such lines).
- `editor.rs` inline tests (`mod tests`, lines 4 401–5 746) moved to
  `editor/tests.rs`.
- The `workspace.md` dev-dependency sentence for `glyph-ui` (it names
  `glyph-config` and `glyph-syntax`; the manifest also has `glyph-git`
  and `glyph-remote`).
- Doc paths in `docs/architecture/` that name a moved `glyph-editor`
  file (`git.md`, `editing-model.md`, `lsp.md`).
- Version bump and changelog.

Out of scope:

- Any change inside a moved file beyond its `mod`/`use` lines and the
  `super::` paths a move breaks.
- `glyph/src` folders (phase B, its own change), `Editor` state (C),
  splitting `editor.rs` (D).
- Compatibility re-exports under the old paths.

## Sources of truth

- The tree at 14b9f8e: none of the 40 files has a folder yet; none uses
  `pub(super)` except `snippet.rs` (inside its own `mod tests`, which
  moves with it); all `super::` uses sit in inline `mod tests`.
- `lib.rs`: the crate root's `pub use` list stays the crate's API; it
  only changes the module path after `pub use`.
- `[workspace.lints.rust] unreachable_pub = "warn"`: a `pub mod` under
  a private parent warns, so a parent holding a public child is
  `pub mod`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| Folders | `git/`, `lsp/`, `panels/`, `edit/` with the files listed in change 239 phase A | As approved in 239 |
| File names in a folder | Drop the folder's prefix: `git_branch.rs` → `git/branch.rs`, `explorer_git.rs` → `git/explorer.rs`, `git_log` → `git::log` | `git::git_log` repeats itself; the folder carries the family. `git mv` with a rename keeps `git log --follow` (content unchanged) |
| Parent modules | Existing `git.rs` and `panels.rs` stay as the parents of `git/` and `panels/`, keeping their own code; new `lsp.rs` and `edit.rs` hold only `mod` lines | Repository style is `x.rs` + `x/` (as `lsp.rs`, `recovery.rs`), no `mod.rs`; moving `git.rs`'s code into a child is a code change, out of scope |
| Visibility | A child keeps its old visibility; a parent is `pub mod` when any child is `pub`, otherwise `mod` | Keeps the public surface the same set of items, satisfies `unreachable_pub` |
| Old paths | No re-exports at old paths; callers in other crates updated | Internal workspace crate, one caller set; shims would keep two names for one module |
| `editor.rs` tests | `#[cfg(test)] mod tests;` in `editor.rs`, body in `editor/tests.rs` | Convention of `lsp.rs`, `recovery.rs`, `session.rs` |
| Mutants | `exclude_re` patterns match `<file>\.rs:` without a folder anchor, so they still match after moves; patterns naming a renamed file (`git_*\.rs`, `explorer_git\.rs`) are updated to the new name | Excluded equivalent mutants stay excluded |
| Version bump | Next **patch**, untagged | Refactor (`docs/process.md`) |
| Changelog | `### Changed`: "Internal: `glyph-editor` sources grouped into `git`, `lsp`, `panels` and `edit` folders." | Program definition of done in 239 |

Folder contents (new names):

- `git/`: `branch`, `commit`, `commit_files`, `conflict`, `diff`, `log`,
  `reword`, `status`, `sync`, `tree`, `explorer` (parent `git.rs`).
- `lsp/`: `completion`, `completion_style`, `signature`, `inlays`,
  `inline_diagnostics`, `colors`, `symbols`, `workspace_edit`,
  `format`, `diagnostic`, `server_messages`.
- `panels/`: `panel`, `problems`, `locations`, `dock` (parent
  `panels.rs`).
- `edit/`: `motion`, `object`, `object_scan`, `surround`, `move_text`,
  `indent`, `pairs`, `select`, `words`, `snippet`, `label`, `jump`.

## Files created / modified

- Moved: the 40 files above; created: `crates/glyph-editor/src/lsp.rs`,
  `edit.rs`, `editor/tests.rs`.
- Modified: `crates/glyph-editor/src/{lib.rs,git.rs,panels.rs,editor.rs}`
  and `use` lines across `glyph-editor`, `glyph`, `glyph-ui`,
  `glyph-bench` sources and tests.
- `.cargo/mutants.toml` (renamed-file patterns).
- `docs/architecture/{workspace,git,editing-model,lsp}.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — moves

`git mv` each file, add parents and `mod` lines, fix `lib.rs` paths
and in-crate `crate::old::` paths. `cargo check -p glyph-editor
--all-targets`.

## Phase B — callers and tests

Update `glyph_editor::<old>::` paths in other crates; move `editor.rs`
tests. `cargo check --workspace --all-targets`, `cargo nextest run -p
glyph-editor`.

## Phase C — docs, mutants, version

Doc paths, `workspace.md` sentence, `exclude_re`, version, changelog,
roadmap row.

## Tests

No test added or edited except `use` paths. Checked locally in the
container: `cargo nextest run -p glyph-editor -p glyph-ui`, `cargo
check --workspace --all-targets`, `make lint`. Full check left to `CI`.
Bench not needed: no code changes (the 239 bench check applies to C–F).

## Definition of done

- 40 files in the four folders, `git log --follow` shows their history.
- `editor.rs` has no inline tests; `editor/tests.rs` holds the 66.
- Workspace builds without new warnings; tests pass unchanged; `make
  lint` clean.
- Doc paths resolve; `workspace.md` dev-dependency sentence matches the
  manifest.
- Version next patch, changelog `### Changed` line, roadmap rows of 240
  (done, version) and 239 (phase A landed).

## Open risks to watch during implementation

- Similar names after dropping prefixes (`git::status` vs the crate's
  other `status` items, `lsp::format` vs `std::fmt`/`format!`): a
  module named `format` is legal and `format!` is a macro, no clash;
  check imports compile without aliases.
- `git log --follow` loses history if a moved file also changes in the
  same commit by more than its `use` lines: keep edits inside moved
  files to path lines.
- Merge conflicts with work in flight: none open at 14b9f8e.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| 40 files moved | 38 moved; `git.rs` and `panels.rs` stay at the root as parents | The 40 counted the two parents of 239's list, which this plan's Decisions keep in place |
| A child keeps its old visibility (`mod` stays `mod`) | A crate-private child is `pub(crate) mod` | Under a parent, `mod` hides the child from its siblings outside the folder; `pub(crate)` is what a root `mod` was. Public children stay `pub mod` |
| `exclude_re` patterns naming renamed files updated | `.cargo/mutants.toml` unchanged | No pattern names a renamed file (`git_*`, `explorer_git`); the others match without a folder anchor |
| `lsp.md` paths updated | `lsp.md` unchanged | It names no moved `glyph-editor` file or module path |
| Doc paths only | `git.md` lines naming one file for three crates now name each crate's file (`commit.rs` in `glyph-git`, `git/commit.rs` in `glyph-editor`, `git_commit.rs` in the binary) | After the move the names differ per crate; the old line also gave `glyph-git` a `git_commit.rs` it does not have |
| Edits inside moved files limited to path lines | Also `rustfmt`'s reordering of those `use` lines | Formatting is `CI`'s first step; renames stay at 97–100 % similarity |
| Bench not needed | Bench inputs changed: `glyph-bench` reads `glyph-editor/src/editor.rs` as its Rust source (`text`, `syntax`, `symbols`, `frames`, `preview`, `typing`), now 1 345 test lines shorter | Not foreseen; benches before and after this change measure different inputs. Raised with the maintainer |

## Status

done (0.13.3, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| `glyph/src` folders | Phase B of 239 | Its own change |
