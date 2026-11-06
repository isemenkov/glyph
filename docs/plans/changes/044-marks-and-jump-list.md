# Change 044 Implementation Plan — Marks and jump list

Step S28 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
a jump list per view and named marks. Moves that go far (file start
and end, a line number, a search hit, a diagnostic, another document)
remember the selection they left; `C-o` goes back through those
places and `C-i` / `tab` forward again, as in Helix. `M <c>` keeps
the focused view's selection under the letter `<c>`, `' <c>` goes
back to it from any view. Places in a document that was closed keep
its path and reopen it. `space j` and `space '` list jumps and marks
in the picker.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(editor state, views, `show`, requests, the character wait, key
dispatch, pickers), [core.md](../../architecture/core.md#transactions)
(`Selection::map`, which the doc already names for marks), change
[021](021-open-and-save.md) (`open_file`, `Request::Open`, hidden
unmodified documents closed by `show`), change
[028](028-motions.md) (`wait_for_char`, the goto motions), change
[031](031-search-and-replace.md) (search, the preview restored on
`esc`), change [037](037-fuzzy-picker.md) (`PickerKind`, `Target`,
`accept_picker`) and change [039](039-splits.md) (views copied on
split, `Place::Split`).

## Scope recap

In scope:

- **Spots.** `Spot { at, selection }`, `at` either `Where::Open(id)`
  (an open document) or, once that document is closed,
  `Where::Closed(path)`. While the document is open the selection maps
  through every change to its text by the rule other views' selections
  follow (`Selection::map`): `apply`, `undo`, `redo`, `reload`,
  `restore`. When a document closes, spots on it keep its path; a
  document without a path takes its spots with it. When a document
  opens at a path (`open_file`, compared as written, as
  `document_at`), spots with that path point at it again. Two spots
  are the same place when they are on the same document and their
  primary ranges' heads are on the same line.
- **Jump list** per view:
  - Entries oldest first and a position in `0..=len`; `len` means
    "at the present place, not in the list".
  - **Push** (before a far move): entries after the position are
    dropped; an older entry that is the same place as the new one is
    removed (Vim), so `n` along one line or `g g` twice leaves one
    entry; the present spot is appended; past `JUMP_LIMIT` = 30 the
    oldest is dropped; the position becomes `len`.
  - **Back** (`jump_backward`, `C-o`, count n): at `len`, the present
    spot is pushed first so forward returns to it. Then the position
    moves n entries back, entries that are the same place as the
    present one not counted, clamped to the first; the view goes to
    that entry. Nothing moves at the first entry, or when every
    earlier entry is the present place.
  - **Forward** (`jump_forward`, `C-i` and `tab`, count n): the same
    rule forward, clamped to the last entry; nothing at the last one
    or at `len`.
  - Going back or forward pushes nothing; only the position moves.
  - Entries whose document closed without a path are removed, the
    position kept on the same entry (or the next one, when it was
    removed).
  - A split (`C-w v`, `C-w s`, a picker split) copies the jump list
    with the selection and top line; closing a view drops its list.
- **What pushes a jump** (the view's spot before the move, only when
  the command succeeds and the view's document or selection changes):
  `goto_file_start` (`g g`), `goto_line` (`G` with a count),
  `goto_last_line` (`g e`), `:goto` / `:g`, `search_next` /
  `search_prev` (`n`, `N`), a search accepted with `ret` (`/`, `?`;
  the spot from before the preview, not its last hit),
  `goto_next_diagnostic` / `goto_prev_diagnostic` (`] d`, `[ d`),
  `goto_mark` (`' <c>`), a row taken from the jump or mark picker, and
  every other document shown in a view through `show` (`:open`, the
  file and buffer pickers, `open_file` into the focused view): the
  spot of the document left, pushed before `show` may close it, so the
  entry turns into a path rather than vanishing. A split that shows a
  document pushes in the new view. Not jumps: word, find, paragraph,
  bracket (`m m`) and vertical motions, `*` (it does not move),
  selection edits, text objects. `save_selection` (no default key:
  Helix's `C-s` is `write` here) pushes on demand.
- **Going to a spot** (`Editor::go_to_spot(spot, place)`):
  - Same open document: the selection, clamped to its length, cut to
    grapheme boundaries (never between `\r` and `\n`) and settled into
    the mode, scrolled into view.
  - Another open document: shown at `place` as `show` / `show_at` do
    (the left one closed by their rule) without pushing, then the
    selection as above.
  - A path: `open_path` as `:open` does. The spot's selection waits as
    the editor's one pending jump (view, path, selection) and lands
    when `open_file` brings that path into that view, clamped and
    settled as above, since the file may have changed on disk. A newer
    jump or open replaces it; the view showing another document by any
    other path, or closing, drops it. A failed open shows the binary's
    error and leaves the view and the entry as they are.
- **Marks.** One editor-wide table, letters `a`–`z` and `A`–`Z`
  (case kept, 52 marks), each a `Spot`:
  - `set_mark` (`M <c>`): the focused view's document and whole
    selection (every range, primary kept) under `<c>`, replacing the
    old one. Normal and select mode; select mode stays.
  - `goto_mark` (`' <c>`): pushes a jump, then goes to the mark's spot
    in the focused view.
  - The wait shows `M` / `'` in the status bar as `f` does; `esc`, a
    `C-` / `A-` key, a key without text and a mode change cancel it.
    From the `:` line both wait for the letter.
  - Errors: `not a mark name: <c>` for any other character, `no mark
    <c>` for an unset one; nothing changes.
  - Marks follow edits, closing and reopening as jump entries do.
- **Pickers** (new `PickerKind::Jumps` and `PickerKind::Marks`, a
  `Target::Spot(Spot)` row):
  - `jump_picker` (`space j`): the focused view's entries newest
    first. `marks_picker` (`space '`): the set marks, `a`–`z` then
    `A`–`Z`.
  - Label: `<name>:<line>:<column>  <line text>` for an open document
    (`<name>` as the buffer picker labels it, the line text trimmed),
    `<path>:<line>:<column>` for a closed one; mark rows start with
    the letter. Line and column of the primary head, one-based.
  - `ret` goes to the row's spot (pushing a jump first, the position
    of the list moved to `len`); `C-v` / `C-s` do it in a new split,
    as for files. Ranking: the picker's default config, as buffers.
- **Keymap** (`[normal]`, inherited by select mode): `C-o` →
  `jump_backward`, `C-i` and `tab` → `jump_forward`, `M` →
  `set_mark`, `'` → `goto_mark`, `space j` → `jump_picker`,
  `space '` → `marks_picker`. All seven keys are free today. Insert
  mode: none.
- **Docs**: `editing-model.md` (a Jumps and marks section, built-in
  commands, keymap table, views keeping a jump list, the two picker
  kinds), `testing.md`, `CHANGELOG.md`.

Out of scope:

- Mark and jump signs in the gutter: S30 (gutter signs), which
  `ui.md` already lists for mark signs.
- Keeping marks and jump lists across restarts: S29 (sessions) will
  save them; `Spot` and `JumpList` stay plain data, and an open spot
  can always be written as its path.
- LSP jumps (go to definition, references): S33 pushes through the
  same `push_jump`. Mouse clicks far away: S31 decides.
- Deleting marks (Vim `:delmarks`), Vim's `` ` `` vs `'` (exact vs
  line), `''` (last jump) and special marks (`.` last change, `^`
  last insert): later if asked; overwriting covers the need for now.
- Spots in a closed document shifted by changes on disk: no tracking
  without the text; the clamp on arrival is the rule.

## Sources of truth

- Helix jump list (`helix-view/src/view.rs` `JumpList`,
  `JUMP_LIST_CAPACITY` = 30; `helix-term/src/commands.rs`
  `jump_forward`, `jump_backward`, `save_selection`, `jumplist_picker`,
  the `push_jump` call sites; `helix-view/src/editor.rs` `switch`
  pushing the left document), MPL-2.0: behaviour only, no code copied,
  so the repository stays MIT.
- Vim `:help jumplist` (an older entry on the same line removed on
  push), `:help mark-motions` (`m`, `'`, file marks that reopen their
  file). Behaviour only.
- [core.md](../../architecture/core.md#transactions): `Selection::map`
  for spots.
- `crates/glyph-editor/src/view.rs` (`View`), `editor.rs` (`show`,
  `show_at`, `open_file`, `open_path`, `remove_document`, `land`,
  `reload`, `restore`, `split_view`, `settle_view`, `buffer_picker`,
  `buffer_label`, `accept_picker`), `picker.rs` (`PickerKind`,
  `Target`), `motion.rs` (goto commands), `search.rs`,
  `diagnostic.rs`, `typed.rs` (`:goto`), `command.rs` (`Context`,
  `wait_for_char`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Jump list model | Helix's: per view, truncate on push, cap 30, back pushes the present at the head | Glyph follows Helix keys and semantics; per view so splits keep their own history |
| Same place | Same document and primary head line; an older same-place entry removed on push, same-place entries skipped by back / forward | Helix compares whole selections, so `n` along a line fills the list and `C-o` right after a jump can land where the cursor already is (a key that does nothing); Vim's line rule avoids both |
| Count past the ends | Clamped to the first / last entry | Helix does nothing; `9 C-o` reaching the oldest is what the count asks for |
| What pushes | Helix's set (goto file start / end / line, `n` `N`, a document switch) plus `:goto`, an accepted `/` `?`, `] d` `[ d`, `' <c>` and picker rows | Every move that can land off screen; `/ ret` and `] d` go as far as `n` |
| Spots of closed documents | Keep the path, reopen on jump | `show` closes the hidden unmodified document (change 021), so without this `C-o` after `space f` would have nowhere to go back to: the common case |
| Reopened file changed on disk | Clamp, cut to grapheme boundaries, settle into the mode | Positions cannot be tracked without the text; a clamp never leaves a bad selection |
| Pending reopen | One pending jump in `Editor`, matched by view and path in `open_file` | `Request::Open` and the binary stay as they are; the binary needs no change |
| Named marks keys | `M <c>` set, `' <c>` go | Vim's `m` is Glyph's match prefix (`m m`, `m s`, …); `M` and `'` are free in Helix and here, and `'` is Vim's go-to-mark key |
| Mark scope | Editor-wide, `a`–`z` and `A`–`Z`, whole selection | Vim's buffer-local lowercase marks would die each time `show` closes a document; one rule is simpler; the whole selection fits multiple cursors as the jump list does |
| Pickers | `space j` (Helix's key) and `space '` in this change | The picker exists and takes a new kind and target; marks without a list are hard to remember; splits from a row come free with `Place` |
| `save_selection` key | None by default; palette, `:` and `keymap.toml` reach it | Helix's `C-s` is `write` here; `M <c>` covers saving a place on purpose |
| `C-i` and `tab` | Both bound to `jump_forward` | Helix binds both; Glyph's key notation tells them apart (no terminal folding) |
| Split | The new view copies the jump list | Splits already copy selection and top line; `C-o` in the copy returns where the original would |
| Names | `jump::Spot`, `jump::Where`, `jump::JumpList`, `jump::Marks` | `picker::Target` and `Place` exist; distinct names keep imports plain |
| Where the code lives | New `glyph-editor::jump` module (pure types and their rules, unit and property tested, plus the commands); `Editor` keeps marks and the pending jump, `View` its list; one helper maps views and spots for `land`, `reload` and `restore` | Testable without a window; no edit path can skip spots |
| Experiment | No: a planned Phase 3 step, on by default | Not a trial feature; nothing existing changes |
| Version | 0.2.4, patch, untagged | New backward-compatible feature before 1.0; the new keys were unbound. If 029 or 030 land first, the next free patch |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.4 |
| `crates/glyph-editor/src/jump.rs` | New: `Where`, `Spot` (map, close, reopen, fit, same place), `JumpList` (push, back, forward, retain, entries), `Marks`, `JUMP_LIMIT`, the seven commands; unit and property tests |
| `crates/glyph-editor/src/lib.rs` | `mod jump`; `Spot`, `Where` public (picker target, S29) |
| `crates/glyph-editor/src/view.rs` | `View::jumps` |
| `crates/glyph-editor/src/editor.rs` | `marks`, `pending_jump`; one helper mapping views and spots through a change (`land`, `reload`, `restore`); `remove_document` closes spots and the pending jump's view check; `open_file` reopens spots and lands the pending jump; `show` pushes unless going to a spot; `push_jump`, `go_to_spot`; `split_view` copies the list; search `ret` pushes the preview's spot; `jump_picker`, `marks_picker`; `accept_picker` for `Target::Spot` |
| `crates/glyph-editor/src/picker.rs` | `PickerKind::Jumps`, `PickerKind::Marks`, `Target::Spot` |
| `crates/glyph-editor/src/command.rs` | `Context::push_jump` |
| `crates/glyph-editor/src/motion.rs`, `search.rs`, `diagnostic.rs`, `typed.rs` | Push before `g g`, `G`, `g e`, `n`, `N`, `] d`, `[ d`, `:goto` |
| `crates/glyph-editor/src/commands.rs` | Register the seven commands |
| `crates/glyph-editor/src/error.rs` | `NotAMarkName(char)`, `NoMark(char)` |
| `crates/glyph-config/src/default_keymap.toml` | `C-o`, `C-i`, `tab`, `M`, `'`, `space j`, `space '` |
| `crates/glyph-editor/tests/jumps.rs` | New: keys → document, text and selections |
| `crates/glyph-editor/tests/picker.rs` | Jump and mark pickers |
| `crates/glyph-editor/tests/commands.rs` | Cursor-model property test runs the commands |
| `crates/glyph-editor/tests/keymap.rs`, `crates/glyph-ui` palette snapshots | New binding and command counts |
| `docs/architecture/editing-model.md`, `docs/architecture/testing.md` | Jumps and marks section, pickers, commands, keymap, views, tests |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Spots and the jump list

`jump` module: `Where`, `Spot::map` (through a `ChangeSet`),
`Spot::close` (to a path or gone), `Spot::reopen`, `Spot::fit` (clamp,
grapheme boundaries), same-place test; `JumpList` push / back /
forward / retain with the position, same-place and clamp rules and
`JUMP_LIMIT`; `Marks`. Unit and property tests only.

## Phase B — Editor wiring

`View::jumps`; `Editor::marks` and `pending_jump`; the shared mapping
helper in `land`, `reload`, `restore`; closing and reopening spots in
`remove_document` and `open_file`; `push_jump` and `go_to_spot` (same
document, other open document, path with the pending jump, at a
`Place`); `show` pushing; split copying.

## Phase C — Jump commands and push sites

`jump_backward`, `jump_forward`, `save_selection`; pushes in the goto,
search, diagnostic and `:goto` commands and on search `ret`; keymap
entries; `tests/jumps.rs` for the list.

## Phase D — Marks

`set_mark`, `goto_mark` with `wait_for_char`, the two errors, keymap
entries; `tests/jumps.rs` mark cases.

## Phase E — Pickers

`PickerKind::Jumps` / `Marks`, `Target::Spot`, labels, `jump_picker`
and `marks_picker`, accept in place and in a split; keymap entries;
`tests/picker.rs` cases; property test entry for all seven commands.

## Phase F — Docs and release

Architecture files, changelog, version, roadmap row, plan status.

## Tests

- `jump` unit tests: push dropping the entries after the position, an
  older same-place entry removed (same line other column, other
  secondary ranges), another line or document kept, the cap dropping
  the oldest; back at the head pushing the present, back skipping
  same-place entries, back with a count clamped to the first, back at
  the first or with only same-place entries doing nothing; forward
  with a count clamped to the last, forward at the head doing
  nothing; back then push truncating; retain removing entries before,
  at and after the position; `Spot::map` through an insert before, a
  delete over and an edit after the selection; `close` with and
  without a path, `reopen` matching the path as written only; `fit`
  on a shorter text, inside a combining cluster, between `\r` and
  `\n`, next to a lone `\r`, on an empty text.
- `jump` proptest: random pushes, backs, forwards and retains against
  a plain `Vec` model of the rules keep the position in `0..=len`,
  `len ≤ JUMP_LIMIT`, no two adjacent entries the same place, and give
  the model's entry.
- `tests/jumps.rs` through the built-in keymap: `g g C-o` and `C-i`
  back; `G`, `g e`, `:goto`, `n`, `N`, `/ ret`, `? ret`, `] d` each
  pushing once; `/ esc` and a failed `n` pushing nothing; `w`, `f x`,
  `m m`, `*` pushing nothing; `n n n` on one line leaving one entry;
  `2 C-o`, `9 C-o` reaching the oldest; `tab` as `C-i`; a push after
  going back dropping the forward entries; a selection of several
  ranges restored whole; edits before a spot shifting it, an edit
  deleting it collapsing it; undo, a reload and a recovery restore
  mapping spots; `space b` to another document and `C-o` showing the
  first again; `:open` of a second file closing the first
  (unmodified) and `C-o` queuing `Request::Open` of its path, the
  answer landing the selection, a shorter file clamping it, an answer
  for another path or after the view showed another document not using
  it; a scratch document's spots gone when it closes and the position
  kept; splits copying the list and diverging after; select mode
  staying select mode with ranges kept, normal mode settling blocks.
  Marks: `M a` then `' a` from far away and from another view, `A`
  apart from `a`, overwrite, `M 1` and `' 1` refused, `' b` unset
  refused, the wait shown, `esc` cancelling it, a mark in a closed
  file reopening it, `' a` pushing a jump so `C-o` returns, a mark
  mapped through edits from another view, from the `:` line waiting
  for the letter.
- `tests/picker.rs`: `space j` rows newest first with labels for an
  open document, a scratch and a closed path; `space '` rows in letter
  order; `ret` going there and pushing; `C-v` going there in a split;
  an empty list opening an empty picker; a closed-path row reopening
  the file.
- Proptest (`tests/commands.rs`): the cursor-model test runs the seven
  commands with random letters among the other commands (pickers
  opened and cancelled or accepted); every range stays on grapheme
  boundaries in its mode's cursor model and inside the text, and undo
  to the root restores the text.

## Definition of done

- Jump list, marks, pickers, keys and errors as in the scope; tests
  above pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `editing-model.md` and `testing.md` describe them.
- Version `0.2.4` in `Cargo.toml`; `## [0.2.4] - <date> (untagged)` on
  top of `CHANGELOG.md` with an **Added** entry for the jump list
  (`C-o`, `C-i` / `tab`, `save_selection`, `space j`) and marks (`M`,
  `'`, `space '`).
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- `C-i` from `winit`: some layouts or compositors may report Ctrl+I
  as `Tab`. Check `glyph/src/keys.rs` maps it to `C-i`; `tab` is bound
  too, so forward works either way.
- Three places map view selections today (`land`, `reload`,
  `restore`); a spot missed in one goes stale after that kind of edit.
  One helper for all three, and a test per path.
- `show` is called from `open_file`, the pickers and jumps
  themselves: going to a spot must not push, or `C-o` across files
  would grow the list on every step. A parameter on the internal
  `show`, not a second copy of it.
- The pending jump against a slow open: a key typed before the answer
  moves the cursor, then the answer overwrites it. Accepted (the user
  asked for that place); the drop rules in the scope keep it from
  landing in the wrong document.
- Same-place by line can hide a jump the user wants on a long line
  (two hits far apart on one line): `C-o` then skips it. Watch it in
  the Locus check; switch to whole-selection equality if it bites.
- Mark and jump labels read the line text of every open entry: cap the
  shown text as the buffer labels do so a huge line does not cost a
  frame.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Where::Closed(path)` | `Where::Closed { path, line, column }`, the primary cursor's line and grapheme column when the document closed | Without the text a closed spot has no line: the picker label and the same-place rule need it |
| `Editor::go_to_spot(spot, place)` | `go_to_spot(spot)` in the focused view; a picker row into a split splits first, pushes in the new view, then goes there | One path for the pending jump (always the focused view); the split rule stays in `accept_picker` |
| Spots reopen in `open_file` | Also in `open_document` with a path, a recovery `restore` of a new document and `set_path` (save as) | Every way a document comes to a path; a spot left on a path that is open again would never land in it |
| "Settled into the mode" on landing | Clamped and snapped to grapheme boundaries, then in normal mode only ranges of at most one grapheme made blocks (`commands::fitted`), select mode keeping ranges, insert mode gaps | `commands::settle` in normal mode collapses every range to a block, which would lose a multi-grapheme selection the plan restores whole |
| Labels: `<name>` as the buffer picker labels it | The buffer label without ` [+]`; the line text capped at 120 chars | ` [+]` between the name and `:<line>` reads as part of the path |
| Back from the present at a full list | When the push of the present drops the oldest entry and that was the target, the next oldest is gone to | The cap and the target meet only on `JUMP_LIMIT` entries with a count reaching the oldest |

## Status

Planned 2026-11-06, approved and implemented 2026-11-06 as 0.2.4
(untagged). Check on Locus pending (`C-i` from `winit`, a long-line
jump hidden by the same-line rule).

| Deferred | Why | Where it would go |
|---|---|---|
| Mark and jump signs in the gutter | Gutter signs are their own step | S30 |
| Marks and jumps across restarts | Sessions are their own step | S29 |
| LSP jumps (definition, references) | No LSP navigation yet | S33, through `push_jump` |
| Far mouse clicks as jumps | No mouse yet | S31 |
| Deleting marks, `` ` `` vs `'`, `''`, special marks (`.`, `^`) | Not needed for the first cut | Follow-up when asked |
