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

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
