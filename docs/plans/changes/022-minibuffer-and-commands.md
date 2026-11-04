# Change 022 Implementation Plan — Minibuffer and `:` commands

Step S14 of the [implementation plan](../../implementation-plan.md#files-and-safety):
a one-line minibuffer at the bottom of the window takes over the
status message and reads input for `:` commands. `:open`, `:write`
(with an optional path and `!` to overwrite a file changed on disk),
`:quit` and `:quit!` run from it, and quitting with unsaved changes,
by command or by closing the window, asks first and waits for saves
still running. Config problems found at start show up there instead
of only in the log, and `:log` opens the log file.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md),
[editing-model.md](../../architecture/editing-model.md),
[files.md](../../architecture/files.md),
[concurrency.md](../../architecture/concurrency.md),
[config.md](../../architecture/config.md) and changes
[007](007-editor-documents-views-modes.md) (`Request`, registry),
[015](015-compositor-pane-status-bar.md) (compositor, status bar),
[016](016-keyboard-input.md) (key dispatch) and
[021](021-open-and-save.md) (open, save, message, `Disk`).

## Scope recap

In scope:

- `glyph-editor`:
  - New `prompt` module: `Prompt { kind, input, cursor, history
    position }` with grapheme-safe editing of one line, `Editor::prompt()`
    to read it. Kinds: `Command` (`:` line) and `Confirm` (the quit
    question). While a prompt is open `Editor::key` and `insert_text`
    go to it, not to the keymap.
  - New `typed` module: `:` commands as a table of `TypedCommand {
    name, aliases, doc, args, run }`, parsed from the line (name, `!`,
    one argument). Any registry command name with no argument also
    runs from the line (`:undo`).
  - Built-in command `command_mode` (opens the `:` prompt), bound to
    `:` in normal mode.
  - Typed commands: `open` / `o` `<path>`, `write` / `w` `[path]`,
    `write!` / `w!`, `quit` / `q`, `quit!` / `q!`, `write-quit` / `wq`
    (and `!`), `log`.
  - `Request::Open` path may be relative or start with `~/`; the binary
    resolves it. `Request::Save` gains `force` and `rename` (save to a
    new path). `Request::Quit { force }` gets its meaning; new
    `Request::OpenLog`.
  - `:open` of a path already open shows that document instead of
    reading it again (`Editor::show_document`).
  - Quit: `quit` with modified documents opens the confirm prompt
    (`y` save all and quit, `n` quit without saving, `esc` cancel);
    without, it queues `Request::Quit { force: false }`.
    `Editor::modified_documents()` lists them.
  - Prompt history: the last 100 `:` lines of the session, `up` /
    `down`.
  - `tab` completes the command name (longest common prefix, then
    cycling through candidates in name order).
- `glyph-ui`: new `Minibuffer` component, one row under the status
  bar: the prompt (`:` + input + caret) while open, otherwise the
  message. `StatusBar` no longer shows the message. `caret` returns the
  prompt caret while a prompt is open, so the input method follows it.
- `glyph` binary:
  - Carries out `Open` with a relative or `~/` path, `Save` with
    `force` / `rename`, `Quit`, `OpenLog`.
  - Quit: sets a pending quit; exits once no save is in flight and
    either `force` or no document is modified; otherwise cancels the
    quit with a message naming what is still unsaved.
  - `WindowEvent::CloseRequested` runs `quit` (prompt when modified);
    a second close request while the confirm prompt is open or a quit
    waits for saves exits at once.
  - Input method enabled while a prompt is open, as in insert mode.
  - Config problems from start: the message is the first problem and
    `(N more in the log)` when there are more.
- `glyph-config`: default keymap binds `:` to `command_mode` in normal
  mode.
- Docs: ui.md (minibuffer, status bar, input routing), editing-model.md
  (prompt, typed commands, quit, keymap table), files.md (save as,
  `:write!`, relative paths, log buffer, planned table), concurrency.md
  (waiting for saves on quit), config.md (messages); testing.md rows;
  CHANGELOG, roadmap.

Out of scope:

- Path completion in `:open` / `:write` (needs directory reads on a
  worker; the file picker S23 covers finding files).
- Buffer list and switching other than `:open` of an open path (S23).
- `:` commands with more than one argument, ranges, `:s`, `:e!`
  (revert), `:set`, config reload (S34).
- A rebindable prompt keymap; prompt keys are fixed in this change.
- History kept across sessions (S29).
- Search prompts `/` `?` (S19 reuses `Prompt`).
- Closing a view or document by command (`:close` comes with splits,
  S25).
- Mouse in the minibuffer (S31).

## Sources of truth

