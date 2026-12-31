# Change 367 Implementation Plan — See the agent's usage and limits

Glyph says that a usage limit exists only once it is reached. How much of
the plan is used, when it resets, how full a conversation is and what it
took cannot be seen without running `claude` in a terminal. Show the
limits at the prompt, and everything else on a page one command away.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[348](348-agent-messages.md), [349](349-agent-conversation.md) and
[355](355-several-conversations.md).

## What is known

From the code, the recordings in `crates/glyph-agent/tests/fixtures/`
(Claude Code 2.1.358) and the types of the Agent SDK 0.3.355. The two
requests below were not tried yet.

| What | Today |
|---|---|
| `rate_limit_event` | Read as `Event::Limits`: state, share used and reset of the five-hour and weekly windows. Recorded during turns with a plan. The editor uses it only for the reset time of a limit reached |
| Request `get_usage` | Not used. By its types it gives the plan, each window with its reset, weekly windows of single models, extra usage with its monthly limit, and for the session tokens by model, time, lines changed and an estimated price. Marked experimental |
| The same, `behaviors` | What used the limits in the last day and week, from the transcripts on this machine; `skip_behaviors` leaves the scan out |
| Request `get_context_usage` | Not used. Gives how full the context is and with what. `detail: summary` does so without calls that count tokens |
| Answer to a request | `Event::Answered` keeps the id and the error; the content is dropped |
| Price | An estimate at API prices, also with a plan, which is not billed by it |

## Scope recap

- **The status line of the prompt** adds what is known:
  `Claude · manual · ready · 5h 42% · week 18% · context 31%`.
- **A warning** in a message, once for a window, when Claude Code says
  that its limit is near.
- **`exp_agents_usage`** opens a page with the limits of the account, the
  numbers of the current conversation, and what used the limits. It works
  without a conversation too, then without the middle part.
- **With several accounts** ([365](365-agent-accounts.md)) the page has
  the limits of each.

What it looks like:

```text
# Claude usage

Plan Pro · as of 14:05 · r asks again

## Limits

five hours      ████████░░░░░░░░░░░░  42%  resets 16:30
week            ███░░░░░░░░░░░░░░░░░  18%  resets Mon 09:00
week, Opus      █░░░░░░░░░░░░░░░░░░░   6%  resets Mon 09:00
extra usage     off

## This conversation: fix the failing test

context         31%, 62k of 200k tokens
  messages 41k · tools 14k · memory files 5k · other 2k
time            12 min, Claude answered for 7 min
lines           +48 -12
at API prices   about $1.84, not billed: your plan pays

model           read     from cache   written
Opus 5.6        12k      840k         9k
Haiku 5.5       3k       0            400

## What used the limits, last 24 hours

On this computer only, shares overlap.

long conversations   38%
helper agents        21%
```

Out of scope: a history or charts over weeks (Claude Code gives no
numbers by day), limits of an API key's organisation, buying or switching
on extra usage, changing the model, shortening a conversation, changing
account by itself, usage of other agents.

## Sources of truth

