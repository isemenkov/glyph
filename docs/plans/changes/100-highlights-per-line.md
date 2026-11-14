# Change 100 Implementation Plan — Highlights kept per line, changed ranges from the parse worker

Change [098](098-profiling-research.md) measured that every typed char
in a highlighted document costs about 2.7 ms on the UI thread: the
highlight query reruns over all visible lines once in the key's frame
(1.3 ms, edited tree) and again when the reparse lands (1.4 ms, new
tree), at 200 lines of Rust. The edited line alone costs 26 µs. The
maintainer approved candidate R3 (b): spans kept per line, only the
edited lines queried at the key, `Tree::changed_ranges` computed on the
parse worker and only those ranges queried when the tree lands.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md#highlighting),
[concurrency.md](../../architecture/concurrency.md), and needs change
[099](099-highlight-precedence.md) landed first: per-line caching is
only exact once a line's colors no longer depend on the queried range.

## Scope recap

In scope:

- A per-document cache of highlight spans per line, line-relative,
  moved with every edit: the lines an edit touched dropped, the lines
  after it renumbered when the line count changed.
- `Editor::highlights(view, lines)` builds its answer from the cache
  and queries only the missing lines, in runs of consecutive lines; its
  signature and the per-view kept answer stay.
- The parse job computes the byte ranges whose syntax changed between
  the edited old tree and the new one and returns them with the tree;
  taking the tree drops only the cached lines those ranges reach. A
  parse without an old tree drops all.
- Bench numbers before and after with `highlight_type_char` of change
  098.

Out of scope: the picker preview's and the git diff's highlights (their
own one-shot queries); the `HEAD` parse; moving the query itself to a
worker (R3 (c), not chosen); R1, R2, R4, R5 (own changes).

## Sources of truth

- Change 098 Status, R3: numbers and the analysis.
- `crates/glyph-editor/src/editor.rs`: `highlights`, `highlight_lines`,
  `Highlighted`, `parse_result`; `document.rs`: `edited`,
  `set_grammar`; `git_log.rs`: `set_log_text` (replaces the rope).
- `crates/glyph-syntax/src/highlight.rs`: `highlights`;
  `parse.rs`: `Tree`.
- `crates/glyph/src/parse.rs`: `ParseJob::run`, `ParseDone`;
  `app.rs`: `parsed`.
- Tree-sitter 0.27 `Tree::changed_ranges`: the ranges where the
  syntactic structure differs between an edited old tree and the new
  one.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the cache lives | In `Document`, next to `syntax`: `LineSpans`, a `BTreeMap<line, Arc<[Span]>>` with spans in bytes from the line start | Views of one document share it (splits); `Document::edited` is the one place every edit (apply, undo, redo, reload, restore, workspace edits) already moves the tree |
