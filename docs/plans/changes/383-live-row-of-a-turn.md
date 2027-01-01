# Change 383 Implementation Plan — Show in the conversation that the agent works

That Claude is thinking shows only as a few words and a timer in the status
line of the prompt, which is easy to miss. Show it at the end of the
conversation too, where the next text will appear, for as long as the turn
goes on.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#what-it-does) and changes
[364](364-see-what-the-agent-does.md),
[375](375-agent-page-as-one.md).

## What is known

- `Progress::status` has the step, its time, `+N` for other calls and the
  tokens of the thinking. The status line of the prompt, the list of
  conversations and the heads of talks show it; the conversation does not.
- Claude Code sends no text of the thinking: it is empty in every
  recording. Only the time and the number of tokens can be shown.
- A view can have virtual rows after its last line (`Block::line` at the
  line count). They are not text, and can have a colored bar (`RowGuide`)
  and colored parts (`RoleSpan`).
- `last_row_shown` counts such rows, but `go_to_end` scrolls to the cursor
  on the last line of the text only. With a row below it out of sight,
  `goes_along` would be false and the view would stop following.
- `tick_agents` runs once a second while a time is on the screen. It asks
  whether the prompt is in view, not the conversation.

## Scope recap

One row at the end of the conversation, an empty one above it:

```text
> fix the parser bug

│ ● thinking 0:08 · 297 tokens
```

| State | Row |
|---|---|
| Working | The words of the status line: `waiting for the model`, `thinking`, `writing`, `preparing …`, the call that runs |
| Saving the project's state before the prompt is sent | `saves the project's state` |
| Stopping | `stopping`, the dot still |
| A question, a choice or a plan waits | None: what waits for the user has to stand out |
| Ready, failed, not trusted, background tasks only | None |

The dot changes between `●` and `○` each second, with the time.

In scope: every view of a conversation, in all windows, also when it is
split or its prompt is not in view.

Out of scope: the status line, the list and the heads of talks, which stay
as they are; the text of the thinking; a smooth animation; a sound or a
desktop notification; the looks of other blocks
([382](382-blocks-told-apart.md)).

## Sources of truth

- `glyph-editor`: `agent/progress.rs` (`Progress::status`,
  `timed_agents`, `tick_agents`, `agents_second`), `agent.rs`
  (`agent_status`, `goes_along`, `go_to_end`, `go_along_to`,
  `keep_at_end`), `rows.rs` (`BlockSource`, `VirtualRow`, `RowGuide`),
  `editor/rows.rs` (`set_blocks`), `agent/talk/rows.rs`
  (`sync_talk_rows`, the pattern to follow).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, proposed to the maintainer, who then asked for this plan | It shows a state Glyph already has, in a core feature |
| Where | A row at the end of the conversation | The eyes are there while waiting. Coloring the status line alone keeps it at the edge |
| Text or virtual row | Virtual rows with a source of their own, `BlockSource::AgentStep` | Text would be found by search, copied, commented on and written anew every second |
| Words | Those of `Progress::status`, cut to the width of the view | One source, so that the row and the status line never differ |
| While a call runs | The row stays and names the call | The call's own row says `running` without a time, and may be far up when several run |
| Color | Bar and dot in the color of `info`, words in the text color, time and tokens muted | An existing key that themes set, and the one 382 takes for `running` |
| Movement | The dot, once a second, by the seconds shown | It proves that Glyph is alive and costs no frame beyond those for the time. A smooth spinner would draw all the time |
| Empty row above | Yes | Sets it off from an answer being written |
| Following | `go_to_end` brings the rows after the text into view too, and a view that went along before the row came still does after | Else the row would stop the view from following, or stay out of sight |
| A view scrolled up | Not moved by the row coming, changing or going | The user reads there; the status line still tells the state |
| Setting to turn it off | None | One quiet row; can be added if it disturbs |
| Order with 382 | Either first | No shared drawing code. Whichever lands second merges `progress.rs`, `agent.rs` and `agents.md` |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/step_row.rs` (new) | Makes the row and brings it up to date in every view of a conversation |
| `crates/glyph-editor/src/agent/progress.rs` | The status in parts (words, time, tokens); the clock also runs for a conversation in view |
| `crates/glyph-editor/src/agent.rs` | Module; the row updated where the state changes; `go_to_end` with the rows after the text |
| `crates/glyph-editor/src/rows.rs` | `BlockSource::AgentStep` |
| `crates/glyph-editor/tests/agents/step_row.rs` (new), `tests/agents.rs`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,code-map}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Following with rows after the text

