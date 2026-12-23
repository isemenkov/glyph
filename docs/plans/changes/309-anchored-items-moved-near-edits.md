# Change 309 Implementation Plan — Inlays moved without mapping them all

Change request: the maintainer took the recommendations of change
[304](304-research-key-cost-with-servers.md). `move_anchored` maps two
positions of every inlay through each edit. The server's inlay hints go
through it twice, as hints and as what is drawn of them: 0.45 ms per key
at 10 000 lines (4 571 hints) and about 3 ms at 50 000 (22 798), when
the whole file's hints are held.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) and change
[286](286-lsp-inlay-hints.md).

## Scope recap

- `move_anchored` leaves items before the edit alone, maps those around it and shifts those after it by the change in length.
- Hints, color swatches and code lenses all gain, since all go through it.

Out of scope: holding the hints once instead of twice; diagnostics and symbols, under the threshold of change 304.

## Sources of truth

- `crates/glyph-editor/src/lsp/inlays.rs` (`move_anchored`) and its callers.
- `crates/glyph-bench/benches/server_data/anchored.rs` (`map_near`), checked against the editor.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Method | Map only items from one char before the first edit to one after the last | Change 304: 46 µs instead of 1.4 ms per list at 50 000 lines; relative positions would save little more and change every reader |
| Order | Items must be sorted by position; `HintState::replace` sorts the answer before moving it | It moves the server's answer unsorted now |
| Cursors far apart | Everything between the first and last edit is mapped, as now | Splitting per edit is more code for a rarer case |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-editor/src/lsp/inlays.rs`, `inlay_hints.rs`.
- `crates/glyph-bench/benches/server_data/anchored.rs`, `server_keys.rs`, `tests/server_data.rs`: the prototype removed.
- `docs/architecture/editing-model.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — `move_anchored`

The new method, the answer sorted first, the prototype gone.

## Tests

- Property test: the result equals mapping every item, for both affinities, several edits, and items at the edits' ends and the text's end.
- An unsorted answer that arrives after an edit lands where a sorted one does.
- `cargo nextest run -p glyph-editor -p glyph-bench` and `make lint`;
  the full check is left to `CI`.

## Definition of done

- `server_keys` `key` with hints within 0.25 ms of "nothing" at 50 000 lines.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- Items sharing a position keep the order their source gave them.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| With hints within 0.25 ms of "nothing" at 50 000 lines | 0.13 to 0.17 ms in the middle, 0.33 to 0.39 ms on the first line | Each of the two lists is 1.4 MB that is out of the cache by the next key: shifting one takes about 0.15 ms in the editor, against 46 µs in the prototype's bench, which moved one list over and over |
| The prototype removed | `benches/server_data/` and `tests/server_data.rs` deleted whole, `hints_edit` gone | Nothing else was left in them; the property test in `inlays.rs` checks the method now |

## Status

Done, 0.13.67 (untagged), short of the bench target on the first line.
The tests of `glyph-editor` and `glyph-bench` pass (2223) and
`make lint` is clean. The full check is left to `CI`.

`server_keys` `key` at 50 000 lines (22 798 hints), the key without its
requests, median of 50 (one run before, two after):

| Key | Hints before | Hints after | Nothing after |
|---|---|---|---|
| char, first line | 3.17 ms | 0.45, 0.47 ms | 0.12, 0.11 ms |
| char, middle | 4.22 ms | 0.29, 0.31 ms | 0.14, 0.18 ms |
| `ret`, first line | 3.24 ms | 0.52, 0.51 ms | 0.13, 0.17 ms |
| `ret`, middle | 3.26 ms | 0.34, 0.34 ms | 0.17, 0.18 ms |

| Deferred | Why | Where it would go |
|---|---|---|
| The rest of the shift on the first line, about 0.3 ms | Needs the hints held once instead of twice, or kept in blocks as semantic tokens are | A change of its own, if wanted |
