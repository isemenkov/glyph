# Change 389 Implementation Plan — Acting from the page of all agents

The page of change [387](387-agents-of-all-editors.md) tells that an agent
waits or goes wrong. Read there the whole question, stop an agent of any
editor, and go to the next that waits wherever it is.

Roadmap row: [change requests](../../roadmap.md#change-requests). Needs
[387](387-agents-of-all-editors.md). Builds on
[agents.md](../../architecture/agents.md) and changes
[349](349-agent-conversation.md), [371](371-stop-agent-tasks.md).

## What is known

- A question shows all that a yes allows, only `y` allows, and no key counts in
  the first 0.3 s.
- The report of an editor has the question on one line.
- The agents run as the same user as the editors, and so does all they start.
  What the socket takes from a page it would take from them too.

## Scope recap

- **`tab`** on a conversation that waits unfolds its question below the row, as
  written in the conversation; `tab` again folds it.
- **`x`** stops what the agent does, after a question that names the
  conversation and its project; the conversation goes on, as with `agent_stop`.
- **`ret`** on one that waits goes to it and opens its question, ready to be
  answered there.
- **`agent_next_waiting`** (`space i w`) goes on to the conversations of other
  editors when none of this one waits.

Out of scope: answering on the page (see Decisions); sending prompts from it;
closing conversations of other editors.

## Sources of truth

- `glyph-editor`: `agent.rs` (`Asked`, `stop_agent`), `agent/prompt.rs`
  (`agent_question_key`, `answer_agent`, `open_agent_question`), `agent/list.rs`
  (`go_to_waiting_agent`), `agent/tasks.rs`, `agent/board.rs`.
- `glyph`: `instance.rs`, `agent/peers.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, as the page | Decided by the maintainer for the page |
| Answering on the page | No: `ret` opens the question in its editor | A yes over the socket could be given by any process of the user, so by a command of an agent, to its own questions. The peer cannot be told apart safely: a process can leave its parent. With `ret` and `y` it is one key more, and a yes stays a key pressed in the editor that asks |
| Stopping over the socket | Yes | The worst a wrong one does is a stopped turn, which the next prompt goes on with. The user could be annoyed, nothing is allowed |
| Question before stopping | Yes, unlike `agent_stop` | The cursor can be on another row than thought when rows move, and the conversation is not in view |
| The whole question | Sent in the report while it waits, up to 64 KB, then cut with a note that the rest is in its editor | Nothing is allowed on the page, so a cut is safe there |
| What is stopped | The turn under way when `x` was confirmed; the message names it, another one is left alone | It may have ended and a new one begun meanwhile |
| `space i w` | Conversations of this editor first, then others by how long they wait; asks the other editors once, for at most 500 ms | One key for whatever waits |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/{report,board,list}.rs`, `agent.rs` | The whole question, folding, stopping with its question, the next that waits |
| `crates/glyph-editor/src/request/agent.rs` | `StopElsewhere`, `FindWaiting` |
| `crates/glyph/src/instance.rs`, `agent/peers.rs`, `app.rs` | The message `stop`, asking once |
| Tests beside each, UI snapshots | Tests |
| `docs/architecture/{agents,files}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The whole question

In the report and on the page; `ret` opens it in its editor.

## Phase B — Stopping

The key, its question, the message, what the other editor says back.

## Phase C — The next that waits

`agent_next_waiting` over all editors.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Question**: a command, an edit, a choice, a plan, trust in a folder; over
  64 KB; invisible characters written out; answered elsewhere while unfolded.
- **Stopping**: this editor, another, one at rest, a turn that ended meanwhile,
  an editor that is gone; `n` and `esc` stop nothing.
- **Socket**: there is no message that answers a question.
- **Next**: own ones first, then others, none at all, an editor that does not
  answer in time.
- **UI**: snapshot with a question unfolded.
- By hand with two projects and the real `claude`. Uses the maintainer's plan,
  so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui
  -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- From the page any question can be read whole, and any agent of a running
  Glyph stopped.
- `space i w` finds whatever waits in any running Glyph.
- Nothing sent over the socket can allow an agent anything.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The question opens only when the user is at the conversation and pressed no
  key for 1 s; after `ret` it must open at once, yet still ignore keys for the
  first 0.3 s.
- Without a token the window of the other editor may open without the focus;
  then the message here has to say where the question is.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A question up to 64 KB | Also at most 256 KB for all of an editor | A report is one line, and the reader refuses one over 1 MiB |
| "As written in the conversation" | For a plan its text too | The conversation only says that there is one |
| Keys ignored for the first 0.3 s | Also whether to trust the folder, and again from when the new window first has the focus | That question took keys at once, and a window can take longer than 0.3 s to open |
| | A question answered in one window closes in the others | `ret` now opens a second one of the same question often; a `y` or `n` to one left open could have cleared or closed the conversation |
| | `agent_next_waiting` works over ssh | It finds conversations of this computer, as the page does |
| | An editor that gives no answer in 500 ms is told when nothing else waits | "None waits" would not be known |
| Files listed | Also `agent/{choice,conversation,plan,progress,prompt,tasks}.rs`, `prompt.rs`, `editor/prompt.rs`, `remote.rs`, `lib.rs`, and `glyph`'s `agent.rs`, `app/{agent,session}.rs` and `outcome/session.rs`; `concurrency.md`, `remote.md` | The question's text and its keys, the count of turns, the ssh rule, wiring |

## Status

Done, but for trying it by hand. Landed as 0.14.8 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it with two projects and the real `claude` | Uses the maintainer's plan, so it is asked for first | After approval |
| Answering on the page | Agents could answer themselves over the socket | A change of its own, if a safe way is found |
