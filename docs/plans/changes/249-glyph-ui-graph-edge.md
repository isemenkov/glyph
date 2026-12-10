# Change 249 Implementation Plan — `glyph-ui` edges in the crate graph

The crate graph in `workspace.md` lists `glyph-ui → glyph-render,
glyph-editor, glyph-core, glyph-config`, but `glyph-ui`'s manifest has
`glyph-config` only under `[dev-dependencies]`, together with
`glyph-syntax`, `glyph-git` and `glyph-remote` (found while
implementing change [240](240-editor-module-folders.md)). The sentence
under the graph already names these four as dev-dependencies of the
scene tests. Make the graph line match the manifest.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md#crates).

## Scope recap

In scope:

- The `glyph-ui` line of the crate graph in `workspace.md`.

Out of scope:

- Other graph lines: each was compared with its manifest and matches
  (`glyph-bench`'s line is all dev-dependencies, marked `(dev)`).
- Manifests: no dependency changes.

## Sources of truth

- `crates/glyph-ui/Cargo.toml`: `[dependencies]` `glyph-core`,
  `glyph-editor`, `glyph-render`; `[dev-dependencies]` `glyph-config`,
  `glyph-git`, `glyph-remote`, `glyph-syntax`.
- `workspace.md`: the graph shows normal dependencies; dev-only edges
  are explained in the text below it, as for `glyph-ui` since 240.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: docs fix | No code or behaviour changes |
| Graph line | `glyph-ui → glyph-render, glyph-editor, glyph-core` | The graph's "dependencies point downward" is about what the crate's code uses; the dev edges are already in the sentence below, and listing them with a per-line `(dev)` would be ambiguous next to `glyph-bench`'s whole-line marker |
| Version bump | None | Docs-only (`docs/process.md`) |
| Changelog | None | Docs-only |

## Files created / modified

- `docs/architecture/workspace.md`, `docs/roadmap.md`, this plan.

## Phase A — graph line

Drop `glyph-config` from the `glyph-ui` line.

## Tests

None: Markdown only, no build.

## Definition of done

- The `glyph-ui` graph line lists exactly its `[dependencies]` crates
  of the workspace.
- Roadmap row done, no version.

## Open risks to watch during implementation

- None.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

done (docs-only, no version)

Actuals: one line of `workspace.md`; it lists exactly the workspace
crates under `[dependencies]` in `crates/glyph-ui/Cargo.toml`.

| Deferred | Why | Where it would go |
|---|---|---|
| — | — | — |
