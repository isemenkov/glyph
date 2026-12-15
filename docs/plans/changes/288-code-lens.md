# Change 288 Implementation Plan — Code lens

Code lenses from the language server (`Run test`, `3 references`,
`Debug` aside) are shown as a dim row above their line; `space A` picks
and runs one of the lenses of the cursor's line or the nearest above.

Deferred in changes [051](051-lsp-navigation.md) and
[138](138-inline-virtual-text.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[lsp.md](../../architecture/lsp.md) and the virtual rows of change
[064](064-virtual-rows.md).

## Scope recap

- Client capability `textDocument/codeLens` with resolve; requests
  after saves and when a document opens, `workspace/codeLens/refresh`
  handled (today it answers "not supported").
- Each line with lenses gets a virtual row above it, indented like the
  line, titles joined by ` | `, `inlay-foreground` color.
- `code_lens` (`space A`): the lenses of the cursor's line, else the
  nearest above; one runs at once, several open a small picker. Running
  a lens executes its command through `workspace/executeCommand`;
  commands the client must handle (`rust-analyzer.runSingle` and the
  like) show the status bar message that Glyph cannot run them.
- `code-lens = true` under `[lsp]` turns rows off when false.

Out of scope: running tests or debuggers from client-side commands.

## Sources of truth

- LSP 3.17 code lens, `workspace/executeCommand`.
- `crates/glyph-editor/src/rows.rs`, `lsp/`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `space A` | Free; Shift is the stronger form of `space a` (code actions) |
| Placement | Row above the line | Where VS Code and Zed put them; virtual rows exist |
| Client commands | Not run, message shown | They need a runner Glyph has not got |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-lsp/src/protocol.rs`, `client.rs`;
  `crates/glyph-editor/src/lsp/code_lens.rs` (new), `src/rows.rs`,
  `src/commands.rs`; `crates/glyph-config/src/config.rs`,
  `default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/lsp.md`, `config.md`,
  `editing-model.md`, `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Requests

Capability, requests, resolve, refresh.

## Phase B — Rows and running

Virtual rows, `space A`, execute command.

## Tests

- Fixed lenses produce rows above their lines; edits move them.
- `space A` with one and with several lenses; a client command gives
  the message.
- `cargo nextest run -p glyph-lsp -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Lenses show and run as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Rows appearing and vanishing after saves shift the view; keep the
  cursor's row fixed when rows above it change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