- Helix `helix-term/src/commands/typed.rs` (typable commands, aliases,
  `!` variants, `:write` setting the path) and `ui/prompt.rs` (prompt
  editing keys, history) for comparison only.
- Vim `:help :w`, `:help :q` for the `!` meaning and the refusal to
  overwrite an existing file on `:w path`.
- Existing code: `glyph_editor::{Editor, Request, Registry, input}`,
  `glyph_ui::{Compositor, StatusBar, Component}`,
  `crates/glyph/src/{app.rs, disk.rs, file.rs, config_files.rs,
  main.rs}`.
- [ui.md](../../architecture/ui.md#component-trait): "the minibuffer
  (S14) is the first component that does [take input] and decides its
  shape" — this plan proposes a different split, see Decisions.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the prompt lives | Input text, cursor and history in `glyph-editor` (`Prompt` on `Editor`); `glyph-ui::Minibuffer` only draws it. `Component` still gets no `handle_event` | ui.md says components hold input text, but the prompt runs commands, opens the quit question and must be tested as keys → text → requests without a window, like every other command. **Departs from ui.md; ui.md is updated in this change once approved** |
| Prompt vs mode | No new `Mode`; `Option<Prompt>` on `Editor`. The mode under it stays (normal), the status bar keeps showing it | A prompt is an overlay, not an editing mode; `Mode` stays what the selection model uses |
| Prompt keys | Fixed: printable text inserts; `backspace`, `del`, `left`, `right`, `home`, `end`, `C-a`, `C-e`, `C-u` (clear to start), `C-w` (word back), `up` / `down` (history), `tab` / `S-tab` (complete), `ret` (accept), `esc` / `C-c` (cancel). `backspace` on empty input cancels | Common readline subset; a rebindable `[prompt]` keymap adds config surface with no user yet |
| Grapheme handling | Input as `String`, positions as char indices; boundaries from `glyph_core` grapheme helpers over a `RopeSlice` of the input | Same cluster rules as the document, no new dependency |
| Typed commands | Own table beside the registry: `TypedCommand { name, aliases, doc, args: None \| Optional \| Required, bang: bool, run: fn(&mut Context, Args) }`. The line is `name[!] [argument]`; the argument is the rest after one run of spaces, kept as written (spaces in paths allowed, no quoting). Unknown names fall back to a registry command when there is no argument and no `!`; otherwise `no command named <name>` | Registry commands take no arguments by design (007); `:open` and `:write` need one. One argument covers every S14 command; quoting waits until something needs two |
| `:write [path]` | Without path: the `write` command, plus `force` with `!`. With a path: save to it; on success the document takes that path (and its stamp). An existing file at the new path is refused (`<path> exists; :write! to overwrite`) unless `!` | Helix sets the path; Vim's refusal keeps a typo from replacing another file |
| `:write!` | `Request::Save { force: true }`: `Disk` skips the stamp comparison for that save | Deferred from 021: the user's way past `changed on disk; not saved` |
| `:open <path>` | Relative to Glyph's working directory, `~/` from `HOME`, resolved in the binary with `std::path::absolute` (not canonicalised, as on the command line). A path already open (same absolute path) shows that document in the focused view; otherwise `Request::Open` as in 021 | Pure crates do no I/O; two documents on one file would race each other's saves |
| Quit with unsaved changes | `quit` checks `modified_documents()`. None → `Request::Quit { force: false }`. Some → confirm prompt `<name> [and N more] unsaved. Save all and quit? y/n` (`y` only when every modified document has a path and is writable; otherwise the question offers `n` / `esc` and names the one that cannot be saved). `y` queues a save per modified document, then `Quit { force: false }`; `n` queues `Quit { force: true }` | Plan step says prompt; asking once for all is one key instead of `:wq` per buffer, and documents hidden behind `:open` are not forgotten |
| Waiting for saves | The binary keeps a pending quit. On every save outcome and right after the request: no save in flight → exit if `force` or nothing is modified, else cancel the quit with `not quit: <name> not saved` | One rule covers save failures, edits made while waiting and plain `:q` during a running save; concurrency.md's open step |
| Closing the window | `CloseRequested` runs the `quit` command. A second `CloseRequested` while the confirm prompt is open or a quit waits exits at once, unsaved changes lost | Compositor close must not lose work silently, but a hung save (network file system) must not trap the user |
| Minibuffer place | Its own row under the status bar, always shown (`Height(line + 4 px)`), message when no prompt | Vim / Helix layout; ui.md says the minibuffer takes messages over; a fixed row avoids the pane jumping when a prompt opens |
| Message lifetime | Unchanged: cleared by the next key. Opening a prompt clears it | 021 rule, kept |
| Completion | `tab` completes typed and registry command names only: first press the longest common prefix, then cycles through the matches; `S-tab` cycles back. No argument completion | Pure and cheap; path completion needs a worker and overlaps the picker |
| History | Session-only, 100 lines, no duplicates in a row; `up` with typed text searches lines starting with it | Helix behaviour; persistence belongs with sessions (S29) |
| `:log` | `Request::OpenLog`; the binary opens its log path through the normal open path | files.md lists it for S14; the editor does not know the path |
| Startup config problems | Message `<first problem>` plus ` (N more in the log)` | config.md defers this to S14; the log keeps the full list |
| Version | Patch, 0.1.18 → 0.1.19, untagged | New commands and binding, backwards compatible; the message moving one row down changes no config, key or command |
| Mutation testing | Diff run over `glyph-editor` (new `prompt` and `typed` modules) | process.md: a plan adding a module to a pure crate names a diff run; missed mutants get a test here |
| Dependencies | None | std and `glyph-core` cover it |

## Files created / modified

Created:

- `crates/glyph-editor/src/prompt.rs`, `typed.rs`
- `crates/glyph-editor/tests/prompt.rs`
- `crates/glyph-ui/src/minibuffer.rs`, its snapshots
- `docs/plans/changes/022-minibuffer-and-commands.md` (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`
- `crates/glyph-editor/src/editor.rs`, `commands.rs`, `request.rs`,
  `error.rs`, `lib.rs`; tests in `crates/glyph-editor/tests/`
- `crates/glyph-config/src/default_keymap.toml`
- `crates/glyph-ui/src/status_bar.rs`, `lib.rs`, `compositor.rs` (if
  layout needs it); scene tests and snapshots
- `crates/glyph/src/app.rs`, `disk.rs`, `main.rs`
- `docs/architecture/ui.md`, `editing-model.md`, `files.md`,
  `concurrency.md`, `config.md`, `testing.md`; `docs/roadmap.md`;
  `CHANGELOG.md`

## Phase A — Prompt in `glyph-editor`

1. `Prompt`, its editing keys, history; `Editor::prompt()`,
   `open_prompt`, routing in `key` and `insert_text`.
2. `command_mode` command; `:` in the default keymap.

## Phase B — Typed commands

1. Line parser (`name`, `!`, argument) and the `TypedCommand` table;
   registry fallback; name completion.
2. `open` (with `show_document` for an open path), `write [path]` /
   `write!`, `log`.
3. `quit`, `quit!`, `write-quit`; `modified_documents`; confirm prompt
   and its answers.

## Phase C — `Minibuffer` in `glyph-ui`

1. Component: prompt text and caret, or the message; `caret` for the
   input method.
2. Message removed from `StatusBar`; snapshots updated.

## Phase D — Binary

1. Path resolution for `Open`; `Save { force, rename }` in `Disk`
   (skip stamp check, refuse an existing target unless forced, adopt
   the new path and stamp on success).
2. Pending quit and the exit rule; `CloseRequested`; second close.
3. `OpenLog`; startup config message; IME allowed while prompting.

## Phase E — Docs

Architecture files, testing rows, CHANGELOG, roadmap row.

## Tests

- `glyph-editor` (`tests/prompt.rs`, `tests/commands.rs`):
  - Prompt editing: insert, backspace and delete over a combining
    cluster and a ZWJ emoji, home / end, `C-u`, `C-w`, backspace on
    empty cancels, `esc` cancels without running, IME text goes into
    the prompt.
  - While open, keymap bindings do not run (`u` types `u`, no undo).
  - History: accepted lines recalled with `up` / `down`, prefix search,
    no repeated duplicates, capped at 100.
  - Parser: `w`, `w!`, `w path with spaces`, `  q  `, `wq!`, unknown
    name, argument given to a no-argument command, missing required
    argument, registry fallback (`:undo`) and its refusal with `!` or
    an argument.
  - Completion: common prefix, cycling, `S-tab`, no match.
  - `open`: queues `Open` with the path as written; an open path shows
    the existing document, no request.
  - `write`: plain, `!` sets `force`, path sets `rename`; read-only and
    no-path errors as in 021.
  - Quit: nothing modified → `Quit { force: false }`; modified → confirm
    prompt; `y` queues saves of every modified document then quit; `n`
    → `Quit { force: true }`; `esc` → nothing; a modified scratch
    without path offers no `y`; a modified document hidden by `:open`
    is counted.
  - Keymap test still requires a binding or a `:` name for every
    built-in command.
- `glyph-ui`: snapshots for an empty minibuffer, a message, a `:` prompt
  with caret mid-input, the confirm question; status bar snapshots
  without the message; `caret` follows the prompt.
- `glyph` binary (`disk.rs`, `app.rs` helpers):
  - Forced save over a changed file writes; save to a new path adopts
    path and stamp; save to an existing other file refused unless
    forced.
  - Quit rule: exits with nothing modified; waits for a running save,
    then exits; a failed save cancels the quit with the message; an
    edit made while waiting cancels it; `force` exits after running
    saves even when modified.
  - Path resolution: relative, `~/`, absolute.
  - Startup message with one and with several problems.
- Manual on Locus: `:` prompt with IME text, `:w new.txt`, `:o` of a
  second file and back, close the window with changes (prompt, `y`,
  file on disk), close twice to force.
- Mutation testing: diff run over `glyph-editor`.
- Check: `make ci`.

## Definition of done

- `:` opens the minibuffer; `:open`, `:write [path]`, `:write!`,
  `:quit`, `:quit!`, `:wq`, `:log` and registry command names work from
  it, with name completion and history.
- Quitting with unsaved changes, by command or window close, asks
  first; quit waits for running saves and never exits while a document
  it was asked to save is unsaved, unless forced.
- Messages and startup config problems show in the minibuffer row; the
  status bar no longer carries them.
- `make ci` passes; the diff mutation run reports no missed mutants in
  the changed code (or they are covered / excluded with a reason).
- `Cargo.toml` at `0.1.19`; `CHANGELOG.md` has
  `## [0.1.19] - YYYY-MM-DD (untagged)` with Added and Changed lines;
  roadmap row, architecture docs and testing rows updated.

## Open risks to watch during implementation

- `RopeSlice` over a `&str` for grapheme helpers: if `ropey` 1.6 has no
  cheap conversion, build a small `Rope` per edit (prompt lines are
  short) or add `unicode-segmentation` (already a workspace dependency)
  to `glyph-editor`; record which.
- `:` on non-US layouts: it is `S-;` on US, other characters elsewhere;
  the binding names the logical `:` and the fallback path of 016
  should find it. Confirm on Locus with a non-Latin layout.
- The extra row shortens the pane by one line; viewport tests and
  snapshots move. Expected, but check the "tiny window" case still
  shows only the bars.
- `Rename` save and the focus check: the stamp map is keyed by
  document; make sure a check started before the rename does not
  compare the old path's stamp against the new file.
- `HOME` unset: `~/` stays literal and the open fails with the usual
  message.
- A long message or prompt wider than the window: clipped, the caret
  kept visible by scrolling the input horizontally; if that is more
  work than it is worth now, clip and record.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Typed command tests in `tests/commands.rs` | All prompt and `:` command tests in `tests/prompt.rs`; parser unit tests in `typed.rs` | Keeps one file per topic; `commands.rs` covers registry commands |
| `TypedCommand` table internal | `TypedCommand`, `ArgKind`, `Line` and `typed_commands()` public | Lists the commands with their docs for the discoverability menu and the name test |
| Argument kept as written | Kept as written, trailing spaces cut | `:q  ` must parse as `q`; the plan's parser test needs it |
| — | Two new errors: `<name> takes no argument`, `<name> needs a path` | The parser refusals needed messages |
| — | `:write <path>` naming the document's own file is a plain save | Otherwise the existence check refuses saving over itself |
| — | `Editor::history()`, `close_prompt`, `document_at`, `set_path`, `Document::name()`; `StatusBar` uses `Document::name()` | Needed by the binary and the tests; one place for `[scratch]` |
| `Disk` skips the stamp comparison | `file::save_over`, called by `SaveJob::run` for `force` | Keeps the check inside `file::save` |
| Path resolution in the binary | `paths::typed`, called for `Open` in `App` and for save as in `Disk::save` | Same rule for both |
| Prompt wider than the window: scroll or clip | Scrolls left to keep the caret at the right edge | Cheap: one caret x from the shaped line |
| "Tiny window" still shows the bars | Below two rows only the minibuffer row gets space | Layout docks the lowest component first; a window that small shows nothing useful either way |
| Diff mutation run over `glyph-editor` | Not run | Maintainer asked to skip mutation testing in this session; deferred |

## Status

Planned 2026-11-04. Implemented 2026-11-04: `make ci` passes. Diff
mutation run and the manual Locus check pending.

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over `glyph-editor` | Skipped this session on request | Next mutation run |
| Manual check on Locus (IME in the prompt, `:` on a non-Latin layout, close with changes) | Needs the desktop session | Maintainer |
| Path completion | Needs directory reads on a worker | S23 or a later change |
| Buffer list and switching | Picker | S23 |
| Persistent prompt history | Sessions | S29 |
| Rebindable prompt keys | No user yet | Later change |
| `:e!` revert, `:set`, config reload | Not in S14 | S34 / later |