`go_to_end` and what uses it bring rows after the last line into view.
Tested with rows of the source `Test`; nothing to be seen yet.

## Phase B — The row

The status in parts, the new source, the row made and updated on each event
and each second, and taken away when the turn ends or a question waits.

## Phase C — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **States**: each row of the table above; the row goes at the end of a
  turn, after a stop, a failure and the end of the process.
- **Questions**: the row goes when one comes and is back after the answer;
  the question stays in sight as before.
- **Same words**: the row says what the status line says, also with `+N`
  and tokens.
- **Time**: one change a second; the clock runs with only the conversation
  in view, and not at all with neither it nor the prompt nor the list.
- **Following**: a view at the end goes along while the row comes, an
  answer streams in and the row goes; one scrolled up does not move; one
  with a selection keeps it; a view of one or two rows still shows the
  cursor; a change of size.
- **Not text**: the conversation's text, a search and a copy of all of it
  are the same with and without the row.
- **Several**: two views and two windows of one conversation; a parked
  conversation shows its own state, not that of the current one; a view
  that goes to another document loses the row.
- **UI**: snapshots of thinking with both dots, a running call with a long
  name in a narrow view, and the row below rendered Markdown.
- By hand in the window with the real `claude`. Uses the maintainer's plan,
  so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui`, then `make lint`. The full check is left to `CI`.

## Definition of done

- With the eyes on the conversation one sees that Claude works, on what and
  for how long, from the prompt being sent to the end of the turn.
- Following, scrolling, search, copy, comments and questions work as before.
- No more frames than one a second while nothing else changes.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Following is the delicate part: `goes_along`, `go_along_to` and
  `still_stands` compare tops, which rows after the text move. Hence a
  phase of its own.
- Steps can change several times a second, and the row with them. If it
  flickers in the window, a step shows only once it has lasted a moment.
- A turn that begins and ends within a moment makes the row flash. Same
  remedy.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The row updated where the state changes | Once per round of input, each second, when a view changes its width, and before the conversation's text is written | One place catches every change of state, view and window. Before the text, so that a question or the end of the turn takes the place of the row and nothing scrolls further than it has to |
| `goes_along` true with the rows out of sight would stop following | `end_top` says how far down the end is; a view too low for the rows and the cursor counts as at its end without them | In a view of one to four rows they do not fit with the cursor, and it would never follow again |
| A block at the line count | At `AFTER_TEXT`, the highest line there is | The row stays last while text is added, without being set again for each piece |
| `progress.rs`, `agent.rs` and `rows.rs` only | Also `editor/{rows,views}.rs`, `agent/list.rs`; `cut` moved from `agent/talk/rows.rs` to `agent/box_text.rs` | Setting the rows and scrolling live there; both kinds of rows cut text to cells |
| Tests of search and copy | The text of the document and a selection of all of it | Both read only that text |

## Status

Done as 0.14.3 (untagged), but for the try by hand. `CI` is still to run.

| Deferred | Why | Where it would go |
|---|---|---|
| Time of the whole turn in the row | The line at the end of the turn says it | A follow-up change if wanted |
| A setting to hide the row | Not known to be needed | A follow-up change if wanted |
| Trying it in the window with the real `claude`, also for flicker between short steps | Uses the maintainer's plan and screen | Before the next tag |
