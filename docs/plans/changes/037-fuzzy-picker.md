# Change 037 Implementation Plan — Fuzzy picker

Step S23 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support).
A fuzzy picker drawn over the panes: `space f` lists the files under
the project root (honoring `.gitignore`), `space b` the open
documents; typing narrows the list with fuzzy matching run on a worker,
tagged with a generation so stale answers are dropped; `ret` opens or
shows the chosen entry.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (compositor, components,
`Picker` row of the component table, theme),
[editing-model.md](../../architecture/editing-model.md#prompt) (prompt
line editing, keymap, editor state),
[concurrency.md](../../architecture/concurrency.md) (workers, stale
results, one job at a time), [files.md](../../architecture/files.md)
(opening, absolute paths), [config.md](../../architecture/config.md#colors)
and changes [022](022-minibuffer-and-commands.md) (prompt, request /
answer pattern), [031](031-search-and-replace.md) (`Finder`, generations)
and [032](032-tree-sitter-highlighting.md) (MPL-2.0 decision for
queries).

## Scope recap

In scope:

- **Dependencies** (see Decisions): `nucleo-matcher` 0.3.1 in
  `glyph-editor`, with a `deny.toml` license exception for MPL-2.0 on
  that crate alone; `ignore` 0.4 in the `glyph` binary.
- **`glyph-editor`, new `picker` module** (pure, no threads):
  - `Picker { id, kind, input, items, walking, ranked, selected,
    generation, asked }`. `id` from a per-editor counter, never
    reused, so answers for a closed picker are dropped. `kind` is
    `Files { root }` or `Buffers`.
  - `Item { label: String, target: Target }` with `Target::Path(PathBuf)`
    (absolute) or `Target::Document(DocumentId)`. Items live in
    append-only chunks, `Items(Vec<Arc<[Item]>>)`, so a snapshot for a
    worker is a clone of a few `Arc`s and an index stays valid while
    files stream in.
  - `rank(items, query, kind, cap) -> Ranked`: one `nucleo_matcher`
    `Matcher` (path config for files, default for buffers), the query
    parsed with `Pattern::parse` (smart case, smart normalization, fzf
    atoms `'` `^` `$` `!` as nucleo gives them); every matching item
    scored, the best `RANK_CAP` (1000) kept in order of score, then
    shorter label, then item order; each kept row has its matched char
    indices. `Ranked { rows: Arc<[Row]>, total }`, `Row { item: usize,
    indices: Vec<u32> }`.
  - The input line reuses the prompt's editing (insert, backspace,
    `C-u`, `C-w`, `home` / `end`, `C-a` / `C-e`, `left` / `right`, input
    method text) by moving it out of `Prompt` into a shared `LineInput`
    both use; no history, no completion.
  - An empty query shows the items in order without asking a worker.
- **Commands and keys**:
  - `file_picker` (`space f`): root is the nearest ancestor of the
    working directory holding `.git`, else the working directory;
    queues `Request::ListFiles { picker, root }`. Labels are paths
    relative to the root.
  - `buffer_picker` (`space b`): every open document, the most recently
    shown first (a `shown` counter on `Document`, raised by `show`);
    label is the path relative to the working directory when under it,
    else the absolute path, `[scratch]` without one, ` [+]` when
    modified.
  - While a picker is open every key goes to it (as with the prompt):
    text and line-editing keys edit the query; `down` / `C-n` / `tab`
    and `up` / `C-p` / `S-tab` move the selection, wrapping;
    `pagedown` / `pageup` by the visible rows; `ret` opens the selected
    row and closes the picker; `esc` / `C-c` close it. `ret` with no
    row does nothing.
  - Opening: `Target::Path` goes through `open_path` (shows the
    document if one is open at that path, else `Request::Open`);
    `Target::Document` through `show_document`, a closed document giving
    the message `buffer closed`.
  - Pickers open from normal and select mode only; opening one closes
    an open prompt first (cannot happen from the keymap, kept as a
    rule).
- **Requests and answers**:
  - `Request::ListFiles { picker, root }`; answers
    `Editor::picker_items(picker, labels: Vec<String>, done: bool)`
    (appends a chunk, raises `generation` when the query is not empty)
    and `Editor::picker_error(picker, message)` (message
    `cannot list files: <reason>`, walking stops).
  - `Request::RankPicker { picker, generation, query, kind, items }`,
    queued by `take_requests` once per generation whose ranking is
    behind; answer `Editor::picker_ranked(picker, generation, ranked)`,
    taken when `picker` is the open one and `generation` is newer than
    the shown ranking. Older rankings stay on screen until a newer one
    arrives, so the list never blanks while typing.
  - The selection stays on the same item across a new ranking when
    that item is still in the rows, else goes to the first row.
