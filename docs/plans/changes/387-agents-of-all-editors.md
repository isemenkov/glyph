# Change 387 Implementation Plan — Conversations of all running editors

Each project has a Glyph of its own, and each knows only its own
conversations with Claude. Show those of all running editors on one page, live,
so that one look tells which agent works, which one waits for the user and what
is left of the limits; `ret` goes to the conversation in its editor.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#several-conversations),
[files.md](../../architecture/files.md) (joining a running Glyph) and changes
[115](115-linked-windows.md), [355](355-several-conversations.md),
[367](367-agent-usage.md), [386](386-agent-status-box.md). Followed by
[388](388-agents-not-open.md) and [389](389-acting-from-the-agents-page.md).

## What is known

- An editor owning a project listens on `$XDG_RUNTIME_DIR/glyph/<key>.sock`
  (`instance.rs`), dir `0700`, socket `0600`, peers of other users refused. So
  the sockets there are the list of running editors. A socket file without a
  listener is left by a crash.
- The socket takes one message, `Handoff` (files and an activation token), and
  closes. Its thread answers one connection after the other.
- State, step, tasks, waiting question, account, model, mode, context, price
  and tokens are in `Conversation`; the limits of each account in `Known`, with
  the time they were told.
- The usage page is a generated document the editor writes again when its
  numbers change: the pattern to follow.
- On Wayland `winit` 0.30 cannot raise a window that is open: `focus_window`
  does nothing. A new window takes the focus with a token, as joining starts do.
- `space i L` is free.

## Scope recap

```text
Claude in all projects                                   2 work · 1 needs you

work       5h 64%  resets in 24:10       week 18%  resets in 1 day, 5 hours
private    5h 12%  resets in 3 hours     week 40%  resets in 4 days

fleet
  ● needs you         Move the import to a queue      work · Opus 5.6 · manual · context 41%
      asks: run `php artisan migrate`
glyph
  ● working 1:12      Agents dashboard                private · Opus 5.6 · auto · context 31%
      runs cargo nextest · 2 in background
  ● done in 2:40      Status box colors               private · Opus 5.6 · auto · context 78%
```

The picture only shows the places.

- **Header**: how many work and need the user.
- **Accounts**: a row for each account in use, its limits and their resets
  once, from the editor that was told last, with the time when old.
- **Projects**: those with a conversation that needs the user first, then by
  name. In each, conversations that need the user first, then those that work,
  then by last use. An editor without conversations has its name and `no
  conversation`.
- **A conversation**: dot and status as in the status box, first prompt,
  account (with several), model, mode, context. A second row has the question
  on one line, else the step and tasks in the background; none when it rests.
- **`ret`** goes to the conversation: one of this editor in this window, one of
  another in a window its editor opens with the focus. On a project without one
  it opens a window of that project.
- **Motions, search and splits** are those of any document. The cursor
  stays on its conversation when rows move.

In scope: every running Glyph of this user with a socket.

Out of scope: conversations not open and `claude` in a terminal
([388](388-agents-not-open.md)); stopping and reading whole questions
([389](389-acting-from-the-agents-page.md)); other machines; notifications.

## Sources of truth

- `glyph`: `instance.rs` (`Handoff`, `Owner::listen`, `answer`, `Inbox`),
  `app.rs` (`joined`, `ask_token`), `files/watch.rs`, `session.rs` (`key_in`).
