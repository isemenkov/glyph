# Change 337 Implementation Plan — Line breaks found with memchr

Change request: the maintainer asked for plans to optimize, from the last
`Profile` run (51587877268, 2026-12-24, `87bad1f`). `LineTable::new` is
the second of all functions by self time in `frames` (3.2 %). Every frame
builds one per pane, and it looks for line breaks byte by byte.

Change [306](306-research-unexplained-numbers.md) measured the fix and
deferred it: a scrolled 4K frame (`wheel_wrapped_4k` without wrapping)
took 168 instead of 261 µs in the dev container, with 40 % fewer
instructions. On the profile server that frame takes 152 µs today.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#line-tables).

## Scope recap

- `LineTable::new` and `line_at` find `\n` and `\r` with `memchr`.
- The same lines, offsets and borrowed texts as now.

Out of scope: counting a line's chars; how often a frame builds a table;
`ropey`'s own line lookups.

## Sources of truth

- `crates/glyph-core/src/line_table.rs` (`Walk::run`, `line_at`).
- Change 306, "U1".

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Search | `memchr2` in `Walk::run`; `memrchr2` and `memchr2` in `line_at` | Vector code instead of a byte loop; measured in change 306 |
| Per line or over the chunk | One `memchr2_iter` over the chunk if it measures faster than a call per line, else a call per line | Code lines are short, so the cost of a call counts |
| Dependency | `memchr` 2.8.3 as a workspace dependency of `glyph-core` | In the tree already through `regex-cursor` and others at this version: no new package, no duplicate. Std has no search for two bytes; own vector code would need `unsafe` |
| `cargo vet` | The exemption for `memchr` in `supply-chain/config.toml` covers it | The version does not change |
| Experiment | No: no visible behaviour changes | — |
| Version bump | Next patch, untagged | Performance, no behaviour change |

## Files created / modified

- `Cargo.toml` (dependency, version), `crates/glyph-core/Cargo.toml`,
  `Cargo.lock`.
- `crates/glyph-core/src/line_table.rs`.
- `docs/architecture/workspace.md` (why `memchr`), `core.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — `Walk::run`

Both forms measured, the faster one kept.

## Phase B — `line_at`

Kept only if `diagnostics_rows` does not get slower: most lines are
shorter than 100 bytes, where the byte loop may be as good.

## Tests

- The existing comparisons with the rope's lookups, on every short text
  and on texts of many chunks, stay as they are and pass.
- `cargo nextest run -p glyph-core -p glyph-ui`, `make deny`, `cargo vet
  --locked`, `make lint`; the full check is left to `CI`.

## Definition of done

- `wheel_wrapped_4k` without wrapping at least 25 % faster in the dev
  container, `split_4k` and `cursors_4k` not slower beyond their noise.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with a Changed entry
  under an `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- A `\r` at a chunk's end and the `\n` after it: the walk's handling of
  both must stay.
- Files of very short or empty lines may gain nothing; measure one.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-12-24.

| Deferred | Why | Where it would go |
|---|---|---|
