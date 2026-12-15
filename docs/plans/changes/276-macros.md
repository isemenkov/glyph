# Change 276 Implementation Plan — Record and replay macros

`Q` starts recording the keys pressed into a register (`@` by default,
or the one named with `"`), `Q` again stops; `q` replays them, `count`
times. Repetitive edits over many places without a regex.

Deferred in change [023](023-clipboard-and-primary-selection.md).
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#registers) and
the key handling of `input.rs`.

## Scope recap

- `record_macro` (`Q`): records every key the editor handles (all
  modes, prompts and pickers included) until `Q` in normal mode; the
  keys are stored in the register as key notation text
  (`w d i foo esc`), so `"ap` pastes and `"ay` of edited text loads it.
- `replay_macro` (`q`): feeds the register's keys to the input handler
  `count` times as one undo step per replay; stops at the first key
  that fails (an error in the status bar).
- The status bar shows `recording @` while recording. A macro calling
  `q` on itself stops at depth 1.

Out of scope: macro editing UI, persistence beyond what registers keep
across runs today.

## Sources of truth

- Helix `Q` / `q` (keys stored as text in a register); Vim `q` / `@`.
- `crates/glyph-editor/src/input.rs`, `editor/input.rs`,
  `register.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `Q` record, `q` replay | Helix's keys; free; Vim's `q`/`@` would take `@` from nothing but break Helix habits |
| Default register | `@` | Helix's choice; does not clobber yanks |
| Stored as | Key notation text | Editable and pasteable as in Helix |
| Undo | One step per replay | A failed replay undoes cleanly |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/macros.rs` (new), `src/editor/input.rs`
  (recording tap, replay feed), `src/register.rs` (`@`),
  `src/commands.rs` (registry), `crates/glyph-ui/src/` status bar
  indicator, `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Recording and storage

Tap in key handling, register text, indicator.

## Phase B — Replay

Feeding keys, counts, failure stop, undo grouping.

## Tests

- Record `w d`, replay three times with `3q`.
- Record with insert text and `esc`; with `f x`; with a prompt (`/foo
  ret`).
- `"aQ ... Q` then `"ap` pastes the keys; editing and yanking back
  replays the edit.
- Replay stops at a failing key; `u` undoes one replay.
- `cargo nextest run -p glyph-editor -p glyph-ui -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `Q` and `q` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Input-method text and keys typed into pickers that load
  asynchronously: replay may run ahead of a picker's items; replay
  waits for pending jobs a key depends on, or the deviation is recorded.
- `q` is `panel_close` in panels; replay only from editor focus.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Key notation `w d i foo esc` | One key per token, `w d i f o o esc` (any whitespace between keys when read) | The keymap's `KeySequence` notation; a multi-character token would be ambiguous with named keys such as `ret` or `f1` |
| Undo grouping in `editor/input.rs` | `History::start_group` / `restart_group` / `end_group` in `glyph-core`, called for every open document per replay; `docs/architecture/core.md` updated | Commands seal and cursor moves split revisions, so one step per replay needs the history to merge on purpose; `restart_group` keeps a saved revision unchanged |
| Replay waits for pending jobs a key depends on | No waiting: a picker filled asynchronously gets the keys before its items; keys after a system paste are held until it arrives and run outside the replay's undo step | Synchronous replay inside a key press has nothing to wait on; recorded in `editing-model.md` |
| — | Replayed keys get the US-layout fallback the same key had when last pressed in the window | Macros recorded on a non-US layout would otherwise lose every binding found through the fallback |
| — | Binding `q` leaves `z` as the only safe jump label; label tests moved to two targets | `q` was a safe label because it was unbound, as `r` was before change 263 |
| — | Status bar indicator `recording <register>` lives in `status_bar.rs`, `Editor::recording_macro` | The plan named only `crates/glyph-ui/src/` |
| — | Macro state per window (`WindowState::macros`) | Keys and pending state are per window |

## Status

Done in 0.13.33 (untagged). `cargo nextest run -p glyph-core -p
glyph-editor -p glyph-ui -p glyph-config` passes in the dev container;
`make lint` clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
