# Change 272 Implementation Plan — Move through undo history by time

`A-u` / `A-U` step back / forward through the undo tree in the order
the changes were made, reaching branches `u` cannot. `:earlier` /
`:later` take a count of steps or a time (`10m`, `2h`). The undo tree
already has `earlier`, `later` and `revision_at`; nothing calls them.

Deferred in change [005](005-undo-tree.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md) (`History`) and
[editing-model.md](../../architecture/editing-model.md#built-in-commands).

## Scope recap

- `earlier` (`A-u`), `later` (`A-U`): `count` steps in creation order
  through `History::earlier` / `later`, with selections restored as
  `u` restores them.
- Typed `:earlier [N|Ns|Nm|Nh|Nd]` and `:later [...]` (aliases
  `:ear`, `:lat`): steps, or the revision current that long ago / that
  much later through `revision_at`.
- The status bar names how far it went (`3 changes back`, `at 14:02`).

Out of scope: `f` (file writes) as a unit, an undo-tree view, history
kept across runs (change 273).

## Sources of truth

- `crates/glyph-core/src/history.rs`: `earlier`, `later`,
  `revision_at`, `jump_to`.
- Vim `:earlier` / `:later`; Helix `A-u` / `A-U`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `A-u`, `A-U` | Free; Helix's keys |
| Names | `earlier`, `later`; typed `earlier`, `later` | Vim's and Helix's |
| Time units | `s`, `m`, `h`, `d` | Vim's set without `f` |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (two commands), `src/typed.rs`
  (two typed commands, argument parser), `src/document.rs` if the
  history call needs a wrapper; `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (normal table, typed table),
  `docs/architecture/editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands

Keys, typed commands and the time parser with tests.

## Tests

- After `abc`, `u`, `d`: `u` cannot reach `abc`, `A-u` twice can.
- `:earlier 2`, `:later 1`; `:earlier 10m` with a test clock lands on
  the revision of that time; bad arguments give an error in the status
  bar.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `A-u`, `A-U`, `:earlier` and `:later` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `History` uses `Instant`; tests need the clock injected where
  `revision_at` is called.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
