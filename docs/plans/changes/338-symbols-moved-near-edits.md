# Change 338 Implementation Plan — Breadcrumb symbols moved without mapping them all

Change request: the maintainer asked for plans to optimize, from the last
`Profile` run (51587877268, 2026-12-24, `87bad1f`), the first with the
`server_keys` bench. After changes 307 to 309 the symbols are the largest
part of what language server data adds to a key.

Medians on the profile server, a char typed on the first line:

| Held | 1 000 lines | 10 000 lines | 50 000 lines |
|---|---|---|---|
| Nothing | 38 µs | 42 µs | 45 µs |
| Tokens | 41 µs | 44 µs | 50 µs |
| Diagnostics | 38 µs | 41 µs | 45 µs |
| Lenses | 45 µs | 53 µs | 62 µs |
| Hints | 40 µs | 54 µs | 101 µs |
| Symbols | 42 µs | 76 µs | 243 µs |
| All | 51 µs | 102 µs | 316 µs |

`SymbolCache::edited` maps four positions of every symbol through each
edit: 2 972 symbols at 50 000 lines. It does so in the middle of the file
too (255 µs against 67).

The gain is small: 34 µs per key at 10 000 lines, 0.2 ms at 50 000, under
the threshold change [304](304-research-key-cost-with-servers.md) set for
a fix. This is the least urgent of the plans from this run.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#breadcrumbs) and
change [309](309-anchored-items-moved-near-edits.md).

## Scope recap

- Symbols wholly before an edit stay, those wholly after it shift, only
  those the edit reaches are mapped.
- The same ranges, and the same symbols gone, as now.

Out of scope: inlay hints held twice, the next largest part (deferred in
change 309); when symbols are asked for.

## Sources of truth

- `SymbolCache::edited` in `crates/glyph-editor/src/breadcrumbs.rs`.
- `touched` in `crates/glyph-editor/src/lsp/inlays.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Method | One pass over the symbols: all four positions before the first edited char leave a symbol as it is, all after the last shift it, the rest are mapped together | A position not at or between the edits' ends moves the same way whatever its side |
| No binary search | Every symbol is looked at | A server need not send symbols in order, and a class ends after its methods; a pass of comparisons is cheap |
| `touched` | Shared with `inlays.rs`, moved next to `ChangeSet` in `glyph-core` | Both ask a change set the same question |
| Cursors far apart | Everything between the first and last edit is mapped, as in change 309 | Rare |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `crates/glyph-editor/src/breadcrumbs.rs`, `lsp/inlays.rs`.
- `crates/glyph-core/src/change.rs`.
- `docs/architecture/editing-model.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — `touched` in `glyph-core`

## Phase B — `SymbolCache::edited`

## Tests

- Property test: ranges, selections and `gone` equal those of mapping
  every symbol, for nested and unordered symbols, several edits, and
  edits at a range's ends.
- `cargo nextest run -p glyph-core -p glyph-editor`, `make lint`; the
  full check is left to `CI`.

## Definition of done

- `server_keys` `key` with symbols at 50 000 lines at most twice
  "nothing", for a char and `ret`, first line and middle.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- An empty range at an edit must be mapped, not shifted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `touched` a function next to `ChangeSet` | A public method, `ChangeSet::touched` | Reads the ops it owns; the callers in `glyph-editor` need no import |

## Status

Done 2026-12-27, 0.13.104 (untagged). The tests of `glyph-core` and
`glyph-editor` pass (3043) and `make lint` is clean. The full check is
left to `CI`.

`server_keys` `key` at 50 000 lines, the key without its requests, on
the maintainer's machine: one run before, two after. The machine was
under load in the runs after and "nothing" is slower there too, so
compare symbols with "nothing" of the same run:

| Key | Symbols before | Nothing before | Symbols after | Nothing after |
|---|---|---|---|---|
| char, first line | 831 µs | 154 µs | 210, 209 µs | 156, 166 µs |
| char, middle | 616 µs | 142 µs | 233, 241 µs | 188, 191 µs |
| `ret`, first line | 537 µs | 128 µs | 236, 231 µs | 193, 191 µs |
| `ret`, middle | 563 µs | 167 µs | 270, 276 µs | 229, 226 µs |

At 10 000 lines symbols add 5 to 19 µs, before 75 to 208.

| Deferred | Why | Where it would go |
|---|---|---|
| Hints held once instead of twice | Another structure, 56 µs per key at 50 000 lines | A change of its own, if wanted |
