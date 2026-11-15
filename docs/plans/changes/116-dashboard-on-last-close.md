# Change 116 Implementation Plan — Dashboard after closing the last buffer

Closing the last open document (`:bc`, `buffer_close`, a middle click
on its tab, the buffer picker's close action, a finished commit closing
its message) shows the start dashboard over the empty scratch, instead
of leaving a bare scratch with nothing to do. A new `config.toml` key
`dashboard-on-last-close` turns it off. Core behaviour, not an
experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#dashboard)
(dashboard state, rows, closing rules),
[editing-model.md](../../architecture/editing-model.md) (closing a
buffer: "a new scratch when there is none"),
[config.md](../../architecture/config.md#configtoml) and change
[115](115-linked-windows.md) (linked windows share documents).

## Scope recap

In scope:

- When a user-facing close leaves no document to fall back to (the
  `close_buffer_of` branch that opens a new scratch), the window that
  ran the close shows the dashboard over that scratch.
- The user-facing closes are `:bc` / `:bc!` and the `buffer_close`
  command, `close_tab` (middle click on a tab), the buffer picker's
  `CloseBuffer` action, and `git_committed` closing the commit message.
- `dashboard-on-last-close = true | false` in `config.toml`, default
  `true`, applied with the other settings (so a config reload picks it
  up).
- Tests, docs, changelog, version.

Out of scope:

- Closes the user did not ask for: `replace_preview` and closing a
  window's preview document in `window.rs`. These keep the plain
  scratch.
- Showing the dashboard in other linked windows (see Decisions).
- `:quit` on the last view, closing a window, or a split. Those quit
  or close the window as today.
- The dashboard's rows, layout or keys.

## Sources of truth

- `crates/glyph-editor/src/editor.rs` (`close_buffer`,
  `close_buffer_of`, `tabs`, the `set_*` setting setters).
- `crates/glyph-editor/src/dashboard.rs` (`show_dashboard`, `Under`,
  `settle_dashboard`).
- Callers: `typed.rs` (`buffer_close`), `commands.rs`
  (`buffer_close`), `mouse.rs` (`close_tab`), `pickers.rs`
  (`change_rows`, `ActionId::CloseBuffer`), `git_commit.rs`
  (`git_committed`), `window.rs` and `editor.rs` (`replace_preview`,
  left as they are).
- `crates/glyph-config/src/config.rs` (`Config`, `UserConfig`,
  `apply`), `crates/glyph/src/app.rs` (`apply_settings`).
- `crates/glyph-editor/tests/dashboard.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Trigger | Only when the close has no other tab to show and opens a fresh scratch. `close_buffer_of` reports that (`Ok(Closed::ToScratch)` vs `Ok(Closed::ToTab)`, or a `bool`) | The dashboard covers the whole panes area, so it fits only when nothing is left. With any other tab, falling back to it is still right |
| Which closes | User-facing closes call a shared `close_buffer_then_dashboard` style wrapper (name settled in code). Preview replacement and window-close preview cleanup call `close_buffer_of` directly and never show it | Closing a preview is housekeeping, not the user emptying the editor. A dashboard appearing while they open a file or close a window would be wrong |
| Commit message | Counts as user-facing: committing with nothing else open shows the dashboard | The user finished the last thing open. The same "nothing left" state as `:bc` |
| Buffer picker | Closing the last buffer from the picker shows the dashboard. `show_dashboard` closes the picker | The picker would only list the new scratch. The dashboard is the useful next screen |
| Closing the scratch itself | `:bc` on the only document (an unmodified scratch) shows the dashboard too. Repeating it rebuilds the dashboard, a no-op for the user | Same state: nothing open. It also makes `:bc` a way back to the dashboard |
| Linked windows | Only the window that ran the close shows it. Other windows end on the plain scratch as today | With no tab left, every view in every window falls back to the scratch. But `show_dashboard` forces normal mode and closes popups, which would interrupt someone working in another window who did not act |
| Splits | Kept. The dashboard draws over the panes, and `esc` / `n` returns to the splits on the scratch | Matches start-up behaviour. The layout is not the close's business |
| Config key | `dashboard-on-last-close`, `true` / `false`, default `true`, flat kebab-case like `restore-session` | Some users want the bare scratch (Helix, Neovim habit). Default on because it is the better next screen |
| Not an experiment | Lands as core behaviour | Maintainer's call. It reuses a core feature (change 054) and has an off switch |
| Version bump | Minor, untagged: `0.7.0` | Changes default behaviour users rely on (closing the last buffer gave a scratch to type in). Before 1.0 that is a minor bump with a **Breaking:** entry |

## Files created / modified

Created:

- `docs/plans/changes/116-dashboard-on-last-close.md` (this file)

Modified:

- `crates/glyph-editor/src/editor.rs` (`close_buffer_of` result, the
  setting and its setter, the wrapper)
- `crates/glyph-editor/src/typed.rs`, `commands.rs`, `mouse.rs`,
  `pickers.rs`, `git_commit.rs` (use the wrapper)
- `crates/glyph-config/src/config.rs` (key, default, merge, tests)
- `crates/glyph/src/app.rs` (`apply_settings`)
- `crates/glyph-editor/tests/dashboard.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md` (closing a buffer, Dashboard),
  `docs/architecture/config.md` (key table), `CHANGELOG.md`,
  `docs/roadmap.md`

## Phase A — Config

1. `dashboard_on_last_close: bool` in `Config` (default `true`),
   `Option<bool>` in `UserConfig`, merged in `apply`.
2. `Editor::set_dashboard_on_last_close`, called from
   `apply_settings`. The editor default is `true`.

## Phase B — Editor

1. `close_buffer_of` returns whether it fell back to a new scratch.
   Callers that ignore it keep compiling with `.ok()` / `?`.
2. A wrapper that closes and, on the scratch fallback with the setting
   on, runs `show_dashboard`. `close_buffer`, `close_tab`, the picker
   action and `git_committed` go through it.
3. `show_dashboard` runs after the views are settled, so `Under`
   records the scratch state and `settle_dashboard` does not close it
   at once.

## Phase C — Docs and check

1. editing-model.md (closing a buffer, the `show_dashboard` trigger
   list), config.md row, changelog, version, roadmap row, plan status.
2. `make ci`.

## Tests

- `:bc` on the last file: dashboard shown, normal mode, the focused
  view on an empty scratch. `esc` leaves the scratch.
- `:bc` with another tab: that tab shows, no dashboard.
- `:bc!` on the last modified file: dashboard. `:bc` without `!`:
  `Unsaved`, no dashboard, nothing changes.
- `:bc` on the only (scratch) document: dashboard.
- Two splits on one file, `:bc`: dashboard over both, layout kept.
- `close_tab` and the picker's close on the last buffer: dashboard
  (the picker closed).
- A commit closing the last open document (its message): dashboard.
- Opening a file over a preview, or closing a window with a preview:
  no dashboard.
- Two linked windows on one file, `:bc` in the first: the dashboard
  shows in the first only, the second on the scratch keeps its mode.
- `dashboard-on-last-close = false`: every case above ends on the bare
  scratch as today.
- Config: default `true`, `false` parses, a non-bool reports
  `dashboard-on-last-close: …`.
- `make ci`.

## Definition of done

- Closing the last buffer by any user-facing close shows the dashboard
  in that window. `dashboard-on-last-close = false` keeps today's bare
  scratch.
- Version `0.7.0`, `CHANGELOG.md` `## [0.7.0] - <date> (untagged)`:
  - **Changed**: "**Breaking:** closing the last open buffer (`:bc`, a
    tab's middle click, the buffer picker, a commit closing its
    message) shows the start dashboard instead of an empty scratch."
  - **Added**: "`dashboard-on-last-close` in `config.toml`; `false`
    keeps the empty scratch after closing the last buffer."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `Under` must be taken after `close_buffer_of` has settled every view
  and cleared `pending`. If not, the next key closes the dashboard.
