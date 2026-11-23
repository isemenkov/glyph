# Change 137 Implementation Plan — Diagnostic docs and copy

Two diagnostic actions from nvim-rulebook, without its per-linter
tables. `open_diagnostic_docs` opens the rule's documentation in the
browser, using the link the language server sends with the diagnostic
(LSP 3.16 `codeDescription.href`; rust-analyzer, ruff, eslint, clangd
and others fill it). `copy_diagnostic` copies the diagnostic under the
cursor to the clipboard. The hover popup's diagnostics section shows
the link.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [034](034-lsp-foundation.md), [050](050-lsp-popups.md),
[lsp.md](../../architecture/lsp.md),
[editing-model.md](../../architecture/editing-model.md).

## Scope recap

In scope:

- **Client** (`glyph-lsp`):
  - Offer `textDocument.publishDiagnostics.codeDescriptionSupport:
    true`.
  - Each diagnostic item carries `href: Option<String>` from
    `codeDescription.href`.
- **Editor**: `Diagnostic` gains `docs: Option<String>`.
- **`open_diagnostic_docs`**:
  - Uses the most severe diagnostic under the primary cursor that has
    a link. Without one there, it uses the first diagnostic with a
    link on the cursor's line.
  - Only `http` and `https` links are opened.
  - The link is opened by `xdg-open <url>` (Glyph is Linux only),
    spawned detached on a blocking job.
  - Messages:
    - `opening <url>`
    - `no diagnostic here`
    - `this diagnostic has no docs link`
    - `not a web link: <url>`
    - `xdg-open not found`
    - `xdg-open failed: <reason>`
- **`copy_diagnostic`**:
  - Copies the diagnostic under the primary cursor (most severe) to
    the clipboard register: its whole message, then ` (<source>
    <code>)` when it has them.
  - Message `copied diagnostic`, or `no diagnostic here`.
- **Hover popup**: under each diagnostic's message, its link as a
  markup link line.
- **Keys**: `open_diagnostic_docs` on `space K`, `copy_diagnostic`
  on `space D` (change [143](143-keymap-after-119.md)).
- **Docs**: `lsp.md`, `editing-model.md` (commands), `ui.md` (popup),
  `keymap.md` (both keys), `CHANGELOG.md`.

Out of scope:

- Per-linter URL tables for servers without links (rulebook's
  `ruleDocs`); a follow-up if a common server lacks them.
- Ignore-rule comments: servers' code actions cover them (`space a`).
- An action for this in the Problems panel.

## Sources of truth

- LSP 3.17 `Diagnostic.codeDescription`,
  `PublishDiagnosticsClientCapabilities.codeDescriptionSupport`.
- nvim-rulebook `lookupRule` and `yankDiagnosticCode`.
- The test payload in `crates/glyph-lsp/src/protocol.rs` already
  carries `codeDescription`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's choice, with 136 |
| Link source | The server's `codeDescription.href` only | No tables to maintain; the servers that matter send it |
| Opener | `xdg-open` via `std::process` | Linux only (scope.md); no dependency |
| Allowed schemes | `http`, `https` | The link comes from a server process; no `file:` or custom handlers launched from it |
| Default keys | `space K` `open_diagnostic_docs`, `space D` `copy_diagnostic` | Every command has a key (keymap design rule 4, change [143](143-keymap-after-119.md)). `K` is the stronger form of `space k` hover, which shows the diagnostic and its link; `d` names diagnostics, `D` acts on the one under the cursor |
| Version bump | Next patch, untagged | New feature, backwards compatible (before 1.0) |

## Files created / modified

Created:

- `docs/plans/changes/137-diagnostic-docs.md` (this file)

Modified:

- `crates/glyph-lsp/src/protocol.rs` (capability, `href`)
- `crates/glyph/src/lsp.rs` (conversion), `app.rs` (open job)
- `crates/glyph-editor/src/diagnostic.rs` (`docs`, both commands),
  `request.rs` (open request), `popup.rs` (link line)
- `crates/glyph-config/src/default_keymap.toml` (`space K`, `space D`)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/lsp.md`, `editing-model.md`, `ui.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Link through the client

1. Capability, `href` parsing, `Diagnostic::docs`.
2. Hover popup link line.

## Phase B — Commands

1. `open_diagnostic_docs` with the request and opener job.
2. `copy_diagnostic`.
3. `space K`, `space D` in the keymap and `keymap.md`.
4. Docs, changelog, version, roadmap, plan status.

## Tests

- Protocol: capability present; `href` parsed; missing or malformed
  `codeDescription` gives `None`.
- Command: picks the most severe under the cursor with a link; falls
  back to the line; each message above; a `file:` link refused.
- Opener job against a fake `xdg-open` on `PATH` (records its
  argument); missing program message.
- `copy_diagnostic`: register text with and without source and code.
- Popup snapshot with a link line.
- `make ci`.

## Definition of done

- Both commands work as above; the popup shows links.
- Version is the next patch; `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "`open_diagnostic_docs` opens the
  documentation link a language server gives with a diagnostic;
  `copy_diagnostic` copies the diagnostic under the cursor; the hover
  popup shows the link."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- Some servers send links to pages that need a login, or to stale
  pages; nothing to do but open them.
- `xdg-open` blocks on some setups until the browser exits; it is
  spawned and not waited on.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Opener in `app.rs` | `app.rs` starts the job; the spawn itself is `link::open` in a new `crates/glyph/src/link.rs` | Keeps the spawn and its tests apart from the app loop |
| Fake `xdg-open` on `PATH` | The test runs the fake script by its path | Changing `PATH` in a test changes the whole process's environment |
| Capability in `protocol.rs` | Field in `protocol.rs`, set in `glyph-lsp/src/client.rs` | That is where the client builds its capabilities |
| Files listed | Also every test and bench building a `Diagnostic` (new `docs` field) | A new field of a public struct |

## Status

Done in 0.11.16 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Per-linter URL tables | Servers send links | Follow-up change if needed |
