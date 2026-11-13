# Change 089 Implementation Plan — Preview: plain text first, stale parses stopped

Change [087](087-preview-parse-cap-research.md) measured the picker
preview of a closed file: the parse is the whole job (275 ms for 1 MiB
of Rust), and with one job at a time (`Latest<PreviewJob>`) a walk past
a big file makes every following row wait behind its parse. Of six
options, only "plain first + cancel" showed a preview within 6 ms of
every stop in every mix while keeping colors on every file up to
1 MiB; the maintainer chose it on 2026-11-13. This change builds it:
the worker sends the decoded text at once, then parses with
`parse_until`, stopping when a newer preview is asked or the picker
closes; the tree comes as a second answer that colors the shown text.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md) (the
preview job, `Latest`), [editing-model.md](../../architecture/editing-model.md#pickers)
(preview cache, generations) and [syntax.md](../../architecture/syntax.md#parsing)
(`parse_until`).

## Scope recap

In scope:

- The preview job answers twice for a file that wants colors: the text
  without syntax as soon as it is decoded, then the tree (or "stopped")
  after a `parse_until` whose stop is "a newer preview generation was
  asked, or the picker closed".
- The editor shows the plain text at once, adds the tree to the cached
  entry when the second answer is for the newest coloring it asked for,
  and asks again for colors of a cached plain file whose parse was
  stopped when the walk comes back to it (the text sent with the
  request, no second read).
- `Latest` frees the slot only on a job's last answer, so the next job
  still waits for the worker (at most the stop latency, about 5 ms).
- A panic after the first answer clears the pending coloring, so the
  file stays plain and is asked again on the next visit.

Out of scope:

- The 1 MiB parse cap, `PREVIEW_BYTES`, the cache size: unchanged
  (087 recommended keeping the cap).
- Several preview parses at once, incremental parses across previews,
  colors for files over the cap.
- Open documents' previews: they keep their own tree.

## Sources of truth

- 087's Status (numbers, recommendation, costs).
- `crates/glyph/src/preview.rs` (`PreviewJob`, `read`, `decode`),
  `crates/glyph/src/app.rs` (`previewed`, `start_preview`,
  `Request::Preview`, `check_walk`), `crates/glyph/src/find.rs`
  (`Latest`), `crates/glyph/src/workers.rs` (`Spawner::deliver`).
- `crates/glyph-editor/src/pickers.rs` (`queue_preview`,
  `preview_result`, `asked`, `take_picker`),
  `crates/glyph-editor/src/picker/preview.rs` (`PreviewFile`, `Cache`),
  `crates/glyph-editor/src/request.rs` (`Request::Preview`).
- `glyph_syntax::parse_until` (change 087).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Option | Plain first + cancel, cap 1 MiB | Chosen by the maintainer from 087's numbers |
| Stop signal | `Arc<AtomicU64>` in `App` holding the newest preview generation asked; 0 when no picker is open (generations start at 1). The job's stop: the value differs from its generation | A newer request or a closed picker both make the parse stale; one load per check costs nothing measurable (087) |
| When the stop is raised | `App` stores the generation when it gets `Request::Preview` / `Request::PreviewColors`, before `Latest::request`; `check_walk`'s spot stores 0 when the picker it was for is gone | A request that waits in `Latest` must still stop the running one; a cache hit asks nothing and lets the running parse finish, so going back to that file finds it colored |
| Who decides a file wants colors | One `pub fn wants_colors(text: &Rope, grammar: Option<Grammar>) -> bool` in `glyph-editor` (grammar known and at most `PREVIEW_PARSE_BYTES`), used by the worker and the editor | The two sides must agree whether a second answer follows |
| Answers | `PreviewDone { picker, generation, path, answer, last }`, `answer` one of `File(PreviewFile)`, `Colors(Option<Syntax>)`; `last` false only on a `File` answer a parse follows | `App` frees `Latest` on `last`; the editor gets each answer as it comes |
| Editor state | `pickers.coloring: Option<(PathBuf, u64)>`, set by `preview_result` when the plain answer wants colors, cleared by `Editor::preview_colors(picker, generation, path, syntax)` (tree put into the cached entry when picker, generation and path match) and by picker close | Same shape as `asked`; a stale or stopped answer changes nothing shown |
| Coming back to a stopped file | `queue_preview` on a cache hit whose entry is plain, wants colors and is not `coloring`: new generation, `Request::PreviewColors { picker, generation, path, grammar, text }` | No second read of the file; the rope clone is cheap |
| Panic after the plain answer | `on_panic` delivers `Colors(None)` with `last`; the editor clears `coloring` when it matches, keeps the plain text | The entry is asked again on the next visit; the message would hide text already shown |
| Version bump | Patch, untagged: `0.4.3` if it lands next | Faster previews, no config, command or key change |

## Files created / modified

Modified:

- `crates/glyph-editor/src/picker/preview.rs`: `wants_colors`; a
  `Cache` method putting a tree into an entry.
- `crates/glyph-editor/src/pickers.rs`: `coloring`, `preview_colors`,
  `queue_preview` asking for colors of a stopped entry, close clearing
  `coloring`; unit tests.
- `crates/glyph-editor/src/request.rs`: `Request::PreviewColors`.
- `crates/glyph-editor/src/lib.rs`: exports.
- `crates/glyph/src/preview.rs`: `PreviewJob` as `Read` / `Colors`,
  run with a `send` and a `stop`, answers as above; unit tests.
- `crates/glyph/src/app.rs`: `Outcome::Previewed` with the new
  `PreviewDone`, the stop `AtomicU64`, `Latest` freed on `last`,
  `Request::PreviewColors`, the stop cleared when the picker closes.
- Docs: `docs/architecture/concurrency.md`,
  `docs/architecture/editing-model.md` (pickers), `docs/architecture/syntax.md`
  (`parse_until` used), `docs/roadmap.md`, `CHANGELOG.md`, root
  `Cargo.toml` version, 087's Status (the maintainer's choice).

## Phase A — Editor side

1. `wants_colors`, `Request::PreviewColors`, `coloring`,
   `preview_colors`, `queue_preview` for a stopped entry, close.
2. Unit tests (below).

## Phase B — Worker and App

1. `PreviewJob` run with `send` and `stop`; plain answer, stop check,
   `parse_until`, colors answer; `Colors` jobs skip the read.
2. `App`: the stop atomic, two answers, `Latest` on `last`, panic path.
3. Unit tests (below).

## Phase C — Docs and check

1. Architecture docs, changelog, version, roadmap, 087's Status.
2. `make ci`; `make bench ARGS="--bench preview_walk"` unchanged
   (benches only).

## Tests

- `glyph-editor` unit:
  - a plain answer for a file that wants colors is shown at once and
    sets `coloring`; `preview_colors` with that generation puts the
    tree in, the drawn body has the syntax;
  - `preview_colors` with an older generation, another path or a
    closed picker changes nothing;
  - `preview_colors(None)` (stopped) leaves the text plain; selecting
    another row and coming back asks `Request::PreviewColors` with the
    text and a new generation; a colored entry asks nothing;
  - a file over `PREVIEW_PARSE_BYTES`, without a grammar, or a message
    never sets `coloring` nor asks for colors;
  - closing the picker clears `coloring`.
- `glyph` unit (`preview.rs`):
  - a Rust file sends `File` (no syntax, not last) then `Colors(Some)`
    (last); a file without a grammar or over the cap sends one `File`,
    last;
  - a stop already raised after the plain answer sends `Colors(None)`,
    last, without parsing to the end (a 1 MiB input returns well under
    its parse time);
  - a `Colors` job parses the given text without reading the path.
- `make ci` passes.

## Definition of done

- Phases A–C done; a preview shows the plain text before the parse and
  colors after it; a newer request stops a running parse.
- `make ci` passes.
- `CHANGELOG.md`: `## [0.4.3] - YYYY-MM-DD (untagged)`, Changed: the
  picker previews a closed file at once and colors it when its parse
  ends; moving on stops the parse. Root `Cargo.toml` version raised one
  patch.
- Roadmap row with status; 087's Status names the choice.
- Incremental cache cleared after the last build.

## Open risks to watch during implementation

- Plain then colored is a visible change on files of 64 KiB and more
  (the parse over 14 ms); if it reads as a flicker on mid-size files, a
  short wait before the plain answer is a follow-up question, not part
  of this change.
- The stopped parse's state takes 3–4 ms to drop (087); the next job
  waits that long. If it matters, dropping the parser after sending the
  answer is a follow-up.
- `generation` must be the same counter the editor bumps for both
  request kinds, or the stop misses a request; tested through `App`'s
  handling where possible, else by the `glyph-editor` tests on the
  generations asked.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `glyph-editor` tests as unit tests in `pickers.rs` | In `crates/glyph-editor/tests/picker_preview.rs` | The preview tests already live there and drive the editor through keys and public answers |
| Panic after the first answer delivers `Colors(None)` | `Colors(None)` when the text was sent, else the `cannot read the file` message as before | A panic before the text answer must still end the "loading" preview; a flag set by the job's `send` tells the two apart |
| The stop raised in `App` as a bare `Arc<AtomicU64>` | `(Option<PickerId>, Arc<AtomicU64>)` | `check_walk` needs the picker of the newest request to know when it is gone |
| `PreviewJob` as `Read` / `Colors` | `PreviewJob { picker, generation, path, work: PreviewWork }`, `PreviewWork::Read(grammar)` / `Colors(grammar, text)` | The fields shared by both kinds stay in one place |

## Status

Planned 2026-11-13. Implemented 2026-11-13, version 0.4.3 (untagged).
The preview job sends the plain text first, then parses with
`parse_until` until a newer preview is asked or the picker closes; a
kept plain file whose parse was stopped is asked again for colors on
coming back. `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| A short wait before showing plain text | Only if plain-then-colored reads as flicker | Follow-up change |
| Parallel or incremental preview parsing | 087: not needed for the waits | Further option |
