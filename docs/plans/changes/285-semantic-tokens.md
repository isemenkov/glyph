# Change 285 Implementation Plan — Semantic tokens

Colors from the language server's semantic tokens on top of
Tree-sitter's: a parameter, a mutable variable, a static member or a
macro gets its own color where the server knows more than the syntax.

Deferred in changes [034](034-lsp-foundation.md),
[149](149-theme-font-styles.md) and [150](150-call-highlights.md).
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[lsp.md](../../architecture/lsp.md),
[syntax.md](../../architecture/syntax.md) (highlights per line) and
[render.md](../../architecture/render.md).

## Scope recap

- Client capability `textDocument/semanticTokens` with `full` and
  `full/delta`; requests after a change once the server is ready,
  debounced like other per-edit requests; `workspace/semanticTokens/refresh`
  handled.
- Token types and modifiers map to theme keys
  (`semantic.<type>`, `semantic.<type>.<modifier>`, falling back to the
  existing `[syntax]` keys by a fixed table: `parameter` →
  `variable.parameter`, `macro` → `function.macro` …); a token whose
  key the theme lacks keeps Tree-sitter's color.
- Tokens are kept per line and moved by edits until the next answer,
  like highlights; a stale answer for an older revision is dropped.
- `semantic-tokens = true` under `[lsp]` in `config.toml` turns them
  off when false.

Out of scope: range requests, semantic tokens for injected layers.

## Sources of truth

- LSP 3.17 semantic tokens (encoding, legend, delta).
- `crates/glyph-lsp/src/protocol.rs`, `client.rs`;
  `crates/glyph-editor/src/line_spans.rs`; built-in themes.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Default | On | Servers that send them improve colors; themes without keys see no change |
| Merge | Server color over Tree-sitter's where the theme has a key | Keeps instant Tree-sitter colors while the server loads |
| Theme keys | New `semantic.*` keys plus a fallback table | Built-in themes get values for the common types |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-lsp/src/protocol.rs`, `client.rs` (capability,
  requests, decoding); `crates/glyph-editor/src/lsp/semantic.rs`
  (new: per-line tokens, edits); `src/line_spans.rs` (merge);
  `crates/glyph-config/src/theme.rs`, themes; `config.rs`.
- `docs/architecture/lsp.md`, `syntax.md`, `config.md`, `code-map.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Protocol

Capability, requests, delta decoding with tests.

## Phase B — Colors

Per-line store, edits, merge with highlights, theme keys.

## Tests

- Decoding of a full answer and a delta against fixed data.
- Merge: a parameter token recolors only where the theme has the key.
- Edits move tokens; a stale answer is dropped.
- The rust-analyzer test gets a semantic token check.
- `cargo nextest run -p glyph-lsp -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Semantic colors show with rust-analyzer as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Flicker when an answer arrives after typing; tokens moved by edits
  must cover the gap.
- Large files: full answers can be megabytes; delta keeps typing cheap.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Merge in `glyph-editor/src/line_spans.rs` | The editor gives `semantic_spans` per view; `glyph-ui/src/pane.rs` merges them over the highlights and `Theme::semantic_style` picks the style; `line_spans.rs` only shares `touched_lines` with the token store | The editor does not know the theme, and whether a token recolors depends on which keys the theme has |
| Theme keys looked up like highlight names | Looked up whole, never by dotted prefix | By prefix, `semantic.variable.mutable` would fall back to `semantic` and the fallback `variable.parameter` to `variable`, recoloring tokens the theme has no key for |
| Files listed | Also the `semantic-tokens` feature in `languages.toml` (`ServerFeature::SemanticTokens`, `glyph-config/src/languages.rs`), the binary's `lsp/` (`requests.rs`, `task.rs`, `gather.rs`, `answer.rs`, `convert.rs`, `servers.rs`, `roots.rs`, `documents.rs`), `app.rs`, `app/lsp.rs`, `glyph-ui/src/theme.rs` | Requests reach servers by feature, so a server entry can opt out as for every other feature, and a document with several servers takes the first non-empty answer |
| Fallback table of standard types | Also rust-analyzer's `lifetime` → `label`, `selfKeyword` → `variable.builtin`, `selfTypeKeyword` → `type.builtin`, `const` → `constant`, and `namespace` → `module`; modifier keys tried in a fixed order, most telling first (`deprecated`, `mutable`, `static`, `readonly`, …) | Keeps those tokens in the colors the grammars give them where the server knows them better |
| — | `Asked::ask_colors` became `ask_per_document` (colors and tokens, each cancelling its own older request); colors decoding moved to `convert.rs`; the pane turns the highlights into color spans once per frame | Shared logic, and clippy's function length limit |

## Status

Planned. Done 2026-12-16, 0.13.35 (untagged). Checked with the
rust-analyzer test (a call colored as `semantic.function`), not in
the GUI; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Range requests (`semanticTokens/range`) for the visible lines | Out of scope; full with deltas covers typing | A change if large files show slow first answers |
| Tokens of injected layers | Out of scope | A change after this one |
| Underlined mutable variables as the JetBrains scheme draws them | Theme styles have no underline | Change 149's deferral |