- `git_committed` lands from a request. The binary calls
  `settle_dashboard` after it lands, so the dashboard must be shown
  inside `git_committed`, after the close, not before.
- The picker action runs while the picker is open. `show_dashboard`
  closes popups, so the picker code after the close must not reopen or
  refresh it. Check `change_rows`' tail.
- A muscle-memory key right after `:bc` hits a dashboard row. `q` runs
  `:quit-all`, which quits when nothing is unsaved. Accepted: it is a
  normal quit, and the setting turns the dashboard off.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `show_dashboard` closes the picker | The buffer picker's close action closes the picker itself, then shows the dashboard; `show_dashboard` is unchanged | `close_popups` closes only hover, completion and signature popups, not the picker. Closing it in the action keeps `show_dashboard` from closing pickers opened over the dashboard by its own rows |
| A test closing a window with a preview | No such test; the preview replacement test asserts no dashboard | A preview closes only while no view shows it, so another tab is always left and the scratch fallback cannot happen there. Both paths call `close_buffer_of`, which never shows the dashboard |

## Status

Planned 2026-11-15. Done 2026-11-15 in 0.7.0 (untagged):
`close_buffer_of` returns whether it fell back to a new scratch;
`close_buffer_by_user` and `dashboard_after_last_close` show the
dashboard for user-facing closes. `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
| Dashboard in other linked windows on the same close | Would interrupt a window whose user did not act | A follow-up change, if it is asked for |
