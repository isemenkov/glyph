# Change 038 Implementation Plan — Command palette

Step S24 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support),
without its space menu (the keybinding help popup, skipped by the
maintainer on 2026-11-05). `space ?` opens a picker listing every
registered command with its current bindings and its one-line doc, and
every `:` command with its aliases and doc; typing narrows the list by
fuzzy matching on the name; `ret` runs the chosen command with the
count and register the palette was opened with, or, for a `:` command
that needs an argument, opens the `:` line with its name typed.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on change [037](037-fuzzy-picker.md) (picker state, ranking on a
worker, `Picker` component),
[editing-model.md](../../architecture/editing-model.md#discoverability)
(registry, `Editor::run`, keymap) and [ui.md](../../architecture/ui.md)
(`Picker` component).

## Scope recap

In scope:

- **`glyph-editor`, `picker` module**:
  - `PickerKind::Commands`, ranked with nucleo's default config (not
    the path config).
  - `PickerKind::Commands { count: Option<NonZeroUsize>, register:
    Option<char> }`: the count and register `command_palette` was run
    with, given to the chosen command.
  - `Target::Command(CommandEntry)` with `CommandEntry { run: Run, keys:
    String, doc: &'static str }`, `Run::Registered(&'static str)` or
    `Run::Typed { name: &'static str, needs_argument: bool }`. The
    item's `label` is the name (`:` before a typed one's), so matching
    and the matched-char indices are on the name only.
