# Change 366 Implementation Plan — Let the agent work without asking

Every edit and command of the agent needs a yes, also after its plan was
accepted. Offer two more modes at the prompt: one that edits unasked, and
`auto`, in which Claude Code decides what to ask. The user chooses them;
Glyph never starts in one.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[349](349-agent-conversation.md) and [354](354-agent-plans.md).

## What is known

From the code and change
[339](339-research-agents.md#phase-b-with-claude--p-2026-12-27-claude-code-21358)
(Claude Code 2.1.358):

| What | Today |
|---|---|
| `S-tab` in the prompt, `exp_agents_mode` | Switch between `manual` and `plan` only |
| `glyph-agent` | Can already tell and read every mode; `Edit` and `Auto` are never told |
| `acceptEdits` | Edits unasked, and ran `echo blue >> b.txt` unasked |
| `auto` | Edited and ran the same command unasked. What it does ask was not tried |
| `bypassPermissions` | Never asks |
| Switching during a turn | Recorded for `plan` and `default`, answered at once |
| Starting the agent | Always `--permission-mode manual`; afterwards only `plan` is told to it |
| Accepting a plan | Always sets `manual` first |

## Scope recap

- `S-tab` goes through `manual`, `edits unasked`, `auto` and `plan`.
- The status line shows the mode, and a message says what it allows.
- A plan can be accepted into one of the two new modes.

Out of scope: `bypassPermissions` and `dontAsk`, a default mode in
`config.toml`, rules for single commands
([363](363-allow-from-now-on.md)), a sandbox.

## Sources of truth

- `PermissionMode` and the request `set_permission_mode` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk` 0.3.355.
- The recordings `mode` and `plan` in `crates/glyph-agent/tests/fixtures/`,
  and the new ones of Phase A.
- Table B3 of change 339, for what each mode did unasked.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It completes that experiment's conversation |
| Earlier decision changed | 349 allowed only `manual`, since `acceptEdits` ran a command unasked. That stays the start, but no longer the only choice | The maintainer finds a yes to each step too much; the risk is said where the mode is chosen |
| A new conversation, and one taken up again | `manual` | Working unasked is chosen each time, never found on |
| The agent started again within an open conversation | Keeps the mode the status line shows, told before the prompt | As `plan` does today; the line must stay true |
| Order of `S-tab` | `manual`, `edits unasked`, `auto`, `plan`, and again | The order known from Claude Code. `plan` is three presses away instead of one |
| Passing through a mode | A step to `edits unasked` or `auto` is told to the agent once no `S-tab` came for 1 s, or with the next prompt. A step to `manual` or `plan` is told at once | During a turn, a press on the way to `plan` must not let a command run |
| What the status line shows meanwhile | The mode chosen, with `…` until the agent has taken it | It must not claim what does not hold yet |
| Names | `edits unasked` stays; `decides itself` becomes `auto` | `auto` is what users of Claude Code look for |
| What is said when chosen | `edits unasked: Claude edits files and may run some commands without asking`; `auto: Claude decides itself what to ask you` | The name alone hides that commands run too |
| In the conversation | One line when such a mode begins to hold and one when it ends | Shows later which steps ran unasked |
| `auto` refused, such as by the model or an organisation | The conversation says why, the mode told last holds, and `S-tab` leaves `auto` out in this conversation until the agent starts again | Otherwise the cycle never gets past it to `plan` |
| A question already waiting | Stays for the user to answer, unless Claude Code withdraws it | A switch of mode is not a yes to a command on screen |
| Accepting a plan | `a` works in `manual`, as today. `A` lists `edits unasked` and `auto` with what each allows; `ret` accepts in it, `esc` goes back to the plan | One key must not start work that goes on unasked |
| `A` and its guards | As for `a`: deaf for 0.3 s, warns once about comments not sent, only for the plan in view. New command `exp_agents_plan_accept_in` | The same mistakes are possible |
| `bypassPermissions` | Not offered. When Claude Code reports it, the warning of today stays | Change 339 says to leave it out: nothing at all would be asked |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/tests/fixtures/`: new recordings; `incoming/tests.rs`,
  and `event.rs` if a doc comment there proves wrong.
- `crates/glyph-editor/src/agent/mode.rs` (new: the cycle, the wait, what
  is said; the mode code of `plan.rs` and `agent.rs` moves here),
  `agent.rs`, `agent/plan.rs`, `agent/prompt.rs`, `agent/files.rs` (the
  hint names the next mode).
- `crates/glyph-editor/tests/agents.rs`, `tests/agents/plans.rs`,
  `tests/commands.rs`, `tests/experimental.rs`, and the snapshots of
  `glyph-ui` that show the status line.
- `docs/architecture/agents.md`, `docs/architecture/editing-model.md`
  (list of commands), `docs/architecture/code-map.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Try it

With the real `claude` in a throwaway repository, recorded:

- `acceptEdits` and `auto` told before a turn and during one, then
  `manual` again while the agent works.
- A mode told while a question waits: is it withdrawn, does it still take
  an answer?
- A plan accepted with each of the two set first: which mode holds after
  the yes?
- What `auto` asks: an edit, a command in the project, one outside it, one
  that uses the network.
- What a refused `auto` answers, if a model without it is at hand.

Uses a little of the maintainer's plan, asked for first. The results go
into this plan before the code; one that contradicts a decision above is
brought to the maintainer.

### Results (2026-12-31, Claude Code 2.1.358, Haiku 5.5, no user settings)

| Tried | Result |
|---|---|
| Each mode told before a turn | An edit and `echo green >> colors.txt` ran unasked in both |
| Told during a turn, then `manual` again | Holds from the next step on; the first step after `manual` asked again |
| Told while a question waits | Not withdrawn within 10 s; still took the yes, and the command ran then |
| A plan accepted with the mode set first | The mode set holds after the yes; edit and command ran unasked |
| What `auto` asks | None of: an edit, a command in the project, one writing next to it, `curl` to `example.com` |
| A refused `auto` | Haiku, Sonnet and Opus all take it. With `disableAutoMode` in the settings: an error with the reason, no status, the mode before holds |

No result contradicts a decision. Recorded as `mode-during`, `mode-waits`,
`mode-refused` and `plan-auto`. Files with unsaved changes: Glyph never
reloads such a document, and a save says `changed on disk; not saved`, so
no text is lost.

## Phase B — The cycle

The four modes, the wait before a mode that acts unasked, the status line,
messages and hint, a refused mode, the start of the agent.

## Phase C — Accepting a plan

`A`, its list and its command.

## Tests

- `S-tab` goes through all four and back; the hint names the next one.
- During a turn, `S-tab` from `manual` to `plan` without a pause tells the
  agent only `plan`. After 1 s in `edits unasked` it is told that, once.
- From `auto`, `plan` and then `manual` are told at once.
- A prompt sent within the 1 s tells the mode first, then the prompt.
- The mode chosen before the first prompt is told at the start, for each
  of the four; so it is after the agent ended and starts again.
- A new conversation and one taken up again are in `manual`, also while
  another is in `auto`.
- A refused `auto`: the line shows the mode that holds, the next `S-tab`
  gets to `plan`.
- A question waiting stays unanswered through a switch.
- `a` still sets `manual`. `A` sends nothing before a row is chosen, then
  the mode before the yes; `esc` sends nothing; comments not sent are
  warned about; a plan replaced while the list is open is not accepted.
- `bypassPermissions` is in neither the cycle nor the list.
- UI snapshots of the status line in each mode and of the list.
- By hand in the window with the real `claude`: a task in each new mode,
  and a plan accepted into one. Uses the maintainer's plan, asked for
  first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui`, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- A task can run from its prompt, or from its accepted plan, to its end
  with edits unasked.
- Such a mode holds only after the user chose it for this conversation,
  and the status line shows it all the while.
- What was changed unasked can be seen in the agent review
  (`exp_agents_review`) as before.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- What `edits unasked` and `auto` let through is decided by Claude Code
  and can change with any release. The words shown must promise no limit.
- A command that ran unasked can change files outside the project or use
  the network. The review shows only files, and nothing undoes the rest.
- Edits come faster than with questions, so files open with unsaved
  changes are met more often. Check what happens to them today before
  Phase B; if text can be lost, stop and ask.
- Changes [364](364-see-what-the-agent-does.md) and
  [365](365-agent-accounts.md) touch the same status line. Whichever lands
  later adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `A`: the mode, then the yes | `manual`, the mode, then the yes | If the mode is refused, `manual` holds and not whatever came before `plan` |
| `S-tab` leaves out a refused `auto` | Any refused mode but `manual` | The cycle would get stuck on another one as well |
| `…` until the agent has taken the mode | None while no process runs | Nothing is there to take it, and nothing can run |
| Starting again keeps the mode shown | Not one the user cannot choose, such as `bypassPermissions`: `manual` then | Glyph must not tell a mode it does not offer |
| Files as listed | Also `agent/list.rs`, `agent/choice.rs`, `pickers.rs`, `picker/`, `tests/keymap.rs` | The wait uses the deadline there; the list is a picker kind of its own |

## Status

Implemented 2026-12-31, 0.13.119 (untagged). All 4256 tests of
`glyph-agent`, `glyph-editor`, `glyph-ui` and `glyph` that ran pass (3
skipped) and `make lint` is clean. The full check is left to `CI`, which
has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it by hand in the window with the real `claude` | It uses the maintainer's plan and needs their yes | This change, before the experiment is judged |
| A default mode in `config.toml` | First see how the modes do in daily use | A change of its own |
