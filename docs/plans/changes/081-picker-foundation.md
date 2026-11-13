# Change 081 Implementation Plan — Picker foundation

Every picker gets the same set of tools, in the core and not per
kind: rows made of styled cells instead of one label, a preview of
the selected row in the right part of the box, a table of actions per
kind with a hint row, marked rows that actions apply to, resuming the
last picker, a query history per kind, and recent files first in the
file picker. Today a picker row is one string, the keys are fixed and
the same for every kind, and the planned pickers (git status 067,
explorer 073, symbols 079, panels 080) would each add their own keys,
columns and preview. The design takes from Telescope, fzf-lua,
snacks.nvim, Helix and VS Code / Zed (survey in the session that wrote
this plan; summary under Sources of truth). A core feature, not an
experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers)
(pickers, ranking, generations, keys, jumps and marks, sessions),
[ui.md](../../architecture/ui.md) (picker overlay, hit testing,
theme), [syntax.md](../../architecture/syntax.md#highlighting)
(`highlights`), [files.md](../../architecture/files.md) (reading and
decoding files, sessions), [concurrency.md](../../architecture/concurrency.md)
(workers, one job at a time, stale answers),
[config.md](../../architecture/config.md#configtoml) and changes
[037](037-fuzzy-picker.md), [038](038-command-palette.md),
[044](044-marks-and-jump-list.md), [045](045-sessions.md),
[049](049-mouse.md), [051](051-lsp-navigation.md) and
[052](052-recent-projects.md).

## Scope recap

In scope:

- **Rows as cells.** `Item { cells: Box<[Cell]>, target }` replaces
  `Item { label, target }`. `Cell { text: Box<str>, style: CellStyle,
  matched: bool }`. The query matches the `matched` cells joined by two
  spaces; the match indices are mapped back to cells for drawing. Each
  kind has a fixed column layout (`PickerKind::columns() -> &'static
  [Column]`, `Column { max: Option<usize>, cut: Cut::Left | Cut::Right,
  fill: bool }`); column widths are the widest cell of the column up to
  `max`, computed in the core when items arrive (not per frame), so a
  100 000-file list costs nothing more to draw. `CellStyle` is
  `Normal`, `Dim` (status text color), `Modified`, `Error`, `Warning`,
  `Info`, `Hint`, `Mark` (`mark` color).
  Rows per kind:
  - Files: path (matched, cut left).
  - Buffers: path (matched, cut left), `[+]` (`Modified`), the error
    and warning counts of its diagnostics as `E2` `W1` (`Error`,
    `Warning`, empty when none).
  - Commands: name (matched, at most 32), keys (`Dim`, at most 24), doc
    (`Dim`, fill) — today's palette rows, now as cells.
  - Jumps and marks: letter (`Mark`, marks only), `<name>:<line>:<col>`
    (matched), line text (`Dim`, matched, fill). Matching on both keeps
    today's behaviour.
  - Projects: root with `~` (matched, cut left).
  - Locations: `<name>:<line>:<col>` (matched), line text (`Dim`,
    matched, fill).
  - Code actions: title (matched), `disabled: <reason>` (`Dim`) when
    disabled; preferred first as today.
- **Preview** in the box, split: the list on the left 45 %, a
  separator column, the preview on the right 55 %.
  - `Item::preview()` from its target: `Preview::Document { id,
    range }` for an open document (buffers, and paths, spots and
    locations whose document is open), `Preview::File { path, range }`
    for a closed one, `Preview::Text(Box<str>)` for commands (the
    whole doc, then `keys: <keys>`), none for projects and code
    actions (deferred).
  - An open document is read from its rope with its own syntax and
    highlights (`highlights` over the lines shown), so unsaved text is
    what the preview shows.
  - A closed file: `Request::Preview { picker, path }` to a worker that
    reads at most `PREVIEW_BYTES` (8 MiB) as `open` does (UTF-8, BOM,
    lossy fallback), says `binary file` when the first 8 KiB hold a
    NUL byte and `file too large to preview` above the cap, picks the
    language from `languages.toml` by path and parses it when the text
    is at most 1 MiB (plain text above). One job at a time; a newer
    selection drops the older job's answer (generation, as rankings).
    The answers are kept in an LRU of 16 entries by path and
    modification time, so walking back up the list shows them at once.
  - Shown: a title row `<path>:<line>` (`Dim`), line numbers in the
    `line-number` colors, the text with syntax colors, the row's line
    on `current-line` and its range on `search-hit`. The row's line is
    placed a third from the top. No wrapping; long lines are cut at the
    right. While a closed file is being read the pane shows the title
    alone.
  - `S-up` / `S-down` scroll it by a line, `S-pageup` / `S-pagedown`
    by its height; a new selection resets the scroll.
  - Key `picker-preview` in `config.toml`, `true` / `false`, default
    `true`. `A-p` toggles it for the rest of the run. Below 80 cells
    of box width the preview is hidden and the list takes the box.
- **Actions.** Each kind has an action table `&'static [Action]`,
  `Action { key, label, id: ActionId, marks: Marks::One | Marks::Many,
  stays_open: bool }`. The keys are fixed picker keys as today (the
  keymap is not used while a picker is open). This change's actions:

  | Kind | `ret` | `C-v` / `C-s` | Others |
  |---|---|---|---|
  | Files | open | open in splits | — |
  | Buffers | show | show in splits | `A-d` close, `A-w` save |
  | Commands | run | — | — |
  | Jumps | go to | go to in a split | `A-d` remove |
  | Marks | go to | go to in a split | `A-d` delete |
  | Projects | open in a new Glyph | — | `A-d` forget |
  | Locations | go to | go to in splits | — |
  | Code actions | apply | — | — |

  `Marks::Many` actions apply to the marked rows when any are marked,
  else to the selected row; `Marks::One` ones to the selected row.
  With several marked files `ret` opens them all, the selected one (or
  the first marked one) in the focused view and the others as tabs;
  `C-v` / `C-s` open each in a new split until there is no room, the
  rest as tabs, saying `no room for 2 more splits; opened as tabs`.
  `A-d` on buffers closes the unmodified marked ones and says
  `2 buffers have unsaved changes` for the others; `A-w` saves them
  (through `write`, the usual errors). An action with `stays_open`
  keeps the picker, rebuilds its items, and keeps the query, the
  selection and the marks by target (gone targets lose theirs).
- **Hint row** at the bottom of the box: the kind's actions as
  `ret open  C-v/C-s split  tab mark  A-d close  A-p preview`, in the
  status text color, cut with `…` when the box is narrow. Key
  `picker-hints` in `config.toml`, `true` / `false`, default `true`.
- **Marks.** **Breaking:** `tab` marks the selected row and moves down,
  `S-tab` marks and moves up (today they move without marking);
  marking a marked row unmarks it. `A-a` marks every row shown, or
  unmarks them all when every one is marked. In a kind without a
  `Marks::Many` action (commands, projects, code actions) `tab` /
  `S-tab` move as before. A marked row has `●` in `picker-match`
  before its first cell; the status row reads `3 marked · 12/1840`.
  Marks are by item, so they stay through query changes.
- **Resume.** `picker_resume` (`space .`, palette, `:picker-resume`)
  opens the last closed picker again with its query, selection,
  scroll, marks and preview scroll. Items come from the kind's builder
  again (files are walked again, the list kept until the first chunk
  arrives; buffers, jumps, marks, projects rebuilt), so the list is
  current; the selection and marks are put back by target. Locations
  keep their items as they were (the server is not asked again); code
  actions are not resumable (`nothing to resume`), since their edits
  refer to the document version they were asked for. Kept for the run,
  not across runs.
- **Query history.** Accepting a row with a non-empty query records the
  query for the kind, newest last, at most `HISTORY_LEN`, no repeats in
  a row. `C-up` / `C-down` step through it as `up` / `down` do in the
  prompt, prefix search on what is typed included. Kept across runs in
  the shared history (`History::picker`), merged as the prompt history
  is.
- **Recent files first.** A frecency list of file paths: a path counts
  once when a document with it becomes the focused view's document
  (open, picker, tabs, jumps), at most once a second per path. Score
  is the count weighted by the age of the last visit (`×4` within an
  hour, `×2` within a day, `×1` within a week, `×0.25` older), as
  zoxide does; when the counts sum over 10 000 they are scaled by 0.9
  and those under 1 dropped. Kept in the shared history (absolute
  paths) at most 2 000 paths; a run adds its own counts to the file's
  on merge, the newer time winning.
  - Empty query in the file picker: paths with a score first, best
    first, then the walk order; the focused document's path last.
  - With a query: the matcher's score plus a frecency bonus of at most
    16 (one matched char's worth in `nucleo`), `round(4 × ln(1 +
    score))` capped, so it decides between close matches and never
    lifts a clearly worse one.
- **Mouse** over the box: a click on a row selects it, a double click
  accepts it (`ret`), the wheel scrolls the list or, over the preview,
  the preview by `scroll-lines`; a click outside the box closes the
  picker. Off with `mouse = false` as the rest.

Out of scope:

- Project grep, live sources, query prefixes (`>` `@` `:` `/`), field
  filters: change [082](082-picker-grep-and-prefixes.md).
- Picker keys in `keymap.toml` (a `[picker]` mode): deferred.
- Follow (the view behind showing the selected row) as a preview
  mode: 079 keeps it for the outline; deferred for other kinds.
- Previews for projects and code actions, diff previews: later changes
  (067 adds the diff preview).
- Sending rows to a list (`C-q`): change 080, as an action.

## Sources of truth

- Telescope (`actions.lua`, `previewers/`): `tab` / `S-tab` toggle and
  move, multi-select default actions, `resume`, `cache_picker`, query
  history on `C-up` / `C-down`, previewer scrolling on separate keys.
- fzf-lua: split preview with a hidden-when-narrow layout, `resume`,
  per-picker actions with a key hint header.
- snacks.nvim picker: items as formatted segments with highlight
  groups, frecency bonus on the matcher score, actions table per
  source, `toggle_preview`.
- Helix `ui/picker.rs`: columns with per-column matching, preview on
  the right hidden under a minimum width, last-picker resume.
- zoxide `db/`: age buckets and aging when the total grows.
- VS Code / Zed quick open: recently opened files first, the current
  file last.
- `nucleo-matcher` 0.3.1 `score.rs`: `SCORE_MATCH = 16`, the unit the
  frecency bonus is capped at.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Feature status | Core, not an experiment | Maintainer's call; every picker uses it and later plans build on it |
| Row shape | Cells with style and a `matched` flag, columns per kind, widths computed in the core | One drawing path for every kind; drops the `match` on `Target` in the UI; keeps matching on the line text where it is today |
| Preview layout | Split of the box, list 45 % / preview 55 %, hidden below 80 cells, `picker-preview` key and `A-p` | Maintainer's call (split with a setting); the list stays readable and the preview shows a useful width |
| Preview of open documents | From the rope, with its syntax | Shows unsaved text; no disk read |
| Preview of closed files | Worker read, 8 MiB cap, parse up to 1 MiB, LRU of 16 | Keeps the UI thread free; a large file still previews as plain text; walking up and down the list is instant |
| `tab` meaning | **Breaking:** marks and moves; moves in kinds without marks | Telescope, fzf and snacks use it so; moving stays on `down` / `C-n` |
| Mark-all key | `A-a` | `C-a` edits the query (home); `A-` keys are free in pickers |
| Action keys | `A-d`, `A-w` | Free in pickers; `d` for delete, `w` for write as in Vim |
| Preview scroll keys | `S-up` / `S-down`, `S-pageup` / `S-pagedown` | `C-u` / `C-d` edit the query; shift reads as "the other pane" |
| History keys | `C-up` / `C-down` | Telescope's keys; `up` / `down` move the selection |
| Resume key | `space .` | `space '` is the marks picker (Helix's resume key); `.` reads as "again" |
| Resume content | Items rebuilt, state put back by target; locations kept; code actions not resumable | A resumed list should be current; code action edits go stale with the document version |
| Frecency weighting | zoxide's buckets, bonus capped at one matched char | Known behaviour; never lets frecency beat a clearly better match |
| Frecency store | Shared history, absolute paths, 2 000 at most | Kept with `restore-session = false` as the other history is; paths are absolute so projects do not collide |
| Version bump | Minor, untagged: the next minor at landing (`0.4.0` if it lands next) | Changes the `tab` key users rely on in pickers |
| Order with planned changes | Implemented before 067, 073, 079 and 080, which then use its cells, actions, preview and marks | Avoids four separate key, column and preview schemes; those plans need amending (see Open risks) |

