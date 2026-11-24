# Change 194 Implementation Plan — Language server errors shown

Go to definition in a Vue 3 component did nothing and Glyph said
nothing. The request had not failed: the TypeScript server was still
loading the project, which the loader of changes
[192](192-activity-loader.md) and [193](193-lsp-progress.md) will show.
The search for the reason found that most language server failures are
silent: they go to the log file alone, are replaced by another server's
empty answer, or are dropped. The maintainer asked for a plan that shows
language server errors.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (servers in the binary,
several servers per document), [ui.md](../../architecture/ui.md)
(status bar, minibuffer) and
[editing-model.md](../../architecture/editing-model.md). Independent of
192 and 193; they explain waiting, this change explains failing.

## What shows nothing today

| Case | Today | Where |
|---|---|---|
| `window/showMessage` | Logged, never shown | `Event::Log` in `lsp.rs` |
| `window/showMessageRequest` | Refused with `MethodNotFound`, its text lost | `client.rs`, server requests |
| Hover, signature help, completion fails | Logged; hover says `no hover information` | `popup_answer` |
| One of several servers fails, another answers empty | The first server's empty answer stands: Volar's `[]` hides the TypeScript server's error behind `no definition found` | `settle` |
| Answer `ContentModified` (-32801), or `RequestCancelled` (-32800) that Glyph did not ask for | No event: the ask waits for ever, and with several servers the others' answers with it | `answer` in `client.rs` |
| The only server of a document ends with a request out | No answer (only gathered requests get one) | `ended`, `Asked` |
| Request that cannot be sent (channel closed, server between crash and restart) | `route` gives `false`, go to ignores it | `goto` |
| Go-to answer after the cursor moved | Dropped | `goto_result_here` |
| Server crashes, first five times | Logged | `ended` |
| Reason on the server's stderr | Logged at `debug`, off by default | `serve` |
| Server starting, missing, failed or stopped when a command asks for it | `no language server for this file` | `served` |
| `<command> not found`, `failed to start`, `stopped after …` | A message the next key clears, usually said while a file opens | `set_message` |
| Volar's request to the TypeScript server fails, or there is none | Volar gets `null`, nothing said | `TsserverAnswer { body: None }`, `Pick::Nowhere` |
| Message that does not decode | Logged | `skipped` |

## Scope recap

In scope:

- **A message store** of the language servers: what they said, what
  failed and what state each server is in, kept while Glyph runs.
- **Minibuffer messages** for what the user asked for or must know:

  | Case | Message |
  |---|---|
  | A request the user made fails | `typescript-language-server: definition failed: <first line>` |
  | Every server answers nothing, one fails | The failure, not `no definition found` |
  | Server ends with the request out | `vue-language-server ended before answering` |
  | `ContentModified` or an unasked cancellation | `typescript-language-server dropped the request, the text changed` / `… cancelled the request` |
  | Go-to answer 1 s or more after it was asked, the cursor moved | `the definition came after the cursor moved` |
  | Server crash | `vls crashed (exit status: 1), starting again in 2 s` |
  | `showMessage` error, warning, info | `intelephense: <first line>` |
  | `showMessageRequest` | As `showMessage`; the server is answered `null` (nothing chosen) |
  | Volar without a TypeScript server | `vue-language-server has no TypeScript server, script features are off` (once per Volar start) |
  | Volar's request fails at the TypeScript server | `typescript-language-server cannot answer vue-language-server: <first line>` (once per Volar start) |

- **Server states in place of `no language server for this file`** for
  go to, rename, code actions, hover, signature help, symbols and
  formatting: `vue-language-server is starting`, `<command> not found`,
  `<command> failed to start: <reason>`, `<command> crashed, starting
  again in 4 s`, `<command> stopped after 5 crashes, :lsp-restart
  starts it`. The old text stays for a language that has no server.
- **A mark in the status bar** of the focused view while a server of
  its document is missing, failed, crashed or stopped, or has an error
  not seen yet: the codicon `error` (`LSP!` with `icons = false`) in
  `diagnostic-error`, left of the diagnostic counts. Keys do not clear
  it. Opening the list marks errors seen; a state is cleared by the
  server running again.
- **The list**: command `lsp_messages` (`:lsp-messages`, `space L`), a
  picker. First the servers with their state and root, then messages,
  newest first: time, severity, server, first line, `×N` for repeats.
  The preview shows the whole text; `ret` copies it to the system
  clipboard, as `copy_diagnostic` does.
- **The reason of a crash**: the last 20 stderr lines of a server are
  kept and belong to the message of its crash or failed start.
- **Every ask is answered**: no request stays open after its server
  answered in any way or ended.
- Docs, changelog, version.

Out of scope: choosing one of a `showMessageRequest`'s actions; a time
limit for requests (a project load takes as long as it takes);
answering a definition before the server has loaded; the loader (192)
and progress (193); server settings; an option to silence one server.

