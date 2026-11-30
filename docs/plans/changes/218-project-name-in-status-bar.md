# Change 218 Implementation Plan — the project's name in the status bar and window title

Request: with several Glyph windows open on different projects it is
hard to tell which project each window shows. Show the open project's
name in the status bar.

Today the status bar shows the mode, the file (relative to the working
directory), its marks and the branch; nothing names the project. The
window title is `Glyph` (`Glyph — <host>` in a remote Glyph), so the
taskbar and the window switcher cannot tell the windows apart either.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md#component-trait)
(`StatusBar`), [editing-model.md](../../architecture/editing-model.md)
(project root, switching project, change
[157](157-switch-project-in-place.md)) and [remote.md](../../architecture/remote.md)
(window title).

## Scope recap

In scope:

- `Editor::project_name()`: the last component of the project root
  (`walk::project_root`, or the host's in a remote Glyph), lossy UTF-8;
  `None` when the root is empty, `/` or the home directory, as the
  recent projects' rule (`project::under_root`) treats those as no
  project.
- Status bar of the focused view: the name after the mode, before the
  file, two spaces each side as the other left parts:
  `NOR  glyph  src/main.rs ●  master`. Same color as the rest of the
  left text. Views without focus stay as now (file and position).
- Window title: `<name> — Glyph`, in a remote Glyph
  `<name> — Glyph — <host>`; `Glyph` / `Glyph — <host>` without a
  name. Every OS window of the process (linked windows included) gets
  it when it opens, and all of them are retitled when the project
  changes (switching project, a remote Glyph's root found on the host).

Out of scope:

- A config key to hide the name or change its place: none asked; the
  segment is short and only on the focused view.
- Showing the full path (`~/code/glyph`): the dashboard and recent
  projects already do; the basename is what tells windows apart.
- Breadcrumbs: unchanged (they show directories from the project root).

## Sources of truth

- `crates/glyph-ui/src/status_bar.rs`: `StatusBar::texts`.
- `crates/glyph-editor/src/editor.rs`: `set_directories`,
  `project_root`, `home`, `root_label`.
- `crates/glyph/src/project.rs`: `under_root` (empty, `/`, home are no
  project).
- `crates/glyph/src/app/ssh.rs`: `App::title`;
  `crates/glyph/src/app.rs`: `App::open` (`with_title`), the project
  switch (`set_directories` after `set_current_dir`).
- `docs/architecture/ui.md` (`StatusBar`, components table),
  `docs/architecture/remote.md` (window title).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer's answer) | Small, always useful with more than one window |
| Where in the status bar | Left, after the mode, focused view only (maintainer's answer) | Seen first, before the file; the project is the same for every view of the process, so once per window is enough |
| What is shown | Basename of the project root | Short; what users call the project. Two projects with one basename stay ambiguous, accepted (the dashboard shows full paths) |
| No project | `$HOME`, `/`, an empty root show nothing | Same rule the recent projects use; `ixaker` in the bar would read as a project |
| Color | Same as the left text, inside its shaped line | Keeps one shaped line; the branch is shown the same way |
| Window title too | Yes (maintainer's answer): `<name> — Glyph` | Taskbar and window switcher are where windows are told apart; name first so it survives truncation |
| Where the name lives | `Editor::project_name()` in `glyph-editor` | Pure crate, unit-testable; the status bar and the title use one rule |
| Version bump | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

- `crates/glyph-editor/src/editor.rs`: `project_name()`, its tests.
- `crates/glyph-ui/src/status_bar.rs`: the name in the left text; doc
  comment.
- `crates/glyph-ui/tests/scene.rs` (status bar tests): the name shown,
  not shown for `$HOME` / no root, not shown unfocused.
- `crates/glyph/src/app/ssh.rs`: `App::title` with the name; unit
  test of the four forms.
- `crates/glyph/src/app.rs`: retitle every running and parked OS
  window after the project changes.
- `docs/architecture/ui.md`, `docs/architecture/remote.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phases

1. `Editor::project_name` and tests
   (`docker compose run --rm dev cargo nextest run -p glyph-editor`).
2. Status bar left text and tests (`-p glyph-ui`).
3. Window title and retitling on change (`-p glyph`, `title` tests);
   checked by hand: two windows on two projects, a switch, a remote
   Glyph.
4. Docs, changelog, version; `cargo clippy` of the three crates; the
   full check is left to the `CI` workflow.

## Tests

- `project_name`: a git root (`/p/glyph` → `glyph`), a non-UTF-8 name
  (lossy), empty, `/`, the home directory, home unset.
- Status bar: `NOR  glyph  main.rs` with a root; unchanged text with no
  root and with root = home; an unfocused view without the name.
- `title`: name and no name, local and remote.
- Existing status bar tests unchanged (they set no root).

## Definition of done

- [x] The focused view's status bar shows the project name after the
  mode; none for no project.
- [x] Window titles `<name> — Glyph` (and `— <host>` remote), updated
  on every window when the project changes.
- [x] Tests above pass; clippy clean for the changed crates.
- [x] `ui.md`, `remote.md` updated.
- [x] Root `Cargo.toml` at the next patch; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with `### Added` (the status bar
  and the window title show the project's name).
- [x] Roadmap row updated; incremental cache cleared.

## Open risks to watch during implementation

- A remote Glyph learns its root after the window opens; the retitle
  must follow that too, not only the local switch.
- Narrow panes: the left text gets longer; check the existing clipping
  still keeps the right side readable.
- `set_title` on parked windows: check winit accepts it on a window not
  being drawn.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `project_name` leaves out "the home directory" | The local home, or in a remote Glyph the host's: `Remote::home` and `Editor::set_remote_home`, set when the target is placed | The editor knew only the local home, so a remote Glyph opened at the host's home would show the user's name |
| Existing status bar tests unchanged | Five scene snapshots that set a project root now show its name (`tmp`, `w`, `glyph`, `x`) | Those cases set a root; only the cases without one stay as they were |
| Phase 3 checked by hand (two windows, a switch, a remote Glyph) | Not checked by hand; covered by the `title` unit test and the retitle calls after both `set_directories` calls | No display in the dev container |

## Status

Implemented in 0.12.7 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
