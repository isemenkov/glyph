# Change 239 Implementation Plan — refactor program for a readable code base

The maintainer asks for a refactor plan from an analysis of the whole
code base: the code should be easy to understand and to support. This
plan records the analysis and orders the refactors into phases. It
changes no code itself; each phase is implemented as its own change
with its own plan (next free number when reached), which links back
here.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md),
[concurrency.md](../../architecture/concurrency.md),
[editing-model.md](../../architecture/editing-model.md#editor-state) and
[lsp.md](../../architecture/lsp.md).

## Analysis

Measured at 14b9f8e (0.13.2): 222 k lines of Rust in 12 crates. The
layering in `workspace.md` holds: pure crates do no I/O, edges point
downward, `glyph-core`, `glyph-syntax`, `glyph-lsp`, `glyph-git`,
`glyph-remote`, `glyph-render` and `glyph-config` are well cut and
need no structural work. The cost sits in three places.

### 1. Three god objects

| Type | File | Size |
|---|---|---|
| `Editor` (`glyph-editor`) | `editor.rs` 5 746 lines, one `impl` of ~3 900 lines; 40 more `impl Editor` blocks in other files | ~90 fields, almost all `pub(crate)`, mixing settings, counters, caches, history, project and 8 git states |
| `App` (`glyph`) | `app.rs` 5 381 lines, one `impl` of ~3 400 lines | 103 fields; `requests` 164 lines, `job` 142, `finished` 109, `job_kind` 155 |
| `Lsp` (`glyph`) | `lsp.rs` 5 747 lines, one `impl` of ~2 700 lines | server processes, document sync, multi-server gather/merge, answer conversion, roots and position conversion in one file |

Any field of `Editor` is reachable from any of its 41 `impl` files, so
a reader cannot tell which module owns which state. 17
`#[allow(clippy::too_many_lines)]` mark the longest functions.

### 2. Shotgun surgery on the request path

`Request` (`glyph-editor/src/request.rs`) is one flat enum of 87
variants. A request is matched in `App::requests`, `App::job`,
`job_kind` (via `Outcome`), `activity::shown` (123 arms) and
`app/ssh.rs::route` (98 arms). Adding or changing one git feature
(e.g. reword) touches `request.rs`, `editor.rs`, `app.rs` (13 places),
`activity.rs` (6), `app/ssh.rs` (2) plus the feature's two own
modules. Each match is exhaustive (change 235), which is correct, but
the arms of one feature are scattered over five files.

### 3. Flat module trees

`glyph-editor/src` has 87 files side by side, `glyph/src` 57. Feature
families are visible only by prefix: 12 `git_*` files in
`glyph-editor`, 10 in `glyph`; file and disk workers (`disk`, `file`,
`file_op`, `list_dir`, `walk`, `watch`, `trash`) and LSP-fed editor
features (`completion`, `signature`, `inlays`, `inline_diagnostics`,
`colors`, `symbols`, `workspace_edit`, `format`) are spread through
the list.

### Smaller findings

- 23 of 72 test files in `glyph-editor/tests` build their own
  `editor()` / `editor_with()` instead of the shared `tests/common`.
- `editor.rs` and `app.rs` keep 66 and 25 tests inline at the bottom
  of the file, adding to their length; `lsp.rs`, `recovery.rs` and
  `session.rs` already use `<module>/tests.rs`.
- Docs: `workspace.md` says `glyph-ui` reaches `glyph-config` and
  `glyph-syntax` only as dev-dependencies; its manifest also has
  `glyph-git` and `glyph-remote` there. Fixed in phase A.
- No map from feature to files: a new reader learns where a git
  feature lives only by grepping.

Not a problem: 114 `#[allow(clippy::unnecessary_wraps)]` follow the
uniform command signature; casts allowed in rendering are deliberate.

## Scope recap

In scope: structure only. Module layout, splitting the three god
objects, grouping the request path by domain, shared test fixtures, a
code map in the docs. Every phase keeps behaviour, config keys,
commands, keybindings, messages and on-disk formats unchanged.

Out of scope:

- Behaviour changes, new features, performance work.
- Splitting `glyph-editor` into more crates (see deferrals).
- Renaming public commands or config.
- Rewriting algorithms inside modules that are already well cut
  (`glyph-core`, `glyph-syntax`, `glyph-lsp`, `glyph-git`,
  `glyph-render`).

## Sources of truth

- The code at 14b9f8e; sizes above from `wc -l` and `grep`.
- [workspace.md](../../architecture/workspace.md#crates) for layering,
  [concurrency.md](../../architecture/concurrency.md) for the
  request/outcome flow between `Editor` and `App`.
- Change [235](235-database-connect-routed.md): exhaustive request
  dispatch stays.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| One change or many | This plan is docs-only; each phase below lands as its own change with its own plan, version bump and `CI` run | A 20 k-line diff cannot be reviewed; one phase per change keeps each reviewable, bisectable and revertable |
| Order | Moves first (A, B), then state grouping (C), then splits of the big impls (D, E, F), then fixtures and docs (G, H) | Pure file moves make later diffs show real changes, not moves; grouping `Editor` fields first gives D its seams |
| Request shape | Nested domain enums: `Request::Git(GitRequest)`, `Request::Lsp(LspRequest)`, `Request::File(FileRequest)`, … each with its own `route`, `shown` and handler in one module per domain | Keeps exhaustive matching (change 235) while putting a feature's arms in one file; the alternative of keeping the flat enum and only moving arms leaves five files to touch per feature |
| `Editor` state | Sub-structs with private fields and methods: `Settings`, `Project`, `Histories`, `ViewCaches`, `GitStates`, `Serials` | Readers see who owns what; the borrow checker allows disjoint borrows of sub-structs, which a flat struct of `pub(crate)` fields hides |
| Inline tests | Move to `<module>/tests.rs` as `lsp.rs` already does | Same convention everywhere; file length shows code, not tests |
| Mutation and blame | Each move phase is pure `git mv` plus `mod` paths; update `exclude_re` in `.cargo/mutants.toml` and doc paths in the same change | Keeps `git log --follow` working and excluded mutants excluded |
| Version bump | This plan: none (docs-only). Each phase: next patch, untagged | Refactor, no user-visible change (`process.md` versioning table) |

## Files created / modified

This change: `docs/plans/changes/239-refactor-program.md` (new),
`docs/roadmap.md` (row).

Per phase (in its own plan): see each phase.

## Phase A — module folders in `glyph-editor`

Group by feature with `git mv`, no code change beyond `mod` and `use`
paths:

- `git/`: `git`, `git_branch`, `git_commit`, `git_commit_files`,
  `git_conflict`, `git_diff`, `git_log`, `git_reword`, `git_status`,
  `git_sync`, `git_tree`, `explorer_git`.
- `lsp/`: `completion`, `completion_style`, `signature`, `inlays`,
  `inline_diagnostics`, `colors`, `symbols`, `workspace_edit`,
  `format`, `diagnostic`, `server_messages`.
- `panels/`: `panel`, `panels`, `problems`, `locations`, `dock`.
- `edit/`: `motion`, `object`, `object_scan`, `surround`, `move_text`,
  `indent`, `pairs`, `select`, `words`, `snippet`, `label`, `jump`.
- `editor.rs` inline tests → `editor/tests.rs`.
- Fix the `workspace.md` dev-dependency line for `glyph-ui`.

## Phase B — module folders in `glyph`

- `git/`: `git`, `git_branch`, `git_commit`, `git_commit_files`,
  `git_conflict`, `git_diff`, `git_log`, `git_reword`, `git_status`,
  `git_sync`.
- `files/`: `disk`, `file`, `file_op`, `list_dir`, `walk`, `watch`,
  `trash`, `preview`.
- `app.rs` inline tests → `app/tests.rs`.

## Phase C — `Editor` state in sub-structs

Move fields into the sub-structs named in Decisions, fields private to
the sub-struct's module, accessors where other modules read them.
`Editor` keeps documents, views, windows, registry, keymap, requests
and the sub-structs. Target: under 30 fields on `Editor`, no new
`pub(crate)` field.

## Phase D — split `editor.rs`

Move the methods of the 3 900-line `impl Editor` next to the state
they use, into `editor/{documents,views,input,prompt,highlight,
search}.rs`. Target: no file in `glyph-editor/src` over 2 000 lines,
`editor.rs` under 800.

## Phase E — split `lsp.rs`

`lsp/{servers,documents,gather,answer,roots,convert}.rs`: process
lifecycle and crash handling; `didOpen`/`didChange` sync; multi-server
gather, forward and merge; `Answer` building; root discovery and root
options; position, range and change conversion. `Lsp` keeps its fields
and public methods. Target: no file over 1 500 lines.

## Phase F — request path by domain

1. Nest `Request` into domain enums (`Git`, `Lsp`, `File`, `Search`,
   `Remote`, `Session`, `Ui`), the same for `Outcome` in `glyph`.
2. One module per domain in `glyph/src/app/` holding that domain's
   `requests`, `job`, `finished`, `job_kind`, `activity::shown` and
   ssh `route` arms; `App` fields used by one domain move into that
   domain's controller struct.
3. `App::requests`, `App::finished`, `activity::shown`, `ssh::route`
   become one arm per domain.

Target: adding a git request touches `glyph-editor/src/git/` and
`glyph/src/app/git.rs` only; `App` under 40 fields; the 17
`too_many_lines` allows down to the test and render ones.

May split into two changes (enum nesting, then controllers) if the
diff is too large to review.

## Phase G — shared test fixtures

Builders in `glyph-editor/tests/common` (`editor()`,
`editor_with(text)`, `editor_in(mode, marked)`) replace the 23 local
copies. No test changes what it asserts.

## Phase H — code map

`docs/architecture/code-map.md`: for each feature family, its files in
each crate and the request/outcome it uses; linked from
`docs/architecture/README.md` and `CLAUDE.md`'s docs index line.
Updated by every later change that moves a feature.

## Tests

Each phase is behaviour-preserving: the full existing suite (unit,
property, scene snapshots in `glyph-ui/tests/scene.rs`, `ci/test.sh`)
passes unchanged, no snapshot updated, no test assertion edited except
paths in `use` lines. Phases C–F also check `make bench` against the
baseline for `typing` (no regression over noise), since state access
patterns change on the hot path.

## Definition of done

For this plan: plan and roadmap row written, approved. For the
program: phases A–H landed as their own changes, targets above met,
`code-map.md` matches the tree, each phase with its own version and
changelog line (`### Changed` — "Internal: …").

## Open risks to watch during implementation

- Moves break doc links and `exclude_re` paths in
  `.cargo/mutants.toml`: grep both in each move phase.
- Phase F touches every request; merge conflicts with feature work in
  flight. Land it in a quiet window, one domain per commit.
- Sub-structs in C can surface borrow conflicts that a flat struct
  allowed through `&mut self`; the fix is a narrower method, not
  `RefCell`.
- Mutation baseline: moved code keeps its mutants; the next run after
  phase F may report renamed functions as new. Not a reason for a run
  inside the program.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Editor` under 30 fields | 30 | One short; grouping the state language servers feed was deferred in [242](242-editor-state-substructs.md) |
| `make bench` `typing` in phases C–F | Not run | Maintainer decision (2026-12-09): benches run once the program is done |

## Status

done; phases A–H landed as 240–248 and 250. `App` has 37 fields,
`editor.rs` 500 lines, 13 `too_many_lines` allows are left (17 before).
The `typing` bench comparison is still to run.

Phase plans: A [240](240-editor-module-folders.md),
B [241](241-app-module-folders.md), C [242](242-editor-state-substructs.md),
D [243](243-split-editor-rs.md) and [250](250-split-popup-explorer.md), E [244](244-split-lsp-rs.md),
F [245](245-requests-by-domain.md) and [246](246-app-domain-controllers.md),
G [247](247-shared-test-fixtures.md), H [248](248-code-map.md).

| Deferred | Why | Where it would go |
|---|---|---|
| Split `glyph-editor` into several crates (e.g. `glyph-editor-git`) | Needs phases C and D first to know the seams; compile-time gain unmeasured | A follow-up plan after phase F, with build-time numbers |
| Split `glyph-ui/src/picker.rs` (1 982) and `pane.rs` (1 853) | Under the 2 000-line target; no ownership confusion found | If they grow past it |
