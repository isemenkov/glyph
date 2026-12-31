# Change 364 Implementation Plan — See what the agent does

While Claude works, the user cannot tell what happens: the status line
says only `working`, a call's row does not say whether it still runs, and
the output of a command is never shown. What is shown is hard to read:
clipped shell code, raw JSON, and every answered question in full. Show
what is done now, for how long, why, and what came of each step.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[348](348-agent-messages.md) and [349](349-agent-conversation.md).

## What is known

From the code and the recordings in `crates/glyph-agent/tests/fixtures/`
(Claude Code 2.1.358):

| What | Today |
|---|---|
| State of a turn | `working`, the same for thinking, writing and a command of ten minutes |
| A call's row | Added when the call is complete; changed only when it failed |
| Output of a command | Reaches Glyph as a whole once the command ended; dropped unless it failed, then one clipped line |
| An edit's lines | Shown only in the question, so never for an edit that needs none |
| `status: requesting`, `thinking_tokens`, `task_started`, `task_notification` | Dropped. `thinking_tokens` counts what was thought so far; the notification has `duration_ms` |
| Start of a call (`content_block_start`, `tool_use`) | Dropped. Names the tool before its arguments are there, so a long `Write` looks like nothing happens |
| Purpose of a command (`description`) | Sent with every command recorded, kept as `note`; shown in the question only, its row has the first 120 chars of the shell code |
| An answered question | Stays whole, with `You allowed it.` below, though its call has a row too. A conversation of the maintainer on 2026-12-31 was mostly such blocks |
| Calls of other tools | Name and raw JSON, such as `ToolSearch {"query":"select:TaskStop"}` |
| Text of the thinking | Empty in every recording, with and without pieces: only the count can be shown |
| Output of a command while it runs | Not in any recording |

## Scope recap

- **The status line of the prompt** says the step and its time:
  `Claude · manual · thinking 0:08 · 297 tokens`,
  `Claude · manual · Run the tests again 0:17`.
- **Rows in plain words**: a command's row is its purpose, and the shell
  code only when none was sent. Other tools say what they do, without
  JSON.
- **Answered questions become one row**: the question goes, and the row of
  its call says `allowed`, or `refused` with the reason typed.
- **Rows of calls** say how they stand: running, done with the time it
  took, failed, stopped.
- **Details of a row**: `ret` on it shows under it what the call was given,
  the whole command first, and gave back; `ret` again hides it.
- **Helper agents**: how many calls each made, on the row of the call that
  started it.
- **The end of a turn**: one line with its time and calls.

Out of scope: what a question shows while it waits, choices and plans,
the text of the thinking and output while a command runs
(neither is sent), notifications on the desktop, cost, a panel of all
conversations, details of conversations taken up again.

What it looks like:

```text
> fix the failing test

- read `src/lib.rs` · done
- Run the tests of the parser · allowed · failed 0:42
    test parse ... FAILED
    test result: FAILED. 11 passed; 1 failed
- edit `src/parse.rs` +3 -1 · allowed · done
- Run the tests again · allowed · running

────────────────────────────────────────────
 Claude · manual · Run the tests again 0:17
```

## Sources of truth

- The recordings named above, `edit`, `interrupt`, `plan` and `shell` in
  particular.
- `SDKThinkingTokensMessage`, `SDKTaskStartedMessage`,
  `SDKTaskNotificationMessage` and `SDKToolProgressMessage` in `sdk.d.ts`
  of `@anthropic-ai/claude-agent-sdk` 0.3.355, names to be checked there
  in Phase A.
