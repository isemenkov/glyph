# Change 311 Implementation Plan — Line breaks checked without applying the edit

Change request: the maintainer took the recommendations of change
[305](305-research-whole-text-keys.md). Before each edit `keep_breaks` applies it to a copy of the text, only
to see whether a `\r` met a `\n`. That is over half of a key at many
cursors: 28.7 of 43.5 ms at 10 000 cursors in 100 MB.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md).

## Scope recap

- `keep_breaks` finds the joins from the old text and the edit; the edit is applied to a copy only when there is one.
- Typing, pasting and the servers' workspace edits gain, since all call it.

Out of scope: applying the edit itself, which is `ropey`'s cost per cursor.

## Sources of truth

- `keep_breaks` in `crates/glyph-core/src/change.rs`; its callers `editor/input.rs` and `lsp/workspace_edit.rs` stay as they are.
- `crates/glyph-bench/benches/edit_breaks/mod.rs`, checked against it.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where | Inside `keep_breaks` | Both callers gain and none can forget the check |
| Method | The chars next to each edit, read from the old text and the inserted text | Between two edits at least one char is kept, so the neighbours of an edit are always old chars; 0.1 ms instead of 28.7 |
| When a break joins | As now, on a copy | Rare, and an `ending` starting with `\n` has to look back over the new text |
| Experiment | No | No visible change |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-core/src/change.rs`.
- `crates/glyph-bench`: `benches/edit_breaks/`, `tests/edit_breaks.rs` and the `Unapplied` parts removed.
- `docs/architecture/core.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — `keep_breaks`

The new check; the prototype gone.

## Tests

- Property test: the same change set as the version of today, kept in the test module, on random texts of `\r`, `\n` and letters, with edits that insert, delete and replace, for `\n`, `\r\n` and `\r` endings.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph-bench`.
- `make lint`; the full check is left to `CI`.

## Definition of done

- `cursor_part` `Key` at 10 000 cursors at or under 20 ms at 100 MB and 5 ms at 1 MB.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- A wrong length still has to be an error, also when nothing joins.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done, 0.13.68 (untagged). The tests of `glyph-core`, `glyph-editor` and
`glyph-bench` pass (2429) and `make lint` is clean. The full check is
left to `CI`.

`large_file` `cursor_part` at 10 000 cursors, medians in ms, one run
before and one after:

| Input | `Breaks` before | `Breaks` after | `Key` before | `Key` after |
|---|---|---|---|---|
| 1 MB | 5.2 | 0.06 | 8.8 | 3.7 |
| 100 MB | 25.5 | 0.06 | 42.7 | 15.6 |
| 1 GB | 52.8 | 0.08 | 92.0 | 40.9 |

| Deferred | Why | Where it would go |
|---|---|---|
