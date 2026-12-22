# Change 284 Implementation Plan — `:set` for settings while running

`:set <key> <value>` changes a `config.toml` setting for this run
without editing the file; `:set <key>` shows its value. Keys and values
complete in the prompt.

Deferred in changes [022](022-minibuffer-and-commands.md) and
[117](117-config-reload.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[config.md](../../architecture/config.md) and the config reload of
change 117.

## Scope recap

- Keys are the dotted paths of `config.toml` (`tab-width`,
  `soft-wrap`, `panels.bottom-height`), values parsed with the same
  rules and errors as the file.
- The change applies as a reload with one key overridden, so every
  setting a reload can change works; one that needs a restart says so.
- Overrides last until quit; a config reload keeps them on top of the
  file. `:set <key>` with no value prints the current value;
  `:set! <key>` drops the override.
- Completion lists keys with their one-line descriptions, then valid
  values for enums and booleans.

Out of scope: writing `config.toml` from Glyph, per-buffer settings.

## Sources of truth

- `crates/glyph-config/src/config.rs` (keys, parsing),
  `crates/glyph-editor/src/typed.rs`, the reload path of change 117.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Scope | Global, this run | `config.toml` keys are global; per-buffer settings need their own design |
| Persistence | None | Writing the file is a feature of its own (change 117's deferral) |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-config/src/config.rs` (override by path),
  `crates/glyph-editor/src/typed.rs` (`set`, completion),
  `src/editor/` reload with overrides.
- `docs/keymap.md` (typed table), `docs/architecture/config.md`,
  `editing-model.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Overrides

Override by path, reload with overrides, errors.

## Phase B — Command

`:set`, `:set!`, completion.

## Tests

- `:set tab-width 2` changes the tab width; a bad value errors as the
  file would; `:set tab-width` shows `2`; `:set! tab-width` returns to
  the file's value; a reload keeps the override.
- Completion lists keys and boolean values.
- `cargo nextest run -p glyph-config -p glyph-editor` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `:set` works as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Keys only read at start (font, GPU settings) must say a restart is
  needed rather than silently do nothing.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `tab-width` as an existing key | The key added: 1 to 16, 4 by default, read by the text layout, the indent comparisons and the tab size sent to language servers | The key did not exist, tab width was a constant; maintainer: "make the best" |
| `panels.bottom-height` | `panels.bottom-size` | The key's real name |
| Completion lists keys with descriptions, no file for it named | A list over the prompt while a `:set` line is typed: `Editor::choices()`, drawn by `crates/glyph-ui/src/popup.rs` | The prompt had no list, `tab` only cycled names; maintainer: "make the best" |
| Override by path in `config.rs`, applied as a reload | `crates/glyph-config/src/settings.rs` (`settings()`, `Config::value`, `Overrides`); a change applies over the settings in use without reading the files, only `theme` reads its file | A reload would drop `:theme` and what commands toggled, and needs a config dir |
| A key read only at start says a restart is needed | No such key; `log-level` says when `GLYPH_LOG` decides | Font and drawing settings already apply on a reload |
| `src/editor/` for the reload | `crates/glyph/src/config_files.rs`, `crates/glyph/src/app/session.rs` | Where the reload is |

## Status

Planned. Done 2026-12-22, 0.13.42 (untagged). Checked with tests, not
in the GUI; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Writing `config.toml` from Glyph | Out of scope | A change of its own |
| Settings per buffer | Out of scope, needs its own design | A change of its own |
| The list over the prompt for command names and `:theme` | Only `:set` in this change | A change after this one |
