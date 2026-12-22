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
| `char::to_uppercase` / `to_lowercase` | `Σ` goes through `str::to_lowercase` with up to 32 characters on each side, selected or not | The `char` mapping never gives the final `ς`; the rule needs the word around |
| Each character switched on its own | A grapheme switches one way as a whole, by its first cased character | A combining iota below is lower case under a capital too, so the two would swap |
| A `backtick` key name might be needed | `` ` `` and `` A-` `` parse as they are; the keymap test's reader of code spans now takes double fences | Only the test could not read the cells |
| Tests in `glyph-editor` and `glyph-config` | A new `crates/glyph-editor/tests/change_case.rs`; also the binding counts in `tests/keymap.rs`, the list in `tests/commands.rs` and the count in three `glyph-ui` palette snapshots (253 to 256) | The behaviour goes through keys and undo; every command and binding is counted there |
| Not named | The mode stays, insert mode does nothing, and text already in the case adds no undo step | As `replace_char`, whose code now serves both |

## Status

Done 2026-12-22, 0.13.40 (untagged). `cargo nextest run -p glyph-editor
-p glyph-config -p glyph-ui` passes in the dev container and `make lint`
is clean. Not tried in the GUI; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
