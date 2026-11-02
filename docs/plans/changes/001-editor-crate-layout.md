# Change 001 Implementation Plan — Crate layout for editor state

Step S01 of the [implementation plan](../../implementation-plan.md#phase-0--decisions-before-code):
decide which crate owns `Editor`, `Document`, `View`, modes, the command
registry, `Context` and commands, before phase 1 writes any of them.
Today [workspace.md](../../architecture/workspace.md) gives "modes and
commands" to `glyph-core`, which cannot hold syntax-aware commands
without depending on `glyph-syntax`. This change adopts research
option B: a new pure crate `glyph-editor` between the text core and the
UI, added empty, with the crate table and dependency graph rewritten.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md),
[core.md](../../architecture/core.md),
[editing-model.md](../../architecture/editing-model.md),
[ui.md](../../architecture/ui.md),
[config.md](../../architecture/config.md).

## Scope recap

In scope:

- New crate `crates/glyph-editor` (library, empty `lib.rs`), declared in
  `[workspace.dependencies]`, with path dependencies on `glyph-core`,
  `glyph-syntax` and `glyph-config`.
- `glyph-ui` and `glyph` depend on `glyph-editor`.
- `glyph-core` shrinks in the docs to rope, positions, selections,
  change sets and history; modes, registry and commands move to
  `glyph-editor`.
- Keymap direction: `glyph-config` parses keymaps into
  `(mode, key sequence) → command name` with file and line kept;
  `glyph-editor` validates names against its registry.
- Docs: crate table and dependency graph in `workspace.md` and
  `README.md`; crate names in `core.md`, `editing-model.md`, `ui.md`,
  `config.md`, `testing.md`; pure-crate list in `process.md`.

Out of scope:

- Any type or code in `glyph-editor` (`Editor`, `Document`, `View`,
  `Context`): S06.
- Dependency edges not touching `glyph-editor` (`glyph-syntax` →
  `glyph-core`, `glyph-ui` → `glyph-render` / `glyph-config`): added
  by the first step that uses them; documented in the graph now.
- Enforcing the layering with a tool (see deferrals).
- The mutation-run scope question (see open risks).

## Sources of truth

- [Editor state ownership across crates](../../research/Editor%20state%20ownership%20across%20crates.md),
  options A–C and the proposed graph (unverified input).
- Helix's `helix-core` / `helix-view` split, which option B resembles.
- Current manifests: `Cargo.toml`, `crates/*/Cargo.toml`; the new
  manifest copies `crates/glyph-core/Cargo.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where editor state lives | Option B: new pure crate `glyph-editor` | Keeps `glyph-core` small and heavily property-tested; syntax-aware commands need `glyph-syntax`, which core must not pull in (option A); commands stay testable without the binary (option C fails that) |
| Crate name | `glyph-editor` | Names what it holds; matches research |
| `glyph-core` role | Rope, positions, selections, change sets, history | Everything a transaction needs and nothing about modes or commands |
| `glyph-editor` role | `Editor`, `Document` (text + history + syntax tree), `View`, modes, registry, `Context`, commands, I/O effects returned as requests | Pure: the binary executes effects, same pattern as UI actions |
| `Context` shape | Borrow of `Editor` plus count, register and pending input for one invocation | Commands keep no state; matches `editing-model.md` |
| Config ↔ editor direction | `glyph-editor` → `glyph-config`; config knows nothing of the registry | Commands read settings (tab width); names checked where the registry is, using file/line kept by config |
| UI ↔ editor | `glyph-ui` → `glyph-editor`, reads state, returns actions | Matches `ui.md` "components return actions" |
| Wire edges now | Only edges that touch `glyph-editor` | The crate's place is fixed by its manifest; other edges come with the code that needs them, so no unused path deps elsewhere |
| `glyph` keeps `glyph-core` dep | Yes | Binary may use core types directly (rope clones for workers) |
| Version bump | Patch, `0.1.0` → `0.1.1`, untagged | Tooling/layout change, no user-visible feature; not tagged, maintainer has not asked |

Resulting graph:

```
glyph         → glyph-ui, glyph-editor, glyph-core, glyph-lsp, glyph-config, glyph-syntax, glyph-render
glyph-ui      → glyph-render, glyph-editor, glyph-config
glyph-editor  → glyph-core, glyph-syntax, glyph-config   (pure)
glyph-syntax  → glyph-core                               (pure)
glyph-core    → (none)                                   (pure)
glyph-config  → (none)                                   (pure)
glyph-lsp     → (none)                                   (pure, talks to glyph by messages)
glyph-render  → (none)
```

## Files created / modified

Created:

- `crates/glyph-editor/Cargo.toml`
- `crates/glyph-editor/src/lib.rs` (empty)
- `docs/plans/changes/001-editor-crate-layout.md` (this file)

Modified:

- `Cargo.toml`: `glyph-editor` in `[workspace.dependencies]`; version
  `0.1.1`.
- `crates/glyph-ui/Cargo.toml`, `crates/glyph/Cargo.toml`: depend on
  `glyph-editor`.
- `Cargo.lock`
- `docs/architecture/workspace.md`: crate table, graph, keymap
  direction.
- `docs/architecture/core.md`: role narrowed, link to editor crate.
- `docs/architecture/editing-model.md`: names `glyph-editor` as owner
  of documents, views, modes, registry, `Context`.
- `docs/architecture/ui.md`: document state from `glyph-editor`.
- `docs/architecture/config.md`: keymap names validated by
  `glyph-editor`.
- `docs/architecture/testing.md`: commands layer row names
  `glyph-editor`.
- `docs/process.md`: `glyph-editor` in the pure-crate list of
  mutation testing.
- `README.md`: crate table and graph.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.1` section.

