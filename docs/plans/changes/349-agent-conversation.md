# Change 349 Implementation Plan — A conversation with Claude

Start the installed `claude` from Glyph, write prompts below the
conversation, answer its permission questions and stop it.

Step 2 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [348](348-agent-messages.md) first. Roadmap
row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- The experiment `agents` and `exp_agents_new`: a conversation in the
  project's root, as a generated document with the prompt view below.
- The question whether to trust the folder, before the first start
  there.
- Text as it arrives, tool calls as one row each, questions with the
  whole command or the change, the answers yes and no with a message.
- `exp_agents_stop` interrupts; closing the conversation ends the
  process and what it runs.
- Plain messages for: `claude` not found, not signed in, usage limit
  reached, process ended.

Out of scope: several conversations, resuming, comments, adding files,
plans as their own view (354), modes that act unasked, ssh projects
(refused with a message).

## Sources of truth

- Findings A9, A10, B2, B3, B6, C1, C2, C8 of change 339.
- `crates/glyph/src/lsp/task.rs`, `servers.rs`: process, groups, stderr.
- `crates/glyph-editor/src/git/log.rs` for the generated document,
  `git/commit.rs` for text typed in a document.
- [Claude Code on `-p`](https://code.claude.com/docs/en/headless).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Experiment | `agents`: "Work with the coding agent installed on this machine: conversations, reviewing its changes, sending comments back." | Line written above it in `config.toml` |
| What decides keeping it | After four weeks of the maintainer's use from change 352 on: most agent work was reviewed in Glyph, no change was missed in a review, no update of Claude Code broke it for longer than a day | As recommended in 339 |
| Login | None offered, none stored; not signed in: `sign in by running claude in a terminal` | The user signs in to the unmodified program; Anthropic's terms |
| Permission mode | Always `manual`, shown at the prompt | `acceptEdits` ran a shell command unasked |
| How questions are answered | Over stdin (`--permission-prompt-tool stdio`), behind one event | It names the blocked path and needs no second process. Not documented; the documented MCP way also worked and can replace it without touching the views |
| Offered rules ("always allow") | Not in this step | A rule such as `echo blue *` allows more than was asked |
| Default answer | None: `y` or `n` must be pressed, `esc` leaves the question open | A stray `ret` must not run a command |
| Trust | Asked per folder, `no` first, remembered in the state folder | `-p` runs a project's hooks without asking |
| Settings | The user's and the project's are loaded, as in the terminal | The agent should behave as the user knows it. Rules there can answer in Glyph's place, which the trust text says |
| Sending | `ret` sends, `A-ret` breaks the line, in insert mode of the prompt view; fixed keys as in pickers | As the chosen mockup |
| Ending | Interrupt, wait 2 s, close stdin, wait 2 s, then list the processes descended from `claude`, kill its group and those | Killing the group alone left a command running. The list is made before the kill: a process whose parent died can no longer be traced to it |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-config/src/experimental.rs`.
- `crates/glyph-editor/src/agent.rs`, `agent/conversation.rs`,
  `agent/prompt.rs`, `request/agent.rs`; `commands.rs`, `prompt.rs`,
  `document.rs`.
- `crates/glyph/src/agent.rs`, `agent/task.rs`, `agent/trust.rs`,
  `paths.rs`; `crates/glyph-ui/src/` for the prompt's frame.
- `README.md` (the lines saying there are no embedded AI tools);
  `docs/architecture/agents.md`, `config.md` (table),
  `editing-model.md`, `ui.md`, `concurrency.md`; `docs/keymap.md` (fixed
  keys).
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Process

Start, read, write, end; a scripted program in place of `claude` for
tests.

## Phase B — Trust

The question, the remembered folders, the ssh refusal.

## Phase C — Conversation

Appending text, replacing the last part while it arrives, a reader who
scrolled up stays where they are.

## Phase D — Prompt and questions

Prompt view, sending, questions, interrupt.

## Phase E — Failures

The messages listed in the scope; the login error arrives as text and
must not look like an answer.

## Tests

- With the scripted program: a prompt and its answer, an edit allowed, a
  command refused with a message, an interrupt, a program that dies in
  the middle, one that writes nonsense.
- No start without a yes to the trust question; a no starts nothing.
- After closing, no process of the conversation is left, a command it
  started included.
- With the experiment off, no command, no process and no new file.
- UI snapshots of conversation, prompt and question.
- By hand with the real `claude`: one edit, one command, one interrupt.
  Uses the maintainer's plan, asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check
  is left to `CI`.

## Definition of done

- The scope works with the installed `claude`.
- A command shown in a question is shown whole, control characters made
  visible.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- What happens to a running command when Glyph itself is killed is not
  known; to be tried first in Phase A.
- The user's own hooks and plugins run too and can slow the start.
- An update of Claude Code can change the messages: a question Glyph
  cannot read must be refused with a message, never allowed.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Trust asked with `no` first | `y` or `n` on the answer line, no default, `esc` is no; the text stands in the conversation | The same way to answer as every question; nothing to press by accident |
| A question is open as soon as it arrives | It opens itself only when the user is at the conversation, has typed no text and pressed no key for 1 s; else a message says so and `ret` opens it. No key counts in its first 0.3 s | Keys meant for a text must not allow a command |
| Processes listed before the kill | Listed before stdin is closed too, compared by start time before the kill; quit and panic kill them as well | The agent may end by itself at the closed stdin, and its command can then no longer be traced |
| Not planned | Texts of helper agents are left out, their calls shown | Pieces of several texts would mix |
| Not planned | A choice Claude offers is refused with a message | Its view is change [354](354-agent-plans.md) |
| Not planned | `exp_agents_new` goes to the open conversation; the prompt has no tab and is not kept by recovery | One conversation at a time; the prompt is part of it |
| `crates/glyph-ui/src/` for the prompt's frame | The prompt's status line shows state and keys | A frame would repeat what the status line has room for |
| Files as listed | Also `agent/processes.rs`, `app/agent.rs`, `lsp.rs`, `lsp/servers.rs`, `lsp/fault.rs` (groups and stderr shared), `outcome.rs`, `app.rs`, `app/ssh.rs`, `activity.rs`; `editor.rs` and files in `editor/`, `pickers.rs`, `project.rs`, `remote.rs`, `edit/history.rs`; `docs/architecture/README.md`, `workspace.md`, `files.md`, `remote.md`, `testing.md` | Wiring; `glyph-editor` and `glyph` now depend on `glyph-agent` |
| What a kill of Glyph does to a running command, tried first in Phase A | Tried last: `claude` and the command go on. When the command ended, `claude` ended within 5 s | It needs the real program, which uses the maintainer's plan |
| Not planned | A call that fails while the turn is being stopped reads `(stopped)` | Claude Code calls it refused by the user |

## Status

Implemented 2026-12-30, 0.13.112 (untagged). Tried with the real
`claude` 2.1.358 (model Haiku) through the editor and the process code,
without the window: an edit and a command each ran only after `y`, an
interrupt ended the turn and the command, closing during a command left
no process after 1.4 s. The tests of
`glyph-agent`, `glyph-config`, `glyph-editor`, `glyph-ui` and `glyph`
pass, `make lint` and `ci/test.sh` are clean. The full check is left to
`CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| Ending a running command when Glyph itself is killed (`SIGKILL`, out of memory) | Nothing of Glyph is left to do it; the command was allowed and `claude` ends after it | None planned |
| Views for plans and choices | Out of scope; a plan is asked as a question, a choice refused | Change [354](354-agent-plans.md) |
| Several conversations, resuming | Out of scope | Change [355](355-several-conversations.md) |
| Ending a command that detached itself, or whose agent crashed | It can no longer be traced to the agent | None planned |
