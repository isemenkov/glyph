# Change 242 Implementation Plan — `Editor` state in sub-structs

Phase C of the refactor program in change
[239](239-refactor-program.md#phase-c--editor-state-in-sub-structs):
`Editor` has ~90 fields, almost all `pub(crate)`, reachable from 41
`impl Editor` files, so no reader can tell which module owns which
state. Group the fields into sub-structs with private fields, each
owned by one module. No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#editor-state)
and change [240](240-editor-module-folders.md) (folders exist).

## Scope recap

In scope:

- New sub-structs, fields moved into them, field visibility reduced to
  the sub-struct's module, accessors or methods where other modules
  read or write them.
- `editing-model.md#editor-state` rewritten to list the sub-structs.

Out of scope:

- Moving `Editor` methods between files (phase D).
- Changing what any state means, its type or its initial value.
- `RefCell` caches stay `RefCell` (they are filled during `&self`
  rendering); only their place changes.

## Sources of truth

- `pub struct Editor` in `editor.rs` at 14b9f8e (field list below);
  re-read at implementation time, fields added since go to the
  matching group.
- Change 239 risk: a borrow conflict is fixed by a narrower method,
  never by `RefCell`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| `Settings` (`editor/settings.rs`) | `auto_pairs`, `soft_wrap`, `code_blocks`, `tab_width`, `dashboard_on_last_close`, `jump_labels`, `search_labels`, `primary_selection`, `color_preview`, `breadcrumbs`, `auto_format`, `experiments`, `theme_name`, `theme_names`, `panel_settings`, `scan_limit` | Values set from config and read everywhere: read-only accessors, one `apply` from config |
| `Project` (`project.rs`, existing module) | `working_dir`, `project_root`, `home`, `projects`, `hidden_projects`, `project_head`, `remote`, `ssh_hosts` | Where the editor is and what it is connected to |
| `Histories` (`editor/history.rs`) | `history`, `search_history`, `recent_commands`, `registers`, `next_paste`, `offered`, `last_motion`, `last_label_pair`, `marks` | Things recalled later; session save reads them through one method |
| `ViewCaches` (`editor/caches.rs`) | `highlighted`, `inlaid`, `blocked`, `measure`, `blocks_generation`, `problem_cache` | Derived, rebuildable per view; one `forget(view)` replaces scattered removals |
| `GitStates` (`git.rs`) | `git_status`, `commit_files`, `git_commit`, `git_reword`, `git_sync`, `git_branch`, `git_conflict`, `log_loads` | One field per git feature today; each feature module keeps its own state type and gets `&mut` through `GitStates` |
| `Serials` (`editor/serials.rs`) | `generation`, `hits_serial`, `colors_serial`, `diagnostics_serial`, `popup_seq`, `focus_count`, `next_shown`, `next_document`, `next_view`, `next_window`, `next_picker` | Counters with one rule (increase, never reuse): methods `next_*` instead of `+= 1` at call sites |
| Stays on `Editor` | `window`, `parked`, `typing`, `documents`, `views`, `registry`, `keymap`, `requests`, `pickers`, `file_ops`, `query`, `inline_diagnostics`, `inline_shown`, `colors_shown`, `languages`, `language_names`, `restoring`, `activities`, `server_messages`, `servers`, `loading`, `asks`, `locations`, `explorer_taken`, and the six sub-structs | Core state or one feature's single field; under the 30-field target |
| Visibility | Sub-struct fields private; `Editor`'s sub-struct fields `pub(crate)` | Ownership shows in the type; disjoint borrows of two sub-structs still work |
| Order | One sub-struct per commit inside the change | Each commit builds and tests alone; easy to bisect |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: `Editor` state grouped by owner." | Program definition of done |

## Files created / modified

- Created: `crates/glyph-editor/src/editor/{settings,history,caches,serials}.rs`.
- Modified: `editor.rs`, `project.rs`, `git.rs` and the `impl Editor`
  files using moved fields; `glyph-editor/tests` only if a test reads a
  field through a `#[cfg(test)]` accessor.
- `docs/architecture/editing-model.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — `Serials`, `Settings`

Smallest blast radius first: counters and config values.

## Phase B — `Histories`, `ViewCaches`

## Phase C — `Project`, `GitStates`

## Phase D — docs, version

## Tests

No assertion changes. Locally per commit: `cargo nextest run -p
glyph-editor`; at the end `-p glyph-ui -p glyph`, `make lint`,
`make bench` `typing` against a baseline taken before phase A (no
regression beyond noise). Full check left to `CI`.

## Definition of done

- `Editor` under 30 fields; no new `pub(crate)` field; sub-struct fields
  private.
- Tests pass unchanged, no new warnings, bench within noise.
- `editing-model.md#editor-state` lists the sub-structs.
- Version next patch, changelog line, roadmap rows.

## Open risks to watch during implementation

- Methods holding `&mut self.documents` while touching a moved field
  now need the sub-struct passed explicitly; prefer splitting the
  method over cloning.
- Session save/restore reads many fields: keep the on-disk format
  identical (session tests and `SESSION_VERSION` untouched).
- Field list may have grown since 14b9f8e: classify new fields with the
  rules above, record in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Editor` under 30 fields | 30 fields | The plan's own "Stays on `Editor`" list (24) plus the six sub-structs is 30; no field outside the groups was left to move without misplacing it. Maintainer asked for the best option |
| `Settings`: one `apply` from config | Private fields with getters and setters; `Editor`'s public per-value setters stay | An `apply` would change the binary's config code and the public API, outside the files list; several setters act on a change (rewrap, block edges, colors, search labels) |
| `ViewCaches`: one `forget(view)` replaces scattered removals | `forget()` drops everything but the measure; no per-view `forget` | No per-view removals exist: the maps drop closed views on their next fill, which `each_view_keeps_its_own_highlights_until_it_closes` asserts. `forget` replaces the four clears of `leave_project` (problem cache included) |
| `GitStates`: each feature gets `&mut` through `GitStates` | Fields private to `git`; the feature modules under it use them directly, others call `GitStates::leave` | Rust privacy lets a module's children read its private fields, so no accessors are needed; `leave` replaces seven lines of `leave_project` |
| One sub-struct per commit | No commits; each sub-struct built and checked in turn | Commits wait for an explicit request |
| `make bench` `typing` against a baseline | Not run | Maintainer decision (2026-12-09): benches run once the 239 program is done, as `glyph-bench` reads `editor.rs`, which phases change |
| Counters raised at call sites through `next_*` | Also `Serials::peek_view` / `skip_views_to` | Session restore numbers views before it knows the layout is kept; ids stay unused when it gives up, as before |
| Moved fields keep their names | `Settings::panels`, `Project::{root, hidden, head}`, `Histories::{commands, searches}`, `GitStates::{status, commit, …}` | Names inside the owner drop the owner's prefix; clippy's `struct_field_names` refuses `panel_settings` in `Settings` |
| Methods stay in place | `note_command` moved from `pickers.rs` to `Histories`; the explorer's `next_id` wrapper removed | Each only touched the moved state |

## Status

done (0.13.5, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| `Lsp`-fed state (`inline_diagnostics`, `servers`, `asks`, `loading`) as one `LspStates` | Several are read by rendering on every frame; group once phase D shows their users | Phase D's plan, if the seams are clear |
