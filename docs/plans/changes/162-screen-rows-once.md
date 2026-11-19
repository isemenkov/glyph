# Change 162 Implementation Plan — A pane's rows built once per frame from one rope walk

The profiling pass of 2026-11-19 (`typing` and `frames` benches on RADV
and lavapipe, `perf record` of `full_4k type_char` and
`wheel_wrapped_4k true` in the `profile` service, bisected over the
commits since change [109](109-kept-line-buffers.md)) found the 4K
typing frame at 4.8–5.1 ms on RADV against its 2.5 ms budget
(`make bench-check` fails) and the CPU part of the frame
(`Compositor::frame`) grown from 154 µs to 1.55 ms. The largest CPU
part is `Screen::new`: 25 % of the typing frame's user cycles and 77 %
of a wrapped wheel scroll's. It is built seven times per pane per
frame (pane `lines`, `render`, `caret`, `follow`, gutter `layout`,
`Panes` twice), and each build asks the rope for every drawn row's line
(`ViewRows::span` → `line_content_len` → `RopeSlice::line`), and with
soft wrap on hashes every visible line's text with SipHash for the
wrap cache key (`WrapCache::breaks`) and slices it again
(`ViewRows::content`). Change [125](125-soft-wrap.md) added this path;
the frame grew by 600 µs there with wrap off, before code blocks.

This change builds each pane's `Screen` once per frame, from the
visible lines' offsets of one pass over the rope's chunks, and looks a
line's wrap breaks up once per frame.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md#profiling),
[ui.md](../../architecture/ui.md), [core.md](../../architecture/core.md).

## Measurements that motivate it

Bisect, `typing` bench `full_4k type_char`, RADV (R7 240, Oland),
medians of one run per commit:

| Commit | Key | Frame | `prepare` | Draw | Sum |
|---|---|---|---|---|---|
| 2bb77cc (change 109) | 21 µs | 154 µs | 456 µs | 330 µs | 962 µs |
| d9da811 (change 125, soft wrap) | 26 µs | 753 µs | 466 µs | 381 µs | 1627 µs |
| 33a8b75 (change 145, gutter) | 26 µs | 913 µs | 500 µs | 636 µs | 2077 µs |
| 156df45 (changes 146/147) | 184 µs | 1372 µs | 730 µs | 2037 µs | 4324 µs |
| 30eb3b2 (change 152, corners) | 182 µs | 1587 µs | 821 µs | 2351 µs | 4943 µs |
| c436699 (HEAD, 0.11.2) | 191 µs | 1565 µs | 815 µs | 2361 µs | 4933 µs |

`frames` bench, dev container, medians:

| Case | After change 097 | 0.11.2 |
|---|---|---|
| `split_4k 1` (one view) | 234 µs | 661 µs |
| `split_4k 2` (two views) | 521 µs | 1.58 ms |
| `wheel_wrapped_4k false` | not measured | 1.29 ms |
| `wheel_wrapped_4k true` | not measured | 4.94 ms |

`perf`, `full_4k type_char`, inclusive share of user cycles:
`Screen::new` 25 %, `line_content_len` 20 %, `RopeSlice::line` 22 %
(self 19 %), gutter `layout` 9 %. `wheel_wrapped_4k true`: `Screen::new`
77 %, `ViewRows::breaks` 35 %, `RopeSlice::new_with_range` 26 % self,
SipHash in `glyph_editor` 4 %.

The draw and key growth (changes 146–152) are changes
[163](163-code-block-edges-across-edits.md) and
[164](164-code-block-fill-research.md).

## Scope recap

In scope:

- `Screen` built once per pane per `Compositor::frame` and handed to
  every component that reads it (pane, gutter, `Panes`, caret, follow).
- Line offsets and lengths of the drawn lines from one pass over the
  rope's chunks (the `LineTable` of change
  [102](102-pane-rope-walks.md)), built before `Screen` and used by
  `ViewRows::span`, `ViewRows::content` and the pane's own text.
- Wrap breaks: each line looked up at most once per frame, its key
  hashed from text already borrowed from the table.
- Benches: `frames` and `typing` numbers before and after.

Out of scope: code block edges on the key path (change 163), GPU fill
(change 164), `glyphon`'s per-glyph `prepare`, any change to what is
drawn.

## Sources of truth

- `crates/glyph-ui/src/pane.rs` (`Screen::new`, `LineTable`),
  `panes.rs`, `gutter.rs`, `compositor.rs`.
- `crates/glyph-editor/src/rows.rs` (`ViewRows::span`, `breaks`,
  `content`, `forward`), `wrap.rs` (`WrapCache::breaks`).
- Bench output and `perf` reports of 2026-11-19 (above).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the once-per-frame `Screen` lives | `Compositor::frame` builds a `Screen` per visible view after layout and keeps them in the frame's state, components read them by `ViewId`; a component asked outside a frame (tests, hit tests) builds one as now | One build per pane per frame, without changing the `Component` trait's callers; hit tests keep working between frames |
| Line lengths | `Screen::new` builds the `LineTable` first; `ViewRows::span` and `content` take a line's start and length from it, the rope only for lines outside it | `RopeSlice::line` per row is the largest single cost; the table already exists and is tested against the rope |
| Wrap breaks per frame | `ViewRows` keeps every line it was asked for during its life (today one entry), so `forward`, `span` and `part_of` share one lookup | Each visible line is measured or hashed once |
| Wrap cache key hash | Keep std `DefaultHasher`, hash once per line per frame | The hash is 4 % after the repeat lookups go; a faster hasher would be a new dependency for little gain. Revisit if it stays visible after this change |
| What a frame draws | Unchanged; PNG goldens and scene tests untouched | Pure speed fix |
| Version | Next patch, untagged | Fix of a per-frame cost, nothing user-visible but speed |