| Moving it with an edit | In `Document::edited`: the old lines from the first to the last line a non-retain op touches are dropped; keys after them shift by the line delta | Line-relative spans of untouched lines stay valid as they are; at a few hundred cached lines the shift costs microseconds |
| Other ways the rope changes | `set_log_text` and `set_grammar` clear the cache; a cached line count that differs from the rope's clears it on read | No path keeps stale spans, even one missed here |
| What gets queried | The missing lines of the asked range, consecutive ones as one query, lines over `HIGHLIGHT_LINE_LIMIT` kept as empty; the answer's spans split at line ends into the cache | Same per-byte result as today's `highlight_lines`, which already runs the query over runs of lines |
| Changed ranges | New `glyph_syntax::changed_bytes(old: &Tree, new: &Tree) -> Vec<Range<usize>>`; `ParseJob::run` calls it when it had an old tree; `ParseDone` and `Editor::parse_result` gain `changed: Option<Vec<Range<usize>>>`, `None` meaning all | 2.9 ms at 100 000 lines walks both trees, so it belongs on the worker. The old tree the job got is the document's tree edited to that version, so the ranges cover every structural change since the last tree taken, also across dropped parses |
| Lines cached between request and answer | Kept unless the changed ranges reach them | They were queried with the same edited tree the worker diffed against |
| Cache size | After each answer, lines outside every live view's last asked range, widened by one screen each side, are dropped | Bounded by the views, not by scrolling; two views far apart in one document keep both their lines |
| Per-view kept answer | Stays as in change 097, rebuilt from the cache when document, version, tree or lines differ | Blink and cursor frames still reuse one `Arc` |
| Version | Patch, untagged, next free at landing | Performance fix; no config, command or default changes |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-syntax/src/parse.rs`, `lib.rs` | `changed_bytes`; export; tests |
| `crates/glyph-editor/src/line_spans.rs` (new) | `LineSpans`: get, insert from a run's spans, map through a `ChangeSet`, drop byte ranges, prune; unit tests |
| `crates/glyph-editor/src/document.rs` | The cache; moved in `edited`, cleared in `set_grammar` |
| `crates/glyph-editor/src/git_log.rs` | Clear on `set_log_text` |
| `crates/glyph-editor/src/editor.rs` | `highlights` from the cache; `parse_result` with `changed`; tests |
| `crates/glyph/src/parse.rs`, `app.rs` | Changed ranges in the job's result, passed on |
| `crates/glyph-bench/benches/typing.rs` | `Session::answer` passes the changed ranges, so `highlight_type_char` measures the new path |
| `docs/architecture/syntax.md`, `concurrency.md` | Highlighting and parse job sections |
| `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/roadmap.md`, this plan | Version, entry, row, status |

## Phases

1. **glyph-syntax**: `changed_bytes` with tests.
2. **`LineSpans`** with unit tests for the edit mapping (insert and
   delete within a line, line breaks inserted and deleted, a delete
   across lines, several edits in one change set) and range drops.
3. **Editor**: cache in the document, `highlights` from it,
   `parse_result` with `changed`; the binary's parse job and the bench
   updated.
4. **Measure** `highlight_type_char` before and after; docs, version,
   changelog; `make ci`.

## Tests

- `glyph-syntax`: `changed_bytes` gives nothing or the edited token for a typed char in
  an identifier, and a range running to the end for an opened `/*`.
- `line_spans`: the mapping cases of phase 2; a property test over
  random edits: after mapping, every kept line's spans equal those of a
  fresh query of that line with the same tree, edited the same way.
- `editor`: after edits (typed chars, new lines, joined lines, a
  multi-line delete, undo, redo) and after `parse_result` with the
  worker's changed ranges, `highlights` equals `highlight_lines` over
  the same tree; a typed char queries only its line (a test-only
  counter of queried lines); two split views far apart keep their
  lines across frames; a grammar change and a replaced log text start
  over.
- `glyph` parse job: a reparse with an old tree returns changed ranges,
  a first parse `None`.

## Definition of done

- `highlight_type_char` (dev container): highlights in the key's frame
  and after the reparse each under 100 µs, against 1 318 and 1 402 µs
  before; numbers in Status and syntax.md.
- All tests above pass; version and changelog entry; `make ci` passes.

## Open risks to watch during implementation

- Text predicates (`#eq?`, `#match?`) read node text that can cross
  line ends: a capture whose predicate depends on text on another,
  edited line would keep a stale result. Tree-sitter's Rust, JSON and
  TOML queries use predicates on single tokens only; check them, and
  if any spans lines, drop the lines its node covers.
- `changed_ranges` misses a change the highlight query sees: the
  editor test against a fresh query catches it; if it shows, widen the
  dropped lines to the parents of the changed ranges.
- A document edited by another path that bypasses `Document::edited`:
  the line-count check clears the cache; the editor tests cover every
  edit command.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Per line `Arc<[Span]>` | `Line { len, spans: Box<[Span]> }` | Nothing shares one line's spans; the kept length lets the answer place each line without a rope lookup per line |
| Edit moved by rebuilding the map | Touched lines removed in place; only the tail after the first edit re-keyed, and only when the line count changed | Rebuilding 200 entries cost up to 200 µs in the key |
| Answer as the cache's spans | Spans of one highlight meeting at a line end joined | The answer equals `highlight_lines` over the same tree exactly |
| Per-view kept answer holds a tree copy | It holds `Tree::id` (new); `Syntax::set_tree` returns the tree it replaced; `Editor::parse_result` returns `Result<Option<Tree>, Tree>` (the replaced tree, or the refused one); the app frees them on a `glyph-drop` thread (`workers::Dropper`, held by `parse::Parses`) | The kept answer was the last copy of the replaced tree, freeing it cost 0.2–0.5 ms inside `highlights` after each reparse; approved by the maintainer |
| `Session::answer` parses on the bench thread | Parses on a thread of its own and frees the given-back trees on another, as the app does | On one thread the allocator adds 150–250 µs to the first query after each edit, which the app never pays (shown in isolation: other allocations first absorb it) |

## Status

Landed 2026-11-14 as 0.5.18 (untagged).

`highlight_type_char` (dev container, 100 000 lines, 200 visible):

| | Before | After |
|---|---|---|
| Key | 25 µs | 28–60 µs |
| Highlights in the key's frame | 1 335 µs | 94–155 µs |
| Highlights after the reparse | 1 415 µs | 88–158 µs |
| Reparse (worker) | 4.8 ms | 8.8–9.5 ms |

The after column spans six runs on a loaded host (load average 7,
other desktop apps busy, 18 % I/O wait); the key, whose code did not
change, moved from 28 to 60 µs with the load. The quietest run met
the definition of done (94 and 88 µs); the others did not. Of the
frame, one line's query takes 20–40 µs and joining 200 lines about
15 µs. The worker's extra time is `changed_bytes` (about 2 ms) and the
parse running on a fresh thread in the bench. The predicate risk is
closed: the Rust, JSON and TOML highlight queries match single
identifier tokens only.

| Deferred | Why | Where it would go |
|---|---|---|
