# Change 286 Implementation Plan — Inlay hints from language servers

Type and parameter-name hints from the language server, drawn inside
lines through the inline virtual text of change 138; `space t i`
toggles them.

Deferred in changes [050](050-lsp-popups.md),
[064](064-virtual-rows.md) and [138](138-inline-virtual-text.md).
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[lsp.md](../../architecture/lsp.md) and `lsp/inlays.rs`.

## Scope recap

- Client capability `textDocument/inlayHint`; requests for the visible
  lines plus a margin after edits and scrolling, debounced;
  `workspace/inlayHint/refresh` handled.
- Each hint becomes an inlay with the `inlay-foreground` theme color,
  padding as the server says; label parts joined; tooltips shown on
  hover of the inlay's line only through `space k`.
- Hints move with edits until the next answer; hints inside an edited
  range are dropped until it.
- `toggle_inlay_hints` (`space t i`); `inlay-hints = false` by default
  in `config.toml`; the toggle is kept in the session.

Out of scope: `inlayHint/resolve`, clicking hints, hint text edits.

## Sources of truth

- LSP 3.17 inlay hints.
- `crates/glyph-editor/src/lsp/inlays.rs` (change 138),
  `crates/glyph-lsp/src/`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `space t i` | Free; `space t` toggles what views show |
| Default | Off | Hints shift text while typing; Helix and Zed default off |
| Range | Visible lines plus margin | Large files stay cheap |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-lsp/src/protocol.rs`, `client.rs`;
  `crates/glyph-editor/src/lsp/inlay_hints.rs` (new), `lsp/inlays.rs`,
  `src/commands.rs`; `crates/glyph-config/src/config.rs`,
  `default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/lsp.md`, `config.md`,
  `editing-model.md`, `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Requests

Capability, ranged requests, refresh.

## Phase B — Drawing and toggle

Inlays from hints, edits, key, config, session.

## Tests

- Fixed answers become inlays at the right columns with padding.
- Edits move hints; hints in an edited range drop.
- Toggle hides and shows; the session keeps it.
- rust-analyzer test shows a type hint.
- `cargo nextest run -p glyph-lsp -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Hints show with `space t i` as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Color swatches (change 139) and hints on the same position: order
  them by position, swatch first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Swatch first where a color swatch and a hint share a position | A type hint goes after the swatch, a parameter's name before it | A parameter's name has to stay before typed text (`Before` affinity), and `Before` inlays show before `After` ones, since the cursor sits between them; the swatch also stays next to its color |
| `inlay-hints = false` in `config.toml` | `[lsp] inlay-hints`, next to `semantic-tokens` | The table for language server settings came with change 285 |
| The toggle is kept in the session | Kept in the workspace only when it differs from the setting; a new value of the setting, or `:set`, ends it | Else a session would hide a later change of `config.toml` |
| Files listed | Also the `inlay-hints` server feature (`glyph-config/src/languages.rs`), `settings.rs`, the editor's `session.rs`, `popup/hover.rs`, `document.rs`, `editor.rs`, `lsp/colors.rs` (`shown_lines` shared), `request/lsp.rs`, and the binary's `lsp/`, `app.rs`, `app/lsp.rs`, `app/session.rs`; `docs/architecture/files.md` | Requests reach servers by feature, so a server entry can opt out as for every other one |

## Status

Planned. Done 2026-12-22, 0.13.52 (untagged). Checked with the
rust-analyzer test (`: String` after a `let` name), not in the GUI; the
full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| `inlayHint/resolve`, clicking hints, hint text edits | Out of scope | A change after this one |
| Settings that make servers send hints which do not by default (`typescript-language-server`'s `includeInlay…` preferences, `gopls`' `hints`, `lua-language-server`'s `hint.enable`) | Which hints to ask for per server is its own decision; `initialization-options` in `languages.toml` can set the first already | A change to `default_languages.toml` |
