# Change 245 Implementation Plan — requests and outcomes nested by domain

Phase F, part 1, of the refactor program in change
[239](239-refactor-program.md#phase-f--request-path-by-domain):
`Request` is one flat enum of 87 variants matched in `App::requests`,
`App::job`, `job_kind`, `activity::shown` (123 arms) and
`app/ssh.rs::route` (98 arms), so one git feature touches five files.
Nest `Request` and `Outcome` into domain enums, keeping exhaustive
matching (change 235). Part 2 ([246](246-app-domain-controllers.md))
moves the arms into per-domain modules. No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md) and
change [235](235-database-connect-routed.md).

## Scope recap

In scope:

- `Request` → `Request::{Git, Lsp, File, Search, Syntax, Remote,
  Session, Ui}(…)` with one enum per domain in `glyph-editor`;
  `Outcome` in `glyph` the same way.
- Every construction site (`self.request(Request::GitStatus { … })` →
  `Request::Git(GitRequest::Status { … })`) and every match updated.
- Each top-level match in `App::requests`, `App::job`, `job_kind`,
  `activity::shown`, `ssh::route` gets one arm per domain calling a
  per-domain function in the same file (moved out in 246).

Out of scope: moving `App` fields or arms into new modules (246);
renaming what requests do; activity texts.

## Sources of truth

- `glyph-editor/src/request.rs` and `glyph/src/app.rs` `enum Outcome`
  at 14b9f8e (mapping below); variants added since go to the matching
  domain.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| Domains | 239's seven plus `Syntax` | `Parse`, `ParseBase`, `SyntaxSymbols` run the tree-sitter worker and fit none of the seven; folding them into `File` or `Lsp` would mislabel them |
| `Git` | `GitRepo`, `GitForget`, `GitDiff`, `GitWriteIndex`, `GitStatus`, `ProjectHead`, `ExplorerGitStatus`, `GitStageFiles`, `GitOperation`, `GitCommit*`, `GitReword*`, `GitSwitch*`, `GitBranchCreate`, `GitSync*`, `GitLog*`, `GitCommitFiles`, `GitCommitFile` (prefix dropped: `GitRequest::Status`) | |
| `Lsp` | `LanguageServer`, `DidChange`, `DidSave`, `DidClose`, `RestartLanguageServer`, `Run`, `Hover`, `Completion`, `Resolve`, `SignatureHelp`, `DocumentSymbols`, `DocumentColors`, `WorkspaceSymbols`, `Goto`, `PrepareRename`, `Rename`, `CodeActions`, `ChooseAction`, `Format`, `EditDone`, `WillRenameFiles` | |
| `File` | `Open`, `Reread`, `Save`, `ListDir`, `ListPathDir`, `PreviewDir`, `ResolveFileOps`, `FileOp`, `Preview`, `PreviewDiff`, `PreviewCommit`, `PreviewColors` | Local or remote file system |
| `Search` | `FindAll`, `IndexWords`, `ListFiles`, `Grep`, `CancelGrep`, `RankPicker` | |
| `Syntax` | `Parse`, `ParseBase`, `SyntaxSymbols` | |
| `Remote` | `SshHosts`, `SshConnect`, `SshReconnect`, `RemoteAnswer` | |
| `Session` | `OpenProject`, `ScanRecovery`, `Recover`, `ReloadConfig` | Project and persisted state |
| `Ui` | `Quit`, `NewWindow`, `CloseWindow`, `OpenLog`, `ProfileReport`, `SetSelection`, `Paste`, `CopyLocation`, `OpenUrl`, `SetTheme` | Window, clipboard and desktop |
| Where domain enums live | `glyph-editor/src/request.rs` becomes `request.rs` + `request/{git,lsp,file,search,syntax,remote,session,ui}.rs`; `git::request` alternative rejected | All request types in one folder keep the request protocol readable as a whole; the feature folder owns the handling (246) |
| `Outcome` | Same domains in `glyph/src/outcome.rs` + `outcome/`; existing grouped variants (`Git`, `GitLog`, `GitStatus`, …) move under `Outcome::Git` | Symmetry with `Request` |
| Exhaustiveness | No `_ =>` arms at any level | Change 235 |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: editor requests grouped by domain." | Program definition of done |

## Files created / modified

- Created: `crates/glyph-editor/src/request/*.rs`,
  `crates/glyph/src/outcome.rs`, `crates/glyph/src/outcome/*.rs`.
- Modified: `request.rs`, `lib.rs` (re-exports), every `Request`
  construction in `glyph-editor`, `app.rs`, `activity.rs`,
  `app/ssh.rs`, worker modules sending `Outcome`, tests constructing or
  matching requests (`use` and constructor paths only).
- `docs/architecture/concurrency.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — `Request` nesting

One domain per commit, `Git` first (largest), each building alone with
the flat variants of other domains still in place.

## Phase B — `Outcome` nesting

## Phase C — docs, version

## Tests

Test bodies change only where they name a request or outcome path
(`Request::GitStatus` → `Request::Git(GitRequest::Status)`); no
assertion changes otherwise. Locally per commit `cargo check
--workspace --all-targets`; at the end `cargo nextest run -p
glyph-editor -p glyph`, `make lint`, `make bench` `typing`. Full check
left to `CI`.

## Definition of done

- `Request` and `Outcome` have one variant per domain.
- No `_ =>` arm added; tests pass; bench within noise.
- `concurrency.md` describes the nested shape; version, changelog.

## Open risks to watch during implementation

- Large mechanical diff: one domain per commit, reviewed with
  `--color-moved`.
- `Request` derives (`Debug`, `PartialEq` in tests) must hold on every
  domain enum.
- Requests matched with guards across domains (e.g. "any request for
  this document"): keep as a method on `Request` delegating to domains.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `App::job` split into per-domain functions | `App::job` is gone: `file_request`, `search_request` and `syntax_request` hold its arms; `grep` and `diff_preview`, which only unpacked one request each, went into them | With domain functions it would match part of a domain again and need a `_ =>` arm |
| `GitRequest` variants: prefix dropped | Also `ExplorerGitStatus` → `ExplorerStatus`; the other domains keep their variant names | Same stutter |
| `Outcome` variants: existing git ones move under `Outcome::Git` | `Git(GitDone)` is `GitOutcome::Base`, the git dir watch `GitOutcome::Watched`; `Remote(RemoteEvent)` is `RemoteOutcome::Event`; `Outcome::Lsp` holds `LspDone` with no enum between | `GitDone` is the bases' jobs; an `LspOutcome` would have one variant |
| `App::finished` not named in scope | One arm per domain too (`git_finished`, …) | It matches every `Outcome` |
| Workers take `Request` | They take their domain's enum (`GitRequest`, `LspRequest`, …), `Loader::of` a `GitRequest` | The caller has only the domain's value; `Lsp::carry_out` and `ParseJob::of` lose their `_ =>` arms |
| `activity::shown` unchanged but for nesting | Marked `expect(dead_code)` outside tests; the git and server tables are called directly | Only those two parts ever ran in the app; the rest is the table the tests check, kept so a new request needs a decision |
| No type changes | `ThemeRead` boxes its theme | Clippy `large_enum_variant` on the smaller `UiOutcome` |
| `make bench` `typing` | Not run | Maintainer decision (2026-12-09): benches run once the 239 program is done |
| One domain per commit | No commits | Commits wait for an explicit request |

## Status

done (0.13.9, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| Per-domain handler modules | Part 2 | [246](246-app-domain-controllers.md) |