## Files created / modified

Created:

- `crates/glyph-editor/src/picker/` (the module split): `mod.rs`
  (`Picker`, keys), `item.rs` (`Item`, `Cell`, `CellStyle`, `Column`,
  widths), `rank.rs` (`rank`, haystacks over cells, index mapping,
  frecency bonus), `action.rs` (`Action`, `ActionId`, tables per kind),
  `preview.rs` (`Preview`, the LRU, preview scroll).
- `crates/glyph-editor/src/frecency.rs` (scores, aging, merge).
- `crates/glyph/src/preview.rs` (the worker job: read, detect, parse).
- `crates/glyph-editor/tests/picker_actions.rs`,
  `crates/glyph-editor/tests/picker_preview.rs`.

Modified:

- `crates/glyph-editor/src/picker.rs` (moved into `picker/`),
  `editor.rs` (builders per kind returning cells, actions dispatch,
  marks, resume state, history, frecency counting on focus),
  `request.rs` (`Request::Preview`), `session.rs` (`History::picker`,
  `History::frecency`, merge), `commands.rs` (`picker_resume`),
  `typed.rs` (`:picker-resume`), `mouse.rs` (picker hits), `lib.rs`.
- `crates/glyph-editor/tests/picker.rs` (tab, labels as cells).
- `crates/glyph-config/src/config.rs` (`picker-preview`,
  `picker-hints`), `default_keymap.toml` (`space .`).