## Files created / modified

- `crates/glyph-ui/src/pane.rs`: `Screen::new` from a `LineTable`;
  components read the frame's `Screen`.
- `crates/glyph-ui/src/compositor.rs`, `panes.rs`, `gutter.rs`: build
  once, read by view.
- `crates/glyph-editor/src/rows.rs`: line lengths from a table, breaks
  kept per line for the `ViewRows`' life.
- `crates/glyph-editor/src/wrap.rs`: only if the key needs the borrowed
  text.
- `docs/architecture/render.md` (profiling numbers), `ui.md` if the
  frame's state is described there, `CHANGELOG.md`, root `Cargo.toml`
  version, `docs/roadmap.md` row.

## Phases

1. Before numbers: `frames` (all cases) in the dev container, `typing`
   `full_4k`, `full_1080p`, `split_4k` on RADV and lavapipe, two runs.
2. Tests first: a `Screen` built from the table equals one built from
   the rope (rows, spans, gaps, ys) for wrapped and unwrapped views,
   with and without code block gaps, across rope chunk boundaries.
3. `ViewRows` takes lengths from the table; breaks kept per line.
4. One `Screen` per pane per frame in `Compositor::frame`.
5. After numbers, docs, `make ci`.

## Tests

- New, `glyph-ui`: `Screen` from the table equals `Screen` from the
  rope, as above (property-style over generated text like
  `line_table_equals_the_ropes_own_lookups`).
- New, `glyph-editor`: `ViewRows::span` / `parts` / `forward` with the
  table equal the rope-backed ones; a line's breaks are measured once
  per `ViewRows` (counting `Measure` calls).
- New: one `Compositor::frame` builds each visible view's `Screen`
  once (a counter in test builds, or the scene equal and a build count
  from a test hook).
- Existing scene tests (`tests/scene.rs`), PNG tests, soft wrap,
  horizontal scroll and code block tests pass unchanged.

## Definition of done

- `frames split_4k 1` back near the change 097 number (under 350 µs);
  `wheel_wrapped_4k true` under 2 ms; `full_4k type_char` frame part on
  RADV under 700 µs; numbers in render.md and here.
- Tests pass, goldens untouched; version (next patch) and changelog
  entry under Fixed; `make ci` passes.

## Open risks to watch during implementation

- The frame's `Screen` must match the state components read: a
  component that changes the view (follow scrolling inside the frame)
  must rebuild it. If follow can move the view mid-frame, build after
  follow, or rebuild that one pane; a test covers a follow that
  scrolls.
- A `LineTable` borrowing chunk text holds the rope borrow for the
  frame; fine while the frame takes `&Editor`.
- Lines longer than one chunk fall back to the rope (as in change 102);
  the long-line bench (`frames long_line_4k`) must not get slower.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Compositor::frame` builds a `Screen` per view and keeps it in the frame's state | `Panes` builds each pane's `Screen` in `lines` (the frame's `shape`) and keeps it with a key (view, document version, top, blocks generation, wrap, text area, line height) for `follows`, `render` and `caret`; a mismatched key builds and keeps a new one. `Screen` no longer borrows the editor (no `RowMap`, no `left`; callers pass the view's map, `Rows` reads `View::left`) | The binary does not call `Compositor::frame`: it runs `shape`, `follows`, `Editor::follow_x` (`&mut`, changes only `View::left`), `render`, so a `Screen` borrowing `&Editor` could not live across the frame. Only `Panes` holds `EditorPane` and `Gutter`. Asked the maintainer; answer: take the best. Builds per pane per frame were nine, not seven |
| `LineTable` stays in `glyph-ui/src/pane.rs` | Moved to `glyph_core::line_table` with its tests; `ViewRows::with_lines` builds one | `ViewRows` in `glyph-editor` needs it and cannot depend on `glyph-ui` |
| Breaks measured once per `ViewRows`, counted by `Measure` calls | Counted by `WrapCache` lookups (a test-only counter) | `WrapCache` already measures a text once, so `Measure` calls do not change; the repeated cost was the lookup and its hash |
| — | `Panes::record` reads the drawn rows' offsets from a `LineTable` too | It asked the rope per row as `Screen::new` did |

## Status

Done in 0.11.3 (untagged). Numbers in
[render.md](../../architecture/render.md#profiling). All definition of
done targets met but one: `full_4k type_char` frame on RADV was 632 µs
and 794 µs in two runs against "under 700 µs" (1577–1595 µs before);
the 794 µs run also had `prepare` 860 µs against 589 µs, so the
machine was busier. Lavapipe 622–634 µs.

| Deferred | Why | Where it would go |
|---|---|---|
| A faster hasher for the wrap cache key | Not measured visible after the repeat lookups went; would be a new dependency | A later change if a profile shows it |
| One `LineTable` shared by `Screen::new`, the pane's `lines` and `render` | Each walks only the visible lines (a few µs); sharing needs a borrow across components | A later change if a profile shows it |
