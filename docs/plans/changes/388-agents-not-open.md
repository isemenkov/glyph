# Change 388 Implementation Plan — Conversations not open in any editor

The page of change [387](387-agents-of-all-editors.md) shows what is open in a
running Glyph. Add `claude` running in a terminal, and the latest closed
conversations of all projects, to be taken up again from there.

Roadmap row: [change requests](../../roadmap.md#change-requests). Needs
[387](387-agents-of-all-editors.md). Builds on
[agents.md](../../architecture/agents.md#resuming) and change
[355](355-several-conversations.md).

## What is known

- What Glyph keeps of each conversation names its project (`Kept::root`), for
  all projects in one folder. `records::list` reads all of it and drops those
  of other projects.
- Claude Code 2.1.358 writes `<config folder>/sessions/<pid>.json` for each
  running process: `pid`, `procStart`, `sessionId`, `cwd`, `status` (`busy` and
  `idle` seen), `statusUpdatedAt`, `entrypoint`. None of it is documented.
- The processes Glyph starts are there too, with `entrypoint` `sdk-cli`. Their
  `kind` is `interactive` as well, so it tells nothing.
- Files of ended processes can stay: one of three seen on 2027-01-01 had no
  process. In the two others `procStart` was the start time in
  `/proc/<pid>/stat`.
- Nothing there tells the model, the context, the question or the limits.

## Scope recap

- **In a terminal**: in its project on the page, `works` or `rests` with the
  time since, the first prompt, `in a terminal`. Projects without a Glyph get a
  heading too.
- **Closed**: below the projects, `Earlier`, the 30 used last of all projects:
  project, first prompt, files changed, age. Older ones stay in `agent_list` of
  their project.
- **`ret`** on a closed one takes it up again: in this editor when it is of
  this project, in the running Glyph of its project, else in a new Glyph
  started there. The question whether to trust the folder comes as always.
- **`ret`** on one in a terminal says that it is open there and does nothing:
  two writing to one conversation would not know of each other.

Out of scope: conversations begun in a terminal and closed in projects Glyph
keeps nothing of; going to the terminal's window; deleting conversations.

## Sources of truth

- `glyph`: `agent/records.rs` (`list`, `Kept`, `Texts`, `first_prompt`),
  `agent/accounts.rs` (`ConfigFolders`), `app/host.rs` (`exe`), `main.rs`.
- `glyph-agent`: `history.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, as the page | Decided by the maintainer for the page |
| Which processes count | Those whose `pid` runs with the same `procStart`, and whose session no running Glyph reports | Left files and reused process ids would show agents that are not there; Glyph's own would show twice |
| Unknown shape | A file that cannot be read so is passed over and logged once; a status not known is shown as `runs` | The format may change with any version. The page must not fail for it |
| Others started with `claude -p` | Shown as `in the background` instead of `in a terminal` | They use the limits too |
| Which accounts | Those named in `config.toml` and the one of Glyph's environment | The same as `agent_list` |
| Keeping up | The `sessions` folders are watched while a page is in view; what is kept is read when the page opens and after a change told by an editor | No polling |
| A project without a Glyph | A new Glyph process is started there with the token and the conversation to open, as an option of its command line | Switching this editor would close its project and end its agents |
| Folder gone | Said, nothing is started | |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-agent/src/running.rs` (new) | Reads a file of `sessions` into a plain type |
| `crates/glyph/src/agent/terminals.rs` (new) | Finds and watches those files, checks the process |
| `crates/glyph/src/agent/records.rs` | The latest of all projects |
| `crates/glyph/src/{agent.rs,app.rs,main.rs}`, `app/host.rs` | Wiring, starting a Glyph, the option |
| `crates/glyph-editor/src/agent/board.rs`, `request/agent.rs` | The rows and what `ret` does |
| Tests beside each, `crates/glyph/tests/cli.rs`, UI snapshots | Tests |
| `docs/architecture/{agents,files,code-map}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Running in a terminal

Reading, checking and watching, then the rows.

## Phase B — Closed conversations

The list over all projects, then taking one up here, in a running Glyph and in
a new one.

## Phase C — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Files**: a whole one, fields missing, more fields, an unknown status, not
  JSON, half written.
- **Processes**: gone, id reused with another start, running; one a Glyph
  reports is there once.
- **Closed**: several projects and accounts, the newest 30, one open in some
  Glyph left out, a record of another version left alone, text gone (`cannot be
  resumed`).
- **Taking up**: each of the three ways, a folder that is gone, a folder not
  trusted, one that was opened elsewhere meanwhile.
- **Option**: with an id that is not there, with odd characters refused.
- **UI**: snapshots with terminals and earlier ones.
- By hand with `claude` in a terminal. Uses the maintainer's plan, so it is
  asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p glyph-editor
  -p glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- A `claude` started in a terminal is on the page within a second, and gone
  from it when it ends, also when killed.
- Any of the earlier conversations shown can be taken up with `ret`.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The `sessions` files are not documented and may go or change. Then these rows
  are missing and the rest of the page works.
- `procStart` in a container or another pid namespace (`pidDomain`) cannot be
  compared; such entries are left out.
- Reading every record when the page opens may take long with hundreds kept; it
  runs on a worker, and the page shows the open ones first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Glyph's own processes are told by the session an editor reports | Also by the process that started them, which the report names now | An agent has no session to report before its first prompt, and those asked for the limits never do. They would show as `in the background` |
| The `sessions` folders are watched | Also the ends of the processes, by pidfd | The file of a killed process stays and nothing in the folder changes |
| The option carries the conversation | `--resume ID`, refused with a file or target | A file read later would take the place of the conversation |
| `ret` in a running Glyph of the project | It opens a window there, and looks for the conversation by its id | As joining does; the same code serves a new Glyph and this one |
| Files listed | Also `glyph-editor`'s `agent/{elsewhere,list,report,slash}.rs`, `glyph`'s `agent/{processes,peers}.rs`, `instance.rs`, and `concurrency.md`, `workspace.md`, `keymap.md` | The types and rows, taking up by id, the process and the folder in a report, the socket message |

## Status

Done, but for taking one up by hand.

Tried on 2027-01-01 with `claude` 2.1.358 in a terminal and the finder on the
real config folder: a prompt showed as `works` after 0.3 s, and after
`SIGKILL` the row was gone within 0.1 s while its file stayed.

| Deferred | Why | Where it would go |
|---|---|---|
| Taking a closed conversation up by hand in the window, here, in a running Glyph and in a new one | Needs somebody at the keyboard; tests cover the three ways with a stand-in | The maintainer |
