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
| Files: `workspace.md`, `core.md` | Also `render.md` | Its note on `wheel_wrapped_4k` named the byte loop, now gone |

## Status

Implemented in 0.13.96 (untagged), 2026-12-27. The tests of `glyph-core`
and `glyph-ui`, `make deny`, `cargo vet --locked` and `make lint` pass;
the full check is left to `CI`.

Phase A: a call per line is kept. `LineTable::new` over 108 lines alone,
medians of 1 000 samples in the dev container (a temporary bench, not
kept):

| Lines | Byte loop | Call per line | Iterator over the chunk |
|---|---|---|---|
| Rust code | 5.3 µs | 3.0 µs | 3.2 µs |
| 324 chars of prose | 30.0 µs | 6.4 µs | 6.6 µs |
| Empty | 0.93 µs | 1.19 µs | 1.42 µs |
| `  }` | 1.44 µs | 1.53 µs | 1.76 µs |
| `  }` with `\r\n` | 1.5 µs | 2.4 µs (fastest 1.6) | 2.2 µs (fastest 2.1) |

Very short lines lose up to 0.9 µs per table, under 1 % of a frame.

Phase B: kept. 100 `line_at` in Rust code take 15.4 instead of 18.3 µs,
in prose 40 instead of 57 µs, in empty lines 13.8 instead of 12.6 µs;
`diagnostics_rows` stays the same.

Frames, the fastest of three runs in turn with the old build. The
machine was busy, so medians varied up to twofold between runs; the
fastest times agreed within 4 % except for the first run of the old
build:

| Bench | Before | After |
|---|---|---|
| `wheel_wrapped_4k`, no wrapping | 262 µs | 166 µs (-37 %) |
| `wheel_wrapped_4k`, wrapping | 588 µs | 497 µs |
| `split_4k` 1 / 2 | 170 / 428 µs | 158 / 403 µs |
| `cursors_4k` 1 / 10 000 | 171 / 217 µs | 159 / 204 µs |
| `diagnostics_rows` | 30.3 ms | 30.3 ms |

| Deferred | Why | Where it would go |
|---|---|---|