- **`glyph-editor`, editor and commands**:
  - New command `command_palette` (doc: "Open the command palette."):
    one item per registry command in name order (`Registry::iter`),
    then one per `:` command in table order (`typed_commands`).
    For a registry command `keys` lists every key sequence bound to it
    in the mode the palette opens in (normal or select; select includes
    what it inherits from normal), in key order, joined by `, `,
    printed in the canonical spelling (`KeySequence`'s `Display`);
    empty when unbound. For a `:` command `keys` is its aliases, each
    after `:` (`:w`), joined by `, `.
  - Opens like the other pickers: normal and select mode only, closes
    an open prompt.
  - `ret` closes the palette, then:
    - a registry command runs through `Editor::run(name, Invocation {
      count, register, char: None, now })` with the palette's count and
      register (`3 space ?` then `move_line_down` moves three lines);
    - a `:` command with no or an optional argument runs through
      `Editor::run_typed(name, now)`, as if `:name` was typed (count
      and register unused, as from the `:` line); the line is not added
      to the `:` history;
    - a `:` command with a required argument (`open`, `goto`,
      `replace`) opens the `:` line with `name ` typed and the caret
      after it, so the next keys type the argument.
    `picker_key` and `accept_picker` take `now` for that. The run's
    error is returned from `Editor::key`, so the binary shows it as for
    a bound key.
  - A command that waits for a character (`find_next_char`,
    `select_textobject_inner`, …) waits as when run from its binding:
    the next key gives the character.
  - A command that opens a picker or prompt (`command_palette`,
    `file_picker`, `command_mode`, `search`) opens it: the palette is
    closed before the run.
- **`glyph-ui`, `Picker` component**: for command rows, the name
  (matched chars in `picker-match`), then the keys, then the doc, the
  last two in the status text color the count uses. The name column is
  as wide as the longest name among the palette's items, capped at 32
  cells; the keys column as wide as the longest keys, capped at 24
  cells; a name or keys cell wider than its column is cut at the right
  with `…`. The doc fills the rest of the row, cut at the right with
  `…`, and is not drawn when no cell is left. File and buffer rows are
  unchanged.
- **`glyph-config`**: default keymap row `"space ?" = "command_palette"`
  (normal mode; select inherits it).
- Tests (below) and docs.

Out of scope:

- The space menu, keybinding help shown after a prefix key: skipped by
  the maintainer.
- Insert-mode bindings in the keys column: the palette does not open
  in insert mode.
- Remembering the last run commands to list them first.
- Mouse in the palette (S31).

## Sources of truth

- Helix `helix-term/src/commands.rs` (`command_palette`), for
  comparison only (MPL-2.0; behaviour reimplemented, tests our own):
  `space ?`, one row per command with bindings and doc.
- Existing code: `glyph_editor::{picker, command::{Registry, Invocation},
  keymap::Keymap::bindings, typed::{typed_commands, ArgKind},
  prompt::Prompt, editor::{open_picker, picker_key, accept_picker, run,
  run_typed}}`, `glyph_config::KeySequence` (`Display`),
  `glyph_ui::picker`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Space menu | Not built | Maintainer, 2026-11-05 |
| Component | The change-037 picker with a third kind, not a new component | Same input line, ranking, selection, scrolling and overlay; only the row drawing differs |
| Key | `space ?` | Free in the default keymap (`?` alone is `rsearch`); Helix's binding |
| Matching | Name only, nucleo default config | Docs would match most queries by accident and bury the name hits; names are snake_case words, which nucleo's boundary bonus ranks well |
| Ranking | On a worker through `Request::RankPicker` as the other pickers | No new path; ~80 items rank in well under a frame either way |
| Order with no query | Name order | Registry order, deterministic; a recently-used order needs history (deferred) |
| Keys shown | All sequences bound in the mode the palette opened in, `, `-joined, canonical spelling | The palette is where a user finds a binding; the spelling matches errors and the status bar ([config.md](../../architecture/config.md)) |
| Where keys live | Computed once when the palette opens, stored in `CommandEntry` | The keymap cannot change while the palette is open; draws stay cheap |
| Invocation | The count and register `command_palette` got, the `ret` key's `now` | `3 space ?` / `"a space ?` work as `3j` / `"ay`: the palette replaces the binding, not the prefix. Kept on `PickerKind`, so nothing else holds state |
| `:` commands | Listed after the registry commands as `:name`, aliases in the keys column; run at once unless an argument is required, then the `:` line opens prefilled | One place to find every command, including ones with no binding (`:log`, `:lsp-restart`, `:recover`); a required argument cannot be guessed, the `:` line is where it is typed |
| Doc column | Shown | It says what an unfamiliar name does, which is why a user opens the palette; ~80 short lines cost nothing to draw |
| Columns | Name ≤ 32 cells, keys ≤ 24 cells, doc the rest | Longest names are ~40 chars (`search_selection_detect_word_boundaries`), longest keys a few sequences; the doc is the least needed |
| Version | 0.1.33, patch, untagged | New backwards-compatible feature before 1.0. If 029 or 030 lands first, this takes the next free patch |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml` | Version 0.1.33 |
| `Cargo.lock` | Version |
| `crates/glyph-editor/src/picker.rs` | `PickerKind::Commands`, `Target::Command`, `CommandEntry`, rank config |
| `crates/glyph-editor/src/editor.rs` | `command_palette`, `now` through `picker_key` / `accept_picker`, running a command target, prefilled `:` line |
| `crates/glyph-editor/src/commands.rs` | `command_palette` command |
| `crates/glyph-editor/src/prompt.rs` | A `:` prompt opened with text typed, caret at its end |
| `crates/glyph-editor/src/lib.rs` | Export `CommandEntry`, `Run` |
| `crates/glyph-editor/tests/picker.rs` | Palette tests |
| `crates/glyph-ui/src/picker.rs` | Command row columns |
| `crates/glyph-ui/tests/scene.rs`, `snapshots/` | Palette snapshots |
| `crates/glyph-config/src/default_keymap.toml` | `space ?` |
| `docs/architecture/{ui,editing-model,config}.md` | Palette rows, keys, default binding |
| `docs/implementation-plan.md` | Nothing (S24 row already names the palette and the skipped space menu) |
| `docs/roadmap.md`, `CHANGELOG.md` | Row, `0.1.33` section |

## Phase A — Editor

`PickerKind::Commands`, `CommandEntry`, `Run`, `command_palette`
building the items with their keys and aliases, `now` through the
picker key path, `ret` running the command with the count and register
or opening the prefilled `:` line. Tests in `tests/picker.rs`.

## Phase B — UI and keymap

Command row columns in the `Picker` component, snapshots, `space ?` in
the default keymap.

## Phase C — Docs and release

Architecture files, changelog, version, roadmap row, plan status.

## Tests

- `glyph-editor` `picker` unit tests: `rank` with `PickerKind::Commands`
  matching on the label only (a query found only in a doc gives no
  row), word starts in snake_case names ranked first.
- `tests/picker.rs` (keys through the built-in keymap):
  - `space ?` in normal mode lists every registry command once, in
    name order, then every `:` command as `:name` in table order:
    `Registry::len` plus `typed_commands().len()` items. `:write` and
    the registry's `write` are two rows.
  - Keys of a command bound once (`file_picker` → `space f`), bound
    several times (all of them, key order, `, `-joined), unbound
    (empty); in select mode an inherited binding and a select-only
    one; a user keymap rebinding shown.
  - Typing narrows the list (one `RankPicker`, answer applied).
  - `ret` runs the selected command and closes the palette
    (`select_all` changes the selections; `insert_mode` changes the
    mode; history sealed as for a bound key).
  - `ret` on `find_next_char`: the next key `x` moves to the next `x`.
  - `3 space ?`, `move_line_down`, `ret`: three lines down; `"a space
    ?`, `yank`, `ret`: register `a` holds the selection; no count gives
    the command none.
  - `:lsp-restart` and `:write` (no argument) run at once, nothing
    added to the `:` history; `:open` opens the `:` line holding
    `open ` with the caret at its end, then typing a path and `ret`
    queues `Request::Open`; aliases in the keys column (`:w`).
  - `ret` on `command_mode` opens the `:` prompt; on `file_picker`
    opens the file picker (`ListFiles` queued); on `command_palette`
    opens a fresh palette.
  - A command failing (`delete_selection` in a read-only document):
    `Editor::key` returns the error, the palette is closed.
  - `esc` closes it, nothing run; not opening in insert mode.
- Cursor-model property test: random keys may now open the palette
  (no change needed if it draws keys from the keymap; checked).
- `glyph-ui` snapshots: an open palette with a query, matched chars in
  the name, the keys and doc columns, a name and a keys cell cut with
  `…`, a doc cut at the right, a narrow window where the doc is not
  drawn; file picker snapshots unchanged.
- `glyph-config`: the new binding checked against the registry
  (existing test).

## Definition of done

- `space ?` lists, filters and runs commands on Locus (checked by
  hand), including one that waits for a character.
- `make ci` passes (disk checked first); incremental cache cleared.
- Version `0.1.33` in `Cargo.toml`; `## [0.1.33] - <date> (untagged)`
  in `CHANGELOG.md` with Added: command palette on `space ?`.
- `ui.md`, `editing-model.md` (Discoverability, Keymap table),
  `config.md` updated; plan status and roadmap row filled.

## Open risks to watch during implementation

- `accept_picker` with `now` changes the signature of the picker key
  path; file and buffer picker tests must pass unchanged.
- A command run from the palette while the palette's own state is
  borrowed: the picker is closed (moved out) before `run`, so the
  command sees no open picker.
- Column widths from the longest name: if one long name makes the doc
  column too small on a common window size, cap lower and record the
  change in `Deviations`.
- 029 and 030 are approved and unfinished with work in the tree; their
  roadmap versions (0.1.25, 0.1.26) are already taken and need fixing
  when they land.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Cursor-model property test needs no change | `command_palette` added to its `PICKERS` set in `tests/commands.rs` | As a plain `Step::Run` the palette stayed open and swallowed later key steps; as a picker step it is opened, keyed (never `ret`) and closed like the other pickers |
| Files table lists `tests/picker.rs` only for editor tests | Also `tests/commands.rs` (builtin name list, `PICKERS`) and `tests/keymap.rs` (binding and error counts) | The new command and binding change their expected lists and counts |
| `ret` "closes the palette" | Closed without the recovery offer in between (`picker = None`, not `close_picker`) | The offer could otherwise open its prompt before the chosen command runs; `Editor::key` still makes the offer afterwards |
| — | Command rows have trailing spaces cut; columns two cells apart | Not specified by the plan; keeps snapshots and shaping free of blank cells |

## Status

Planned 2026-11-05; implemented 2026-11-05 as 0.1.33 (untagged).
`make ci` passes (1057 tests). Pending: the check by hand on Locus
(`space ?` lists, filters and runs commands, one waiting for a
character included).

| Deferred | Why | Where it would go |
|---|---|---|
| Space menu (keybinding help after a prefix) | Maintainer skipped it | Not planned |
| Recently run commands first | Needs per-session history | With sessions (S29) |
| Mouse in the palette | No mouse input yet | S31 |
