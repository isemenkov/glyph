# Change 042 Implementation Plan — Leaving select mode keeps valid blocks

Fix found while testing change [041](041-surround.md#status): in select
mode on `()` with an empty line below, `[ p`, `] p`, `y` leaves the
normal-mode range `()#[|\n]#`, a one-grapheme range on the line break
of a line with content, which the normal-mode cursor model forbids
(the cursor-model proptest rejects it). Leaving select mode must turn
such a range into the block normal mode allows.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#cursor-model)
(cursor model, select mode) and change
[027](027-multiple-selections-and-select-mode.md) (select mode,
`leave_select`).

## Scope recap

In scope:

- **Cause.** Select mode keeps any range on grapheme boundaries; its
  extend motions do not clamp to line content (`f ret`, `] p`, `[ p`
  may end on a break), so a range of one grapheme can cover the break
  of a line with content. Both ways back to normal mode keep the
  ranges as they are: `commands::leave_select` (run first by `d`,
  `A-d`, `y`, `space y`, `p`, `P`, `R`, `space p/P`, `:s`) and
  `normal_mode` from select mode (`v`, `esc`). Commands that edit
  settle or set the selection afterwards; the yanks and `normal_mode`
  do not, so normal mode then holds a block on a line break.
- **Fix.** The action still works on the range as select mode showed
  it (`d` on a selected break deletes the break); afterwards the
  ranges are fitted to normal mode: a range of at most one grapheme
  becomes the normal-mode cursor at its start (`commands::fit`, the
  rule text objects and search matches already use), so a block on
  the break of a line with content moves to the line's last content
  grapheme, as `esc` from insert mode does. Longer ranges stay (normal
  mode allows them, as after `x`). New helper `fit_selection(ctx)`,
  called by `normal_mode` from select mode and by `yank` /
  `yank_to_clipboard` after yanking.
- **Audit**: every other caller of `leave_select` (`d`, `A-d`, `p`,
  `P`, `R`, `space p/P`, `:s`) is checked to end with a selection in
  the normal-mode model; any that does not calls `fit_selection` too.
- **Docs**: the select-mode paragraph and cursor model in
  `editing-model.md`, `testing.md`, `CHANGELOG.md`.

Out of scope:

- `Editor::set_mode` stays plain (no selection change): it is the API
  tests and the binary use to set a mode, and changing selections there
  would be a surprise; the commands are the ways out of select mode.
- Other views' selections: the mode change settles the focused view
  only, as `esc` from insert mode does today.
- Whether select-mode motions should clamp off line breaks: Helix lets
  `f ret` reach a break in select mode; kept.

## Sources of truth

- [editing-model.md](../../architecture/editing-model.md#cursor-model):
  normal-mode block rules, `Esc` leaving the line break.
- `crates/glyph-editor/src/commands.rs` (`leave_select`, `normal_mode`,
  `fit`), `crates/glyph-editor/src/cursor.rs` (`place`, `clamp`).
- The failing proptest input (text `""`, steps `m s (`, `o`, `v`,
  `[ p`, `] p`, `y`) and its minimal form without surround
  (`()` → `o`, `v`, `[ p`, `] p`, `y` gives `()#[|\n]#`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| When to fit | After the action, not in `leave_select` before it | Fitting first would make `d` on a selected lone break delete the grapheme before it instead; actions act on what was shown |
| Where | `fit_selection(ctx)` in `commands`, called by `normal_mode` from select and by the yanks; the audit adds it where else needed | The paths that leave ranges untouched; editing commands already settle |
| Not in `Editor::after_command` | No post-command settle for every command | A blanket settle would hide the next bug of this kind from the proptest |
| Rule | `fit(text, range, Normal)` on every range | Already the rule for objects and matches; keeps longer ranges, turns a one-grapheme range on a break into the block before it |
| Proptest seed | Add the failing seed back to `tests/commands.proptest-regressions` | Change 041 left it out to keep `make ci` green; it guards this fix |
| Version | 0.2.3, patch, untagged | Fix; change 043 took 0.2.2 first |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.2 |
| `crates/glyph-editor/src/commands.rs` | `fit_selection`; `normal_mode` from select and `yank` / `yank_to_clipboard` call it; other `leave_select` callers if the audit finds one |
| `crates/glyph-editor/src/search.rs` | Only if the audit finds `:s` leaving an invalid block |
| `crates/glyph-editor/tests/select.rs` | Cases below |
| `crates/glyph-editor/tests/commands.proptest-regressions` | The seed back |
| `docs/architecture/editing-model.md`, `docs/architecture/testing.md` | Select mode and cursor model lines, tests |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Fix and tests

`fit_selection`, its callers, the audit; `tests/select.rs` cases; the
seed.

## Phase B — Docs and release

Architecture files, changelog, version, roadmap row, plan status.

## Tests

- `tests/select.rs` through the built-in keymap: on `()\n` with the
  cursor on the empty last line, `v [ p ] p y` and `v [ p ] p esc`
  leave the block on `)`; `v f ret v` on `ab\ncd` leaves the block on
  `b`; on an empty line (`a\n\nb`) a block on its break stays there; a
  longer range ending on a break (`v x`-like `v ] p` over two lines)
  stays as it was after `y`; several ranges, one on a break and one
  not, fitted apart; the end cursor stays; `space y` as `y`; `d` and
  `R` on a selected lone break still act on the break.
- The existing select-mode and register tests pass unchanged.
- The cursor-model proptest with the restored seed passes.

## Definition of done

- Leaving select mode by any command never leaves a normal-mode range
  of one grapheme on the break of a line with content; tests above
  pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `editing-model.md` and `testing.md` describe it.
- Version `0.2.2` in `Cargo.toml`; `## [0.2.2] - <date> (untagged)` on
  top of `CHANGELOG.md` with a **Fixed** entry.
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- The yank's register value must stay the selected text (the break),
  only the selection afterwards changes; tested.
- `y` in normal mode on a block already valid: `fit_selection` must
  leave it (and `x` ranges) untouched, so `y` stays a no-op for the
  selection; the register tests catch a change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version 0.2.2 | 0.2.3 | Change 043 landed first with 0.2.2 (the plan's fallback) |
| Seed added back to `tests/commands.proptest-regressions` | Fixed test `yank_from_select_mode_keeps_the_cursor_model` in `tests/commands.rs` running the found steps through the proptest's `check` | Change 041 never saved the seed's hash, so it cannot be restored; the steps are known and fail without the fix |
| Audit adds `fit_selection` where needed; `search.rs` only if `:s` needs it | Pastes fit when nothing was pasted (empty register, empty value, too large; the system paste's failure, timeout and cancel through a new `Editor::fit_focused` in `editor.rs`); `:s` fits on every path (no match, size refusal); `d` no longer leaves select mode before the register check, so an unknown register keeps select mode | Those paths returned to normal mode and kept the select-mode ranges; `editor.rs` was not in the file list |
| `fit` on every range | A range whose span `fit` keeps is left as it is | `fit` re-makes a backward one-grapheme block forward; `y` must leave valid blocks untouched |
| `tests/select.rs`: `v f ret v` on `ab\ncd` leaves the block on `b` | Lone breaks set up in select mode directly (`setup(S, …)`) and through `v [ p ] p` from the end cursor | `f ret` from `b` selects `b` and the break (two graphemes, valid), and `;` collapses off the break; no other key path makes a lone break |

## Status

Planned 2026-11-05, implemented 2026-11-06 (0.2.3, untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Settling other views on a mode change | Mode changes settle the focused view only today | With a change that settles views on focus |
