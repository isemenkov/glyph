# Change 370 Implementation Plan — What runs in the background

A command or helper agent that Claude Code runs in the background is shown
as `started in the background` for ever, and once the turn ends the status
line says `ready` as if nothing ran. Show how many tasks run in the
background, say on their rows how they ended, and keep the agent's process
exactly as long as one runs.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[355](355-several-conversations.md) and
[364](364-see-what-the-agent-does.md). Stopping tasks is
[371](371-stop-agent-tasks.md).

## What is known

From the code:

- `Reader::task` reads `task_started`, `task_updated` and
  `task_notification`, but only `Event::Background` leaves it: that a call
  went to the background. The end of a task is dropped.
- `Stand::Background` is never left, so the row never changes again.
- `+N` in the status line counts other calls of the turn that run at the
  same time, not background tasks.
- The process ends after 30 minutes without use unless it is
  `Process::RunsMore`, which only a command called with
  `run_in_background` sets. So a command moved to the background later, or
  a helper agent there, can be killed while it works; and after one
  background command the process never ends for want of use. Read in the
  code, not reproduced.

From the text inside the program of Claude Code 2.1.358, not yet seen in a
run:

- `system/background_tasks_changed` has all live background tasks in
  `tasks`, and comes on every change of that list. It is meant to replace
  the list kept before.
- Nothing is sent when a process starts: the list is empty then.
- A task that ends leaves the list after its own `task_notification`, but
  it can also leave without one. The order against `task_started` is not
  promised.
- Entries can be marked `ambient` and can have a `parent_task_id`.

## Scope recap

- **The count** of tasks in the background, in the prompt's status line and
  in the list of conversations, during a turn and after it.
- **Rows** say how a background task ended.
- **The process** stays while a task runs in the background, and ends for
  want of use after the last one ended.

Out of scope: stopping a task (371), a list of tasks, their output while
they run.

## Sources of truth

- Recordings made in Phase A with the installed `claude`.
- `SDKBackgroundTasksChangedMessage` and the `SDKTask…Message` types in
  `sdk.d.ts` of `@anthropic-ai/claude-agent-sdk`, names to be checked there
  in Phase A.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It completes what that experiment shows |
| Where the count comes from | The list in `background_tasks_changed`, each one replacing the last | Counting starts and ends goes wrong for good when one is missed |
| A Claude Code that does not send it | Until the first such message of a process, tasks are counted from their starts and ends | An older version would else show nothing |
| What counts | Every entry but `ambient` ones; what `ambient` marks is checked in Phase A | The count should be of work, not of helpers of Claude Code itself |
| Words, at rest | `ready · 2 in background` | `ready` stays true: a prompt can be sent |
| Words, during a turn | `running tests 0:12 +1 · 2 in background` | `+1` keeps its meaning, and the words tell the two apart |
| With none | Nothing is added | The line is short of room |
| While a question, plan or choice waits | The count is shown after `asks` too | The tasks go on meanwhile |
| List of conversations | The same words after the state | One sees which conversation still works |
| Rows at the end | `done in the background 1:42`, `failed in the background 1:42`, `stopped`; the time from the start as Glyph counted it | The result of the call came when it started, so only this tells the end |
| A task that leaves the list without a word on its end | `ended in the background` | Nothing is claimed that is not known |
| The process ends while tasks run | Their rows say `may have run`, the count goes | As for calls of a turn cut off |
| Idle end of the process | Not while the list has any entry, `ambient` ones included; the 30 minutes count from the last message as today | Ending it would kill the task. This replaces `Process::RunsMore` |
| A background task that never ends, such as a server | Keeps the process, as today | The user started it, and the count now shows it |
| Unreadable messages | Passed over, the last list stays | As for all that tells of progress |
| Dependencies | None | |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/event.rs` (`Event::Tasks` with the live list,
  `Event::TaskEnded`), `incoming.rs`, `lib.rs`, `incoming/tests.rs`,
  `tests/fixtures/background.{in,out}.jsonl` (new).
- `crates/glyph-editor/src/agent.rs`, `agent/progress.rs` (rows, count),
  `agent/list.rs` (state in the list, idle end), and wherever
  `Process::RunsMore` is matched.
- `crates/glyph-editor/tests/agents/background.rs` (new),
  `tests/agents.rs`.
- `crates/glyph-ui/tests/agent.rs`: a snapshot of the status line.
- `docs/architecture/agents.md`, `docs/architecture/code-map.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Messages

Record a run with the real `claude`: a background command that ends, one
that fails, a helper agent in the background, and a turn that ends before
they do. It uses the maintainer's plan, so it is asked for first. Write the
events from what was recorded. If `background_tasks_changed` does not come
from `claude -p`, stop and ask: the count would then rest on starts and
ends alone.

## Phase B — Count and rows

The list in `Progress`, the words in the status line and the list of
conversations, the rows at the end.

## Phase C — The process

The idle end by the live list; `Process::RunsMore` goes.

## Tests

- The recording gives the lists and ends, split at any byte alike.
- The count goes up and down, is shown at rest, during a turn and with a
  question waiting, and is absent at zero.
- A list replaces the one before; a missed end leaves no count behind.
- Without `background_tasks_changed` starts and ends are counted.
- Rows: done, failed, stopped, ended without a word, process gone; an end
  that comes before the result of the call.
- Two conversations each show their own count, a parked one included.
- After 30 minutes without use the process stays with a command moved to
  the background and with a helper agent there, and ends once the list is
  empty and the time is over.
- A new process starts with no tasks.
- The fuzz target `agent_messages` runs for a minute without a crash.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- With two tasks in the background the status line says so, also after the
  turn, and the number goes down as they end.
- No row says `started in the background` once its task ended.
- No task in the background is killed for want of use.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- The messages are not documented for use without the SDK and can change.
- Claude Code may begin a turn by itself when a task ends. Glyph then
  shows it as any other turn; the recording shows whether it does.
- Changes [368](368-agent-slash-commands.md) and
  [369](369-talk-at-the-lines.md) touch the same files; whichever lands
  later adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| One recording, `background` | Also `background-asks`: a helper agent whose question waits through another turn | The first showed that a helper agent goes on after the turn |
| Not said what the calls of a helper agent in the background do to a turn | They begin none, are not the step of the status line, and run on when a turn ends | Each would have turned `ready` into `working` with no end to come |
| Not said what becomes of its questions | They stay open over the end of a turn | Claude Code goes on waiting; dropped, the helper would wait for ever and now keep the process |
| Rows `done`, `failed`, `stopped`, `ended` | Also `paused in the background` | A paused task leaves the list too, but may go on |
| Not said for conversations taken up again | A command started in the background there says `may have run` | Its process is gone |
| `Event::Tasks`, `Event::TaskEnded` | `Event::Background` also carries the task and may have no call | To tie the list to rows, and to count where no list comes |
| `agent/progress.rs` | The tasks are in `agent/progress/tasks.rs`; `agent/prompt.rs` and `agent/slash.rs` changed too | `progress.rs` is long; questions, and the ends of the process |

What Phase A showed: `background_tasks_changed` comes from `claude -p`,
right before `task_started` and right after `task_notification`; Claude
Code begins a turn by itself when a task ends; `ambient` marks, by the
types, what is no activity, such as watchers, and was in no recording. The
types also say that a list comes after a repeated `initialize`.

## Status

Done in 0.13.126 (untagged). Tests of `glyph-agent`, `glyph-editor`,
`glyph-ui` and `glyph`, `make lint` and a minute of the fuzz target
`agent_messages` pass locally; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it in the window with the real `claude` | Uses the maintainer's plan, asked for first | This change |