- **`glyph` binary**:
  - New `walk` module: a blocking job walking `root` with
    `ignore::WalkBuilder` (hidden files skipped, `.gitignore`,
    `.ignore`, git global and exclude files, parents' ignore files,
    no symlink following, sorted by file name, files only), delivering
    labels through the `Spawner` in batches of 4096 or every 50 ms,
    whichever first, then `done`. A stop flag (`Arc<AtomicBool>`) per
    walk, set when the editor's open picker is no longer that walk's
    picker (checked after each input and each batch of results); the
    job checks it between entries. At most `FILE_CAP` (200 000) files,
    then `done` and the message `listed the first 200000 files`.
    Unreadable directories are skipped and logged at `debug`.
  - `RankPicker` runs as a blocking job (`glyph_editor::picker::rank`).
    `find::Finder` becomes a generic `Latest<J>` (one running, the
    newest waiting in place of older ones) used by find-all and
    ranking.
  - Job kinds for the profile counters if change 029 has landed by then.
- **`glyph-ui`**:
  - `Size::Overlay`: the compositor gives such a component the fill
    area (the panes) without taking space from it; the component places
    its box inside and draws nothing when it has nothing to show.
  - `Picker` component: a box centered in the fill area, 90 % of its
    width up to 120 cells and 70 % of its height, on
    `picker-background`; the input row at the top (`> ` and the query
    with a 2 px bar caret, on the right `<matched>/<total>`, `…` after
    it while walking or while the shown ranking is not the newest
    generation), then as many rows as fit, the selected one on the
    `selection` color, matched chars in `picker-match`. A label wider
    than the row is cut from the left with `…` so the file name stays.
    The list scrolls to keep the selected row visible (scroll offset
    in the editor's `Picker`, set from the visible row count the binary
    passes, as `set_view_height` does for views).
  - `caret` returns the picker's caret while it is open;
    `EditorPane::caret` returns `None` then.
- **`glyph-config`**: `[ui]` / `[colors]` keys `picker-background` and
  `picker-match` with Catppuccin Mocha defaults (mantle `#181825`, blue
  `#89b4fa`); default keymap rows `space f`, `space b`.
- `README.md` line naming `nucleo-matcher` as MPL-2.0 with its source
  location; `workspace.md` dependency rows and the exception's reason.
- Tests (below) and docs.

Out of scope:

- Command palette and space menu (S24), splits and opening into one
  (S25: `C-s`, `C-v`).
- A preview of the selected file beside the list.
- Pickers for symbols, diagnostics, global search (`space /`), jump
  list: each comes with the feature it lists.
- Config keys for the walk (hidden files, ignore files, follow links,
  file cap): built in; deferral table.
- A file watcher keeping the list current while the picker is open.
- Mouse in the picker (S31).

## Sources of truth

- `nucleo-matcher` 0.3.1 docs and source (`Matcher`, `Config::DEFAULT`,
  `Config::match_paths`, `pattern::{Pattern, CaseMatching,
  Normalization}`, `Utf32Str`, `Pattern::indices`).
- `ignore` 0.4 docs (`WalkBuilder`, `standard_filters`,
  `sort_by_file_name`, `DirEntry::file_type`).
- Helix `helix-term/src/ui/picker.rs`, `commands.rs` (`file_picker`,
  `buffer_picker`), `helix-loader` (`find_workspace`), for comparison
  only: Helix is MPL-2.0 and Glyph's own files MIT
  (change [018](018-mit-only-license.md)); behaviour is reimplemented,
  test cases are our own.
- Existing code: `glyph_editor::{prompt, editor::{take_requests,
  search_result, open_path, show_document}}`, `glyph::{find, workers}`
  (`Spawner::deliver`), `glyph_ui::{compositor, component, minibuffer}`,
  `glyph_config::{Colors, theme}`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Matcher | `nucleo-matcher` 0.3.1, default features | Best-alignment scoring with boundary, camelCase, path and run bonuses, Unicode case folding and normalization, matched indices; its dependencies (`memchr`, `unicode-segmentation`) are already in the tree. An own matcher would need the same DP scoring, prefilter and Unicode handling (≈500 lines plus tuning) and rank worse at first. Maintainer's choice, 2026-11-05 |
