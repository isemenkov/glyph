# Change 307 Implementation Plan — Semantic tokens in blocks of lines

Change request: the maintainer took the recommendations of change
[304](304-research-key-cost-with-servers.md). Every edit takes each
line of semantic tokens from the first touched one on out of a
`BTreeMap` and puts it back: 0.75 ms per key at 10 000 lines and about
5 ms at 50 000, on the UI thread, with a setting that is on by default.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md#semantic-tokens) and change
[285](285-semantic-tokens.md).

## Scope recap

- `SemanticState` keeps its lines in blocks, so an edit touches only the
  blocks it reaches, line breaks and pastes included.
- What is drawn, asked and kept stays the same.

Out of scope: `LineSpans` and the scanned colors, which renumber lines the same way
but hold only lines that were on screen.

## Sources of truth

- `crates/glyph-editor/src/lsp/semantic.rs`, `line_spans.rs` (`touched_lines`).
- `crates/glyph-bench/benches/server_data/tokens.rs` (`Candidate::Blocks`), checked against the editor.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Structure | A list of blocks, each with its line count and its rows numbered from its first line | Change 304: 3 to 14 µs for every edit; a shortcut for edits that keep the line count leaves `ret` at 5 ms |
| Block size | Split over 512 lines into parts of 256; empty blocks go | The prototype's sizes; 50 000 lines are about 200 blocks, found by a walk |
| Where | A type of its own, `LineBlocks<T>`, in `line_blocks.rs` | Tested apart from tokens |
| Without the text before | Every token is dropped, as now | — |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-editor/src/line_blocks.rs` (new), `lib.rs`, `lsp/semantic.rs`.
- `crates/glyph-bench/benches/server_data/tokens.rs`, `server_keys.rs`, `tests/server_data.rs`: the token prototypes removed.
- `docs/architecture/syntax.md`, `code-map.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — `LineBlocks`

The type: build, replace lines, a line's row, the rows of a range.

## Phase B — Tokens on it

`set`, `edited`, `spans`, `at` and `holds` use it; the prototypes go.

## Tests

- Property test of `LineBlocks` against a `BTreeMap` renumbered in full, on random replaces, with blocks split and emptied.
- The property tests of `semantic.rs` stay as they are and pass; one more compares tokens after random edits, `\r` and `\r\n` among them, with those moved in full.
- `cargo nextest run -p glyph-editor -p glyph-bench` and `make lint`;
  the full check is left to `CI`.

## Definition of done

- `server_keys` `key` with tokens within 0.05 ms of "nothing" at 50 000 lines, for a char and `ret`, first line and middle.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- Undo of a large paste merges no blocks: many small ones may stay until the server's next answer builds them again.
- Runs of one edit can share a line; they are made one before lines are replaced.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The property tests of `semantic.rs` stay as they are | One loop reads the rows through `LineBlocks::range` | It iterated the `BTreeMap` field |
| — | `server_data/mod.rs` and `lsp.md` changed too | The module line of the removed prototype; a sentence on renumbering |

## Status

Done, 0.13.65 (untagged). The tests of `glyph-editor` and `glyph-bench`
pass (2217) and `make lint` is clean. The full check is left to `CI`.

`server_keys` `key` at 50 000 lines, the key alone, median of 50 (one
run before, two after):

| Key | Tokens before | Tokens after | Nothing after |
|---|---|---|---|
| char, first line | 6.74 ms | 0.15, 0.17 ms | 0.16, 0.18 ms |
| char, middle | 3.10 ms | 0.15, 0.20 ms | 0.14, 0.18 ms |
| `ret`, first line | 5.24 ms | 0.15, 0.15 ms | 0.17, 0.20 ms |
| `ret`, middle | 3.12 ms | 0.18, 0.19 ms | 0.17, 0.18 ms |

| Deferred | Why | Where it would go |
|---|---|---|
