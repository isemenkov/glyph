# Change 097 Implementation Plan — Frame hot paths: highlights per view, visible cursors only

Profiling of 2026-11-14 (change [029](029-profiling.md), `make bench`
and a read of the per-frame code) found two costs every frame pays,
including the cursor blink frames, that grow with what the user has
open rather than with what the screen shows:

1. `Editor::highlights` keeps one answer for the whole editor. With two
   or more panes showing highlighted text (splits of one document at
   different lines, or of different documents), each pane's call
   replaces the other's answer, so every frame runs the highlight query
   once per pane: about 1.2 ms each for 200 lines of Rust
   (`syntax` bench, `highlight_visible_lines`), against the 4 ms frame
   target. One pane alone is cached as designed.
2. `EditorPane::render` walks every range of the selection twice (the
   selection spans, then the cursors), with two rope lookups and a
   grapheme step per range, also for ranges far off screen. With
   thousands of cursors (select all matches in a large file) every
   frame costs milliseconds before anything visible is drawn. The
   ranges are sorted (`Selection` normal form), so the visible ones
   are a contiguous slice found by binary search.

Both are local fixes inside the current design; no architecture moves.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md#highlighting),
[ui.md](../../architecture/ui.md), [render.md](../../architecture/render.md#profiling).

## Scope recap

In scope:

- The kept highlight answer becomes one per view; an answer for a view
  that no longer exists is dropped.
- The pane draws selection spans and cursors only for the ranges that
  reach the visible lines; the primary cursor keeps its color.
- A bench target measuring both: a 4K compositor frame of highlighted
  Rust with one and with two side-by-side views, and with 1 and
  10 000 cursors spread over the document.

Out of scope (each in the research plan
[098](098-profiling-research.md)): search hits remapped on every
edit, picker ranking cost, re-running the highlight query on every
edit, long-line shaping, grapheme stepping in huge clusters.

## Sources of truth

- `crates/glyph-editor/src/editor.rs` `Editor::highlights`,
  `Highlighted`; `crates/glyph-ui/src/pane.rs` `render`, `Rows::visible`.
- `crates/glyph-core/src/selection.rs`: normal form, ranges sorted by
  `from`, overlaps merged.
- Bench numbers of 2026-11-14 in the status of change 029 and in
  `syntax.md` (Measurements).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Highlight cache shape | `RefCell<HashMap<ViewId, Highlighted>>`; on insert, entries of views that are gone are dropped | One answer per pane is what the frame needs; pruning at insert keeps no answer of a closed view without touching `close_view` paths |
| Cursor and selection range cut | `partition_point` on `to() < first visible char`, stop at the first `from() > last visible char`; primary index compared with the offset added back | Ranges are sorted; the cut is O(log n) and draws exactly what was drawn before |
| Bench | New target `frames` in `glyph-bench`: `split_4k` (1 and 2 views) and `cursors_4k` (1 and 10 000 cursors), compositor frame only | Neither cost is in `typing` (one view, one cursor, plain text) |
| Version | Patch, 0.5.15, untagged | Fix, no behavior change |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/editor.rs` | Highlight answer per view, unit test |
| `crates/glyph-ui/src/pane.rs` | Visible ranges only; tests |
| `crates/glyph-bench/benches/frames.rs`, `crates/glyph-bench/Cargo.toml` | New bench target |
| `docs/architecture/syntax.md`, `ui.md`, `testing.md` | Kept answer per view; pane draws visible ranges; bench target |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |
| `crates/glyph-render/src/text.rs`, `crates/glyph-render/tests/text.rs`, `docs/architecture/render.md` | Carets kept with the shaped line (deviation) |

## Phase A — Bench first

1. `frames` target; numbers before the fix recorded here.

Before the fix, medians in the dev container: `split_4k` 1 view
246 µs, 2 views 2.16 ms; `cursors_4k` 1 cursor 374 µs, 10 000 cursors
9.74 ms.

## Phase B — Highlights per view

1. Map per view, pruning; test: two views of one document at different
   lines each reuse their own answer (`Arc::ptr_eq`) across frames; a
   closed view's answer is gone after the next insert.

## Phase C — Visible ranges

1. The cut in `render`; tests: off-screen ranges draw no quad, a range
   spanning into the screen from above still draws its visible part,
   the primary cursor's color is kept when ranges before it are cut,
   a cursor on the last line and at the end of the text still draws.
2. Bench after; numbers here.

After the cut alone: 2 views 534 µs; 10 000 cursors 750 µs against
294 µs for one. With the cursors below the screen they cost 253 µs
against 250 µs, so the cut works. What was left came from the ~50
cursors the spread puts on screen: `Rows::row` rebuilt the line's
`Carets` on every call (see Deviations).

After the carets are kept with the shaped line: 1 view 234 µs, 2 views
521 µs; 1 cursor 234 µs, 10 000 spread cursors 353 µs, 10 000 with
only the primary on screen (`cursors_off_screen_4k`) 235 µs.

## Tests

- Unit tests above; existing scene snapshots unchanged (`make ci`).

## Definition of done

- Two-view frame within 10 % of the one-view frame plus one pane's
  layout; 10 000-cursor frame within 10 % of the one-cursor frame.
- Version 0.5.15, `## [0.5.15] - <date> (untagged)` with a Fixed
  entry; `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- A range that starts above the screen and ends below it must still
  draw; the cut is on `to()`, not `from()`.
- Views sharing a document and line range compute twice (one per
  view); cheap, and simpler than a shared key.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| 10 000-cursor frame within 10 % of the one-cursor frame, cursors spread over the document | The 10 % target holds for the new case `cursors_off_screen_4k` (235 µs against 234 µs); the spread case, with about 50 cursors on screen, is 353 µs | A spread puts real cursors on screen, and drawing them is work the cut cannot remove. The maintainer asked for the best option |
| `glyph-render` untouched | `ShapedLine::carets` returns `&Carets` built once per cached line (`OnceCell` in the line cache's entry); `Row` in `pane.rs` borrows them; unit test in `text.rs`; `render.md` updated | Each visible cursor or span rebuilt its line's carets (a `BTreeMap`, a grapheme scan and allocations) on every frame: about 9 µs a cursor. Kept with the line, they are built once per shaped line, and every caller (hit tests, picker, minibuffer) gains too. The layout is made once at shaping, so the kept carets cannot go stale |
| Two-view frame within 10 % of the one-view frame plus one pane's layout | 521 µs against 234 µs for one view | The highlight query (about 1.2 ms a pane) no longer runs on blink frames (unit test with `Arc::ptr_eq`); the rest is the second pane's own shaping lookup, layout and drawing, which was not measured apart |

## Status

Planned 2026-11-14, approved and landed 2026-11-14 as 0.5.15
(untagged). `make ci` passed.

| Deferred | Why | Where it would go |
|---|---|---|
| Search hit remap, picker rank, highlight per edit, long lines, clusters | Need design choices | Research plan [098](098-profiling-research.md) |