| MPL-2.0 | `[[licenses.exceptions]]` in `deny.toml` allowing MPL-2.0 for `nucleo-matcher` only; the global allowlist unchanged | Using the crate unmodified keeps every file in the repo MIT; MPL-2.0 is file-level copyleft, its duty for a binary is to say where the source is (README line). Change 032 refused MPL files copied into the repo, which this is not |
| Matcher crate | `glyph-editor` (pure) | Ranking is pure data → data; tests run it without workers; the binary only schedules it |
| Threads | `nucleo` (with its own pool) not used; ranking is a `glyph-job` blocking job | One thread model ([concurrency.md](../../architecture/concurrency.md)); research proposal |
| File walk | `ignore` 0.4 serial `WalkBuilder` on a blocking job | `.gitignore` semantics (negation, anchoring, nested files, global excludes) are too subtle to redo; MIT OR Unlicense passes `deny.toml` as MIT; adds `globset`, `bstr`, `crossbeam-deque`, `crossbeam-epoch` (MIT / Apache-2.0); `walkdir`, `same-file`, `regex-automata`, `memchr`, `log` already in the tree. The parallel walker is not used (own threads) |
| Streaming | Batches of 4096 labels or every 50 ms through `Spawner::deliver` | First rows show at once in a large tree; a re-rank per batch, at most one running, bounds the work |
| File cap | 200 000 files | Bounds memory (~40 MB of labels) and rank time (tens of ms per keystroke); message when hit |
| Root | Nearest ancestor of the working directory with `.git`, else the working directory | Helix's workspace rule without `.helix`; same root as the LSP root search's upper bound |
| Paths | `Target::Path` absolute (`root.join(label)`), same form as the command line's `std::path::absolute` | `document_at` compares paths as written, so the same spelling finds an open document |
| Ranked rows | Best 1000 with indices computed on the worker | Draws stay cheap and pure; nobody pages past 1000 matches |
| Ordering of ties | Score, then shorter label, then item order | Deterministic tests; short paths first as in fzf |
| Buffer order | Most recently shown first, selection on the first row | As Helix |
| Overlay layout | `Size::Overlay` gets the fill area, takes no space | Pickers and popups (S32) float over panes; the layout tree (S25) can keep it |
| Colors | Two new keys, `picker-background`, `picker-match`; selected row uses `selection` | Additions only, existing configs keep working |
| Version | 0.1.32, patch, untagged | New backwards-compatible feature before 1.0. If 029 or 030 lands first, this takes the next free patch |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml` | `nucleo-matcher`, `ignore` in `[workspace.dependencies]`; version 0.1.32 |
| `Cargo.lock` | New crates |
| `deny.toml` | `[[licenses.exceptions]]` for `nucleo-matcher` |
| `crates/glyph-editor/Cargo.toml` | `nucleo-matcher` |
| `crates/glyph-editor/src/picker.rs` | New: `Picker`, `Item`, `Target`, `Items`, `Ranked`, `Row`, `rank`, key handling |
| `crates/glyph-editor/src/line.rs` | New: `LineInput` moved out of `prompt.rs` |
| `crates/glyph-editor/src/prompt.rs` | Uses `LineInput` |
| `crates/glyph-editor/src/editor.rs` | Picker field, key routing, `picker`, `picker_items`, `picker_error`, `picker_ranked`, `set_picker_height`, `take_requests` ranking, `shown` counter |
| `crates/glyph-editor/src/document.rs` | `shown` counter |
| `crates/glyph-editor/src/request.rs` | `ListFiles`, `RankPicker` |
| `crates/glyph-editor/src/commands.rs` | `file_picker`, `buffer_picker` |
| `crates/glyph-editor/src/lib.rs` | Exports |
| `crates/glyph-editor/tests/picker.rs` | New |
| `crates/glyph/Cargo.toml` | `ignore` |
| `crates/glyph/src/walk.rs` | New: walk job, stop flag, root search |
| `crates/glyph/src/find.rs` | `Finder` → generic `Latest<J>` |
| `crates/glyph/src/app.rs` | Requests, answers, stop check, picker height |
| `crates/glyph-ui/src/component.rs` | `Size::Overlay` |
| `crates/glyph-ui/src/compositor.rs` | Overlay layout, caret order |
| `crates/glyph-ui/src/picker.rs` | New component |
| `crates/glyph-ui/src/pane.rs` | No caret while a picker is open |
| `crates/glyph-ui/src/theme.rs` | `picker_background`, `picker_match` |
| `crates/glyph-ui/tests/scene.rs`, `snapshots/` | Picker snapshots |
| `crates/glyph-config/src/{config,theme}.rs`, `themes/catppuccin-mocha.toml`, `default_keymap.toml` | Colors and bindings |
| `README.md` | Third-party license line |
| `docs/architecture/{ui,editing-model,concurrency,config,workspace,testing}.md` | Picker, keys, jobs, colors, dependencies, tests |
| `docs/implementation-plan.md` | Nothing (S23 row stays) |
| `docs/roadmap.md`, `CHANGELOG.md` | Row, `0.1.32` section |

## Phase A — Dependencies

`nucleo-matcher` and `ignore` in the workspace, the crate-scoped
exception in `deny.toml`. Check `cargo deny check` and duplicate
versions; read `nucleo-matcher`'s `unsafe` blocks (count and purpose)
and record them in `workspace.md`.

## Phase B — `LineInput`

Move the prompt's input editing into `line.rs` with no behaviour
change; prompt tests pass untouched.

## Phase C — Picker state and ranking

`picker.rs`: items, ranking with `rank`, selection, scrolling, keys,
`buffer_picker` with the `shown` order, `file_picker` queuing
`ListFiles`; `picker_items`, `picker_error`, `picker_ranked`,
`RankPicker` from `take_requests`. Tests answer requests by calling
`rank` directly.

## Phase D — Binary: walk and rank jobs

`walk.rs` (root search, batched walk, cap, stop flag), `Latest<J>`,
wiring in `app.rs`.

## Phase E — UI

`Size::Overlay`, `Picker` component, caret, colors and bindings in
`glyph-config`.

## Phase F — Docs and release

Architecture files, README line, changelog, version, roadmap row.

## Tests

- `glyph-editor` `picker` unit tests: `rank` on a fixed list (exact
  beats fuzzy, word and path-segment starts, smart case, fzf atoms,
  no match, empty items, ties by length then order, `RANK_CAP` with
  `total` above it, indices on multi-byte labels).
- `tests/picker.rs` (keys through the built-in keymap): `space f`
  queuing `ListFiles` with the root; items arriving in batches shown in
  order with an empty query; typing queuing one `RankPicker` per
  generation, an older or another picker's answer dropped, the shown
  rows kept until a newer answer; selection moving and wrapping,
  `pageup` / `pagedown`, staying on its item across rankings; `ret`
  opening a path (`Request::Open`), showing an already open document,
  showing a buffer, `buffer closed`; `esc` / `C-c` closing, a later
  answer dropped; line editing and input method text in the query;
  keymap bindings not running while open; `space b` order after
  switching documents, labels with `[scratch]` and `[+]`;
  `picker_error` message; pickers not opening in insert mode.
- Cursor-model property test: also opens and closes pickers with
  random keys (selections untouched by a cancelled picker).
- `glyph` `walk`: a temp tree with `.gitignore` (ignored file,
  negated pattern, nested `.gitignore`), a hidden file, a symlink to a
  directory not followed, sorted labels, batches through a counting
  `Spawner`, the cap with a small test cap, the stop flag ending the
  walk early, an unreadable directory skipped; root search with and
  without `.git` above. `Latest<J>`: as the `Finder` tests.
- `glyph-ui` snapshots: an open file picker with a query, matched
  chars, the selected row, a long label cut from the left, the count
  and `…`; a buffer picker; a window too small for any row (input row
  only); no picker drawing nothing; overlay leaving the pane's
  viewport unchanged.
- `glyph-config`: the new keys parsed, defaults equal to `glyph-ui`'s
  `Theme::default()` (existing test), the bindings checked against the
  registry (existing test).

## Definition of done

- `space f` and `space b` work on Locus in this repository (checked by
  hand, a few thousand files, typing stays smooth).
- `make ci` passes (disk checked first); incremental cache cleared.
- `deny.toml` exception scoped to `nucleo-matcher`; `workspace.md`
  rows for both crates with why.
- Version `0.1.32` in `Cargo.toml`; `## [0.1.32] - <date> (untagged)`
  in `CHANGELOG.md` with Added: file and buffer pickers, colors.
