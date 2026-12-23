# Change 313 Implementation Plan — The search prompt leaves far matches to a worker

Change request: the maintainer took the recommendations of change
[305](305-research-whole-text-keys.md). Each char typed in a `/` or `?` prompt searches up to 256 MiB on the UI
thread. Reading once (change
[312](312-searches-read-text-once.md)) leaves 36 ms per key at 100 MB,
over two frames.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md#search) and
[editing-model.md](../../architecture/editing-model.md); needs changes
[310](310-empty-matches-skipped.md) and
[312](312-searches-read-text-once.md).

## Scope recap

- A typed char scans 4 MiB on the UI thread; a nearer match shows at once, as now.
- The rest runs on a worker; the view moves when the answer comes. The next char stops it.

Out of scope: `n`, `N` and `ret` without an answer, which still scan on the UI thread; `s`, `S`, `K` and `A-K` prompts.

## Sources of truth

- `preview_search` in `crates/glyph-editor/src/editor/search.rs`, `accept_search`.
- `crates/glyph/src/find.rs` (`Latest`), `app/search.rs` (stop flags of grep).
- `Stopping` in `crates/glyph-bench/benches/search_scans/mod.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Bound on the UI thread | 4 MiB | At most 5.5 ms measured; matches near the cursor stay instant |
| While the worker runs | The view keeps what it shows; it goes back to the start only once the answer is "no match" | Jumping back and forth at each char would flicker |
| Stopping | A flag the search looks at on each rope chunk and at each skipped empty match | Measured: ends within 0.1 ms and costs nothing |
| Late answers | Taken only for the same prompt, text version, start and pattern | An old answer would move the view under the user |
| `ret` | Takes the answer if it is in, else searches on the UI thread as now | Macros and keys typed ahead need the selection in place before the next key. This replaces the proposal in change 305 to wait for the answer; it costs one pass, once |
| `search-labels` | Labels of the visible matches show when the match does | A label must not appear and then move |
| Experiment | No: core, to be confirmed with this plan | Same result, only later for far matches |
| Version bump | Next patch, untagged | Compatible improvement |

## Files created / modified

- `crates/glyph-core/src/search.rs`: searches that can be stopped and say whether they read all.
- `crates/glyph-editor/src/editor/search.rs`, `search.rs`, `request/search.rs`, `editor.rs`.
- `crates/glyph/src/find.rs`, `app/search.rs`.
- `crates/glyph-bench`: `prompt_bounded` becomes `prompt`, the stopping prototype and `tests/search_scans.rs` removed.
- `docs/architecture/core.md`, `editing-model.md`, `concurrency.md`, `code-map.md`, `testing.md`.
- This plan, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`
  (version), `Cargo.lock`.

## Phase A — Core

The stop flag and the three answers: found, none, not read to the end.

## Phase B — Editor

The request, the answer, `ret`, `esc` and labels.

## Phase C — App

The job, one at a time, stopped by the next.

## Tests

- Near match at once and no request; far match by the answer; no match goes back; an answer for an older char, a closed prompt, or an edited text is dropped.
- `ret` before and after the answer selects the same; a macro with `/far<ret>d` deletes the same as today; `esc` puts the view back while a job runs.
- A set flag ends a search of a pattern that matches empty.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph` and `-p glyph-bench`.
- `make lint`; the full check is left to `CI`.

## Definition of done

- No key of `prompt` over 8 ms at 100 MB and 256 MB.
- `Cargo.toml` at the next patch; `CHANGELOG.md` with an entry under an
  `(untagged)` heading; roadmap row and status filled.

## Open risks to watch during implementation

- A far match can show after the user already pressed `ret`: the accepted search has to drop the job.
- Tests that read the selection right after a typed char need the answer delivered.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Three answers: found, none, not read to the end | `Searched { found, sure }`; a match that text past the bound could change is not sure either | `a+` or `a.*c` cut at 4 MiB would show another match than `ret` selects. Patterns of any length across lines (`foo\s+bar`) in texts over 4 MiB so always wait for the worker |
| 4 MiB bound alone | Also at most 5 000 skipped empty matches per key, and no such limit in the worker | 50 000 take 20 to 35 ms. For patterns like `a*b*` the answer can so find a match where `ret` without it says `search stopped`, as it did before |
| One job at a time through `Latest` | Each job starts at once with its own stop flag, the older one stopped after the same input | With `Latest`, one window's prompt could displace another's waiting search |
| A stop looked at on each rope chunk | Only before a chunk not read yet | The engine steps back and forth over chunks it has read and could be left in between |
| Stopping benches removed with the prototype | `stop` and `next_miss_stoppable` kept, on the product's search | They check the 0.1 ms |
| Files listed | Also `route.rs`, `window.rs`, `outcome/search.rs`, `tests/windows.rs`, the bench's `Cargo.toml` | Answers go to the window that asked; two bench dependencies are no longer used |

## Status

Done, 0.13.70 (untagged). The tests of `glyph-core`, `glyph-editor`,
`glyph`, `glyph-ui` and `glyph-bench` pass and `make lint` is clean. The
full check is left to `CI`.

Longest key of each bench, the highest median of five runs, in ms:

| Bench | Longest key |
|---|---|
| `prompt` (1 and 10 MB) | 2.2 |
| `prompt_large`, 100 MB | 2.4 |
| `prompt_large`, 256 MB | 2.2 |
| `prompt_empty` (1 and 100 MB) | 3.0 |

`next_miss` at 100 MB takes 33.0 ms with and without a stop flag; a
search told to stop ends within 0.1 ms.

| Deferred | Why | Where it would go |
|---|---|---|
| `n`, `N` and `ret` on the worker | The next key needs the selection; one pass is 36 ms at 100 MB | A change of its own, if real use shows it |
