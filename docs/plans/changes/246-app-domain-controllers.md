# Change 246 Implementation Plan — `App` domain controllers

Phase F, part 2, of the refactor program in change
[239](239-refactor-program.md#phase-f--request-path-by-domain): after
change [245](245-requests-by-domain.md) nests requests and outcomes by
domain, move each domain's arms (`requests`, `job`, `finished`,
`job_kind`, `activity::shown`, `ssh::route`) and the `App` fields only
that domain uses into one module per domain under `glyph/src/app/`.
`App` (103 fields, `app.rs` 5 381 lines) shrinks to the event loop,
windows and wiring. No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md),
changes [241](241-app-module-folders.md) and [245](245-requests-by-domain.md).

## Scope recap

In scope:

- `app/{git,lsp,file,search,syntax,remote,session,ui}.rs`, each with a
  controller struct holding the domain's `App` fields and functions
  `request`, `job`, `finished`, `job_kind`, `shown`, `route`.
- `App::requests`, `App::job`, `App::finished`, `job_kind`,
  `activity::shown`, `ssh::route`: one arm per domain delegating.
- Removing `#[allow(clippy::too_many_lines)]` from functions that drop
  under the limit.

Out of scope: worker modules' internals (`git/`, `files/`, `lsp/`),
rendering, window and input handling in `App`.

## Sources of truth

- `App` fields at 14b9f8e: `started forced workers text gpu running
  shown parked focused unopened window_tokens ui_options blink editor
  compositor modifiers pointer pointer_on scroll_lines ime key_at
  profile fatal disk log quitting clipboard paste_deadline recovery
  found held_offer opening finder indexes ranker previewer preview_stop
  listings parses lsp laravel git git_log git_status git_commit
  git_reword git_sync git_branch git_conflict saver quit_write
  activation instance joined_tokens launch switch logo config backend
  remote loader restoring followed saves spin` (top-level list; re-read
  at implementation).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| Controller shape | `struct GitDomain { git, git_log, git_status, git_commit, git_reword, git_sync, git_branch, git_conflict }` etc., field `App::git: GitDomain`; handlers take `&mut self` plus a narrow context (`&mut Editor`, worker handles, proxy) passed by `App` | Controllers own their state; context passed explicitly shows each domain's dependencies |
| Shared context | `struct Ctx<'a> { editor, workers, proxy, remote }` built per call by `App` | Avoids each domain borrowing all of `App`; no `Rc<RefCell>` |
| `activity::shown` and `ssh::route` | Domain arms move to the domain module as `fn shown(&GitRequest, host) -> Shown` and `fn route(&GitRequest) -> Route`; `activity.rs` and `ssh.rs` keep the top-level match | A git feature is then one file in `glyph` |
| Order | One domain per commit: `Git`, `Search`, `File`, `Lsp`, `Remote`, `Syntax`, `Session`, `Ui` | Largest seam first; each commit builds and tests alone |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: request handling split into one module per domain." | Program definition of done |

## Files created / modified

- Created: `crates/glyph/src/app/{git,lsp,file,search,syntax,remote,session,ui}.rs`.
- Modified: `app.rs`, `activity.rs`, `app/ssh.rs`, `app/tests.rs`
  (paths only); `docs/architecture/concurrency.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — `Git`, `Search`, `File`

## Phase B — `Lsp`, `Remote`, `Syntax`

## Phase C — `Session`, `Ui`, docs, version

## Tests

No assertion changes. Locally per commit `cargo nextest run -p glyph`;
at the end `ci/test.sh`, `make lint`, `make bench` `typing`. Full check
left to `CI`.

## Definition of done

- Adding a git request touches only `glyph-editor/src/git/`,
  `glyph-editor/src/request/git.rs` and `glyph/src/app/git.rs` (checked
  by listing the files a dry-run variant would need).
- `App` under 40 fields; `too_many_lines` allows only on test and
  render functions.
- Tests pass, bench within noise, `concurrency.md` updated, version,
  changelog.

## Open risks to watch during implementation

- Merge conflicts with feature work: land in a quiet window, one
  domain per commit.
- `finished` arms that touch two domains (e.g. a git outcome refreshing
  the explorer): the owning domain calls the other through `App`-level
  helpers, recorded in Deviations if a cross-domain call is unavoidable.
- `Ctx` lifetimes: if a handler needs `App` window state, pass it in
  `Ctx` rather than giving the controller `&mut App`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `App` (103 fields, `app.rs` 5 381 lines) | It had 65 fields and 4 700 lines when this started | Changes 241 and 245 landed since; the field count was an estimate |
| `Ctx { editor, workers, proxy, remote }` | `Ctx { editor, workers, loader, backend, then }` | `App` keeps no proxy (`Workers` wakes the loop); jobs need the loader, and the backend says whether Glyph is remote |
| Cross-domain calls through `App`-level helpers | A method leaves them in `Ctx` as `Then` values, which `App::then` does in order after it returns | The controller cannot call `App` while it is borrowed from it; the order of the old calls stays |
| `App` passes `Ctx` | The macro `domain!` builds it, calls the method and does what it left | A method building `Ctx` would borrow all of `App`, the domain with it |
| Each controller has `request` and `finished` | `git`, `lsp`, `search`, `syntax` do; in `file`, `remote`, `session`, `ui` the match is an `App` method in the domain's file, calling the controller where an arm is the domain's alone | Opening a file, switching project, applying a config, entering a remote place and pasting work on the windows and several domains |
| Functions `job`, `route`, `shown`, `job_kind` per domain | No `job`; `lsp` and `remote` have no `job_kind` | `App::job` went in 245; none of their outcomes is timed |
| Previews run git with the status jobs' `Runner` | `FileDomain` has a `Runner` of its own on the same process groups; `StatusJobs::runner` removed | The file domain then does not reach into git's |
| `app/ssh.rs` modified only | The connection, its questions and `RemoteApp` (now `RemoteDomain`) moved to `app/remote.rs`; `ssh.rs` keeps the routing and the title | They are the remote domain's state and arms |
| `app/tests.rs` (paths only) | Not touched; `lsp/requests.rs` (path) and `remote.rs` (`Backend::host`) are | The tests name nothing that moved |
| `too_many_lines` only on test and render functions | Also on `app::theme` | One line per color, the render theme's fields; `run` lost its allow |
| `cargo nextest run` and a commit per domain | One pass over all domains, no commits | Commits wait for an explicit request |
| `make bench` `typing` | Not run | Maintainer decision (2026-12-09): benches run once the 239 program is done |

## Status

done (0.13.10, untagged)

Actuals: `App` 65 → 37 fields, `app.rs` 4 700 → 2 094 lines; the
largest domain file is `app/session.rs` (929). Dry run: a new
`GitRequest` variant fails to compile in `app/git.rs` alone (`request`,
`shown`, `route`).

| Deferred | Why | Where it would go |
|---|---|---|
| Split `glyph-editor` into several crates | Needs these seams first; build-time gain unmeasured | Follow-up plan per 239's deferral table |
