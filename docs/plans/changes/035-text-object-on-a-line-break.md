# Change 035 Implementation Plan — Text object on a lone line break

A fix to change [033](033-syntax-text-objects.md). `m i (` on `(\n)`
selects the `\n` alone: in normal mode that is a one-grapheme block on
the line break of a line with content, which the cursor model forbids
([editing-model.md](../../architecture/editing-model.md#cursor-model)).
The cursor-model property test found it
(`glyph-editor::commands commands_keep_the_cursor_model`, seed saved in
`crates/glyph-editor/tests/commands.proptest-regressions` by change
[034](034-lsp-foundation.md)); it fails on every `make ci` since.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope:

- Root cause: `select_textobject` (plain and syntax objects) and
  `expand_selection` / `shrink_selection` turn a span into a range with
  `commands::snap_out`, which only snaps the ends to grapheme
  boundaries. A span of at most one grapheme over a line break keeps
  that grapheme as the block.
- Search had the same case and solved it with `search::fit`: a range of
  at most one grapheme becomes `cursor::place(text, from, mode)`, the
  mode's cursor at its start (a block on a line break moves back to the
  line's last content grapheme, as everywhere else).
- Move `fit` to `commands.rs` as `pub(crate)`, used by search as now
  and by the text objects and expand / shrink through `object.rs`'s
  `selected` and the plain-object path.

Out of scope: what an empty or break-only inner object should select
beyond the cursor model (today an empty `()` inner gives the block on
`)`, unchanged).

## Sources of truth

- `crates/glyph-editor/src/object.rs` (`select_textobject`,
  `selected`), `crates/glyph-editor/src/search.rs` (`fit`),
  `crates/glyph-editor/src/commands.rs` (`snap_out`),
  `crates/glyph-editor/src/cursor.rs` (`place`).
- The cursor model in editing-model.md and its property test
  (`tests/commands.rs` `check`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix | Reuse search's `fit` after `snap_out` for every text object and expand / shrink | One rule for "a span of one grapheme or less becomes a cursor of the mode" instead of a second copy; it is the rule search already follows |
| Result on `(\n)` | `m i (` in normal mode gives the block on `(` (the line's last content grapheme) | What `cursor::place` does for a position on a line break; select mode the same, as search does |
| Version | Patch, 0.1.30, untagged | Fix |

## Files created / modified

Created: this file.

Modified: `crates/glyph-editor/src/{commands.rs,search.rs,object.rs}`,
`crates/glyph-editor/tests/objects.rs`, `Cargo.toml` (version),
`Cargo.lock`, `CHANGELOG.md`, `docs/architecture/editing-model.md`
(text objects: the one-grapheme rule), `docs/roadmap.md`.

## Phases

1. Move `fit` to `commands.rs`; search calls it there.
2. `object.rs`: `selected` and the plain path end in `fit`.
3. Tests, docs, version, changelog.

## Tests

- `tests/objects.rs`: `m i (` on `(\n)` in normal and select mode;
  `m i (` on `(a\n)` still selecting `a\n` (two graphemes, unchanged);
  existing cases unchanged.
- The saved proptest seed passes; `make ci` passes.

## Definition of done

- `make ci` passes in the dev container.
- `[workspace.package] version` 0.1.30; `## [0.1.30] - 2026-11-05
  (untagged)` in `CHANGELOG.md` with the Fixed entry.
- editing-model.md, roadmap row and this plan's status filled.
- Incremental cache cleared.

## Open risks to watch during implementation

- Another caller of `selected` (expand / shrink) relying on a
  one-grapheme span staying as it is: the existing expand tests show it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | — | None |

## Status

Landed; version 0.1.30 (untagged).

- All phases in. `fit` lives in `commands.rs`; search, `selected`
  (syntax objects, expand, shrink) and the plain objects use it.
- `tests/objects.rs` `an_object_of_one_line_break_becomes_the_cursor`
  covers `(\n)` in normal and select mode and `(a\n)` unchanged; the
  saved proptest seed passes.
- `make ci` passes: 997 tests, 1 skipped (the ignored rust-analyzer
  check), doc tests, `cargo deny`.

| Deferred | To |
|---|---|
| What an empty or break-only inner object selects beyond the cursor model | not planned |
