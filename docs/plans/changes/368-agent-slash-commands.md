# Change 368 Implementation Plan — Slash commands in the prompt to the agent

`/clear` typed to the agent seems to do nothing: Claude forgets the
conversation, but Glyph shows no sign of it and loses the old one from its
list. Make `/clear` open a fresh conversation, complete `/` commands in the
prompt, name Glyph's own way where a command does not work here, and give
the user commands to bind to keys.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and changes
[349](349-agent-conversation.md), [353](353-files-for-the-agent.md) and
[355](355-several-conversations.md).

## What is known

Tried on 2026-12-31 with Claude Code 2.1.358, the arguments Glyph uses, an
empty `HOME` and no login, so nothing reached a model:

| Sent | What came back |
|---|---|
| `/clear`, `/new`, `/reset`, also with text after it | `conversation_reset`, `system/init` with a new session id, `result` with an empty text |
| `/context`, `/cost`, `/usage`, `/config`, `/mcp`, `/model`, `/effort` | The answer as a made-up text |
| `/compact` with nothing to shorten | `status: compacting`, then the reason as a made-up text. One that works was not tried: it needs a login |
| `/help`, `/status`, `/resume`, `/permissions`, `/plan`, `/login`, `/logout`, `/exit`, `/quit`, `/memory`, `/export`, `/rewind`, `/tasks` and others | `/help isn't available in this environment.` as a made-up text |
| `/nosuch`, `/CLEAR`, `/clear` after a space | Goes to the model as a prompt |
| `/plan` and `/clear` with a file of that name in `.claude/commands` | The project's own command runs in place of the built-in one |
| Control request `initialize` | The commands, each with `name`, `description`, `argumentHint`, and some with `aliases`, `builtin` or `menuDescription`; skills and the project's commands are among them |

In Glyph, from the code:

- `conversation_reset` is `Event::Unknown`, which the editor drops. A turn
  under a second without calls ends without a line.
- `agent_has_session` takes the new session id, so the next record kept
  overwrites the old one. The old conversation is not found again: sessions
  begun by `claude -p` are not among those listed from a terminal.
- `system/init` names the commands too, but only once a turn began and
  without descriptions.
- A `/` that starts a prompt is a path to the completion menu.
- A key binds a command without arguments.

## Scope recap

- **`/clear`, `/new`, `/reset`** open a fresh conversation. The old one
  stays in the list with its text, its name and its review.
- **Completion**: `/` at the start of the prompt shows the commands Claude
  Code has here, with what each does and takes.
- **Unknown commands** are not sent at the first `ret`.
- **Commands that do not work here** name Glyph's own way, if there is one.
- **Two commands to bind**: `exp_agents_clear` and `exp_agents_commands`.
- **A reset Glyph did not expect** loses no conversation.

Out of scope: running Claude Code's screens such as `/permissions` in
Glyph; completing the arguments of a command; keys for single slash
commands; showing the answers of local commands in conversations taken up
again.

## Sources of truth

- The runs above, repeated and kept as recordings in Phase A.
- `SlashCommand` and `SDKControlInitializeResponse` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk` 0.3.355, names to be checked there in
  Phase A.
- The completion menu: `crates/glyph-editor/src/popup/complete.rs`,
  `lsp/completion.rs`, `path_complete.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It completes that experiment's prompt |
| What `/clear` does | Opens a fresh conversation in the same place, keys in its prompt. Nothing is sent to Claude Code | The maintainer's choice. Text that Claude no longer knows does not stay above the prompt, and the old conversation can be taken up again |
| Which texts count | Exactly `/clear`, `/new` or `/reset`, spaces after it allowed. With more text nothing is sent and a message says that it takes none | Claude Code takes the text as a name, which Glyph has no use for; dropping it silently would lose what was typed |
| A project's own command of that name | Is sent, once the commands are known | Claude Code runs it in place of its own |
| During a turn, or while a question or plan waits | The old conversation goes on in the background, as with `exp_agents_new`; `/clear` is never taken as what to change in a plan | Nothing under way is stopped unasked; `exp_agents_stop` is there for that |
| In a conversation without a prompt yet | Stays there, a message says that it is empty | There is nothing to clear |
| What goes along | Files added but not sent, and the mode `plan`. Other modes start as `manual` | The files were meant for the next prompt; leaving `plan` unasked would loosen what the user set |
| Review and comments | Stay with the old conversation, as with `exp_agents_new` | Its changes are its own |
| Where the commands come from | `initialize`, sent once when a process starts | It has descriptions, arguments and aliases; `init` has names only |
| Before the first prompt | `/` at the start of the prompt starts the process, in a trusted folder only | Else the list would be missing where it is needed most. The next prompt would start it anyway. Meanwhile the menu has Glyph's own three |
| How they are shown | In the completion menu, as one types; matched by name and alias, built-in ones without a leading `__` | The menu's keys are known, and text typed fast is not caught by a picker |
| Keys in the menu | `tab` inserts; `ret` inserts a chosen row, else sends what is typed. An inserted command that takes arguments gets a space after it | As in every other completion menu, so `/clear` and `ret` always works |
| Path completion | Not for the `/` that starts a prompt with one word; everywhere else as today | `/cl` is a command there. A path such as `/home/…` has a second `/` and completes as a path again |
| An unknown command | The first `ret` sends nothing and says `no command /nosuch, ret again sends it as text`; a changed text asks again. Not before the commands are known, and not for a word with a second `/` | A typing error would use up a turn; a prompt may still start with a `/` |
| Commands that do not work here | Are sent; when the answer is `/<name> isn't available in this environment.` a line below names Glyph's way | The project may have its own command of that name, so Glyph must not decide before |
| The ways named | `/plan`: `S-tab`; `/resume`: `exp_agents_list`; `/exit`, `/quit`: close the conversation; `/login`, `/logout`, `/permissions`, `/memory`, `/hooks`: run `claude` in a terminal; others: none | Only what Glyph has |
| An unexpected `conversation_reset` | New `Event::Reset`: Glyph keeps the old session id, ends the process and says that the next prompt goes on with this conversation | Another way to reset may come with any release. No record is overwritten, and what is on the screen is what Claude knows |
| Keys | None by default. `exp_agents_clear` does what `/clear` does, `exp_agents_commands` goes to the prompt and opens the menu; a text already there is kept and a message says so | Experiments bind no key; the user binds them in `keymap.toml` |
| Dependencies | None | |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/event.rs`, `incoming.rs`, `outgoing.rs`,
  `lib.rs`, their tests, and
  `tests/fixtures/commands.{in,out}.jsonl` (new).
- `crates/glyph-editor/src/agent/slash.rs` (new: Glyph's own commands, the
  list, what to say for others), `agent.rs`, `agent/prompt.rs`,
  `agent/list.rs`, `agent/files.rs`, `popup/complete.rs`,
  `lsp/completion.rs` (a source for the menu), `request/agent.rs`.
- `crates/glyph-editor/tests/agents/slash.rs` (new), `tests/agents.rs`,
  `tests/commands.rs`, `tests/experimental.rs`,
  `tests/path_completion.rs`.
- `crates/glyph/src/agent.rs`, `agent/task.rs`, `agent/tests.rs`: a request
  that is no prompt must not count as a turn when the process is ended.
- `crates/glyph-ui`: a snapshot of the menu.
- `docs/architecture/agents.md`, `docs/architecture/code-map.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Messages

