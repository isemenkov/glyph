# Change 393 Implementation Plan — Box with the tasks in the background

Glyph says only `2 in background` of the commands and helper agents that
Claude runs beside the conversation. Show them in a second small box under
the status box, one box for all of them: what each is, how long it runs, what
a helper agent does now, and how those that ended did.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#in-the-background),
[ui.md](../../architecture/ui.md#components) and changes
[370](370-agent-background-tasks.md), [371](371-stop-agent-tasks.md),
[386](386-agent-status-box.md).

## What is known

- `Progress::running_tasks` has id, purpose, start and call of each task.
  The call of a helper agent counts the calls it made.
- Claude Code also sends `task_progress` with what a helper agent does now
  (`Running Sleep for 15 seconds`). Glyph reads and drops it.
- No recording has tokens or a price for a task, nor progress of a command.
- The exit code is only in a sentence for people (`failed with exit code 3`).

## Scope recap

```text
╭────────────────────────────────────────────╮
│ ● working 1:12                 Claude work │
│ Opus 5.6 · auto                            │
│ 5h      ████████░░░░  64%            24:10 │
╰────────────────────────────────────────────╯
╭────────────────────────────────────────────╮
│ 2 in background · 1 failed                 │
│ ● Serve the docs                     12:40 │
│ ● Find the callers · 14 calls         0:48 │
│   Reading progress.rs                      │
│ ● Run the tests               failed  3:05 │
╰────────────────────────────────────────────╯
```

- **First row**: how many run, then how many were done, failed or stopped
  among those shown or left out below. Nothing is added at zero.
- **A task**: a dot in the color of how it stands, its purpose, the calls of
  a helper agent, its time. Running ones first, the oldest first.
- **A helper agent** has a second, muted row with what it does now.
- **Ended ones** stay with `done`, `failed` or `stopped` and the time they
  took until the user sends the next prompt, so that a failure is not missed.
- **No box** when there is nothing to show.
- **Pointer**: a click on a task goes to its row in the conversation, on the
  first row it opens `agent_tasks`; the wheel scrolls the conversation.
- **In less room**: without ended ones, then without the second rows, then
  the oldest with `+3 more`, then no box.

Out of scope: output of a running command; the exit code; stopping from the
box (`agent_tasks` does); the page of all projects; tasks marked `ambient`.

## Sources of truth

- `glyph-agent`: `incoming.rs` and the recordings `background.out.jsonl`,
  `background-asks.out.jsonl`, `stop-task.out.jsonl`.
- `glyph-editor`: `agent/status_box.rs`, `agent/progress/tasks.rs`,
  `agent/tasks.rs`. `glyph-ui`: `agent_status.rs`, `hit.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | |
| One box or one for each task | One for all, decided by the maintainer | |
| Place | Under the status box, half a row between, as wide as it; at the top when that one is hidden | Reads as one column, the eye has one place to look |
| The count in the status box | Left out while this box is shown, else as today | Nothing twice, nothing lost |
| Room | Both boxes together take at most half the height of the view; the status box goes first | Limits and questions matter more than tasks |
| A waiting question | This box is not drawn while it would cover a row of one; the status box decides for itself | The rule of change 386 |
| How long ended ones stay | Until the next prompt | A time limit would hide a failure while the user is away |
| What a helper agent does | `task_progress` as a new event, the last one kept for each task | Told by Claude Code itself, also when its calls are not |
| Hiding it | `toggle_agent_tasks_box` on `space t t`, `agent-tasks-box = false` in `config.toml`; on by default | Apart from the status box: one may want only one of them |
| Drawing | The component of the status box draws both, with its colors | The same frame, dot and rows; no second copy |
| Waking up | Each second only while a running task is in a box in view | An idle Glyph stays idle |
| Dependencies | None | |
| Version bump | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-agent/src/{event,incoming}.rs`, `incoming/tests.rs` | The event of a task's step |
| `crates/glyph-editor/src/agent/progress/tasks.rs` | The step; the ended ones until the next prompt |
| `crates/glyph-editor/src/agent/tasks_box.rs` (new) | What the box says for a view and its room, the command, its clock, the click |
| `crates/glyph-editor/src/agent/{status_box,tasks,progress}.rs`, `agent.rs`, `lib.rs`, `editor/` settings | Shared rows and room, the count left out, the command and the setting |
| `crates/glyph-ui/src/{agent_status,hit}.rs` | Two boxes in a view, the row under the pointer |
| `crates/glyph-config/src/{config,settings}.rs`, `default_keymap.toml` | `agent-tasks-box`, `space t t` |
| `crates/glyph/src/app.rs` | The setting applied, click and wheel |
| Tests beside each, snapshots in `crates/glyph-ui/tests/` | Tests |
| `docs/architecture/{agents,ui,config,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — What is known of a task

The step of a helper agent and the ended tasks, kept in `Progress`.

## Phase B — What the box says

Rows, forms by room, the count in the status box, command, setting, clock.

## Phase C — The box

Drawing, pointer, snapshots.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Reading**: the steps in the recordings; one without a text or for a task
  not known.
- **Rows**: a command, a helper agent with and without a step, each way to
  end, a pause, a task without a call; order; a long purpose cut.
- **Ended ones**: stay after the turn, go at the next prompt and when the
  process ends; the box goes with the last.
- **Room**: each form on both sides of its limit, with and without the status
  box; the count comes back to the status box without this one.
- **Question**: none of it over one that waits, back after the answer.
- **Clock**: each second with a running task in view; none with only ended
  ones, hidden, or out of view.
- **Pointer**: a task, its second row, the first row, one that has just
  ended, the wheel.
- **Config**: the key and the toggle.
- **UI**: snapshots of both boxes, this one alone, each form and color.
- By hand in the window with the real `claude`. Uses the maintainer's plan, so
  it is asked for first.
- The tests of the touched crates in one run, so that `small_chunks` is on as
  on `CI`, then `make lint`. The full check is left to `CI`.

## Definition of done

- One look tells which tasks run, for how long, and whether one failed.
- No part of a question that waits is under a box.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Two boxes cover more text. The limit of half the height may be too much in
  daily use.
- `task_progress` is not documented; without it the second row is missing and
  nothing else.
- Purposes of commands are written by the agent and may be long.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Ended ones say `done`, `failed` or `stopped` | Also `ended` when nobody said how, and `paused`, which stays over a prompt | The rows of the conversation tell them too, and a paused task may still go on |
| As wide as the status box | At least 20 cells, and then the first row may say `2 running` for `2 in background` | The status box in its shortest form can be too narrow for a purpose and a time |
| A click on the first row opens `agent_tasks` | One on `+3 more` too | It stands for no single task |
| The row under the pointer | `Hit::AgentTasks` has a number of the task, kept for as long as it is told of | A task may end between the last frame and the click, which moves the rows |

Ended ones go when the process ends, as planned under `Tests`. It also ends
after 30 minutes without use, so a failure is then no longer in the box, only in
the row of the conversation.

## Status

Done, but for trying it in the window with the real `claude` and the run on
`CI`. Landed as 0.14.12 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Output of a running command | Its file is named only in a sentence for the model | A change of its own |
| Exit code | Only in a sentence for people | With the output |
| Tokens of a helper agent | In no recording | Once Claude Code tells them |
| Trying it with the real `claude` | Uses the maintainer's plan, so it is asked for first | After approval |
| A green `CI` | It runs on a push | Right after the push |