- `crates/glyph-ui/src/picker.rs` (cells and columns, marks, status
  row, split layout, preview pane, hint row), `hit.rs` (`Hit::Picker
  { row }`, `Hit::PickerPreview`), snapshots.
- `crates/glyph/src/app.rs` (dispatch of `Request::Preview`, answers),
  `walk.rs` (cells for file items).
- `crates/glyph-bench` (rank over cells, preview read).
- Docs: `docs/architecture/editing-model.md` (pickers), `ui.md`
  (picker component, hit testing), `config.md` (two keys),
  `files.md` (history file shape), `concurrency.md` (preview job),
  `testing.md` (picker tests), `docs/roadmap.md`, `CHANGELOG.md`, root
  `Cargo.toml` version.

## Phase A — Cells and columns

1. Split `picker.rs` into `picker/`; `Item`, `Cell`, `CellStyle`,
   `Column`; builders per kind give cells; `rank` builds the haystack
   from matched cells and maps indices back; widths kept on the
   picker, updated on `append`.
2. UI draws cells by column; command rows and their snapshots stay the
   same pixels (the palette is the check that nothing moved).

## Phase B — Actions, marks, hint row

1. Action tables, `KeyResult::Action(ActionId)`, dispatch in the
   editor; marks, `tab` / `S-tab` / `A-a`; `stays_open` rebuild keeping
   query, selection and marks.