- `SDKControlGetUsageRequest`, `SDKControlGetUsageResponse`,
  `SDKControlGetContextUsageRequest`, `SDKControlGetContextUsageResponse`,
  `ModelUsage` and `SDKRateLimitInfo` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk` 0.3.355.
- The recordings of Phase A.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it. To be confirmed with the approval | It completes that experiment's conversations |
| Where the numbers come from | Claude Code, asked through its messages. Glyph calls no service and reads no login | Glyph keeps out of the login, as in 349 |
| Always in sight | The two windows and the context, in the status line of the prompt | They decide whether to start a big task or a new conversation |
| Too little room there | The new parts go first, `context` before `week` before `5h`, then the hints | State and mode matter more |
| Numbers not known, or a window past its reset | Left out, never `0%` | An old number would mislead |
| With an API key | No windows, only the context; the page says `no plan limits, paid by use` and gives the price without `not billed` | Limits of a plan do not apply |
| Limits belong to | The account, not the conversation: the newest answer or event of any conversation counts for all of them | Otherwise each would show another number |
| Warning | When the state becomes `allowed_warning`: `80% of the five-hour limit is used, it resets 16:30`. Once until that window resets | Claude Code knows the thresholds; Glyph invents none |
| When Glyph asks | Context after each turn, by `summary`. Usage when the page opens, on `r`, and after a turn while the page is in view, then at most once a minute. No timer | Numbers change only by turns; no traffic while nothing happens |
| No agent running | A `claude` of its own for the page, with `--safe-mode --no-session-persistence`, in an empty folder of the state dir. It gets no prompt and ends with its answer, or after 20 s | It must run no hooks, ask for no trust and use nothing of the plan. An agent under way is asked instead, as only it knows its conversation |
| Page | A read-only generated document, one for all, `exp_agents_usage` again goes to it. Refreshing keeps the cursor's line | Can be searched and copied like other texts; a popup is too small |
| What used the limits | Asked for separately, after the rest is shown; `reads this week's conversations…` stands there meanwhile | The scan reads every transcript of seven days and may be slow |
| Words | `read`, `from cache`, `written`; the behaviours named in plain words, an unknown one left out | `cacheReadInputTokens` tells most users nothing |
| Price | Shown on the page only, always `about` and `at API prices` | It is an estimate, and with a plan nobody pays it |
| Part missing or unreadable | That part says `Claude Code did not say`; the others are shown | The request is experimental and may change with any release |
| Which answer is which | `glyph-agent` puts a fixed word before the id of each of the two requests and reads the content by it | `Reader` keeps no list of requests, as for the mode |
| Times in the answer | ISO 8601, read with `jiff`, already in the workspace, now also used by `glyph-agent` | One `Window` type for event and answer. No new crate, so nothing for `cargo vet` |
| Keys | `r` on the page; the command has no key | Rule for experiments |
| Order | After [365](365-agent-accounts.md) if it is approved. Before it, the page has one account and the rest is deferred | The part with several accounts needs them named |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/event.rs`, `incoming.rs`, `outgoing.rs`, their
  tests, `lib.rs`, `Cargo.toml`; new recordings `usage` and `context` in
  `tests/fixtures/`.
- `crates/glyph-editor/src/agent/usage.rs` (new: what is known of each
  account, the status line's part, the warning, the page), `agent.rs`,
  `agent/prompt.rs`, `request/agent.rs`, `lib.rs`, and tests:
  `tests/agents/usage.rs` (new), `commands.rs`, `keymap.rs`,
  `experimental.rs`.
- `crates/glyph/src/agent.rs`, `agent/usage.rs` (new: the process that is
  only asked), `agent/tests.rs`, `paths.rs`.
- `crates/glyph-ui/src/status_bar.rs`, `tests/agent.rs` and snapshots.
- `docs/architecture/agents.md`, `editing-model.md` (list of commands),
  `code-map.md`, `files.md`, `workspace.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Try it

With the real `claude`, recorded, numbers and ids replaced:

- Both requests before the first prompt, during a turn, after one, and in
  a conversation taken up again: do the session's numbers go on or start
  from zero?
- `get_usage` with and without `skip_behaviors`: how long each takes.
- The process that is only asked: do `--safe-mode` and
  `--no-session-persistence` keep hooks from running and files from being
  left, and is the login still found?
- Without a login, and with the wrong API key.

Uses two or three short prompts of the maintainer's plan, asked for first.
The results go into this plan before the code; one that contradicts a
decision above is brought to the maintainer.

### Results

Claude Code 2.1.358, a Pro plan, 2026-12-31. Two short prompts.

