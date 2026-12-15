# Change 287 Implementation Plan — Call and type hierarchy

`space C` opens a tree picker of the calls into the symbol at the
cursor (`A-o` switches to calls out of it), expanding level by level;
`space T` opens supertypes and subtypes the same way.

Deferred in change [051](051-lsp-navigation.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[lsp.md](../../architecture/lsp.md) and the tree pickers of the symbol
outline (change [079](079-symbol-picker.md)).

## Scope recap

- `call_hierarchy` (`space C`): `textDocument/prepareCallHierarchy`,
  then `callHierarchy/incomingCalls` for the root; `A-l` on a row loads
  its children, `A-h` folds; `A-o` switches incoming / outgoing; `ret`
  goes to the call site pushing a jump; preview shows it.
- `type_hierarchy` (`space T`): `prepareTypeHierarchy`, `supertypes` /
  `subtypes` with `A-o` switching.
- Servers without the capability: the status bar says the server
  cannot show it.

Out of scope: a docked hierarchy panel.

## Sources of truth

- LSP 3.17 call hierarchy and type hierarchy.
- `crates/glyph-editor/src/lsp/symbols.rs` and the symbol picker tree.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `space C`, `space T` | Free; `space` opens pickers |
| Loading | Lazy, per expanded row | Hierarchies can be huge |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-lsp/src/protocol.rs`, `client.rs`;
  `crates/glyph-editor/src/lsp/hierarchy.rs` (new), picker kind,
  `src/commands.rs`; `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/lsp.md`, `editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Requests

Capabilities and the six requests with fixed-answer tests.

## Phase B — Pickers

Tree rows, lazy children, switch, go to.

## Tests

- Fixed answers build the tree; expanding requests children once.
- Switching direction rebuilds from the root.
- rust-analyzer test: incoming calls of a function.
- `cargo nextest run -p glyph-lsp -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `space C` and `space T` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Recursion: a function calling itself expands forever by hand only;
  no automatic expansion.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
