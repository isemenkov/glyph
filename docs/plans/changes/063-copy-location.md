# Change 063 Implementation Plan — Copy location reference (S40)

A command that copies where the selections are as `path:line` or
`path:start-end`, the path relative to the repository root (or the
working directory outside a repository), for pasting into a chat,
an issue or a coding agent. Taken over from change
[009](009-phase-5-vcs-basics.md) by [055](055-phase-5-git.md); not an
experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#registers),
[render.md](../../architecture/render.md#platform-integration)
(clipboard, change 023).

## Scope recap

In scope:

- **Command** `copy_location` (palette, `:copy-location`, no default
  key): one line per selection, in selection order:
  `<path>:<line>` when the range lies on one line, else
  `<path>:<start>-<end>`; lines 1-based; a range ending right after a
  line break does not count the next line. Selections on the same
  lines are written once. Copied to the clipboard; message `copied
  <first line>` or `copied N locations`.
- **Path**: relative to the nearest ancestor holding `.git` (the rule
  of `project::recorded_root`), else to the working directory when the
  file lies under it, else absolute. Found by the binary on a blocking
  job (it stats), as the project root is; the editor sends
  `Request::CopyLocation { path, lines }`. Non-UTF-8 paths are written
  lossy (U+FFFD), since the text goes to other programs.
- No path (scratch): message `no file name`.
- **Docs**: `editing-model.md` (built-in commands), `CHANGELOG.md`.

Out of scope:

- Columns (`path:line:col`), URLs to a forge, Markdown links.

## Sources of truth

- Change 009, S40; revdiff's location copy; `project::recorded_root`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | None | Not a diff feature; works without git |
| Default key | None | No free key that reads well; palette and `:copy-location` reach it; maintainer can pick one later |
| Root | `.git` ancestor, else working directory | Paths agents and colleagues can resolve; needs no `git` process |
| Version bump | Patch, `0.3.15`, untagged | New feature, backwards compatible |

## Files created / modified

Created:

- `docs/plans/changes/063-copy-location.md` (this file)

Modified:

- `crates/glyph-editor/src/commands.rs`, `typed.rs`, `request.rs`
- `crates/glyph/src/app.rs`, `project.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Command

1. Line ranges from selections (pure), request, binary resolves root
   and copies.
2. Docs, changelog, version, roadmap, plan status.

## Tests

- Line ranges: one line, several, ending at a line start, empty
  document, several selections on the same lines.
- Binary: file in a repository, in a subdirectory of the working
  directory, outside both.
- `make ci`.

## Definition of done

- Command copies as above.
- Version `0.3.15`, `CHANGELOG.md` `## [0.3.15] - <date> (untagged)`
  under **Added**: "`copy_location` copies `path:line` of each
  selection, relative to the repository root."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- None known.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.15` | `0.4.16` | Changes 056 to 061 landed first, up to 0.4.15; one step up from there |
| Files: `commands.rs`, `typed.rs`, `request.rs`, `app.rs`, `project.rs` | Also `editor.rs` (`Editor::working_dir()`, the directory the binary resolves against) and the editor tests (`registers.rs`, `commands.rs`, `keymap.rs`) | The binary had no way to read the working directory the editor holds; the tests list every command |
| — | Three `glyph-ui` palette snapshots count 158 commands instead of 156 | `copy_location` and `:copy-location` join the palette |

## Status

Planned 2026-11-07. Implemented 2026-11-13 as 0.4.16 (untagged):
`copy_location` and `:copy-location` send `Request::CopyLocation`, the
binary resolves the path on a blocking job (`project::location_path`)
and answers with `Editor::location_result`. `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Column in the reference | Not asked for | Later change if asked |
