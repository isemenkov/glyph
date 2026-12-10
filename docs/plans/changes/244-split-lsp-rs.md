# Change 244 Implementation Plan — split `lsp.rs`

Phase E of the refactor program in change
[239](239-refactor-program.md#phase-e--split-lsprs): `glyph/src/lsp.rs`
is 5 747 lines with one ~2 700-line `impl Lsp`, holding server
processes, document sync, multi-server gather/merge, answer conversion,
roots and position conversion. Split it by concern into `lsp/` files.
No behaviour changes.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) and
[concurrency.md](../../architecture/concurrency.md); `lsp/` already
holds `component`, `fault`, `progress` and `tests`.

## Scope recap

In scope: moving types and whole methods into new `lsp/` files; `Lsp`
keeps its fields and public methods (signatures unchanged), private
items become `pub(super)` where a sibling needs them.

Out of scope: `glyph-lsp` (well cut), protocol behaviour, the test
files under `lsp/tests/`, merging logic changes.

## Sources of truth

- Outline of `lsp.rs` at 14b9f8e (types and methods listed below);
  re-read at implementation time.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: refactor | No behaviour changes |
| `lsp/servers.rs` | `Server`, `State`, `Bridge`, `ServerKey`, `start`, `start_again`, `restarted`, `find_options_again`, `serve`, `stop`, `ended`, `drop_server`, `event`, `init`, `take_event`, status and message reporting (`status`, `tell`, `refused`, `said`, `no_bridge`, `bridge_failed`, `bridge_ended`, `unhelped`) | Process lifecycle and crash handling |
| `lsp/documents.rs` | `Doc`, `Attached`, `Hook`, `attach`, `attached_servers`, `open_waiting`, `change`, `close_everywhere`, `forget_documents`, `restart_document`, `renamed`, `RenameWait`, `Follow`, `follow`, `diagnostics` | `didOpen`/`didChange`/`didClose` sync |
| `lsp/gather.rs` | `Route`, `Gather`, `Forward`, `Pick`, `Groups`, `targets`, `route`, `ask`, `ask_first`, `answered_route`, `not_sent`, `dispatch_forwards`, `settle`, `merge`, `union`, `tsserver_for`, `vue_ask`, `Waiting`, `Kind` | Which servers get a request and how answers merge |
| `lsp/answer.rs` | `Answer` impl, `Asked` and both its impls (`answer`, `popup_answer`, `edit_answer`, `format_answer`, `ask_colors`, …), `answered`, `take_answer`, `locate`, `locate_symbols`, `editor_edit`, `FormatGroup` | Turning server replies into editor outcomes |
| `lsp/requests.rs` | `carry_out`, `symbols_request`, `edit_request`, `popup_request`, `choose`, `goto`, `format`, `edit_done`, `run_command`, `take`, `Command`, `Sent` | One entry per editor request |
| `lsp/roots.rs` | `Roots`, root discovery and root options (`options`, `wants`, `features_of`) | Workspace roots |
| `lsp/task.rs` | `Task`, `Step`, `deliver*`, `abandon`, `send*`, `try_send` | Worker plumbing |
| `lsp/convert.rs` | Position, range and change conversion helpers now free functions in `lsp.rs` | Pure functions, unit-testable alone |
| Stays in `lsp.rs` | `Lsp` struct, `new`, public methods called from `App`, `mod` lines | The type's surface stays in one place |
| Version bump | Next **patch**, untagged | Refactor |
| Changelog | `### Changed`: "Internal: language server client split by concern." | Program definition of done |

## Files created / modified

- Created: `crates/glyph/src/lsp/{servers,documents,gather,answer,requests,roots,task,convert}.rs`.
- Modified: `lsp.rs`, `lsp/tests.rs` (`use` lines only);
  `docs/architecture/lsp.md` (file pointers), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — servers, task, roots

## Phase B — documents, gather

## Phase C — answer, requests, convert, docs, version

One commit per phase; moves verbatim.

## Tests

No assertion changes. Locally: `cargo nextest run -p glyph lsp`,
`make lint`, `make bench` `typing` (the `didChange` path is on it).
Full check left to `CI`.

## Definition of done

- No file in `glyph/src/lsp*` over 1 500 lines; `lsp.rs` holds the
  struct and public methods.
- `git diff --color-moved` shows moves only, besides headers.
- Tests pass, bench within noise, `lsp.md` updated, version, changelog.

## Open risks to watch during implementation

- Generic methods (`carry_out<T>`, `settle<T>`, …) with long `where`
  bounds: moving keeps bounds, no new trait aliases.
- `lsp/tests.rs` reaches private items through `super::`: those paths
  change to `super::<file>::`; test bodies stay.
- `answer.rs` may exceed 1 500 lines (`Asked` impls ~1 000 alone): then
  `Asked` goes to `lsp/asked.rs`, recorded in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Groups` in `gather.rs` | In `servers.rs`, with `kill_group` | It is the set of process groups killed on quit, not a group of requests |
| `Hook` in `documents.rs` | In `roots.rs` | It wraps `RootOptions`, the options servers take from their root |
| `init`, `take_event` in `servers.rs` | In `task.rs` | Both are methods of `Task`, whose `impl` stays whole |
| Items the groups do not name | `Ended`, `crash_reason`, `server_features`, `current` in `servers.rs`; the functions that run a `Command` on the client (`apply`, `ask_goto`, `forward`, …) in `task.rs`; `limited`, `merge_features`, `find_servers`, `package_versions` in `roots.rs`; `part_of`, `route_of`, `is_empty`, `SLOTS` in `gather.rs`; `read_locations`, `read_places`, `empty_answer` in `answer.rs`; completion, signature, symbol and diagnostic conversion in `convert.rs`; `origin`, `shown` in `requests.rs`; `LspDone`, `RawThen`, `RawWaits` in `lsp.rs` | By their callers |
| Private items become `pub(super)` where a sibling needs them | Also struct fields, and `BACKOFF` for its test only | A private field is not visible to a sibling module |
| `lsp/tests.rs`: `super::` paths change | Only `use` lines added | It took its names from `lsp.rs` through `use super::*` |
| No file in `glyph/src/lsp*` over 1 500 lines | `lsp/tests.rs` (2 996) still is | Test files are outside the scope |
| `make bench` `typing` | Not run | Maintainer decision (2026-12-09): benches run once the 239 program is done |
| One commit per phase | No commits | Commits wait for an explicit request |

## Status

done (0.13.8, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
