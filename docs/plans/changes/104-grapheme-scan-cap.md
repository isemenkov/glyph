# Change 104 Implementation Plan — Grapheme steps scan at most 4 KiB

Change [098](098-profiling-research.md) R5 measured a grapheme step
inside a 10 MB cluster at 85 ms forward and 30 ms back (budget 1 ms;
[core.md](../../architecture/core.md#measurements) row 9), and a step
capped at 1 000 chars at 36 / 14 µs. The maintainer approved the cap,
counted inside the scan rather than by slicing (a slice added 0.4 µs
on ordinary text).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#graphemes).

## Scope recap

In scope: `next_boundary_after`, `prev_boundary_before` and the
pre-context fed to `is_boundary_at` stop after scanning `SCAN_CAP`
bytes and take the chunk edge they reached as a boundary. Every
grapheme function goes through them, so motions, deletes, selection
snapping, search widening and cursor placement all inherit the cap.

Out of scope: shaping and drawing of a huge cluster (cosmic-text
segments the text itself); multi-cursor and other costs on the cluster
input (rows 4–8 of the measurements, within budget).

## Sources of truth

- Change 098 Status, R5: numbers, behaviour of a capped cluster.
- `crates/glyph-core/src/grapheme.rs`: the chunk-by-chunk scan, which
  restarts a fresh `GraphemeCursor` at every chunk edge (the
  `unicode-segmentation` 1.13.3 workaround recorded in core.md).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Unit and size | `SCAN_CAP` = 4 096 bytes, checked at chunk edges | The scan already stops at every chunk edge; checking bytes there costs nothing per char. 4 KiB holds at least 1 024 chars of any width, the approved 1 000 and more, and overshoots by at most one `ropey` chunk (about 1 KiB) |
| What a capped step returns | The chunk edge reached, a char boundary | Steps always move forward or back and never split a char |
| Pre-context | Fed back at most `SCAN_CAP` bytes; past that the position counts as a boundary | A long run of regional indicators asks for context back to its start; the same cap bounds it |
| Behaviour on capped clusters | Steps, deletes and selections move in pieces of about 4 KiB; a cursor can sit inside such a cluster; the text draws as before | Only text with clusters over 4 KiB shows this; real clusters are tens to hundreds of chars |
| Version | Patch, untagged, next free at landing | Fix of a broken budget |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-core/src/grapheme.rs` | `SCAN_CAP` in the forward, backward and context scans; tests |
| `docs/architecture/core.md` | Graphemes: the cap and what it does; measurements row 9 |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. Tests first: steps across a cluster of 3× `SCAN_CAP` move forward
   and back in at most four steps each, every result a char boundary;
   regional indicators as well.
2. The cap in the three scans.
3. `large_file -- grapheme_` before and after; docs; `make ci`.

## Tests

- The phase 1 cases, with `small_chunks` (9-byte chunks) and default
  chunks.
- Existing grapheme tests and the property tests over generated text
  unchanged: no real cluster reaches the cap, so every boundary stays
  where it was.
- `glyph-editor`: `l`, `h`, `x` and `d` on a huge-cluster document
  terminate and move.

## Definition of done

- `large_file` `cluster_10m` `grapheme_next` and `grapheme_prev` under
  1 ms; `multi_*` within 10 % of before; numbers in core.md row 9.
- Tests pass; version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- A boundary found by stepping and `is_grapheme_boundary` disagreeing
  at a cap point (stepping says boundary, the test says not): the snap
  functions then step on; tests check `snap_*` on cap points terminate
  and stay put once there.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A capped step returns the chunk edge it reached | It returns a cap point: the first char start at or after a multiple of `SCAN_CAP` bytes with no UAX #29 boundary in the `SCAN_CAP` bytes before it; `is_grapheme_boundary` holds there too | An edge depends on where the scan started, so `is_grapheme_boundary` said no there and `snap_to_grapheme_prev` (cursor clamp, settle) pulled the cursor back: `l` stuck. Asked; the maintainer chose the best option. No standard limit exists to follow (UAX #29 sets none; UAX #15's 30 non-starters is for normalization) |
| Pre-context past `SCAN_CAP` counts as a boundary | Same, measured from the position tested, so a fresh test and a step agree | Consistency with `is_grapheme_boundary` |
| Steps scan about 4 KiB | Up to about 12 KiB: to the next cap point plus its 4 KiB window check | Price of the position-only rule; still 115 / 110 µs on the 10 MB cluster |
| Regional indicators cross 3× `SCAN_CAP` in at most four steps | Pairs for the first 4 KiB, then one indicator per step; every step lands on a boundary | Such a run is many clusters, not one; the cap bounds each step's work, not their count |
| Tests with default chunks | Unit tests run with `small_chunks` only (feature unified in test builds); the `large_file` benches, built with default chunks, assert each measured step lands on a boundary within the cap | No test build without the feature |
| `crates/glyph-bench` untouched | `grapheme_next_capped` / `_prev_capped` and their bench-only helpers removed; the `cluster_10m` input check tests the text (`a` then U+0301 only) instead of stepping | The helpers measured R5's hypothetical cap, now real; a step no longer spans the whole cluster |
| `SCAN_CAP` private | `pub` in `glyph_core::grapheme` | Tests and benches size their inputs from it |

## Status

Done 2026-11-14, 0.5.25 (untagged).

`large_file -- grapheme_`, slower median of two runs, before → after:

| Input | Next | Previous |
|---|---|---|
| `cluster_10m` | 101.5 ms → 115 µs | 31.4 ms → 110 µs |
| `multi_1m` | 240 → 226 ns | 212 → 233 ns |
| `multi_100m` | 317 → 305 ns | 294 → 310 ns |
| `multi_1g` | 428 → 354 ns | 381 → 347 ns |
| `line_1g` | 519 → 334 ns | 382 → 337 ns |

| Deferred | Why | Where it would go |
|---|---|---|
