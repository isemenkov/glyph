# Change 371 Implementation Plan — Stop the agent with a key, and single tasks

What Claude does now can be stopped with `exp_agents_stop`, but no key does
it and nothing on the screen says so. A single task in the background
cannot be stopped at all. Give the prompt a key that stops the turn, and
let one task in the background be chosen and stopped.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[349](349-agent-conversation.md) and [364](364-see-what-the-agent-does.md);
needs [370](370-agent-background-tasks.md) for the live list of tasks.

## What is known

- `exp_agents_stop` sends `interrupt`; the status says `stopping`, then
  the turn ends with `Stopped after …` and the conversation goes on. It
  is tested and `interrupt` is recorded. With no turn under way it says
  `Claude is not working`.
- The hints beside the prompt name `ret`, `S-tab`, `A-ret` and `@`, not
  how to stop.
- `C-c` is bound to nothing by default in insert and normal mode. On an
  open question it leaves the question for later.
- Claude Code 2.1.358 knows a control request `stop_task` with a
  `task_id`. Found in the text of its program, not tried.
- That text also suggests that an `interrupt` can stop helper agents in
  the background along with the turn. Not tried.

## Scope recap

- **`C-c` in the prompt or the conversation** stops the turn under way.
- **The hint** `C-c stop` is shown while there is a turn to stop.
- **`exp_agents_tasks`** lists the tasks in the background of the current
  conversation; one can be stopped there.

Out of scope: moving a running command to the background, the output of a
task while it runs, stopping all tasks at once, taking back a prompt that
waits for the end of the turn.

## Sources of truth

- Recordings made in Phase A with the installed `claude`.
- The control requests `interrupt` and `stop_task` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk`, names to be checked there in Phase A.
- The picker of conversations, `PickerKind::Agents`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It completes that experiment |
| Key to stop the turn | `C-c`, a fixed key of the prompt and the conversation, in insert and normal mode, only while a turn is under way | Known from terminals. `esc` must stay the way out of insert mode; stopping by it would happen by accident |
| `C-c` otherwise | Is not taken: a binding of the user works | Nothing to stop |
| `C-c` on an open question | Leaves it for later, as today; once it is closed, `C-c` stops the turn | A key keeps its meaning |
| `C-c` again while it says `stopping` | Does nothing | One request is enough; `exp_agents_stop` can still send another |
| Text typed in the prompt | Stays | It may be the next prompt |
| Hint | `C-c stop` first among the hints during a turn; `S-tab` gives up its place | It is what one looks for then |
| Tasks in the background when the turn is stopped | Go on, if Claude Code allows it; Phase A shows what `interrupt` does. If it stops them, their rows say `stopped` | The turn is what the user stops. Nothing may be shown as running that is not |
| Choosing a task | A picker, `exp_agents_tasks`, with what each is for and its time | Works from anywhere and shows all; rows may be far up in the text |
| Key to stop a task there | `A-d`, after a question `Stop <task>? y / n`; `ret` goes to its row in the conversation | `A-d` removes in the prompt's files; work can be lost, so it asks |
| After it | The row says `stopped` once Claude Code says so; when it refuses, a message says why | Only what is known is shown |
| Bound key for `exp_agents_tasks` | None | Experiments bind no key |
| Dependencies | None | |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/outgoing.rs` (`stop_task`), its tests, `lib.rs`,
  `tests/fixtures/stop-task.{in,out}.jsonl` (new).
- `crates/glyph-editor/src/agent/tasks.rs` (new: the picker and stopping),
  `agent.rs` (command), `agent/prompt.rs` (`C-c`), `agent/files.rs`
  (hints), `picker/mod.rs`, `picker/item.rs`, `picker/action.rs`.
- `crates/glyph-editor/tests/agents/stop.rs` (new), `tests/agents.rs`,
  `tests/commands.rs`, `tests/experimental.rs`.
- `crates/glyph-ui/tests/agent.rs`: snapshots of the hint and the picker.
- `docs/keymap.md`, `docs/architecture/agents.md`,
  `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Messages

Record with the real `claude`, asked for first as it uses the maintainer's
plan: `stop_task` for a command and for a helper agent, for a task that
already ended, and `interrupt` with both running in the background. If
`stop_task` is not taken by `claude -p`, stop and ask; Phase B stands
without it.

## Phase B — `C-c` and its hint

## Phase C — The list of tasks and stopping one

## Tests

- `C-c` in insert and normal mode of the prompt and in the conversation
  sends one `interrupt`, keeps the text typed, and does nothing more while
  `stopping`.
- At rest `C-c` runs what the user bound to it; in other documents it is
  never taken.
- On an open question it leaves the question, the next one stops the turn.
- The hint is there during a turn only.
- The picker lists the live tasks of the current conversation, keeps up
  while open, and says so when there are none.
- `A-d` asks; `y` sends `stop_task` with the right id, `n` and `esc`
  nothing. A task that ends while it asks sends nothing.
- A refusal is shown; the row says `stopped` after the message only.
- Without the experiment the command and the key do nothing.
- By hand in the window: stop a turn, and one of two tasks.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- One key stops the turn, and the prompt's hints name it.
- One task in the background can be stopped while the others and the
  conversation go on.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- `stop_task` is not documented for use without the SDK.
- `interrupt` may end background tasks and offer no way to spare them.
- Who binds `C-c` loses that binding in the prompt during a turn.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| One recording, `stop-task` | Also `interrupt-spare`: a turn stopped while two commands and a helper agent run in the background | A plain `interrupt` ends the helper agents there and spares the commands; with `spare_background_tasks` all go on |
| `interrupt` for the turn | `stop_turn`, which asks to spare the background; `interrupt` is left for the end of the process | The decision was that the tasks go on where Claude Code allows it. The types of the SDK leave the field out; a version without it does as before |
| Not said that `exp_agents_stop` changes | It spares the helper agents too | It is the same request |
| `Event::Tasks` as it was | A `Task` also carries what it is for | A task without a known call needs a name in the list |
| `picker/mod.rs`, `item.rs`, `action.rs` | Also `picker/rank.rs`, `pickers.rs`, `prompt.rs`, `editor/prompt.rs`, `agent/list.rs`, `agent/progress.rs`, `agent/progress/tasks.rs`, `glyph/src/app.rs` | The new kinds of picker and prompt, and the times in the open list |
| The list of the live tasks | Without the `ambient` ones | As the count in the status line |
| Not said what a failed call of a helper agent in the background is while the turn stops | It says `failed`, not `stopped` | Its helper goes on, so nobody stopped it |

What Phase A showed: `stop_task` is taken by `claude -p` for a command and
a helper agent, during a turn and at rest. The end and the new list come
before the answer. A task that has ended, or never was, is answered without
an error, so Glyph looks itself whether it still runs; a refusal was not
seen and is tested on a made-up message. When a helper agent is stopped,
Claude Code begins a turn by itself.

## Status

Done in 0.13.127 (untagged). Tests of `glyph-agent`, `glyph-editor`,
`glyph-ui` and `glyph` and `make lint` pass locally; the full check is left
to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it in the window with the real `claude`: stop a turn, and one of two tasks | Needs the window and the maintainer's plan | This change |
