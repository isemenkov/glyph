# Change 193 Implementation Plan — Language server progress

Language servers report long work (indexing, `cargo check`, loading a
project) through `$/progress`. Glyph accepts
`window/workDoneProgress/create` and drops the notifications, so go to
definition finds nothing while the server indexes and nothing says why.
This change shows that work in the loader of change
[192](192-activity-loader.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md#servers-in-the-binary) and
on change 192, which lands first.

## Scope recap

In scope:

- The client capability `window.workDoneProgress`: without it servers
  such as rust-analyzer send none.
- `$/progress` with `begin`, `report` and `end` per token, string or
  number, as a typed event of `glyph-lsp`; tokens the server created
  are known, another token's values are dropped at `debug`.
- The loader: `<server>: <title>  <message>  45%`, after the work
  Glyph started itself (192's activities), with its 300 ms delay and
  500 ms hold. Several tokens count into `+N`.
- A token ends with its `end`, or with the server's exit, crash,
  restart or stop.
- At most 10 updates per second per server reach the UI thread, the
  newest winning; `begin` and `end` always do.
- A request the user made says what it waits for: while a server of its
  document reports progress, the request's entry in the loader is that
  progress with the request in front,
  `definition: Initializing JS/TS language features…  12s`, and the
  progress is not counted again in `+N`.

Out of scope: errors of servers ([194](194-lsp-messages.md));
`window/workDoneProgress/cancel`; `workDoneToken` in
Glyph's own requests and `partialResult`; a progress entry per server
in the status bar.

## Sources of truth

- LSP 3.17, *Work Done Progress* and *Server Initiated Progress*.
- `crates/glyph-lsp/src/client.rs`: `initialize` capabilities,
  `notification`, the answer to `window/workDoneProgress/create`.
- `crates/glyph-editor/src/activity.rs` and the guard of change 192.
- rust-analyzer's `rustAnalyzer/Indexing` and `cachePriming` tokens,
  recorded messages of it and of `gopls` as test data.
- Probe of `typescript-language-server` 6.0.0 (TypeScript 6.0.3) beside
  `@vue/language-server` 3.3.14 in a Vue 3 project of 3353 files
  (2026-11-24): with the capability on, `create` with a string token
  2.0 s after `didOpen`, `begin` with the title `Initializing JS/TS
  language features…` and no percentage, `end` as the project is
  loaded, 19 s later (50 s in all with a cold disk cache). Volar sends
  no progress: its first go to waits for `_vue:projectInfo` from the
  TypeScript server, so only that server's progress says why. Go to
  definition looked dead all that time, which is what the maintainer
  saw and asked to have a loader for.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, as 192 (maintainer, 2026-11-24) | The same loader with one more source |
| Where tokens live | In the server's task, each with a guard of 192 | The task ends with the server, so its progress cannot stay behind |
| Order | After Glyph's own activities | What the user just asked for matters more than indexing; alone it is shown |
| Request waiting during progress | Request and progress in one entry, any server of the document | With Volar the server asked is not the one that loads; `vue-language-server: definition +1` would hide the reason behind `+1` |
| Unknown token | Dropped | Only created tokens and those Glyph sends may report; Glyph sends none |
| Text | Title, message and percentage, one line, control characters dropped, cut by the loader's room | A server's text is not trusted to be short |
| Percentage | Shown as given, clamped to 100; none when missing | Servers may go back or leave it out |
| Rate | 100 ms per server, in the task | rust-analyzer reports per crate; each would be a wake and a frame |
| Version | Next patch, untagged | New feature, backwards compatible |

## Files created / modified

- `crates/glyph-lsp/src/protocol.rs`, `client.rs`, `client/tests.rs`:
  the capability, the types, the event.
- `crates/glyph/src/lsp.rs`, `lsp/tests.rs`: tokens, rate, guards.
- `crates/glyph-editor/src/activity.rs`: the order of sources.
- `docs/architecture/lsp.md`, `ui.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Protocol

1. Capability, `create` remembered, `$/progress` decoded to an event;
   a malformed one logged at `debug` and skipped.

## Phase B — Loader

1. Tokens with guards in the server's task, rate limit, order.
2. Docs, changelog, version, roadmap row; `make ci`.

## Tests

- Decoding: begin, report, end; string and number tokens; missing
  message and percentage; unknown kind, unknown token and malformed
  values give no event.
- The capability is in `initialize`.
- Server task: begin shows and end removes; a crash and a restart end
  every token; a second begin of one token replaces it; 100 reports in
  one burst give one update and the last text.
- Order: Glyph's own activity first, progress alone shown, `+N` counts
  both.
- A go-to waiting on one server while the document's other server
  reports: one entry with both, the plain request once the progress
  ends, the plain progress once the request ends; a server of another
  document only is not joined.
- The recorded `typescript-language-server` messages (string token, no
  message, no percentage).

## Definition of done

- Opening a Rust project shows rust-analyzer's indexing in the loader
  until it ends, checked by hand; stopping the server ends it.
- Opening a Vue 3 file of a large project shows the TypeScript server's
  load until it ends, and go to definition during it says it waits for
  that load, then jumps; checked by hand.
- `[workspace.package] version` one patch up; `CHANGELOG.md` section
  with an Added entry; lsp.md no longer lists progress as unread;
  roadmap row `done`; `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- Some servers send `begin` without `end` (a check that was replaced);
  if one does in use, a time limit without reports is needed.
- Servers that behave differently once the capability is on (more
  requests, longer start) show up in the first hand check.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Control characters dropped, the text cut by the loader's room | Also line breaks and tabs become one space, and title and message are cut to 200 chars in the task | Dropping a line break joins two words; a huge text would cost every frame its cutting |
| Tokens in `lsp.rs` | In `lsp/progress.rs` with its own tests; also `activity.rs` of the binary, `glyph-editor/tests/activity.rs` and the fixtures `glyph-lsp/tests/fixtures/*-progress.jsonl` | `lsp.rs` is long, and the rate is tested with given instants; the guard needs to say whose work it is |
| Malformed values give no event | No `Progress` event, but a `debug` log event | That is how the client logs |
| A token's life not named | Forgotten with its `end`; anything after `shutdown` ignored | A token is used once (LSP 3.17); a stopped server must not start work again |
| Seconds of a joined entry not named | The request's | It is how long the user waits; it goes on unchanged as the progress ends |
| Reports of several tokens | One event with all of them (`ActivityEvent::Progresses`) | Ten updates a second per server, not per token |
| Stopping the server ends it, checked by hand | By tests (`stopping_every_server_ends_their_work`, restart, crash, rust-analyzer's shutdown) | A hand check would race the short indexing |

## Status

Done (0.11.39, untagged). `make ci`: 3355 tests passed. Checked in a
headless compositor: a new crate shows `rust-analyzer: Indexing
9/21 (libc + 1 more)  42%  3s` until it ends; a Vue 3 project of 3001
files shows `typescript-language-server: Initializing JS/TS language
features…`, go to definition meanwhile `definition: Initializing JS/TS
language features…  3s`, then jumps. The tests with a real
rust-analyzer take as long with the capability as without (about 6 s).
No `begin` without an `end` in the recordings of rust-analyzer 1.100.0,
`gopls` 0.24.0 and `typescript-language-server` 6.0.0, so no time limit.

| Deferred | Why | Where it would go |
|---|---|---|
| Cancelling a server's work | Not asked | With cancelling from the loader (192's deferral) |
| `workDoneToken` in Glyph's requests | The request has its own activity already | A later LSP change |
