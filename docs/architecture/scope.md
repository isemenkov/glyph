# Scope

Glyph is a custom-drawn desktop editor: own window (`winit`), GPU
rendering (`wgpu`), own text pipeline (`cosmic-text`). It does not run
in a terminal. Wayland only, Linux only; the compositor it is built for
and tested on is [Locus](https://github.com/isemenkov/locus) (protocol
list in [render.md](render.md#locus-protocols)). Research mentions of
X11, macOS, Windows, Hyprland and Sway do not apply.

Editing model: Helix-style selection-first modal editing
(select, then act; multiple selections native), with Emacs-inspired
concepts from the [custom-drawn research](../research/Architecting%20a%20Stable%2C%20Low-Maintenance%20Custom-Drawn%20Editor_%20A%20Synthesis%20of%20Emacs%20Concepts%20and%20Helix%27s%20Modal%20Model%20in%20Rust.markdown).

## Taken from the terminal blueprint

The [terminal blueprint](../research/A%20Solo%20Developer%27s%20Guide%20to%20Building%20a%20Stable%2C%20Maintainable%20Terminal%20Editor_%20An%20Architectural%20Blueprint%20in%20Rust.markdown) is used only for its editing model,
feature priorities and phasing. Overridden there:

| Terminal blueprint | Glyph | Why |
|---|---|---|
| `ratatui` + `crossterm` rendering | `winit` + `wgpu` + `cosmic-text` | Not a terminal editor |
| `tokio` runtime | `smol` workers, UI thread owns state | Custom-drawn research; one small runtime |
| GUI / GPU backend is an anti-pattern | GUI / GPU is the core | Opposite requirement |
| Single crate, modules | Workspace of crates | Pure crates testable in isolation |
| `config-rs` | `toml` + `serde` | Fewer layers; see [config.md](config.md) |

## Feature priorities

- **Must:** modal editing (normal, select, insert), rope buffer,
  selection-first keymap, multiple selections, undo tree, search and
  replace, Tree-sitter highlighting, fuzzy file picker, splits.
- **Should:** LSP (diagnostics, hover, go-to-definition, completion),
  auto-pairs, surround, marks, sessions.
- **Could:** file tree panel, snippets, pipe selection through shell
  commands, recent projects (change
  [052](../plans/changes/052-recent-projects.md); switched to in place
  since change [157](../plans/changes/157-switch-project-in-place.md)),
  a start dashboard
  (changes [053](../plans/changes/053-start-dashboard.md),
  [054](../plans/changes/054-dashboard-core.md)), Git (diff signs and
  hunks, changed files, diff viewer, read-only branch log; change
  [055](../plans/changes/055-phase-5-git.md)); SQL as a language
  (highlighting, indentation, folding; change
  [185](../plans/changes/185-sql-language.md)).
- **Coding agents** the user has installed, Claude Code first:
  conversations, reviewing what they changed and sending comments back
  (change [339](../plans/changes/339-research-agents.md), built from change
  348 on, core since change
  [372](../plans/changes/372-agents-core.md)).
- **Not:** scripting/plugin runtime, AI completion and chat of Glyph's
  own, debugger (DAP), embedded terminal, theme picker with live
  preview, middle-click paste of the primary selection (decided in
  change [265](../plans/changes/265-ideas-not-wanted.md)), database
  tools. Connections, consoles, result grids and schema trees were phase
  6 (change [078](../plans/changes/078-phase-6-databases.md)) and moved
  to Querion, a separate application, in change
  [236](../plans/changes/236-databases-to-querion.md).

Settled: no scripting; both research docs agree (custom-drawn research,
"Configuration and Extensibility Decision"). See [config.md](config.md).