## Phase A — Crate and manifests

1. Add `crates/glyph-editor` (manifest copied from `glyph-core`,
   description "Editor state, modes and commands"), empty `lib.rs`.
2. Add `glyph-editor = { path = "crates/glyph-editor" }` to
   `[workspace.dependencies]`; manifest deps on core, syntax, config.
3. Add `glyph-editor.workspace = true` to `glyph-ui` and `glyph`.
4. Bump version to `0.1.1`.
5. `make build`, check `cargo tree` (see Tests).

## Phase B — Docs

1. Rewrite crate table and graph in `workspace.md` and `README.md`.
2. Update the topic files and `process.md` listed above.
3. `CHANGELOG.md` section, plan status, roadmap row.
4. Check every relative link in touched docs resolves.

## Tests

No code, so no unit tests. Checks:

- `make ci` passes (fmt, clippy, nextest with `--no-tests=warn`, doc
  tests, `cargo deny`).
- `docker compose run --rm dev cargo tree -p glyph-editor --depth 1`
  lists only `glyph-core`, `glyph-syntax`, `glyph-config`.
- `docker compose run --rm dev cargo tree -i glyph-editor` lists only
  `glyph-ui` and `glyph`.
- No diff mutation run: the crate adds no code.

## Definition of done

- `glyph-editor` exists, builds, sits in the graph above.
- `workspace.md`, `README.md` and topic files agree on crate roles and
  the graph.
- Root `Cargo.toml` version `0.1.1`; `CHANGELOG.md` has
  `## [0.1.1] - 2026-11-02 (untagged)` with a `Changed` entry for the
  new crate layout.
- `make ci` green; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- `make mutants` runs `cargo mutants --workspace` and
  `.cargo/mutants.toml` has no crate filter, while `process.md` says it
  covers only the pure crates. Not changed here; the maintainer put
  it off until 2026-11-09 (see deferrals).
- An empty `lib.rs` may trip a pedantic or `missing_*` lint once lints
  change; today the other empty crates pass.
- `glyph-editor` → `glyph-syntax` puts the Tree-sitter C build on the
  path of every editor test once S20 adds it; watch test build time
  then.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `core.md` links to the editor crate | Links to `editing-model.md` and `workspace.md` | No `editor.md` topic file exists; `editing-model.md` now names `glyph-editor` as owner |
| Empty `lib.rs`; no other crate sources touched | `glyph-editor` and the six scaffold `lib.rs` files hold one newline | rustfmt 1.10 (toolchain 1.99.1) fails `--check` on a 0-byte file, so `make ci` was red since the scaffold; folded in with maintainer approval |

## Status

Landed 2026-11-02 in 0.1.1 (untagged). `glyph-editor` added empty with
edges to core, syntax and config; `glyph-ui` and `glyph` depend on it;
crate table, graph and topic docs updated.

| Deferred | Why | Where it would go |
|---|---|---|
| Layering check (pure crates never depend on render, ui or windowing crates) as a test or `cargo deny` ban | Nothing to enforce yet; needs a tool choice | Own change before S09 adds `wgpu` |
| Edges not touching `glyph-editor` | No code uses them | First step needing each (S03, S09, S20) |
| Limit `make mutants` to the pure crates | Maintainer put it off until 2026-11-09 | Own change plan, revisited then |