2. The new actions: close and save buffers, remove jump, delete mark,
   forget project; several files opened, as tabs and splits.
3. Marked rows, the status row count and the hint row in the UI.

## Phase C — Preview

1. `Preview` from targets; open documents from the rope; the worker
   job, detection, caps, LRU, generations.
2. The split layout, the preview pane (title, numbers, syntax, line and
   range), scroll keys, `A-p`, `picker-preview`, the narrow fallback.

## Phase D — Resume, history, frecency

1. Resume state on close, `picker_resume`, rebuild and put back.
2. Query history per kind, keys, session field and merge.
3. Frecency counting, scores, aging, merge; the file picker's empty
   order and the capped bonus in `rank`.

## Phase E — Mouse, benches, docs

1. Row click, double click, wheel on list and preview, click outside.
2. Benches; docs; changelog; version.

## Tests

- `glyph-editor` unit: haystack joins and index mapping across cells
  (multi-byte, an unmatched cell between matched ones); column widths
  with `max` and new chunks; action tables (every key unique within a
  kind and not a query-editing key); marks through query changes and
  item rebuilds; frecency buckets, aging, merge (sum of run counts,
  newer time), the bonus never exceeding 16; history prefix search;
  `proptest`: random marks, queries and rebuilds never keep a mark on a
  gone target and the selection stays in range.