Record the commands above without a login. `Event::Reset`,
`Event::Commands`, and `initialize` written. Check that `initialize`
changes nothing else: the recordings' questions come as before.

## Phase B — `/clear`

The three words and `exp_agents_clear`; what goes along; the unexpected
reset.

## Phase C — Completion

Asking for the list, the menu, the path rule, `exp_agents_commands`.

## Phase D — Unknown and unavailable commands

The second `ret`, and the lines that name Glyph's way.

## Tests

- Each of the three words, with spaces and with text after it: nothing is
  sent, a fresh conversation is open, the old one is listed with its name
  and session, and undo in its prompt works.
- `/clear` during a turn, with a question and with a plan waiting; in an
  empty conversation; with files; in `plan`.
- A project's own `clear` is sent.
- `Event::Reset` keeps the session, ends the process, and the next prompt
  resumes the old session.
- The recording gives the commands and the reset; any split gives the
  same; a command without the optional fields, and an answer that cannot
  be read, leave the prompt working.
- The menu: opens at the start only, matches aliases, inserts with and
  without a space, `ret` with and without a chosen row, before and after
  the list came. No process starts in a folder not trusted.
- Paths complete in the prompt as before, but for its first `/`.
- An unknown command needs a second `ret`, a changed one again two.
- The line for each command named above, none for another.
- Quitting while only `initialize` was sent does not wait for a turn.
- The fuzz target `agent_messages` runs for a minute without a crash.
- By hand in the window with the real `claude`: `/clear`, going back to the
  old conversation, `/compact`. Uses the maintainer's plan, asked for
  first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- `/clear` shows an empty conversation at once, and the old one can be
  taken up again.
- `/` shows what can be typed, and no typing error uses up a turn once the
  commands are known.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- `initialize` is not documented for use without the SDK and may change
  how Claude Code asks. If it does, the list comes from `init` instead:
  names only, and none before the first prompt.
- Starting the process at `/` runs the project's start hooks before a
  prompt is sent.
- The text for commands that do not work here can change; then only the
  line that names Glyph's way is missing.
- Each `/clear` can leave a process that ends after 30 minutes without
  use, as `exp_agents_new` does.
- [366](366-agent-modes.md) adds modes; whichever lands second settles
  what goes along with `/clear`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Reading the commands in `incoming.rs`; the menu in `popup/complete.rs` | `glyph-agent/src/commands.rs` and `glyph-editor/src/popup/commands.rs` | Both files are long already |
| The list comes from `initialize` | `system/commands_changed` replaces it too | Phase A: Claude Code tells it when a skill or plugin changes |
| Every command that is not in the list is unknown | Those Claude Code has but leaves out of its list (`/help`, `/login`, `/resume`, …) are kept by name and sent at once | Phase A: it lists only what works here, so the line with Glyph's way would have come after a needless second `ret` |
| An unknown command always needs a second `ret` | Not while a plan waits | The text is then what to change in the plan and runs nothing |
| `/clear` opens a conversation | An empty one already open for the same folder and account is gone to, unless it has a draft or files | Else each `/clear` in an older one leaves another empty one |
| `/login` and the others name `claude` | With the variable of the conversation's account, when it has one | Plain `claude` would change another account |
| A new request or a change in the process in `glyph` | None: `AgentRequest::Ask` of change 367 starts no turn. Setting a mode while the agent rests goes through it too | Else quitting after `/` in `plan` waited for a turn that never ends |
| Not named | Changing the account before the first prompt ends a process a `/` started, and its commands are forgotten | It runs with the account before |

## Status

Done, except for the window by hand with the real `claude`. The full check
is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| `/clear`, going back to the old conversation and `/compact` in the window with the real `claude` | Uses the maintainer's plan, to be asked for first | The trial of this change |