- `glyph-editor`: `agent/status_box.rs` (`standing`, `gauges`, `until`),
  `agent/usage.rs` (`Known`, `open_usage_page`, `write_usage_page`),
  `agent/list.rs` (`all`, `sync_agents`, `go_to_agent`), `agent/progress.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | |
| Where the data comes from | Each editor tells it over its socket for as long as the page is open elsewhere | A closed connection says that an editor is gone, also after a crash. Files with the state would be written all the time, read by nobody, and left behind by a crash |
| What is sent | One whole report when asked and after each change, at most four a second, one JSON line each | A report is a few KB. Differences would save nothing and could go wrong |
| Times | Sent as points in time since 1970, counted by the page | No message each second for a timer |
| Cost without the page | None: no report is made while nobody asks | |
| New and ended editors | The socket dir is watched with the existing inotify code while a page is in view | No polling |
| Message | `Handoff` becomes an enum: `open` (files, token, and now a conversation) and `watch`; `version` stays 1 | One socket, one check of the peer. Editors still running from before are not supported, decided by the maintainer: one that refuses is left out and logged |
| Many connections | The listening thread reads the first line, a `watch` then goes to a task of its own | A page open elsewhere must not keep the next start waiting |
| A slow reader | Only the newest report is kept for it; a write that takes over 500 ms ends the connection, and the page connects again | An editor never waits for another |
| Form | A generated document, as the usage page | Scrolling, search, splits and motions work without new code |
| Going to another editor | It opens a linked window with the conversation and the token of this window | An open window cannot be raised on Wayland. Closing its last view closes the window; the conversation stays |
| Limits seen by several editors | The ones told last win, per config folder of the account | They are of the account, not of the editor |
| Asking for limits | The page asks nobody; it shows what is known | Opening it must not start processes in all projects. `agent_usage` asks |
| Who reads it | Only processes of the user, as now. First prompts and questions are in it, never answers or file contents | The same user can read Claude Code's own files already |
| Names | `agent_dashboard` on `space i L`, title `Claude in all projects` | `space i l` lists those of the project, the upper case those of all |
| Dependencies | None | `smol`, `serde_json` and `rustix` are there |
| Version | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/report.rs` (new) | `AgentReport` and its parts with serde; `Editor::agent_report` |
| `crates/glyph-editor/src/agent/board.rs` (new), `board/tests.rs` (new) | The page: reports held by editor, order, text, what each row is, `ret`, when a time next changes |
| `crates/glyph-editor/src/agent.rs`, `agent/{list,progress,status_box,usage,views}.rs`, `markdown_view.rs` | `AgentPart::Board`, command, clock, status words and times shared |
| `crates/glyph-editor/src/request/agent.rs` | `WatchEditors`, `LeaveEditors`, `OpenElsewhere` |
| `crates/glyph/src/instance.rs`, `instance/tests.rs` | The enum, watching connections handed on |
| `crates/glyph/src/agent/peers.rs` (new) | Both ends: reports sent to those who watch, sockets found, connected and read |
| `crates/glyph/src/{agent.rs,app.rs,outcome/session.rs}` | Wiring; `joined` shows a conversation |
| `crates/glyph-config/src/default_keymap.toml` | `space i L` |
| `crates/glyph-ui/tests/agent.rs` with snapshots | The page |
| `docs/architecture/{agents,files,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The report

What an editor says of its conversations and accounts, as plain data with
tests. Nothing to be seen yet.

## Phase B — The page

The page with the conversations of this editor only, order, looks, `ret`,
cursor, clock.

## Phase C — The other editors

The message, sending, finding and reading; then `ret` into another editor.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Report**: each status, a parked conversation, no model or limits told yet,
  a long or odd first prompt and question kept to one line with control
  characters written out; there and back through JSON.
- **Page**: order, one and several accounts, newest limits win, an editor that
  ended, none but this one; the cursor stays on its conversation when rows
  move, and goes to the nearest when it is gone.
- **Clock**: a wake only while a page in view shows a time that changes.
- **Socket**: a start joins while two pages watch; a stale socket; a peer that
  sends nothing, half a line, over 1 MiB, or stops reading; an editor that
  starts and one that is killed while the page is open.
- **Cost**: no report is made when nobody watches.
- **Going there**: same editor, other editor with the token, a conversation
  closed meanwhile (said, and no empty window is left).
- **UI**: snapshots of the page, narrow and wide.
- By hand with two projects open and the real `claude`. Uses the maintainer's
  plan, so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui
  -p glyph-config -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- With several editors open, the page shows all their conversations and follows
  them within a second.
- An editor that ends or crashes leaves the page by itself.
- `ret` shows the conversation with the focus, whichever editor has it.
- Starting Glyph in an open project works as before while pages watch it.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A Glyph without `$XDG_RUNTIME_DIR`, or whose claim failed, has no socket and
  cannot be seen. The log says so already.
- A project switch changes the socket of a running editor; the page must follow
  it to the new one without showing it twice.
- Going back and forth opens a window each time. If that is a nuisance, an
  editor could reuse a window it opened for this before.
- Clocks set anew: times are of the system's clock, as in the status box.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `ret` on a project without a conversation opens a window | On the name of any other project; on this one's it says so | The name row is there with conversations too, and doing nothing there would surprise |
| The owner's thread answers each `open` | One with a conversation is answered by the editor | Only it knows whether the conversation is still open |
| `app.rs` `joined` shows a conversation | `App::show_asked` in `app/agent.rs` | No window may open for one that is closed |
| Agent commands are refused over ssh | The page works there | It shows editors of this computer |
| Projects by name | Two of one name are shown with their folders | They could not be told apart |
| Files listed | Also `agent/{conversation,choice,prompt}.rs`, `editor/highlight.rs`, `remote.rs` and `glyph`'s `app/{session,remote}.rs`, and `concurrency.md`, `remote.md` | Question text, keys, colors, the ssh rule, and the socket of a project switched to |

## Status

Done, but for trying it by hand.

| Deferred | Why | Where it would go |
|---|---|---|
| Conversations not open, and those in a terminal | Other sources, read from disk | [388](388-agents-not-open.md) |
| Trying it with two projects and the real `claude` | Uses the maintainer's plan, so it is asked for first | After approval |
| Stopping, reading questions whole | Needs messages that change something | [389](389-acting-from-the-agents-page.md) |