## Sources of truth

- Probe of the reported file (2026-11-24): `ukasko-new`, Vue 3.5.43,
  `jsconfig.json`, 3353 files under `resources/js`;
  `@vue/language-server` 3.3.14, `typescript-language-server` 6.0.0,
  TypeScript 6.0.3, wired as `lsp.rs` does it:
  - the first definition is answered after 50 s with a cold disk cache,
    22 s warm, then 0–10 ms. Tags, imports, paths and props in both
    blocks have the right place; the features work once loaded;
  - the time is TypeScript's: `updateGraph` of the project takes 19 s
    and `_vue:projectInfo` from Volar waits for it;
  - neither server logs or reports anything on stderr meanwhile, so the
    log of the failed try holds no line after `ready`;
  - with `@vue/typescript-plugin` not found, `_vue:projectInfo` fails
    with `<semantic> TypeScript Server Error (6.0.3)\nundefined\n
    undefined`, a tag leads only to its import, and nothing is logged.
- Log of 2026-11-24: `vls` request errors at `WARN`, `vls` `TypeError`
  through `logMessage` as error, `intelephense` about ten `logMessage`
  warnings per start: the last must not reach the minibuffer.
- LSP 3.17: *ShowMessage*, *ShowMessageRequest*, *LogMessage*, *Error
  codes* (`ServerCancelled` -32802, `ContentModified` -32801,
  `RequestFailed` -32803, `RequestCancelled` -32800).
- Code named in the table above; `crates/glyph-editor/src/picker/`,
  `crates/glyph-ui/src/status_bar.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer, 2026-11-24) | Missing feedback, as 192 and 193 |
| Where errors show | Minibuffer, status bar mark and list together (maintainer asked for the best, 2026-11-24) | A message alone is gone with the next key, and start-up errors come while the user types; a mark alone does not say what failed; the log file mixes servers and has no state |
| Which events reach the minibuffer | Failures of what the user asked for, server ends, `showMessage` | Those the user waits for or the server addresses to the user. `logMessage` goes to the list only: its ten warnings per start would train the user to ignore it |
| Failures of requests Glyph makes by itself (automatic completion and signature help, resolve, colors, breadcrumb symbols, `willRename`) | List only, no mark | Not asked for; a server failing on every key would flash. `C-x` and other explicit asks count as the user's |
| Mark | Only states and errors; warnings and `logMessage` do not set it | A mark that is always on says nothing |
| Message over message | A server's own message does not replace one set by the user's command since the last key; failures of asked requests do | The answer to the last command is what the user looks at |
| Error against empty | Among several servers a result wins, then the first error, then the first empty answer | An error says why nothing came; today's rule hides it. Vue's own component lookup still runs first and replaces both |
| One result, one error | The result is shown, the error goes to the list | The user got an answer |
| Unanswered answers | Every response becomes an event; the client says whether it cancelled the request itself | Dropping the event is what leaves asks and gathers open; Glyph's own cancellations stay silent |
| Retry on `ContentModified` | None | Positions are those of the old text; the user asks again |
| Late go-to | A message from 1 s on, the jump never made | Below 1 s moving on is normal and a message is noise; jumping away from where the user works is worse than either |
| Server ends | The task answers every ask in `Asked.waiting` with an error before it returns | One rule for one server and several; replaces `empty_routed` |
| State for the editor | `Editor::set_server_states(document, Vec<ServerStatus>)` beside `set_server_features` | The editor stays free of `Lsp`; `served` has what it needs to say why |
| Store | `glyph-editor::server_messages`, pure, 200 messages per server command and root, the oldest dropped; equal consecutive ones counted; a text over 16 KiB cut | A server in a crash loop or one that repeats an error must not grow it |
| Server text | Control characters but line breaks dropped, first line in rows and the minibuffer, whole text in the preview | Servers send multi-line stacks, escape codes and `undefined` lines |
| stderr | Ring of 20 lines of at most 1 KiB, shown with a crash or failed start only; still logged at `debug` | Node servers write their reason there, healthy ones write noise |
| Volar's bridge | `TsserverAnswer` gets `Result`; Volar still gets `null` | Volar must be answered; the reason is what the user lacks. Once per Volar start, since each request would repeat it |
| List | Picker with preview, not a panel | Opened when something is wrong, then closed; the picker has filter and preview for nothing |
| Key | `space L`, free | Next to `space l`; only adds a binding |
| Secrets | Messages stay in memory, `logMessage` and stderr go to the log as before | Nothing new on disk |
| Dependencies | None | |
| Version | Next patch, untagged | New feature and fixes, backwards compatible; no key, command or config changes meaning |

## Files created / modified

Created: `crates/glyph-editor/src/server_messages.rs`,
`crates/glyph-editor/tests/server_messages.rs`.

Modified:

- `crates/glyph-lsp/src/client.rs`, `protocol.rs`, `client/tests.rs`:
  `Event::Message { level, text }` apart from `Log`,
  `showMessageRequest`, `RequestFailed` with its kind (failed, content
  modified, cancelled), `TsserverAnswer` as a `Result`.
- `crates/glyph/src/lsp.rs`, `lsp/tests.rs`: states, errors kept in
  popup answers, settling, asks answered at the end, stderr ring, crash
  messages, the bridge.
- `crates/glyph-editor/src/`: `lib.rs`, `editor.rs`, `navigate.rs`,
  `workspace_edit.rs`, `popup.rs`, `symbols.rs`, `format.rs`,
  `error.rs`, `picker/mod.rs`, `picker/item.rs`, `picker/preview.rs`,
  `pickers.rs`, `commands.rs`, `typed.rs`.
- `crates/glyph-ui/src/status_bar.rs`, `icons.rs`, `tests/scene.rs`.
- `crates/glyph-config/src/default_keymap.toml`.
- `docs/architecture/lsp.md`, `ui.md`, `editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Every ask is answered

