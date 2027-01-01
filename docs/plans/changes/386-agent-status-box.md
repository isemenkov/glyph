# Change 386 Implementation Plan — Status box over a conversation

What Claude does, which account it uses and how much of its limits is left
stand in one crowded status line under the prompt, without the time until the
limits reset. Show them in a small rounded box in the top right corner of the
conversation, slightly transparent, with a bar for each limit, so that one
look tells what happened and what is left.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#usage-and-limits),
[ui.md](../../architecture/ui.md#components) and changes
[365](365-agent-accounts.md), [367](367-agent-usage.md),
[375](375-agent-page-as-one.md), [383](383-live-row-of-a-turn.md).

## What is known

- The editor already has the account (`account_shown`), the plan, share used
  and reset time of each limit (`Known`), the mode (`mode_shown`), the state,
  the step, how the last turn ended and its time (`Progress::last`), the tasks
  in the background and how full the context is (`Fill`). The model comes with
  an event but is not kept.
- Limits are told during a turn, or asked for only while the usage page is in
  view. Before the first prompt of a conversation no process runs, so nothing
  may be known yet.
- `AgentRequest::AskUsage` starts a process that is only asked. Its last
  question makes Claude Code read a week of conversations, 38 s and 46 s were
  seen; the box does not need that one.
- `agents_second` wakes once a second only while a turn is timed. Nothing
  wakes for a reset time.
- `RoundedBox` and the colors have alpha. `CommentBox` is a component drawn
  over the panes at a place they tell it, the pattern to follow.

## Scope recap

```text
╭────────────────────────────────────────────╮
│ ● working 1:12                 Claude work │
│ Opus 5.6 · auto · 2 in background          │
│ 5h      ████████░░░░  64%            24:10 │
│ week    ███░░░░░░░░░  18%   1 day, 5 hours │
│ context ████░░░░░░░░  31%                  │
╰────────────────────────────────────────────╯
```

**Status**, one word with a dot, in a color of its own:

| Shown | When | Color |
|---|---|---|
| `working 1:12` | A turn is under way, with its time | `info` |
| `needs you` | A question, a choice, a plan or the trust in the folder waits | `warning` |
| `stopping` | The turn is being stopped | muted |
| `done in 2:40` | The last turn ended well | `agent_done` |
| `stopped` | The user stopped the last turn | muted |
| `limit reached` | The last turn failed on a usage limit | `error` |
| `failed` | It failed otherwise, or the agent ended | `error` |
| `ready` | No turn yet | muted |

**Time until the reset**, by what is left:

| Left | Shown |
|---|---|
| A day or more | `1 day, 5 hours` |
| An hour or more | `2 hours, 10 min` |
| 30 min or more | `45 min` |
| Less than 30 min | A timer, `24:10` |
| The reset is past | `reset`, and no share until the new one is told |

The picture only shows the places. Nothing in the box is drawn with chars but
its words: frame, dot and bars are shapes.

**Bars**: a thin rounded track, about a third of a row high, with a rounded
filled part as wide as the share to the pixel; in the color of `info`, from 75 % in `warning`, from 90 % in
`error`; also `warning` when Claude Code itself says that the limit is near.
A weekly limit of the model in use gets a row of its own when it is told.

**Status line of the prompt** while the whole box is shown: `about $0.42 ·
128k tokens`, what the conversation took so far, and the keys on the right
(`C-c stop`). Nothing the box shows stands there too. With the box hidden or in
less room it says all it says today, with price and tokens after it.

**In less room**: without the row of the model, then with short times
(`1d 5h`) and no bars, then one row with the status and the limit used most,
then no box.

In scope: every view of a conversation in all windows; a command and a config
key to hide the box; a click on it opens the usage page.

Out of scope: the usage page and the list of conversations, which stay as
they are; other agents; moving or resizing the box; a notification outside
the window.

## Sources of truth

- `glyph-editor`: `agent/usage.rs` (`Usages`, `Known`, `usage_status`,
  `ask_usage_after_turn`, `refresh_usage`), `agent.rs` (`agent_status`,
  `State`), `agent/progress.rs` (`Progress`, `Over`, `tick_agents`,
  `agents_second`), `agent/mode.rs` (`mode_shown`).
- `glyph-ui`: `comment_box.rs`, `rounded.rs`, `component.rs` (`Places`),
  `panes.rs` (`comment_place`), `status_bar.rs`, `hit.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | It shows what Glyph already knows |
| Over text | The box lies over the text, which is not wrapped around it | Decided by the maintainer: new text is at the bottom, and what is under the box can be scrolled out |
| A waiting question under the box | The box is not drawn while a row of it would be covered, and is back after the answer or a scroll | `y` allows what the question shows, so all of it has to be readable. Happens in a new conversation or with a long question |
| Mode | In the box, as in the status line | Asked for by the maintainer |
| What else is in it | Model, context, tasks in the background | Each changes what one does next: another model, `/clear` or `/compact`, waiting. Context as a bar reads like the limits |
| What is left out | Price, tokens, changed lines, the step | Price and tokens are in the status line, the changes in the review, the step in the last row of the conversation |
| Status line of the prompt | With the whole box shown only price, tokens and keys; else as before, with price and tokens last, the first to go without room | Decided by the maintainer: nothing twice. The keys are in no other place, and without the box the state must not be lost |
| Price and tokens | Of the conversation, as on the usage page: an estimate at API prices, so `about`; tokens read, read again and written added up. Left out until told | The same numbers in both places |
| When they are asked for | After each turn, from the agent under way, in the same answer as the limits | They change with each turn. Only starting a process to ask waits for the minute |
| Bars | Drawn as shapes with `RoundedBox`, not as block chars | Decided by the maintainer: Glyph is a graphical editor. Smooth, exact to the pixel, the same in every font |
| Transparency | The popup background at about 93 % opacity, a theme color of its own, `agent-status-background` | Text shines through without making the box hard to read; a theme can change it |
| Gaps | One cell to the right, half a row above, left of the scrollbar | Small, and the scrollbar stays free for the pointer |
| Hiding it | `toggle_agent_status` on `space t s` for the session, `agent-status = false` in `config.toml` for good | As with other things shown in views; who does not want it turns it off once |
| Pointer | A click opens the usage page, the wheel scrolls the conversation under it | The page has the details; the box must not swallow scrolling |
| When limits are asked for | After each turn; when a conversation is shown, if the numbers are older than a minute and the box or the page is in view | Else the box would be empty or old. Asking uses nothing of the plan |
| Without a running agent | `AskUsage` with the limits alone, not what used them | Short, and no reading of a week of conversations |
| Asking failed | The last numbers stay, muted; without any the rows are left out | The reason is on the usage page |
| Login without limits | `paid by use` instead of the bars | As on the page |
| Waking up | At the next change of a time shown: each second for a timer or a turn, else when the minute or hour changes; never with no box in view | An idle Glyph stays idle |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/status_box.rs` (new) | What the box says for a view and its size, the times, the command, when a time next changes |
| `crates/glyph-editor/src/agent.rs`, `agent/{usage,progress}.rs` | Module and command; the model and the kind of failure kept; limits asked for without the page; the clock |
| `crates/glyph-editor/src/request/agent.rs`, `crates/glyph/src/agent/usage.rs` | `AskUsage` without its slow last question |
| `crates/glyph-ui/src/agent_status.rs` (new) | The component |
| `crates/glyph-ui/src/{component,compositor,panes,hit,status_bar,theme,lib}.rs` | Its place, whether it covers a question, the hit, the shorter status line, the color |
| `crates/glyph-config/src/{config.rs,default_keymap.toml}` | `agent-status`, the color, `space t s` |
| `crates/glyph/src/app.rs` | The component added, the setting applied, click and wheel |
| Tests beside each, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,ui,config,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — What the box says

Status, times, limits and forms by room as plain data in `glyph-editor`,
the command, the config key and the clock. Nothing to be seen yet.

## Phase B — Fresh limits

Asking when a conversation is shown and after a turn, and the short question
without a running agent.

## Phase C — The box

The component with its bars, the place in each view, the exception for
questions, click and wheel, the shorter status line.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Status**: each row of its table, also for a parked conversation in
  another view and after the process ended.
- **Times**: both sides of a day, an hour and 30 min, singular and plural,
  the last second, a reset that is past, none told.
- **Clock**: a wake each second only with a timer or a turn in view; at the
  minute or hour else; none with the box hidden or no conversation in view.
- **Asking**: once when shown, not again within a minute or while an answer
  is due, per account; after each turn from the agent under way; no last question for the box, as before for the page;
  nothing asked with the box hidden and the page closed.
- **Limits**: no plan, a failed answer, numbers of one account only in its
  conversations, a weekly limit of the model.
- **Question**: no box while it would cover a row of one that waits; back
  after the answer and after a scroll.
- **Pointer**: click, wheel, the scrollbar beside the box, the text below it.
- **Status line**: only price, tokens and keys while the whole box is shown, all
  of it in a small form, hidden by the key or by the config, or over a question;
  price and tokens left out until told.
- **Config**: the key, the color, the toggle for the session.
- **Bars**: width at 0, 1, 50 and 100 % and above, a share too small for its
  rounded ends.
- **UI**: snapshots of each form, each color of a bar, text shining through.
- By hand in the window with the real `claude`. Uses the maintainer's plan,
  so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui
  -p glyph-config -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- One look at the corner tells whether Claude works, waits for the user or
  ended and how, in which mode, and what is left of the limits until when.
- No part of a question that waits is ever under the box.
- Glyph does not wake for the box while no time it shows changes.
- `CHANGELOG.md` entry (**Added**); `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `Places` holds one place for each kind of box; this one can be in several
  views at once.
- Text of the conversation under the box is drawn in an earlier layer. That
  it shines through evenly, with the boxes of blocks, has to be seen.
- Reset times are of the system's clock, the editor's clock is monotonic. A
  clock set anew or a computer that slept must not leave a wrong timer.
- Claude Code may count price and tokens from the start of its process. If so,
  they fall when a conversation is taken up again; to be checked in recordings.
- Starting the process that is only asked takes a moment; until then the box
  has no limits and grows when they come.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `component.rs` and `compositor.rs` tell the place of the box and whether it covers a question | Both are unchanged: the form for the room and the question under it are worked out in `glyph-editor`, the component finds its views through `Panes` | The status line has to know whether the whole box is shown, and the editor already has the rows of each view |
| Nothing asked with the box hidden and the page closed | The agent under way is asked after each turn all the same; no process is started and nothing is asked when a conversation is shown | With the box hidden the status line ends with price and tokens, which come in that answer |
| States as in the table | Also `reads the earlier text` and `cannot be resumed` | The status line tells them, and is empty under the whole box |
| `paid by use` without limits | `not signed in` where there is no login; an agent under way without a plan is asked for its login | Nobody pays by use there |
| Limits asked for when a conversation is shown | Not before its folder is trusted | No agent is started for a folder the user may turn down |
| The toggle hides the box | It shows it too, over `agent-status = false`, and a reload keeps what it chose | As `toggle_color_preview` does |

## Status

Done, but for trying it in the window with the real `claude`.

Whether the price falls when a conversation is taken up again could not be
checked: no recording has a price from before and after.

| Deferred | Why | Where it would go |
|---|---|---|
| Time at which the limit will be used up at the current pace | Needs shares kept over time, and a guess can mislead | A follow-up change if wanted |
| Files and lines changed | The review shows them | A follow-up change if wanted |
| Trying it with the real `claude`, with the price after taking up a conversation | Uses the maintainer's plan, so it is asked for first | After approval |
