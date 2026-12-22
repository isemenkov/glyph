# Change 283 Implementation Plan — Your own snippets

Snippet files in `~/.config/glyph/snippets/` in VS Code's JSON format
(`<language>.json` and `*.code-snippets` with a `scope`) appear in the
completion menu by prefix and expand with tabstops through the snippet
sessions of change 134.

Deferred in change [134](134-snippet-tabstops.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#popups)
(completion) and `edit/snippet.rs`.

## Scope recap

- Loading: every file in the folder at start and on config reload;
  errors (bad JSON, bad snippet syntax) listed like config errors,
  other snippets still load.
- An entry `{ "prefix": "fn" | [...], "body": "..." | [...],
  "description": "..." }`; `scope` names languages by Glyph's language
  names; `<language>.json` sets it from the file name; `global` files
  apply everywhere.
- Completion: snippets whose prefix starts with the word before the
  cursor join the menu after server items of equal score, kind
  `Snippet`, documentation showing the body.
- Expansion through `snippet::parse` with VS Code variables Glyph
  already supports; transforms stay out as before.

Out of scope: a snippet picker, editing snippets from Glyph, regex
transforms (change 134's deferral).

## Sources of truth

- VS Code snippet file format and variables.
- `crates/glyph-editor/src/edit/snippet.rs`, `lsp/completion.rs`.
- `crates/glyph-config/src/` loading and reload.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Format | VS Code JSON | Existing collections work unchanged; the snippet syntax already is VS Code's |
| Location | `~/.config/glyph/snippets/` | Next to `config.toml` |
| Ranking | After server items of equal score | Servers know the context better |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-config/src/snippets.rs` (new: loading, errors),
  `src/lib.rs`; `crates/glyph-editor/src/lsp/completion.rs` (source),
  `src/editor/` config reload.
- `docs/architecture/config.md`, `editing-model.md`, `code-map.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Loading

Parser for both file kinds, scopes, errors, reload.

## Phase B — Completion

Snippets in the menu and expansion.

## Tests

- A `rust.json` and a `.code-snippets` with `scope` load; a broken file
  reports and others load.
- Typing a prefix lists the snippet; accepting expands with tabstops.
- Reload picks up a new snippet.
- `cargo nextest run -p glyph-config -p glyph-editor` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- Snippet files work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- VS Code files may contain comments and trailing commas (JSONC); the
  parser must accept them, which may need a JSONC-capable parser, named
  as a dependency decision in `workspace.md`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Expansion "through the snippet sessions of change 134" | Your own snippets always start a session; the `snippets` experiment, off by default, still decides for language servers' snippets alone | The change is core functionality, and the experiment is about servers' snippets; under it tabstops would be missing by default |
| Files list | Also `glyph` (`config_files.rs`, `config_watch.rs`, `app/session.rs`, `app.rs`, `main.rs`), `popup.rs`, `popup/`, `edit/snippet.rs`, `editor/highlight.rs`, a bench call, `workspace.md`, `files.md`, `keymap.md` | The binary reads, watches and reloads config files; the menu and the syntax check live there |
| Snippets by the word before the cursor | Without a word they show only when completion is asked for, not after a trigger character | After `.` they are noise, and an empty server answer would open a menu of them |
| Errors listed | A language name no language has is no error; an entry without a prefix is left out silently | Shared VS Code collections hold both and are valid |
| A broken file is reported | On reload it also keeps its snippets in use | The rule of every other config file |
| JSONC parser to be chosen | `jsonc-parser` 0.34.2 | Comments, trailing commas and the line of each entry; no dependencies |

## Status

Done 2026-12-22, 0.13.55 (untagged). `cargo nextest run -p
glyph-config -p glyph-editor -p glyph-ui -p glyph` passes in the dev
container but for `commands_keep_the_cursor_model`, which fails the same
way without this change (`surround_add`, then `goto_block_end`, on text
with a zero width joiner). `make lint` and `cargo deny check` clean. Not
tried in the GUI; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Prefixes found by chars that are not word chars (`#region`, `!`) | The menu works on the word before the cursor; such a snippet is only listed when completion is asked for without a word, and typed chars before it stay | A change to where a snippet's prefix starts, if it is missed |
| Snippets of the language injected at the cursor (CSS in HTML) | A document's snippets go by its own language | A later change |
