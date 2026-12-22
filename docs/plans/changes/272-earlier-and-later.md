# Change 272 Implementation Plan — Move through undo history by time

`A-u` / `A-U` step back / forward through the undo tree in the order
the changes were made, reaching branches `u` cannot. `:earlier` /
`:later` take a count of steps or a time (`10m`, `2h`). The undo tree
already has `earlier`, `later` and `revision_at`; nothing calls them.

Deferred in change [005](005-undo-tree.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[core.md](../../architecture/core.md) (`History`) and
[editing-model.md](../../architecture/editing-model.md#built-in-commands).

## Scope recap

- `earlier` (`A-u`), `later` (`A-U`): `count` steps in creation order
  through `History::earlier` / `later`, with selections restored as
  `u` restores them.
- Typed `:earlier [N|Ns|Nm|Nh|Nd]` and `:later [...]` (aliases
  `:ear`, `:lat`): steps, or the revision current that long ago / that
  much later through `revision_at`.
- The status bar names how far it went (`3 changes back`, `at 14:02`).

Out of scope: `f` (file writes) as a unit, an undo-tree view, history
kept across runs (change 273).

## Sources of truth

- `crates/glyph-core/src/history.rs`: `earlier`, `later`,
  `revision_at`, `jump_to`.
- Vim `:earlier` / `:later`; Helix `A-u` / `A-U`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `A-u`, `A-U` | Free; Helix's keys |
| Names | `earlier`, `later`; typed `earlier`, `later` | Vim's and Helix's |
| Time units | `s`, `m`, `h`, `d` | Vim's set without `f` |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/commands.rs` (two commands), `src/typed.rs`
  (two typed commands, argument parser), `src/document.rs` if the
  history call needs a wrapper; `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (normal table, typed table),
  `docs/architecture/editing-model.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Commands

Keys, typed commands and the time parser with tests.

## Tests

- After `abc`, `u`, `d`: `u` cannot reach `abc`, `A-u` twice can.
- `:earlier 2`, `:later 1`; `:earlier 10m` with a test clock lands on
  the revision of that time; bad arguments give an error in the status
  bar.
- `cargo nextest run -p glyph-core -p glyph-editor -p glyph-config` in
  the dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `A-u`, `A-U`, `:earlier` and `:later` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `History` uses `Instant`; tests need the clock injected where
  `revision_at` is called.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Commands in `commands.rs`, parser in `typed.rs` | Both in a new `edit/history.rs`; `commands.rs` and `typed.rs` only list them | One place for both forms; `commands.rs` is long already |
| `document.rs` if a wrapper is needed | `Editor::go_to_revision` in `editor/input.rs`, sharing its body with `undo` and `redo`; `History::edited_at` in `glyph-core` | Syntax, servers and other views follow the text as on `u` |
| "That long ago" | From now on the newest revision, else from the last edit of the revision shown; `:later` from the root counts from the first edit | A second `:earlier 10m` would otherwise go nowhere, or forward; Helix counts so too |
| `at 14:02` | With the date on another day; the clock time is kept per revision in `Document` | `d` is a unit; `Instant` stands still while the machine sleeps, so a time worked out from it would be wrong |
| Texts for no move and the root not named | `already at the oldest change`, `already at the newest change`, `no change in that time`, `before the first change` | A key that does nothing should say why |
| After `abc`, `u`, `d`: `A-u` twice reaches `abc` | Once | `abc` is the revision right before `d`'s |
| Not named | Undo, redo and these commands end a run of text moves (`move_run`) | A move could join an older revision after `A-u`, so edit times would no longer rise with the ids and `revision_at` would miss; the docs already said an undo ends the run |
| Not named | Also `error.rs`, `editor/spots.rs`, `editor/documents.rs`, `core.md`, `code-map.md`, tests in `tests/history.rs`, counts in `tests/keymap.rs`, `tests/commands.rs` and `glyph-ui` palette snapshots | Every command and binding is counted there |

## Status

Done 2026-12-22, 0.13.45 (untagged). `cargo nextest run -p glyph-core
-p glyph-editor -p glyph-config -p glyph-ui -p glyph` in the dev
container passes with the recorded case `7571b221` of
`commands_keep_the_cursor_model` left out, and `make lint` is clean.
With that case the test fails: `join_selections` on `\r\r\n`, already
failing before this change (see change 271). Not tried in the GUI. The
full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Counting time the machine slept in `:earlier 2h` | `History` uses `Instant`, which leaves it out | Change [273](273-persistent-undo.md), which needs clock times to save the history |