- `ui.md`, `editing-model.md`, `concurrency.md`, `config.md`,
  `testing.md` updated; plan status and roadmap row filled.

## Open risks to watch during implementation

- `nucleo-matcher` 0.3.1 has had no release since 2024-02; a bug there
  means a patch or a fork. `rank` is the only caller, so swapping
  stays local.
- Re-ranking after every batch of a large walk while the user types:
  if a tree near the cap makes ranks pile up behind each other, rank
  only on query changes and once per 250 ms of new items.
- Path spelling: a document opened as `./a/../b.rs` on the command
  line and `b.rs` in the picker become two documents (`document_at`
  compares as written). Same limit as `:open` today; a fix belongs to
  path normalisation, not here.
- `ignore` reads the git global excludes file through `$HOME` /
  `$XDG_CONFIG_HOME`; tests must not depend on the host's.
- `LineInput` extraction touches prompt behaviour; prompt tests must
  pass with no change.
- 029 and 030 are approved and unfinished with work in the tree; their
  roadmap versions (0.1.25, 0.1.26) are already taken and need fixing
  when they land.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The editor finds the root itself (scope recap: `file_picker` "root is the nearest ancestor of the working directory holding `.git`") | `Editor::set_directories(working, root)`; `main.rs` passes `env::current_dir()` and `walk::project_root` of it; empty until set | `glyph-editor` does no I/O, so it cannot look for `.git` or read the working directory; the plan put the root search in `walk.rs` but did not say how the editor learns it |
