# Change 269 Implementation Plan — Change case

`~` switches the case of each selected character, `` ` `` makes the
selections lower case and `` A-` `` upper case, as in Helix and
Kakoune.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands).

## Scope recap

- `switch_case` (`~`), `switch_to_lowercase` (`` ` ``),
  `switch_to_uppercase` (`` A-` ``): every range's text is replaced by
  its case-changed form with Unicode's full mappings (`ß` upper case is
  `SS`), so a range may grow.
- On a cursor, the grapheme under it. Ranges cover the changed text.
  One undo step. Read-only refused. No count.

Out of scope: camel, snake and title case conversions.

## Sources of truth

- Helix `switch_case`, `switch_to_lowercase`, `switch_to_uppercase`.
- Rust `char::to_uppercase` / `to_lowercase` (full mappings).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `~`, `` ` ``, `` A-` `` | Free; Helix's and Kakoune's keys |
| Names | Helix's | Familiar |
| Mapping | Full Unicode mappings, not ASCII only | Correct for every script |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (three commands, registry),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands and keys

The commands with unit tests, registry, keys and docs.

## Tests

- `~` on `aBc` gives `AbC`; `` ` `` and `` A-` `` on mixed text; `ß`
  upper case gives `SS` and the range covers both; Greek final sigma.
- Several selections in one undo step.
- The keymap test parses `` ` `` and `` A-` `` key names.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- The three commands change case as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The key notation may not accept `` ` `` in `keymap.toml` or in
  `keymap.md`'s backticked cells; a name such as `backtick` may be
  needed, recorded as a deviation.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
