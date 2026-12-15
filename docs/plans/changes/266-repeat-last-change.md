# Change 266 Implementation Plan — Repeat the last change with `.`

`.` repeats the last change at the current selections: a command that
edited text, with its count, register and characters, and for one
that entered insert mode, the text typed until `esc`. Vim, Helix and
Kakoune all have it; Glyph has only `A-.` for motions.

Deferred in change [041](041-surround.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands),
`Context::repeatable` (change [127](127-page-and-screen-motions.md))
and the pending-key state of `input.rs`.

## Scope recap

- A change is recorded when a command run from a key in normal or
  select mode edits the text: its name, count, register and
  `char_arg` / `second_char_arg`. A command that enters insert mode
  (`i`, `a`, `o`, `c`) records the keys pressed in insert mode until it
  leaves, completions taken and `C-r` insertions included, as the text
  they produced.
- `.` runs the recorded command again at every range, then replays the
  insert part as typed text at each cursor. A count given to `.`
  replaces the recorded one.
- Not recorded: motions, selections, undo, yanks, typed `:` commands,
  picker and LSP edits (rename, code actions, format), file and git
  commands. Repeating does not record itself.
- One undo step per `.`.

Out of scope: repeating selection changes (`A-.` does motions), a
repeat history, and macros (change 276).

## Sources of truth

- Helix `repeat_last_insert` / Kakoune `.`: insert sessions replayed as
  typed text, not as keys.
- `crates/glyph-editor/src/input.rs`, `command.rs` (`repeatable`),
  `editor/input.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `.` in `[normal]` | Free; the key every modal editor uses |
| Name | `repeat_last_change` | Pairs with `repeat_last_motion` |
| What counts as a change | A command that changed the text from a key, in normal or select mode | Matches what users mean by "the last edit"; LSP and picker edits depend on state that has moved |
| Insert replay | The text produced, not the keys | Completions and auto-pairs give the same text again without re-asking a server |
| Count | Replaces the recorded count when given | As Vim |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/repeat.rs` (new): the recorded change and
  its replay; `src/editor/input.rs`, `src/command.rs` (marking a run as
  a change), `src/commands.rs` (registry entry),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Recording

The change record and the hook after each command run; insert text
captured until `normal_mode`.

## Phase B — Replay

`.` with count, register and characters; the insert text typed at each
cursor; one undo step.

## Tests

- `d` then `.` deletes the next selection; `3.` uses 3.
- `m s (` then `.` surrounds again; `r x` then `.` replaces again.
- `c foo esc` then `.` on another word changes it to `foo`; `o bar esc`
  then `.` opens another line with `bar`; text from a completion is
  replayed without a server.
- Motions, `u`, `y` and `:` commands leave the record alone.
- `.` with several cursors; `u` after `.` undoes it whole.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `.` repeats as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Auto-pairs typed in the insert part: replaying the produced text must
  not pair again.
- Insert-mode motions (arrows) in the middle of an insert: the record
  keeps only the text, so `.` after typing, moving and typing gives the
  text joined. Recorded as a deviation if it surprises.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `command.rs` marks a run as a change | A run that changed the focused document counts; `Context::not_a_change` marks the exceptions (`undo`, `redo`, git conflict and hunk commands, `.` itself) | Matches the decision "a command that changed the text" and covers editing commands later changes add without each marking itself |
| Recorded state on the editor | `Recording` on each window (the insert being followed, the not-a-change mark), the last change in `Histories` | The mode and the insert belong to the window, the last change is shared as `A-.`'s motion is |
| Text changes only | A `p` / `P` from `+` or `*` that starts a system paste counts too | The paste lands after the run; repeating it asks for the clipboard again |
| Test `r x` then `.` | `m r ( [` then `.` for two characters | `r` (change 263) has not landed; its plan can add the case |
| Files listed | Also `window.rs`, `editor/history.rs`, `editor/spots.rs`, `git/conflict.rs`, `git/diff.rs`, `tests/repeat.rs`, the completion test in `tests/word_completion.rs` and the counts in `tests/commands.rs`, `tests/keymap.rs` | Where the state, the mapping, the exceptions and the tests live |

## Status

Done in 0.13.25 (untagged). A count given to `.` stays the change's
count for the next `.`, as in Vim. Text typed, the cursor moved and
typed again is joined, as the open risk expected.

| Deferred | Why | Where it would go |
|---|---|---|
| `.` after `r` | `r` is change 263 | 263 |