- The loader's clock: `crates/glyph-editor/src/activity.rs`
  (`tick_activities`, `activity_deadline`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It completes that experiment's conversation |
| Where the running time stands | In the status line only; a row gets its time when the call ends | A text that changes every second would move cursors, searches and comments in it, and lay out the text anew |
| What the step is | The oldest call still running; else what the agent does: thinks, writes, prepares a call, waits for the model | With several calls at once `+N` follows, as in the loader |
| Time of a step | Counted by Glyph from the event to the event, without the wait for the user's answer | The messages carry a time for some commands only |
| While a question waits | `asks` as today, no time | The user is the one waited for |
| Several conversations | Each keeps its own step and times; the list shows the step in place of `working` | Otherwise only the one in front could be followed |
| A command's row | Its purpose, on one line, clipped as today, control characters named. Without one the command as today | The purpose says why; shell code of several lines clipped at 120 chars says nothing |
| A purpose that does not fit the command | The question shows the whole command before a yes, as today; the row's details show it at any time, also for a command that ran unasked | The agent writes the purpose, so it must never stand in for the command where the user decides |
| Rows of other tools | Words for the known ones: searches name the pattern, web calls the address or query, a helper agent its task, `ToolSearch` is `look up its tools`. Any other: `use <name>`. The input is in the details | JSON is for programs |
| When a question goes | With its answer. A question withdrawn turns into `not answered` on the row. Without a row for its call it gets one | One step, one row. Nothing is lost: the details have all the question had |
| Where the cursor is in a question that goes | On the row of its call | The place it was about |
| Comments on a question that goes | The question then stays whole | A comment must not lose its lines |
| A command in the background | `started in the background`, not `done` | Its result comes when it starts, not when it ends |
| Where details are shown | In the conversation's own text, under the row | Can be searched, copied and commented on like the rest; virtual rows cannot |
| Key | `ret` in normal mode on a call's row. A question or plan waiting comes first, as today | `ret` acts in every list; no new key to learn. Off a call's row it does what it does today |
| Shown without asking | A failed command's last 10 lines | That is what one looks for; everything else stays one row |
| How much is shown | The first 100 and last 400 lines, with the number left out between them | An output of megabytes must not slow the conversation |
| How much is kept | At most 256 KiB for a call and 16 MiB for a conversation, the oldest given up first; then the row says `output no longer kept` | Bounded memory over a day of work |
| Control characters in output | Colour codes are removed, all others named as in a question | An output must not hide or draw over anything |
| An edit's details | Its lines as in the question | The code exists |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/event.rs`, `incoming.rs`, `incoming/tests.rs`,
  `lib.rs`.
- `crates/glyph-editor/src/agent/progress.rs` (new: the step, times,
  kept results), `agent.rs`, `agent/conversation.rs`, `agent/prompt.rs`,
  `agent/list.rs` (rows of conversations taken up again), `activity.rs`,
  and their tests.
- `crates/glyph-ui/src/` snapshots of the status line and conversation.
- `docs/architecture/agents.md`, `docs/keymap.md` (fixed keys),
  `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Messages

An event for each step: asked the model, thinks with its count, writes a
text, prepares a call of a tool. An unknown one stays harmless. Read the
types for a message about calls under way; if there is one, it is used
for commands that run long.

## Phase B — Status line

The step and its time, redrawn once a second only while a turn is under
way and its status line or the list is on screen.

## Phase C — Rows

The words of each row, answered questions folded into the row of their
call. How each call stands, its time, the calls of helper agents, the line at
the end of a turn. Stopping, a dead agent and a call whose end is unknown
leave no row `running`.

## Phase D — Details

Keeping results, showing and hiding them, the limits.

## Tests

- A command's row with a purpose, without one, with one of several lines
  and with control characters; a row for each known tool and an unknown
  one, none with JSON.
- A question allowed, refused with and without a reason, and withdrawn
  leaves one row; its details give the whole command. Two questions at
  once, answered in either order. One with a comment stays.
- Every recording gives the steps in order; any split gives the same.
- Times with a clock set by the test: a call, two at once, a question in
  between, a stop, an agent that dies.
- No row says `running` after the end of a turn, however it ended.
- Details shown and hidden give the text from before, also while a new
  text arrives below; a comment and a cursor further down stay where they
  are.
- An output over the limits, one with colour codes and with control
  characters.
- `ret` with a question waiting opens the question, also on a row.
- No redraw is asked for without a turn under way.
- The fuzz target `agent_messages` runs for a minute without a crash.
- UI snapshots of the status line at each step and of a row with details.
- By hand in the window with the real `claude`: a task with a long
  command and a helper agent. Uses the maintainer's plan, asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui`, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- At any moment of a turn the status line says what is done and for how
  long.
- Each step is one row that says in words what it is for; the whole
  command is one `ret` away.
- What a command printed can be read in Glyph once it ended.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- The progress messages are not documented; an update of Claude Code can
  drop them. The step then falls back to `working` with its time.
- A command that runs long still shows no output until it ends. If that
  is what is missed most, it needs an answer from outside these messages.
- Details in the text change the lines below them; comments on the
  conversation must move along.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| All control characters but colour codes named as in a question | Tabs stay as they are | They hide nothing, and every line of a file read or of a `Makefile` would show `\t` |
| Steps: asked the model, thinks, writes, prepares a call | Also shortening the conversation (`status: compacting` in the types) | It can take a minute, and nothing would say so |
| A message about calls under way, if there is one, is used for commands that run long | `tool_progress` only tells that a call runs whose question was taken back; times stay those Glyph counts | It is in no recording, and whether its time counts the wait for the answer is not known |
| A command in the background: by its argument | Also one moved there later (`task_started`, `task_updated`) | Its row would say `done` while it runs |
| `ret` again hides the details | Not while a comment is on them; a message says so | As for a question: a comment must not lose its lines |
| 16 MiB kept for a conversation | Counts outputs and the arguments of calls, commands left out | The whole command must stay one `ret` away |
| A failed command's last 10 lines | Each cut to 400 chars, with the number of lines before them; not for conversations taken up again, whose row has the first line as before | One line can be the whole output of a build |
| Times on rows and in the status line | From one second on | `0:00` on every read says nothing |
| Every turn ends with a line | None for a turn under a second without calls, nor when the agent itself ended | The message about the end is there |
| Files as listed | Also `agent/choice.rs`, `agent/comments.rs`, `picker/mod.rs` (a wider column for the step); no new code in `glyph-ui`; tests of `glyph` | Wiring; the column cut the time off |

## Status

Implemented 2026-12-31, 0.13.118 (untagged). All 4235 tests of
`glyph-agent`, `glyph-editor`, `glyph-ui` and `glyph` that ran pass (3
skipped), `make lint` is clean and `agent_messages` ran for a minute
without a crash. The full check is left to `CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it by hand in the window with the real `claude` | It uses the maintainer's plan and needs their yes | This change, before the experiment is judged |
