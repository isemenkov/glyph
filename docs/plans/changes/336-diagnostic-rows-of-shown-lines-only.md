# Change 336 Implementation Plan — Diagnostic rows look only at lines that show them

Change request: the maintainer asked for plans to optimize, from the last
`Profile` run (51587877268, 2026-12-24, `87bad1f`). Its
`diagnostics_rows` bench (20.4 ms) led to `sync_view_diagnostics`; the
case below is the default one and no bench covers it.

By default diagnostics show in rows under the cursor's line alone
(`other-lines` is off). Yet each move to another line, and each edit
outside insert mode, looks up the line of every diagnostic in the
document, only to drop all but the cursor line's.

Measured in the dev container with a temporary bench, not committed:
100 000 lines, no wrapping, default settings, medians of two runs.

| Diagnostics | Cursor down, now | Cursor line only | Delete a char, now | Cursor line only |
|---|---|---|---|---|
| 0 | 34 to 68 µs | 35 to 37 µs | 47 to 53 µs | 47 to 51 µs |
| 100 | 78 to 81 µs | 43 to 44 µs | 103 to 111 µs | 67 to 68 µs |
| 1 000 | 0.46 to 1.10 ms | 44 µs | 0.53 ms | 80 to 94 µs |
| 10 000 | 4.7 to 5.0 ms | 45 to 49 µs | 4.6 ms | 0.21 to 0.27 ms |

With soft wrapping on, every line with a diagnostic is also asked for its
breaks before any is dropped, which costs more; not measured.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md) and change
[303](303-shared-virtual-rows.md).

## Scope recap

- With `other-lines` off, only the cursor's line is looked at.
- A line's breaks are asked for only when one of its diagnostics shows.
- The same rows as now, in every setting.

Out of scope: `other-lines` on (see the deferral); moving diagnostics
through an edit; the text at the end of lines, which already looks at the
shown lines only.

## Sources of truth

- `sync_view_diagnostics` and `by_line` in
  `crates/glyph-editor/src/lsp/inline_diagnostics.rs`.
- The measurements above.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Lines looked at | The cursor's line when `other_lines` is `None`, else all | `by_line` already takes a range and finds its first diagnostic by binary search |
| `cursor_line` off, `other_lines` on | All lines, as now | Every other line can show rows |
| Breaks | After the threshold | A line that shows nothing needs none |
| Benches | A cursor move and a deleted char with 0, 1 000 and 10 000 diagnostics, wrapping off and on, in `virtual_rows` | Nothing measures the default setting today |
| Alternative: shown lines only, for `other-lines` too | Rejected | Rows above the view count for the scroll position, so all must be known |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-editor/src/lsp/inline_diagnostics.rs`.
- `crates/glyph-bench/benches/virtual_rows.rs`.
- `docs/architecture/editing-model.md`, `testing.md` (the bench).
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — The benches, measured on the code as it is

## Phase B — `sync_view_diagnostics`

## Tests

- With `other-lines` off: rows follow the cursor from a line with a
  diagnostic to one without and to another with one; the first line, the
  last line without a line break, and an empty text.
- Several diagnostics on the cursor's line, some under the threshold;
  one in a wrapped line's later part keeps its column.
- `cargo nextest run -p glyph-editor`, `cargo clippy -p glyph-bench
  --all-targets`, `make lint`; the full check is left to `CI`.

## Definition of done

- A cursor move with 10 000 diagnostics costs at most twice one with
  none, in the dev container, wrapping off and on.
- `diagnostics_rows` not slower beyond its noise.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- `by_line` gives the last line every diagnostic left, one at the text's
  end included; the cursor on that line must still show it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-12-24.

| Deferred | Why | Where it would go |
|---|---|---|
| `other-lines` on: 20.4 ms for 10 000 diagnostics, over a 60 Hz frame | Off by default. Needs rows kept while their message, column and width stay, another structure | A change of its own, if wanted |