| Opening a picker closes an open prompt | Also: opening a prompt closes an open picker; the recovery offer waits for an open picker as for a prompt | Keeps at most one overlay open whatever runs a command (`:` cannot be typed into a picker, but `Editor::run` can open a prompt), and the offer must not open a prompt under a picker |
| Matched char indices from `Pattern::indices` | Labels are given to the matcher as `Utf32Str::Unicode` of their chars (ASCII ones as bytes), not through `Utf32Str::new` | `Utf32Str::new` folds each grapheme to its first char and keeps some non-ASCII labels (`e` + U+0301) as bytes, so its indices are neither chars nor bytes; matching chars gives char indices as planned |
| `pagedown` / `pageup` "by the visible rows" | They stop at the last / first row (only single steps wrap); `backspace` on an empty query does nothing | The plan left the ends open; the prompt's "`backspace` on an empty line cancels" would close a picker by accident |
| The visible row count passed "as `set_view_height` does" | `Component::picker_rows` / `Compositor::picker_rows` give it, the binary passes it to `Editor::set_picker_height` before each frame; the editor remembers it for the next picker | Spells out the mechanism; a picker opened by a key starts with the right page size |
| Walk batches checked "through a counting `Spawner`" | `Walk::run` takes a `deliver` closure; tests collect batches in a `Vec`, the binary passes `Spawner::deliver` | Same check without a `Workers` pool in the test |
| "Files only", no symlink following | Symlinked files are listed (symlinked directories are not followed); paths that are not UTF-8 are skipped and logged at `debug`; a root that cannot be read gives `picker_error` before the walk | A symlinked file opens like any file; a lossy label would give a wrong target path |
| `RankPicker` answered with `Ranked` | `RankDone { ranked: Option<Ranked> }`, `None` after a panic, so the next waiting ranking still starts | Same pattern as `FindDone` |
| Matches/total count drawn | In the status text color; the query is clipped before the count | Readable next to the query; a long query does not run under the count |
| Job kinds for the profile counters "if change 029 has landed" | None | 029 has not landed |

## Status

Implemented 2026-11-05; version 0.1.32 (untagged). Approved by the
maintainer's request to implement it on 2026-11-05.

- All phases in. `make ci` (disk checked first, 15 GiB free): fmt,
  clippy, 1043 tests (1043 passed, 0 skipped), doc tests and
  `cargo deny` pass; its duplicate warnings are the known ones, none
  from `ignore` or `nucleo-matcher`.
- Open: the hand check on Locus of the definition of done (`space f`
  and `space b` in this repository, typing smooth over a few thousand
  files) is not done yet; the roadmap row stays "implemented" until it
  is. Rank time near the 200 000-file cap was not measured.

| Deferred | Why | Where it would go |
|---|---|---|
| Preview of the selected file | Needs a split layout inside the overlay | After S25 |
| Open in a split (`C-s`, `C-v`) | Splits do not exist yet | S25 |
| Config keys for the walk (hidden, ignore files, links, cap) | Defaults first | A follow-up change when asked |
| File watcher refreshing an open picker | No `notify` in the tree | With file watching, if it comes |
| Symbol, diagnostic, global search, jump list pickers | Need their features | S32/S33, S28, a search change |
| More than 1000 ranked rows | Nobody pages that far | Raise `RANK_CAP` if asked |
| Mouse in the picker | No mouse input yet | S31 |
| Job kinds for the profile counters | Change 029 has not landed | Change 029 |
