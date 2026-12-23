# Change 304 Implementation Plan — Research: a key's cost with language servers on

Change request: the maintainer asked for plans to investigate places to
optimize, from the numbers of the `Profile` run 51114309799 (2026-12-22,
`e90d1fe`) and the code behind them. The `typing` bench types into a
document without a server's data. Since change 285 a real session holds
much more, and `Document::edited` moves all of it on the UI thread at
every edit.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md),
[syntax.md](../../architecture/syntax.md#semantic-tokens),
[render.md](../../architecture/render.md#profiling). Same shape as
change [098](098-profiling-research.md): numbers and one recommendation
per item; every fix is a change of its own.

## Findings to research

| # | Finding | Evidence | Where |
|---|---|---|---|
| K1 | An edit takes every line of semantic tokens from the first touched line on out of a `BTreeMap` and puts it back, also when no line was added or removed. `semantic-tokens` is on by default | A standalone copy of that loop, 6 tokens per line (dev container, 2026-12-23, two runs): 1 000 lines below the cursor 83 µs, 10 000 lines 0.93 ms, 50 000 lines 5.5 ms per key | `SemanticState::edited` (`lsp/semantic.rs`); `LineSpans::edited` has a shortcut for edits that keep the line count, this has none |
| K2 | Inlays, inlay hints, code lenses, diagnostics and symbols are moved through each edit too | Not measured; read from the code | `Document::edited` and the types it calls |
| K3 | After each event every document is walked to see what to ask, open but unshown ones too | Not measured; read from the code | `queue_semantic_tokens`, `queue_inlay_hints`, `queue_word_index`, `sync_lens_blocks`, `sync_change_blocks` |
| K4 | No bench covers semantic tokens, inlay hints, code lenses, blame, breadcrumbs or the side-by-side diff | Their names occur nowhere in `glyph-bench` | `crates/glyph-bench/benches/` |
| K5 | No timings of a real session | The log at hand holds no `:profile` report | `crates/glyph/src/profile.rs` |

## Scope recap

- A bench of one key with server data, K1 to K3 measured apart.
- The candidates below measured as prototypes in the bench.
- A real session measured by the maintainer.

Out of scope: any change to product code; how long servers take to
answer; the publish of diagnostics (change
[303](303-shared-virtual-rows.md)).

## Sources of truth

- `crates/glyph-editor/src/document.rs` (`edited`), `lsp/semantic.rs`,
  `line_spans.rs`, `lsp/inlays.rs`, `lsp/inlay_hints.rs`,
  `lsp/code_lens.rs`, `lsp/diagnostic.rs`.
- `crates/glyph-bench/benches/typing.rs` (`Session`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Research before fixes | Benches and a recommendation per item, no product change | K1's fix changes a data structure or adds a shortcut; the others may cost nothing worth fixing |
| Bench | New target `server_keys`: one typed char and one `ret`, in the first and the middle line, at 1 000, 10 000 and 50 000 lines | Typing keeps the line count and `ret` changes it: they need different fixes |
| Parts | Each kind of data alone, then all together, against none | Names the part that costs |
| Candidates for K1 | (a) as now; (b) only the touched lines when no line is added or removed; (c) (b) plus line numbers stored relative to blocks of lines, so that `ret` moves blocks | (b) is what `LineSpans` does, and leaves `ret` as it is; (c) covers `ret` too |
| Candidates for K3 | (a) as now; (b) only documents changed since the last event | Measured with 1, 20 and 200 open documents |
| Worth a fix | More than 0.25 ms per key at 10 000 lines, or more than 1 ms at 50 000 | A 4K typing frame has 2.5 ms in all |
| Experiment | No: research | — |
| Version bump | Next patch, untagged | Tooling (a bench) |

## Files created / modified

- `crates/glyph-bench/benches/server_keys.rs`,
  `crates/glyph-bench/Cargo.toml`.
- This plan (numbers, recommendations), `docs/architecture/testing.md`,
  `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml` (version), `Cargo.lock`.

## Phase A — Measure

The bench, K1 to K3, then the parts ranked.

## Phase B — Candidates

Prototypes in the bench file for the parts over the threshold, checked
against the present result on random edits.

## Phase C — Real session

By the maintainer, on a release build: a large Rust file with its
server, five minutes of typing, scrolling and searching, then
`:profile`. The table from the log goes into this plan.

## Tests

- `cargo clippy -p glyph-bench --all-targets`, the new bench run once,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- Numbers and one recommendation for each of K1 to K4, K5 filled or
  marked as not run; the maintainer's choice recorded; fixes listed in
  the deferral table.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- The K1 numbers come from a copy of the loop, not from Glyph; the bench
  may show less or more.
- The state is private to `glyph-editor`: the bench has to deliver
  tokens as a server's answer.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Prototypes in the bench file | In `benches/server_data/`, checked by `tests/server_data.rs` | The check on random edits runs in `CI` with the other tests, as `walk` does |
| Candidates for K1 and K3 | Also for inlay hints and code lenses; none for K3 | Hints and lenses are over the threshold, K3 is under it |
| `code-map.md` updated | Not touched | It leaves `glyph-bench` to `testing.md` |

## Status

Measured 2026-12-23, 0.13.60 (untagged). The maintainer
took the recommendations on 2026-12-23. Open: K5. The new bench ran twice, its test
passes; the full check is left to `CI`.

Dev container (Core i3-6100T), `bench` profile, medians. The document
is `glyph-bench`'s Rust fixtures repeated, parsed and synced. The data is
made up from the text: a token per word (3.5 per line), a type hint per
`let` and a name hint per call argument (4 571 at 10 000 lines, 22 798 at
50 000), a lens and a symbol per function (598 and 2 972), a diagnostic
every 100 lines. Hints are held for the whole text, the worst case:
Glyph asks for them near the screen and keeps those already given.

### One key and the requests after it (`key`)

Two runs, in µs; the threshold is 250 over "nothing" at 10 000 lines,
1 000 at 50 000.

| Held | 10 000, char, first line | 10 000, `ret`, first line | 50 000, char, first line | 50 000, char, middle | 50 000, `ret`, first line |
|---|---|---|---|---|---|
| Nothing | 125 / 121 | 141 / 144 | 145 / 195 | 187 / 182 | 170 / 172 |
| Tokens | 1 038 / 1 064 | 1 054 / 1 075 | 5 973 / 5 918 | 3 220 / 3 187 | 5 789 / 5 333 |
| Lenses | 841 / 847 | 959 / 948 | 3 703 / 3 839 | 3 766 / 3 780 | 3 907 / 3 965 |
| Hints | 572 / 562 | 587 / 603 | 3 167 / 3 538 | 3 395 / 3 191 | 3 216 / 3 182 |
| Symbols | 194 / 192 | 212 / 236 | 589 / 720 | 657 / 579 | 571 / 569 |
| Diagnostics | 123 / 124 | 142 / 138 | 175 / 246 | 205 / 218 | 183 / 191 |
| All | 2 276 / 2 249 | 2 420 / 2 424 | 12 181 / 12 211 | 9 631 / 9 571 | 12 352 / 12 409 |

With everything held a key costs about 2.3 ms at 10 000 lines, nearly
the whole 2.5 ms of a 4K typing frame, and about 12 ms at 50 000.
At 1 000 lines it is 0.3 to 0.4 ms. Tokens, hints and symbols cost in the key itself,
lenses in the requests after it: `sync_lens_blocks` builds the row of
every lens again after each edit, also when none moved.

### K1 — semantic tokens (`tokens_edit`)

The tokens alone, second run:

| Edit | (a) now | (b) touched lines | (c) blocks of lines |
|---|---|---|---|
| Char, first line, 10 000 / 50 000 | 757 µs / 4.8 ms | 3.2 / 3.3 µs | 3.4 / 3.6 µs |
| Char, middle, 10 000 / 50 000 | 395 µs / 2.3 ms | 9.2 / 8.5 µs | 9.6 / 9.7 µs |
| `ret`, first line, 10 000 / 50 000 | 753 µs / 5.1 ms | 755 µs / 5.1 ms | 3.4 / 3.5 µs |
| `ret`, middle, 10 000 / 50 000 | 396 µs / 2.3 ms | 395 µs / 2.6 ms | 13.7 / 9.5 µs |

The finding holds. The first copy's 0.93 ms had 6 tokens per line.

**Recommendation: (c).** (b) leaves `ret`, joins and pasted lines at up
to 5 ms; (c) makes every edit cost the same, for one more structure to
test.

### K2 — hints, lenses, diagnostics, symbols

| Alone, first line | Now, 10 000 / 50 000 | Candidate, 10 000 / 50 000 |
|---|---|---|
| Hints, char, one list (`hints_edit`) | 188 µs / 1.4 ms | 8.3 / 46 µs |
| Lenses and their rows, `ret` (`lenses_edit`) | 640 µs / 3.3 ms | 2.1 / 8.6 µs |

- **Hints: fix.** Map only the items around the edit through the change
  and add the change in length to those after it. The editor moves two
  lists per key, the server's hints and the inlays drawn from them; both
  go through `move_anchored`, so one fix covers both. Cursors far apart
  still map all between them.
- **Lenses: fix.** Build again only the rows on touched lines and
  renumber the blocks after them. The candidate's time leaves out giving
  the blocks to the view, which only a changed line count needs.
- **Symbols: no fix.** 0.07 ms at 10 000 lines and 0.4 to 0.5 ms at
  50 000, under the threshold.
- **Diagnostics: no fix.** Within noise at one per 100 lines.

### K3 — walking every document

| Open documents, 1 000 lines each | 1 | 20 | 200 |
|---|---|---|---|
| Event without an edit (`idle_event`), two runs | 8.6 / 11.7 µs | 12.0 / 11.9 µs | 108 / 61 µs |
| Char typed, requests after it (`key_documents`), two runs | 117 / 116 µs | 123 / 123 µs | 200 / 197 µs |

**Recommendation: no fix.** Walking only changed documents would save at
most 0.1 ms with 200 open, so (b) was not built.

### K4 — what no bench covers

`server_keys` now covers a key with semantic tokens, inlay hints, code
lenses and the breadcrumbs' symbols held. **Recommendation:** a change of
its own adds 4K frames to `frames` with semantic tokens and breadcrumbs
drawn, with blame, and with a side-by-side diff.

### K5 — a real session

Not run: it needs the maintainer (Phase C).

| Deferred | Why | Where it would go |
|---|---|---|
| Semantic tokens in blocks of lines (K1) | Research only | Change [307](307-semantic-tokens-in-blocks.md) |
| Code lens rows built again on touched lines only (K2) | Research only | Change [308](308-code-lens-rows-kept.md) |
| Hints after an edit moved without mapping (K2) | Research only | Change [309](309-anchored-items-moved-near-edits.md) |
| Frame benches for tokens, breadcrumbs, blame and side-by-side diff (K4) | Research only | A tooling change |
| `:profile` of a real session (K5) | Needs the maintainer | This plan's status |