1. `glyph-lsp`: an event for every response; failed, content modified
   and cancelled told apart; own cancellations silent.
2. The task answers what is still waiting when its server ends;
   a request that cannot be sent is answered at once; `locate` without
   a running server too.
3. Settling: result, then error, then empty. Popup answers carry errors.

## Phase B — Store, states and messages

1. `server_messages`: store, repeats, limits, seen.
2. `showMessage`, `showMessageRequest`, `logMessage` into it; minibuffer
   rules.
3. `ServerStatus` per document; texts of `served` and the other
   `no language server for this file` places.
4. stderr ring; crash and failed start with it; late go-to; the Volar
   bridge.

## Phase C — Mark and list

1. Status bar mark.
2. `lsp_messages`: picker, preview, copy, seen; typed command, key.

## Phase D — Docs and check

1. Architecture files, changelog, version, roadmap row.
2. `make ci`, incremental cache cleared.

## Tests

- `glyph-lsp`: `showMessage` and `logMessage` differ; unknown types;
  `showMessageRequest` with and without actions answered `null`;
  -32800, -32801, -32802, -32803 and others; a cancelled request's
  answer gives nothing; `tsserver_request` failed, empty, answered.
- Store (pure): order, repeats, limit, cut text, control characters,
  seen, two servers of one command in two roots.
- Settling, two servers: empty + error, error + empty, error + result,
  both fail (first error), both empty, one content modified, one ends
  while the other is out.
- One server: ends with a definition, hover, rename, format and code
  action out, each answered once with a message; channel closed.
- A `.vue` document whose server errors still takes Glyph's component
  lookup; nothing found shows the error.
- States: each text of `served`; missing, failed, crashed with the
  countdown, stopped, running again clears; a second running server
  keeps features and shows the first one's state in the mark only.
- Minibuffer rules: `logMessage` stays out; `showMessage` does not
  replace a command's message; automatic completion's failure stays
  out, `C-x`'s is shown.
- Late go-to: 0.9 s and moved is silent, 1 s and moved says so, not
  moved jumps; superseded is silent.
- Process tests: a script that writes to stderr and exits (its lines in
  the crash message), one that answers errors, one without
  `typescript.tsserverRequest` beside a Volar stand-in, one whose
  bridge request fails (said once).
- Status bar scenes: mark on and off, icons on and off, unfocused view
  without it. Picker: rows, preview, copy, empty list text `no language
  server messages`.

## Definition of done

- Every row of *What shows nothing today* shows something, by a test.
- By hand in `ukasko-new`: with a wrong plugin location the bridge
  message shows on the first go to; with `vue-language-server` renamed
  the mark and `not found` show and `gd` names it; `kill -9` of the
  TypeScript server during its load answers the waiting go to with a
  message and the mark clears after the restart.
- A normal start of `rust-analyzer`, `intelephense`, `vls` and the Vue
  pair shows no minibuffer message and no mark.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with Added and Fixed entries; roadmap
  row `done`; `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- Some servers send `showMessage` for what is no error (info at every
  start); if one does in use, info moves to the list only.
- Servers that answer an error for a position without a symbol would
  now show it instead of `no definition found`, as with one server
  today; found ones are named in Deviations.
- The bridge's failure is seen only when Volar asks; a `.vue` file
  nobody asks about shows nothing, which is fine.
- Answering asks at the server's end must not also answer those of a
  restarted server: generations are compared as for events.
- Closing a document or switching projects must not raise messages for
  the requests it abandons.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| Choosing a `showMessageRequest` action | Needs a question with the server's choices; errors are shown without it | A later LSP change |
| Definitions in `.vue` files from Glyph's own lookup while the server still loads | Would show a place the server may contradict; a feature of its own | A later change if the load stays a nuisance |
| Silencing one server | No server needs it yet | A key of the language's server entry |
| Time limit for requests | Slow is not failed; the loader shows it | Not planned |