| Question | Seen |
|---|---|
| Before the first prompt, during a turn, after one | Both requests are answered at once each time, also during a turn. The numbers of a turn count once it is over |
| Taken up again | The session's numbers go on, those by model too |
| `get_usage` without `behaviors` | Under 1.1 s from the start of the process |
| With `behaviors` | 38 s and 46 s the first time on two accounts, 0.9 s when asked again. 20 s are too short |
| `--safe-mode --no-session-persistence` | A `SessionStart` hook of the folder does not run, it does without the flag. No conversation is left. The login is found |
| Signed out, and with a wrong API key | The same answer to `get_usage`: no plan, no windows. `initialize` tells them apart (`tokenSource`, `apiKeySource`) and uses nothing of the plan |
| Windows of single models | Neither account has one; read as the types say |

Decided with the maintainer from this: the causes are read by the process
that is only asked, for at most 2 min; that process also sends
`initialize`.

## Phase B — Messages

The two requests, their answers as events, the lenient reading.

## Phase C — Status line and warning

## Phase D — The page

The page, asking an agent under way or a process of its own, `r`, the
part that comes later, several accounts.

## Tests

- Each recording gives its numbers; a missing field, an unknown window or
  behaviour and an answer of another shape lose only their part. An error
  shows as such.
- Any split of the stream gives the same events.
- Status line: nothing known, windows only, all three, a window past its
  reset, an API key; at every width the parts go in the order named.
- An event in one conversation changes the numbers of the others with the
  same account, and not of another account.
- The warning comes once, again after the reset, and not for `allowed`.
- Context is asked once after each turn; usage not at all while the page
  is out of view, and at most once a minute by turns. `r` asks at once.
- A stand-in program: it gets no prompt, the arguments named, the empty
  folder, and is ended after its answer, after 20 s without one, when the
  page is closed and when Glyph quits. The project's trust is not asked
  for.
- The page refreshed keeps the cursor's line; closed during a request, it
  does not come back.
- With the experiment off there is neither command nor process.
- The fuzz target `agent_messages` runs for a minute without a crash.
- UI snapshots of the status line, wide and narrow, and of the page with a
  plan and with an API key.
- By hand in the window: the page beside `/usage` and `/context` in a
  terminal gives the same numbers.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph -p glyph-ui`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- What is left of the plan and of the context can be seen at the prompt.
- Every number `/usage` gives of the limits is on the page, with its
  reset, also before the first prompt.
- Looking at usage uses none of it.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- `get_usage` is marked as not to be relied on. When it goes, the windows
  still come from `rate_limit_event`, though only once a turn ran.
- The service behind the limits may refuse to be asked often; the page
  then shows the last numbers with their time.
- Changes [364](364-see-what-the-agent-does.md),
  [365](365-agent-accounts.md) and [366](366-agent-modes.md) touch the
  same status line. Whichever lands later adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The process that is only asked runs when no agent does, and ends after 20 s | It runs for each account whenever the page asks, for the login and for what used the limits, at most 2 min; for the limits only without an agent under way, at most 20 s | Phase A: the scan takes longer than 20 s, and an agent under way cannot be kept from finishing it when the page closes |
| Reading the answers in `incoming.rs`, the page in `agent/usage.rs` | `glyph-agent/src/usage.rs` and `glyph-editor/src/agent/page.rs` | Both files would have grown too long |
| The page lists the behaviours of the last 24 hours | Those of the last week beside them, and helper agents, skills, plugins and MCP servers by name | Claude Code gives them with the same answer |
| Going to the page again only shows it | It also asks again when the numbers are over a minute old | Else a page left open shows old numbers |
| How the questions reach an agent under way was left open | A request of its own, `AgentRequest::Ask` | `Send` counts as a turn under way, and ending the agent would then wait 2 s for a turn that never ends |
| An empty answer means an API key | `initialize` is sent too, and the page tells `not signed in` from `paid by use` | Phase A: the answer is the same for both |

## Status

Done, approved 2026-12-31, except for comparing the page with `/usage` and
`/context` in the window by hand. The full check is left to `CI`, which
runs with the push.

| Deferred | Why | Where it would go |
|---|---|---|
| Windows of single models and extra usage against a real answer | Neither of the maintainer's accounts has them; read as the types say | A recording, once an account has one |
