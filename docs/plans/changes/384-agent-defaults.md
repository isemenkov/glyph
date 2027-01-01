# Change 384 Implementation Plan — Other defaults for conversations with Claude

Five changes to how a conversation with Claude behaves without being told:
it works in the mode `auto`, its prompt opens in normal mode, `/clear`
closes the conversation before it, the conversation scrolls along with new
text unless the user deliberately left its end, and a file opened from it
never splits the window.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[366](366-agent-modes.md), [368](368-agent-slash-commands.md),
[374](374-agent-views-of-their-own.md) and
[375](375-agent-page-as-one.md).

## What happens today

Read in the code, nothing run yet.

- **Mode**: `Modes::default` is `manual`, and so are `/clear` (unless the
  mode was `plan`), conversations taken up again and talks at the lines.
  `start_agent_mode` already tells any other mode before the first prompt.
- **Prompt**: `show_agent` sets insert mode whenever it shows a
  conversation with its prompt. `S-tab` changes the mode of the agent in
  insert mode only.
- **`/clear`** leaves the old conversation open in the background, with its
  process.
- **Scrolling**: `goes_along` needs the last row in sight, no selection and,
  when the keys are in the conversation, the cursor on its last line. So a
  click in the text stops it although the end is still in sight. That is
  the likely cause of the request, as the installed Glyph already has
  change 375; Phase D confirms it with a failing test first.
- **Files**: change 374 opens a file from a conversation, its prompt, a plan
  or the usage page in the view for files of the window. Without one,
  `leave_agent_for` adds a new view along the left edge, so the window is in
  two columns though nobody asked for a split. Only without room for that
  does the file take the place of the conversation (`give_agents_place`).

## Scope recap

- `auto` is the mode every conversation begins in.
- Showing a conversation with its prompt leaves normal mode on.
- `/clear`, `/new`, `/reset` and `agent_clear` close the old conversation.
- A conversation scrolls along until the user scrolls up, moves the cursor
  up or selects text.
- Opening a file changes no layout by adding a column: the window is split
  only by a command that splits.

Out of scope: settings in `config.toml` for any of these; the modes
themselves and the order of `S-tab`; `agent_new`, which still leaves other
conversations open; a mark for new text below while scrolled up.

## Sources of truth

- `glyph-editor`: `agent/mode.rs`, `agent/slash.rs` (`clear_agent`),
  `agent/views.rs` (`show_agent`), `agent.rs` (`goes_along`,
  `write_conversation`, `agent_closed`, `trust_text`), `mouse.rs`; for files
  `leave_agent_for`, `give_agents_place` (`agent/views.rs`), `pickers.rs`,
  `editor/spots.rs`.
