# Change 090 Implementation Plan — Dashboard row for the file explorer

The start dashboard's menu gets a row `e` File explorer that opens the
explorer of change [073](073-file-explorer.md) on the project root,
shown only while the experiment `explorer` is on.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#dashboard)
(menu rows, keys, running a row),
[editing-model.md](../../architecture/editing-model.md#explorer) and
[config.md](../../architecture/config.md#experimental-features).

## Scope recap

In scope:

- A menu row `e`, label `File explorer`, running `exp_explorer_root`
  as the palette runs it, placed after `f` Find file.
- The row is in the menu only while `explorer` is on; off, the menu
  is the five rows it is today.
- Its keys column as for every registered command: its normal-mode
  binding in the live keymap, empty while unbound (the default).
- Tests, docs, changelog, version.

Out of scope:

- A default key for the explorer (experiments bind none).
- `exp_explorer` (the focused document's directory): on the dashboard
  the focused document is a scratch without a path, so it would open
  the working directory; `exp_explorer_root` opens the root or where
  the explorer was left last.
- Dashboard layout or other rows.

## Sources of truth

- `crates/glyph-editor/src/dashboard.rs` (`MENU`, `Menu`,
  `show_dashboard`, `bound_keys`).
- `crates/glyph-editor/src/explorer.rs` (`explorer_root`),
  `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS`).
- `crates/glyph-editor/tests/dashboard.rs`,
  `crates/glyph-ui/tests/scene.rs` (dashboard snapshots).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Command | `exp_explorer_root` | On the dashboard there is no document directory to start from; the root, or the spot left last, is where browsing a project starts |
| Key | `e` | Free on the dashboard (`f o p n q` and `1`–`9` taken); `e` for explorer, as yazi and Neovim dashboards use it |
| Place | Second row, after Find file | Both find files; New file and Quit stay last |
| Gate | A new `Menu::Experimental(experiment, command)` kind; `show_dashboard` leaves the row out while the experiment is off | The menu must not offer a command `Editor::run` refuses; the gate is data in `MENU`, so a promotion turns it into `Menu::Registered` |
| Experiment | Part of `explorer`, no new experiment; keeping it is decided with `explorer` | The row is only a way into the explorer |
| Version bump | Patch, untagged: `0.4.6` if it lands next | Changes an experiment, off by default (process: patch at any version) |

## Files created / modified

Created:

- `docs/plans/changes/090-dashboard-explorer-row.md` (this file)

Modified:

- `crates/glyph-editor/src/dashboard.rs` (`MENU`, `Menu`,
  `show_dashboard`)
- `crates/glyph-editor/tests/dashboard.rs`
- `crates/glyph-ui/tests/scene.rs` and a snapshot, if a dashboard
  scene with the experiment on is worth one
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md` (Dashboard), `CHANGELOG.md`,
  `docs/roadmap.md`

## Phase A — Code

1. `Menu::Experimental("explorer", "exp_explorer_root")` row in `MENU`
   after Find file.
2. `show_dashboard` filters it on `self.experiment(name)`, building
   it otherwise as `Menu::Registered`.

## Phase B — Docs and check

1. Dashboard section, changelog, version, roadmap row, plan status.
2. `make ci`.

## Tests

- Experiment off: the menu is the five rows as today, `e` passes to
  the keymap.
- Experiment on: six rows, the second `e` File explorer with
  `Run::Registered("exp_explorer_root")`; `e` opens the explorer over
  the dashboard (a `Request::ListDir` for the root); a binding in the
  user keymap shows in its keys column.
- `make ci`.

## Definition of done

- With `[experimental] explorer = true` the dashboard lists `e` File
  explorer and choosing it opens the explorer; off, nothing changes.
- Version bumped one patch, `CHANGELOG.md` `## [x.y.z] - <date>
  (untagged)` under **Added**: "**Experimental:** with `[experimental]
  explorer = true`, the start dashboard lists `e` File explorer."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- The dashboard closes when the panes under it change; the explorer
  over it must leave them alone until a file opens (073 covers opening
  over the dashboard).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `docs/architecture/config.md` not listed | Its `explorer` experiment row names the dashboard row | The experiment table lists what each experiment does |

## Status

Planned 2026-11-13. Landed 2026-11-13 as 0.4.6 (untagged). No scene
snapshot with the experiment on: the row draws as every menu row, and
the editor tests cover which rows the menu holds.

| Deferred | Why | Where it would go |
|---|---|---|
| Default keys `space e` / `space E` | Experiments bind no key | 073's promotion change |