- `tests/picker.rs` through the built-in keymap: `tab` marking and
  moving, `S-tab`, `A-a` both ways, `tab` moving in the palette; `ret`
  with three marked files (focused view and tabs), `C-v` with more
  marks than room (message, tabs); `A-d` on buffers (modified kept,
  message), `A-w`; jump removal, mark deletion, project forgotten and
  gone from the next `space o`; `space .` after each kind with query,
  selection and marks back, the file list walked again, locations kept,
  code actions refused; `C-up` / `C-down` with a prefix, kept per kind,
  seeded from the session; frecency order with an empty query, the
  current file last, a close match decided by frecency and a clearly
  better match not overtaken.
- `tests/picker_preview.rs`: open document preview showing unsaved text
  and its range; a closed file requested once per selection, an older
  answer dropped, an LRU hit with no request, binary and too-large
  messages, a file of another language parsed with its grammar;
  preview scroll reset on a new selection; `A-p` and `picker-preview =
  false` asking for nothing.
- `glyph` binary: the preview job on fixed files (BOM, invalid UTF-8,
  NUL, over the caps, an unknown extension as plain text).
- `glyph-ui` snapshots: file rows with marks and the status count;
  buffer rows with `[+]` and diagnostic counts; jump rows; the split
  with a Rust preview; the narrow box without preview; the hint row
  cut at the right; the palette unchanged.
- Cursor-model property test: opens pickers with random keys including
  `tab`, `A-a`, `A-p`, preview scroll and cancels; the selection is the
  one before.

## Definition of done

- Every scope item works; `make ci` passes.
- Docs updated: editing-model (pickers), ui, config, files,
  concurrency, testing; roadmap row with status.
- `CHANGELOG.md`: a `## [x.y.0] - YYYY-MM-DD (untagged)` section:
  **Breaking:** `tab` marks rows in pickers; Added: preview, actions
  and hint row, marks, `picker_resume`, query history, recent files
  first, picker mouse, `picker-preview` and `picker-hints`; the root
  `Cargo.toml` version raised one minor.
- Bench numbers (rank over cells vs. labels on 100 000 files, preview
  read and parse of a 1 MiB Rust file) in Status.
- Incremental cache cleared after the last build.

## Open risks to watch during implementation

- Planned changes 067, 073, 079 and 080 describe their own keys,
  columns or preview. Before they are implemented they need amending to
  use this change: 067's `A-s` / `A-a` become actions (`A-a` is
  mark-all here, so its unstage key moves to `A-u`), 073's preview
  becomes this preview, 079's rows become cells, 080's `C-q` an
  action. Each amendment is the maintainer's call, asked when that
  plan is picked up.
