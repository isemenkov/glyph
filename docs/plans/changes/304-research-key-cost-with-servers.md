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

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