- What `auto` let through with Claude Code 2.1.358:
  [agents.md](../../architecture/agents.md#modes).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core, no experiment | Defaults of a core feature |
| Earlier decisions changed | 366: working unasked is chosen each time. 368: `/clear` leaves the old conversation open. 374: the first file opens in a new view beside the conversation | The maintainer's request |
| Where `auto` is the start | New conversations, those taken up again, and talks at the lines | One default; the status line and the head of a talk name the mode |
| The question about the folder | Also says that Claude works in the mode `auto`: it edits files and runs commands and decides itself what to ask; `S-tab` changes that | The yes to the folder now allows this. Folders trusted earlier are not asked about again; the changelog says so |
| How it is told | The process still starts with `--permission-mode manual`, then `auto` is told before the prompt | When settings forbid `auto`, the agent stays in `manual` and the conversation says so, as today |
| The line `Claude is in the mode auto now` | Not at the start of a conversation in the default mode, only after a switch | It would stand in every conversation |
| The mode after `/clear` | The old conversation's mode goes along, whichever it is | Else `/clear` would turn a chosen `manual` into `auto` unasked |
| Accepting a plan | Stays: `a` starts the work in `manual`, `A` picks a mode | A plan is the one place where the user asks for control. **Alternative**: `a` goes on in `auto` |
| When the prompt is in normal mode | Each time a conversation is shown with its prompt: new, from the list, after `/clear`, from `space i i` | One rule. After sending, the mode stays insert |
| Exceptions | `space i /` goes to insert mode, since its menu is for typing. An offered plan that opens while one types leaves insert mode on, as today | Otherwise they do not work |
| `S-tab` in normal mode of the prompt | Changes the agent's mode too | It is unbound there, and the prompt now starts in that mode |
| Hints in the status line | In normal mode `i write` in place of `ret send` and `A-ret new line` | `ret` sends in insert mode only |
| Change [381](381-adding-from-agent-views.md), not landed | Its `space i i` "in insert mode" becomes normal mode; whichever lands second adapts | The two plans contradict each other there |
| What `/clear` closes | The old conversation as `:bc` does: both documents, process, talk rows at the lines, comments already sent. The fresh one is shown first; if there is no room for it, nothing closes | Nothing is lost by a `/clear` that fails |
| Going back to it | Through `agent_list`, as an earlier conversation with its text and review | Claude Code and Glyph keep both. The message says so |
| Unsent files and comments | Files go along, comments not sent stay | As today |
| `/clear` while a turn, a question, a plan or a background task is open, or before Claude Code gave the conversation a session | Asks first: `Claude still works here, stop it and close? y yes, n no`, with the reason that applies. `n` and `esc` change nothing and keep the typed text | Closing interrupts the work, or loses the text for good; an idle conversation closes without a question |
| Following | A state of each view, on from the start. Off: scrolled until the end is out of sight, the cursor moved up by a key, or text selected. On again: the end in sight by scrolling, the cursor on the last line, a prompt sent, the conversation shown again | The user's own action decides, not where the cursor happens to be |
| A click in the text with the end in sight | Goes on following; the cursor goes to the end with the next text | The likely cause of the request. To stay at a place: `k`, a selection or scrolling up |
| A question that waits | Still keeps the view from scrolling it out of sight | A yes needs it in view |
| A file opened from a view of the agent, no other view in the window | Takes the whole place of the conversation and its prompt, in normal mode | The alternative 374 named. No split nobody asked for |
| The conversation meanwhile | Stays open and goes on; its tab, `agent_list` and `space i i` from a file bring it back with its prompt, in the place of the file. A draft in the prompt is kept | The way back exists already |
| The window already has a view that is not the agent's | The file opens there, as today; the conversation stays | The user made that split |
| Which ways to open | All: pickers, explorer, project search, Git status, review, jumps, tabs, a file opened from outside | One rule |
| Commands that split | `C-s` / `C-v` in a picker, `C-w v` / `C-w s`, a side-by-side diff, and `agent_talk_open`, which shows a talk beside its code, still do. From the agent's views, a picker's `C-v` puts the file beside the conversation, `C-s` below or above it | They are asked for |
| Previews while choosing | Leaving the list or panel without a choice brings back the conversation and its prompt as they were: shares, scroll place, draft, mode | Else `esc` would cost the prompt |
| Dependencies | None | |
| Version | Next minor, untagged, entries start with **Breaking:** | Default behaviour users rely on changes, above all that Claude acts unasked |

## Files created / modified

- `crates/glyph-editor/src/agent/`: `mode.rs`, `slash.rs`, `views.rs`,
  `prompt.rs`, `files.rs` (hints), `list.rs`, `talk.rs`.
- `crates/glyph-editor/src/agent.rs`, `mouse.rs`, `pickers.rs`,
  `editor/spots.rs`, and the prompt kinds for the question of `/clear`.
- `crates/glyph-editor/tests/agents.rs` and `tests/agents/`: `modes.rs`,
  `slash.rs`, `page.rs`, `talk.rs`, `views.rs`, and others that rely on the old
  defaults; snapshots in `crates/glyph-ui/tests/` if they change.
- `docs/architecture/agents.md`, `docs/keymap.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — `auto`

The default, the mode going along with `/clear`, the folder question, no
line at the start.

## Phase B — Normal mode

`show_agent`, `space i /`, `S-tab` and the hints.

## Phase C — `/clear` closes

Show the fresh conversation, move the files, then close the old one; the
question when work would be lost.

## Phase D — Scrolling along

A failing test for the click first. If it passes, stop and ask how the
scrolling was lost. Then the state for each view.

## Phase E — Files do not split the window

`leave_agent_for` gives the agent's place whenever there is no view for
files. Splits asked for in a picker keep making a view of their own.
Previews restore the pair.

## Phase F — Docs and version

## Tests

- The first prompt sends `auto`, then the text; the same after the process
  ended, for a conversation taken up again and for a talk. Refused, it is
  `manual` and says why. `manual` and `plan` go along with `/clear`.
- Each way to show a conversation ends in normal mode; `space i /` opens
  its menu in insert mode; `S-tab` works in both modes; hints in both.
- `/clear` when idle: one conversation left, its process ended, its files
  moved, the old one offered by the list as an earlier one. With a turn, a
  question, a plan, a background task or no session: asks; `n` changes
  nothing, `y` closes. Without room nothing closes. In two windows and in a
  split no view of the old one is left.
- Following goes on after a click, a resize and a split; `k`, a selection
  and scrolling up stop it; each way back starts it. Existing tests of
  change 375 pass, but for what the table above changes.
- From the conversation, the prompt, a plan and the usage page, each way to
  open a file leaves one view with the file; the tab of the conversation
  brings both parts back with the draft. With a view for files the file goes
  there. `C-v` and `C-s` in a picker split once. A preview left with `esc`
  restores the layout. The tests of 374 that expect a view on the left
  change with the rule.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p glyph-ui`,
  then `make lint`. The full check is left to `CI`.
- By hand with the real `claude`: a new conversation edits a file unasked;
  a click during an answer; `/clear` when idle and during a turn; a file
  opened from the prompt, and back to the conversation.

## Definition of done

- The five defaults hold as in the table above.
- `CHANGELOG.md` entry; `Cargo.toml` at the next minor, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `auto` ran every command that was tried without a question, also one
  that wrote outside the project. What it asks is up to Claude Code and can
  change with any release.
- Most agent tests start from `manual` and insert mode. The helper `started`
  should set both where a test is not about the defaults, so that the tests
  keep checking what they did.
- Unfinished work of other changes is in the same working tree, in the
  `glyph` crate. It is committed apart.
- Showing a file hides a question that comes meanwhile. The message that one
  waits and `agent_next_waiting` must work from the file, as they do for a
  conversation in the background.
- Change [383](383-live-row-of-a-turn.md) also changes `goes_along`; the
  one landing second adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase D stops if the test for the click passes | It failed, so the click was the cause | |
| Only files go along with `/clear` | A text typed in the prompt goes along too when `agent_clear` is run | Closing the old prompt would lose it |
| Hints in normal mode: `i write` in place of `ret send` and `A-ret new line` | `@ file` is left out there too | `@` picks a file in insert mode only |
| On again: the end in sight by scrolling, the cursor on the last line, a prompt sent, shown again | Also a plain click with the end in sight, and the wheel turned down at the end | Otherwise nothing but a key brings it back where the whole text fits the view |
| Nothing said about a pressed pointer | Nothing scrolls while it is pressed in the view | Text would move away under a selection being made |
| A side-by-side diff still splits | From the agent's views it takes their place, then splits that | Both sides are files |
| Leaving a panel without a choice restores the conversation | Going from the panel into the previewed file counts as a choice | The user is then in the file |
| The question about the folder gets a paragraph | It shares one with "Glyph does not limit any of it" | The whole question fits a small window |
| `space i i` from a file brings the conversation back | It adds the file and shows nothing, as before; the tab, `agent_list` and `agent_new` bring it back | The plan took this for today's behaviour, which it is from an empty document only. To be decided by the maintainer |
| Files of `glyph-editor` and `glyph-ui` | Also `crates/glyph/src/app.rs` (the new prompt kind) and the tests `agent/tests.rs` and `app/tests/jobs.rs` in `glyph` | Both tests talk to a process that is now told `auto` first |

## Status

Done as 0.14.0 (untagged), but for the try by hand. `CI` is still to run.

| Deferred | Why | Where |
|---|---|---|
| Settings for these defaults | Not asked | A follow-up change, on request |
| Trying it in the window with the real `claude` | Needs the maintainer's screen and account | Before the next tag |
