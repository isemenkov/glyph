# Change 308 Implementation Plan — Code lens rows kept through edits

Change request: the maintainer took the recommendations of change
[304](304-research-key-cost-with-servers.md). After every edit
`sync_view_lenses` builds the row of every lens again and compares it
with the ones shown, also when no lens moved: 0.7 ms per key at 10 000
lines (598 lenses) and 3.6 ms at 50 000 (2 972).

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md), changes
[288](288-code-lens.md) and [303](303-shared-virtual-rows.md).

## Scope recap

- The rows of lenses are built again on the touched lines only; those after them get new line numbers.
- A view is given its rows again only when they changed.

Out of scope: moving the lenses themselves (change [309](309-anchored-items-moved-near-edits.md)); when lenses are asked and resolved.

## Sources of truth

- `crates/glyph-editor/src/lsp/code_lens.rs` (`blocks`, `sync_view_lenses`, `LensKey`), `document.rs` (`edited`).
- `crates/glyph-bench/benches/server_data/lenses.rs` (`Candidate::Touched`), checked against the editor.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the rows live | In `LensState`, built for one tab width | One build for every view of the document; the rows are shared since change 303 |
| When a view takes them | `LensKey` holds a stamp raised when the rows change, in place of the document's version | A typed char away from lenses then costs a view nothing |
| Touched lines | Built again and compared; the stamp stays when they are equal and no line count changed | The indentation of a touched line may have changed |
| Without the text before, or another tab width | All rows built again | Rare |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-editor/src/lsp/code_lens.rs`, `document.rs`.
- `crates/glyph-bench/benches/server_data/lenses.rs`, `server_keys.rs`, `tests/server_data.rs`: the lens prototypes removed.
- `docs/architecture/editing-model.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — Rows in `LensState`

Built on an answer, a resolved title and a new tab width.

## Phase B — Rows through edits

`edited` takes the text before and after; views compare the stamp; the
prototypes go.

## Tests

- Property test: rows after random edits equal rows built in full.
- Two views of one document both follow an edit; a new tab width indents the rows again; the cursor's row holds its place as before.
- `cargo nextest run -p glyph-editor -p glyph-bench` and `make lint`;
  the full check is left to `CI`.

## Definition of done

- `server_keys` `key` with lenses within 0.15 ms of "nothing" at 50 000 lines for a char, within 0.5 ms for `ret`.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- `ret` still gives the view all its blocks, and `RowMap` merges them: the bench says what is left.
- `change_lenses` relies on rows being brought up to date before a change; the order must stay.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