- Rank over cells may cost more than over one label: measure on
  100 000 files; if more than 10 % slower, keep files on a single-cell
  fast path (no join).
- Parsing a 1 MiB file per preview may take tens of ms on the worker;
  if moving through the list feels late, lower the parse cap.
- Diagnostic counts change while the buffer picker is open; this change
  shows the counts at opening. If stale counts confuse, refresh on the
  diagnostics counter (080 adds one).
- `S-up` / `S-down` may be taken by an input method on some setups;
  the maintainer's Locus check decides.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Builders, actions, preview, resume, history and frecency in `editor.rs` | In a new `crates/glyph-editor/src/pickers.rs` (`impl Editor`), the old picker methods moved there | `editor.rs` is over 4 000 lines; the module keeps the picker's editor side in one place |
| `tests/picker_actions.rs`, `tests/picker_preview.rs` as test files | Modules of the one `editor` test binary (change 084); the locations and code action resume test in `tests/navigation.rs` | Change 084 made the integration tests one binary; the LSP helpers live in `navigation.rs` |
| Preview LRU by path and modification time | Cache of the 16 newest paths, emptied when the picker closes | The editor does no I/O and cannot read a modification time; a picker's life bounds how stale a preview gets |
| `Request::Preview { picker, path }` | `Request::Preview { picker, generation, path, grammar }` | The generation drops older answers; the editor picks the grammar from `languages.toml`, which the worker does not have |
| Marks and jumps as `Target::Spot` | `Target::Mark { name, spot }` for marks | `A-d` deletes a mark by its letter |
| "as tabs" | `Place::Tab`: open in no view, a failed open said as for the focused view | Opening as a tab needed a place of its own |
| Room for several splits found split by split | `size / (2 × least)` splits of the focused view's known size, the rest as tabs | Files open asynchronously, so the views' sizes do not change between the splits being asked for |
| `●` before the first cell of a marked row | Two cells before every row of a kind with marks, `● ` on a marked one | The columns stay put when a row is marked |
| `Modified` style (color not named) | Drawn in `warning` | The theme has no modified color; `warning` stands out from the name |
| A run's visit counts added to the file's on merge | The same, each write adding only the counts since the last written (`frecency::unwritten`, kept with the write sequence) | Idle writes repeat the merge; counts must be added once |
| Rank over cells vs. labels measured | One-cell (files) vs. two-cell rows measured; files use the one-cell path that matches the cell's text as the label was | The label path is gone; the one-cell path is the planned fast path |

## Status

Planned 2026-11-07. Landed 2026-11-13 as 0.4.0 (untagged).

Bench numbers (`cargo bench -p glyph-bench --bench picker`, median):
rank of 100 000 file rows (one cell) 12.0 ms for `file`, 15.9 ms for
`mod5fil`; of 100 000 spot rows (two matched cells joined) 76.5 ms and
34.0 ms; decoding and parsing a 1 MiB Rust file for a preview 227 ms.
The parse is the open risk: walking over files near 1 MiB shows each
preview about a quarter second late; the cap stays 1 MiB until the
maintainer's check decides.

| Deferred | Why | Where it would go |
|---|---|---|
| Project grep, live sources, prefixes, field filters | Separate feature on top of this one | Change [082](082-picker-grep-and-prefixes.md) |
| `[picker]` keymap mode | Fixed picker keys as today; configurable keys are a change of their own | Later change |
| Follow preview for other kinds | Split chosen; follow stays with 079's outline | Later change, if wanted |
| Previews of projects and code actions | Project listing and resolved edits need their own sources | Later change |
| Resume across runs | Items and targets are run-local | Later change, if wanted |
| Key list popup | The hint row covers the actions | Later change, if the hint row is not enough |
