# Coding agents

A conversation with the coding agent the user has installed, Claude Code
first. Since change [349](../plans/changes/349-agent-conversation.md); an
experiment until change [372](../plans/changes/372-agents-core.md), core
since. What it is for: change
[339](../plans/changes/339-research-agents.md). The commands are named
`agent_…` and their keys start with `space i`
([keymap.md](../keymap.md#agent-space-i)). Nothing starts `claude` until a
conversation is asked for and its folder trusted.

Three parts: `glyph-agent` reads and writes the messages (change
[348](../plans/changes/348-agent-messages.md)), `glyph-editor` holds the
conversation, `glyph` runs the process. `glyph-agent` is sans-io: bytes
in, events out, and functions that return the bytes to send. It starts no
process and depends on `serde`, `serde_json` and `jiff` (times of day in
answers) only.

## In the editor

`agent_new` opens a conversation in the project, or goes to one
without a prompt yet. It is two documents: the conversation, read-only
and generated, and below it the prompt, where the keys go in normal mode
each time it is shown (change [384](../plans/changes/384-agent-defaults.md));
`agent_commands` alone goes there in insert mode, and sending keeps that on.
Both are named after the first prompt, highlighted as Markdown and always
wrap, so nothing asked about is cut at the edge. Closing one closes both
and ends the agent; closing only the views, which go together, keeps it. The
conversation
shows its answers and the user's prompts as
[rendered Markdown](editing-model.md#editor-state) (change
[373](../plans/changes/373-rendered-markdown.md)); questions, calls and
outputs are always drawn char by char, as a yes needs all of it in view.
`space t m` switches to the text as written, from the prompt too.

- **Its views stay its own** (`agent/views.rs`, change
  [374](../plans/changes/374-agent-views-of-their-own.md)): a document that
  is not the agent's never takes the place of a conversation, a prompt, a
  plan or the usage page. `Editor::show` moves on first
  (`leave_agent_for`): to the view of the window used last that is not the
  agent's, else to the whole place of the conversation and its prompt
  (`give_agents_place`), which stay open and go on. The tab, `agent_list`
  and `agent_new` bring both back in the place of the file, with the draft.
  The mode is normal then, and a file is read before any of it.
- **Only a split asked for splits** (change
  [384](../plans/changes/384-agent-defaults.md)): it splits the view for
  files. Without one the file gets a view along the left edge of the window,
  or along the upper one for a split below (`split_beside_agent`). A
  side-by-side diff takes the agent's place and splits that.
- **A preview** in a panel takes the place too, until something is chosen
  there. Leaving the panel without a choice brings back the conversation
  and its prompt as they were (`Window::covered`, `uncover`): shares, scroll
  place, cursor. Going to the previewed file counts as choosing it. One
  that arrives after the panel was left is not shown.
- **One item** (change [375](../plans/changes/375-agent-page-as-one.md)):
  the conversation and the prompt below it are a
  [pair](editing-model.md#splits) in the layout, made by `show_agent`, at
  most one per window. They close, move, get their size and open in a new
  window together; the line between them and `C-w A-j` / `C-w A-k` change
  the share of each. A plan and the usage page take the upper part. A split
  asked for in either part is a plain view of the upper one outside the
  pair, and closes alone.
- **Closing the buffer** of either part (`close_buffer_of`) closes the
  prompt, the plan and the conversation. Their places close too while the
  window shows something else; else the last one shows the file used last,
  another conversation with its prompt, or the dashboard. Closing a plan or
  the usage page above a prompt brings the conversation back
  (`bring_back_conversations`).
- **Going to it**: the tab of a conversation goes to its view; one in no
  view, or only in a view without a prompt beside it, comes with its
  prompt, and so does a plan. A click and the buffer picker then go to the
  prompt, `g n` / `g p` and jumps to the conversation itself, so that the
  next key is not typed as text. The dashboard has a row for `agent_new`,
  and `agent_add` / `agent_new_with` from an empty document without a file
  open the conversation.
- **The prompt** has no tab, is never modified and kept in no recovery
  file. Its status line says what the agent may do, what it does and for
  how long ([below](#what-it-does)), and which keys work
  ([keymap.md](../keymap.md#conversation-with-an-agent)). A sent text
  comes back with undo.
- **The text** is a list of items (`agent/conversation.rs`). Each event
  adds one, or changes the one with its key in place: pieces of an answer,
  then the whole of it. Tool calls are [one row each](#rows-of-calls).
  Texts of helper agents are left out, their calls are set in.
- **Taken back**: when another model begins a refused answer again, its
  text goes (`Event::TakenBack`, change
  [362](../plans/changes/362-text-taken-back.md)). A call that ran or may
  have run keeps its row, marked `taken back`: its edits and commands are
  not undone. The row of a call the user refused, or of a read without a
  result, goes. A question that waits stays until it is answered or
  withdrawn. What Claude Code says about the refusal is a line of its own.
- **Following** (`View::goes_along`, change
  [384](../plans/changes/384-agent-defaults.md)): a state of each view, on
  from the start, in which it goes along with new text. Only the user turns
  it off: by scrolling until the end is out of sight, moving the cursor up
  with a key, or selecting text. It is on again once the wheel or the
  scrollbar comes down to the end, the cursor is on the last line, a click
  lands while the end is in sight, a prompt is sent or the conversation is
  shown again. So after a click in the text the cursor goes to the end with
  the next text; to stay, press `k`, select or scroll up. While the pointer
  is pressed in a view nothing scrolls it. What a key did is seen by
  comparing before and after it (`conversations_before`,
  `conversations_after`), the pointer tells by itself
  (`conversation_scrolled`, `conversation_pointed`). A question that waits
  is not scrolled out of sight by text after it: the view stands still and
  goes along again once it is answered.
- **A question** (`Question`) shows all that a yes allows: the whole
  command with every other argument, or the changed lines. Control
  characters, invisible ones and marks of the writing direction are
  written as `\u{…}`, `\r` or `\t`. In the agent's prose only those that
  would change how the rest is drawn are.
- **Answering**: the question opens on the minibuffer when the user is at
  the conversation, has typed no text and pressed no key for 1 s; else a
  message says that one waits, and `ret` opens it. Only `y` allows, or
  [a rule](#rules) after `a`. There
  is no default, and no key counts in the first 0.3 s, so that keys meant
  for a text allow nothing.
- **What Glyph cannot show** is refused with a message the agent reads,
  never allowed: unreadable requests, and a `Choice` without questions.
- **The mode** starts as `auto`: Claude Code edits files and runs commands,
  and decides itself what to ask. The user can choose [others](#modes).
- **Failures**: not found, not signed in, usage limit with the time it
  resets, ended with its exit status and last lines of stderr. The next
  prompt starts the agent again and goes on with the conversation. Glyph
  offers no login and stores none.

## Commands after a slash

`agent/slash.rs`, change
[368](../plans/changes/368-agent-slash-commands.md). A command is the first
word of the prompt after a `/` that is its first char, without a second
`/`, which makes it a path.

- **`/clear`**, `/new` and `/reset` are Glyph's own, as is
  `agent_clear`: a fresh conversation in the same place, folder, account
  and mode. Nothing is sent. Files not sent go along, as does a draft with
  `agent_clear`. An empty conversation already open is gone to instead of
  opening another; one without a prompt yet stays. With text after the
  word nothing happens but a message. A project's own command of that name
  is sent instead, once it is known.
- **The one before closes** once the fresh one is shown, as with `:bc`:
  process, talk at the lines and comments too. Without room for the fresh
  one nothing closes. `agent_list` takes it up again as an earlier one.
  When closing would lose something, a question comes first
  (`PromptKind::AgentClear`, `lost_by_closing`): a plan or a question
  waits, a turn is under way, something runs in the background, or Claude
  Code has given no session yet. Only `y` closes; `n` and `esc` change
  nothing and keep the text.
- **Which commands there are** the agent says when it is asked
  (`initialize`), once for each process, and again when they change. So that they
  are there before the first prompt, a `/` typed at its start starts the
  process, in a trusted folder only; it is asked with `AgentRequest::Ask`,
  which starts no turn, so quitting waits for none. Until then the menu has
  Glyph's own three.
- **The menu** is the [completion menu](editing-model.md#popups)
  (`Source::Command`, `popup/commands.rs`): matched by name and alias, the
  agent's own that start with `__` left out. `tab` inserts, `ret` only a
  row chosen, else it sends. A command that takes arguments gets a space.
  `agent_commands` goes to the prompt and opens it.
- **An unknown one** is sent by the second `ret`; a changed text asks
  again. Not before the commands are known, and not while a plan waits,
  since the text is then what to change in it. Claude Code leaves commands
  out of its list that do not work here: `UNLISTED` names them.
- **One that does not work here** is sent, since the project may have its
  own. When the answer is `/<name> isn't available in this environment.`,
  a line below names Glyph's way, if it has one.
- **A reset nobody asked for** (`Event::Reset`): Glyph keeps the old
  session, ends the process and says that the next prompt goes on with
  this conversation. What comes after it in the same batch is not shown.

## Rules

`agent/rules.rs`, change
[363](../plans/changes/363-allow-from-now-on.md). With many questions
Claude Code offers rules, such as `Bash(mkdir blue *)`. `a` on the open
question shows them whole in the conversation; only then `y` takes them for
the conversation, or `p` keeps them in the project.

- **What is offered**: rules that allow, in the words of Claude Code.
  Folders and modes are left out: they allow far more than the question
  shows. There is no `a` when a yes must hold for one call only
  (`default_to_no`, `suppress_always_allow_rule`, `auto_mode_unchecked`).
- **For the conversation**: until it is closed. A process forgets its rules
  when it ends, so the next one of the open conversation is given them
  again (`--allowedTools`). A rule with a bracket, comma, backslash or
  control character is not: that list is split at commas and brackets. It
  ends with the process, and the question comes again.
- **In the project**: Claude Code writes the rule where it offered to, to
  `.claude/settings.local.json` or `.claude/settings.json`; Glyph writes no
  settings. There is no `p` for any other place, such as the user's own
  settings, or when the rules are offered for different places.
- **What a rule covers** is decided by Claude Code. With 2.1.358 `mkdir
  blue *` let `mkdir blue green` through, but not `mkdir bluest`, a joined
  `&& touch never.txt` or a folder outside the project. `echo red *` did
  not stop the question about `echo red >> colors.txt`, for which it was
  offered. So the text promises no more than that Claude Code may still
  ask, and a rule that holds already is not offered again: the question
  names it as not covering all of it.

## Modes

`agent/mode.rs`, change [366](../plans/changes/366-agent-modes.md).
`S-tab` in the prompt and `agent_mode` go to the next one, also
during a turn: `manual`, `edits unasked` (`acceptEdits`), `auto`, `plan`,
and again.

- **What they let through** is decided by Claude Code and can change with
  any release. `edits unasked` runs some commands unasked too. With 2.1.358
  `auto` asked for none of these: an edit, a command in the project, one
  that wrote outside it, one that used the network. The message shown when
  a mode is chosen promises no limit. `bypassPermissions` is not offered.
- **The first one** is `auto` (change
  [384](../plans/changes/384-agent-defaults.md)), for a new conversation,
  one taken up again and a talk at the lines; `/clear` keeps the mode of the
  one before. The process starts with `--permission-mode manual`, and the
  mode the status line shows is told to it before the prompt, also when it
  starts again within an open conversation. The question about the
  [folder](#trust) says so; folders trusted before that change are not asked
  about again.
- **Passing through**: `edits unasked` and `auto` are told once no `S-tab`
  came for 1 s (`agents_deadline`), or with the next prompt, so that
  nothing runs on the way to `plan`. `manual` and `plan` are told at once.
- **The status line** shows the mode chosen, with `…` until the agent took
  it; without a process there is nothing to take it and no `…`.
- **The conversation** has a line when a mode that acts unasked begins to
  hold, but not for the one it begins in, and one when it ends, and when Claude Code goes to another mode by
  itself.
- **Refused**, as `auto` is when settings turn it off: the conversation
  says why, the mode that held stays (`manual` at the start), and `S-tab` leaves the refused one
  out until the agent starts again.
- **A question that waits** stays for the user; Claude Code does not
  withdraw it when the mode changes.

## Accounts

`agent/account.rs`, change
[365](../plans/changes/365-agent-accounts.md). Claude Code keeps an account,
its settings and conversations in a config folder, `CLAUDE_CONFIG_DIR`.
[`[agent-accounts]`](config.md#agent-accounts) names such folders, and each
conversation uses one. Without the table the environment decides, as in a
terminal. Glyph reads and stores no login.

- **Starting**: the process gets the account's folder in the variable, but
  for `~/.claude`: for that one it is removed. With it Claude Code 2.1.358
  looks for its state in `~/.claude/.claude.json` instead of
  `~/.claude.json` and finds no account. This was seen and is not
  documented. A folder that is missing starts nothing, since Claude Code
  would make it and ask for a login.
- **A new conversation** takes the account last chosen in the project
  ([files.md](files.md)). With several and none chosen there, a list
  (`PickerKind::AgentAccount`) asks first; `esc` opens nothing and forgets
  files that waited for it. A single one is taken without asking.
- **`agent_account`** changes the account of a conversation without a
  prompt. After that it starts a new one: the text is in the folder of its
  account, and Glyph never writes there. Files and comments not sent stay.
  A process started for its [commands](#commands-after-a-slash) ends.
- **Which one** is in the status line of the prompt (`Claude work · auto
  · ready`) and in the rows of the list, with two or more, or when a
  conversation uses one that is not named; that shows its folder.
- **Not signed in** names the account and the command that signs in to it
  (`CLAUDE_CONFIG_DIR=~/.claude-2 claude auth login`).
- **A login in the environment** goes before that of any account:
  `CLAUDE_CODE_USE_BEDROCK`, `_VERTEX` or `_FOUNDRY`,
  `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN`,
  `ANTHROPIC_PROFILE`. Glyph leaves them, and with several accounts each
  conversation says once which one decides, never its value. An
  `apiKeyHelper` in the settings of Claude Code is not noticed.

## What it does

`agent/progress.rs`, change
[364](../plans/changes/364-see-what-the-agent-does.md). The status line
says the step of a turn and its time: `Claude · manual · thinking 0:08 ·
297 tokens`.

- **The step** is the oldest call still running, `+N` for others at the
  same time; without one what the agent told last (`Event::Step`): waits
  for the model, thinks, writes, prepares a call, shortens the
  conversation. The list of conversations shows it too.
- **Times** are counted by Glyph from message to message and shown from one
  second on. While a question, plan or choice waits, the status says so
  without a time, and neither the call nor the turn counts it.
- **The clock**: keys, messages and `tick_activities` tell the time
  (`Agents::clock`); nothing in the editor reads it. A frame is asked for
  once a second, only while a turn is under way and its conversation, its
  prompt or the list is on the screen, or the list of tasks is
  (`agents_second`).
- **In the conversation** (`agent/step_row.rs`, change
  [383](../plans/changes/383-live-row-of-a-turn.md)): while a turn is under
  way the same words, time and tokens stand in a row after the text, below
  an empty one, `● thinking 0:08 · 297 tokens`, in every view of it. The dot
  is `●` in even and `○` in odd seconds. Both come from `Doing`, so the row
  and the status line never differ; here the words are cut to the width of
  the view. There is none while a question, a choice or a plan waits, which
  has to stand out. The rows are
  [virtual](editing-model.md#editor-state), so search and copies leave them
  out. `goes_along` counts them: the end is in sight with them
  (`Editor::end_top`), unless the view is too low to show them with the
  cursor. They go before a question or the end of the turn is written,
  which takes their place. A view that does not go along is not moved.

### In the background

`agent/progress/tasks.rs`, change
[370](../plans/changes/370-agent-background-tasks.md). Commands and helper
agents may go on while the agent does something else, also after the turn.

- **The count** stands after the state, in the status line and in the list
  of conversations: `ready · 2 in background`. Nothing is added at zero.
  `+N` counts calls of the turn, never these.
- **Where it comes from**: Claude Code tells the whole list at every change
  (`Event::Tasks`), which replaces the last one, so a missed end leaves
  nothing behind. Until a process has told a list, starts and ends are
  counted (`Event::Background`, `Event::TaskEnded`). Tasks marked `ambient`
  are no work, such as those that only watch: they keep the process but do
  not count.
- **Rows** say `started in the background`, then `done` or `failed in the
  background` with the time, `stopped`, `paused in the background`, or
  `ended in the background` when a task left the list and nobody said how.
  When the process ends first they say `may have run`.
- **Helper agents** in the background are no part of the turn: their calls
  begin none, are not the step, and run on when it ends. Their questions
  stay open over the end of a turn, since Claude Code goes on waiting for
  the answer.
- **When a task ends** Claude Code begins a turn by itself, shown as any
  other. It does so too when the user stops a helper agent.

### Stopping

Change [371](../plans/changes/371-stop-agent-tasks.md).

- **The turn**: `C-c` in the prompt or the conversation, in insert and
  normal mode, or `agent_stop`. The key is taken only while a turn is
  under way, else a binding of the user works; while it says `stopping` it
  does nothing more. The text in the prompt stays, and `C-c stop` stands
  first among the hints, in place of `S-tab`.
- **What runs in the background goes on** when the turn is stopped. A plain
  `interrupt` would end the helper agents there and spare the commands, so
  `stop_turn` asks to spare both. The end of the process uses the plain one.
- **One task**: `agent_tasks` (`agent/tasks.rs`,
  `PickerKind::AgentTasks`) lists what runs in the background of the
  current conversation with its time, the oldest first, and keeps up while
  open. `ret` goes to its row, `A-d` stops it after a question. `ambient`
  tasks are left out, as from the count. The row says `stopped` when Claude
  Code says so; a refusal is a message.

## Usage and limits

`agent/usage.rs` and `agent/page.rs`, change
[367](../plans/changes/367-agent-usage.md). All numbers come from Claude
Code, asked through its messages: Glyph calls no service and reads no
login. Asking uses nothing of the plan.

- **The status line** of the prompt ends with what is known: `5h 42% ·
  week 18% · context 31% · about $0.42 · 128k tokens`. Where there is too
  little room the last goes first, then the keys on the right. A number not
  known, or of a window past its reset, is left out. While the whole [status
  box](#the-status-box) is shown only price, tokens and keys stand there.
- **Limits belong to the account**: the newest answer or event of any of
  its conversations counts for all of them. Context and what was taken
  belong to the conversation.
- **A warning** comes in a message when Claude Code says that a window is
  near its limit (`allowed_warning`), once until that window resets.
- **`agent_usage`** opens the page `Claude usage`, a read-only
  generated document, or goes to it: the limits of each account named (else
  the one Claude Code takes by itself) and of those in use, what the current
  conversation took, and what used the limits in the last day and week.
  `r` asks again. It works without a conversation or a project. A refresh
  keeps the cursor on its line. The price is an estimate at API prices,
  and the page says so.
- **When Glyph asks**: for the context, the limits, price and tokens after
  each turn, from the agent under way; for the limits when the page is
  opened, on `r`, when it is gone back to after a minute, and when a
  conversation with a status box comes into view and its account was not
  asked for a minute. There is no timer.
- **Who is asked**: for the limits and the conversation an agent under way
  (`AgentRequest::Ask`, which starts no turn). For the rest, and for the
  limits where none runs, a process of its own for each account, for the
  status box without the question what used them
  (`AgentRequest::AskUsage`, `agent/usage.rs` in `glyph`): `claude` with
  `--safe-mode --no-session-persistence` in an empty folder
  ([files.md](files.md)). It gets no prompt, runs no hooks and keeps no
  conversation, so no trust is asked for. The first answers may take 20 s,
  the last one, for which it reads every conversation of a week, 2 min more
  (38 s and 46 s were seen, 0.9 s when asked again). It ends with its last
  answer, when the page closes and when Glyph quits.
- **Without a plan** the page says `paid by use` for a key or a cloud
  service, and how to sign in when nobody is.
- **A part missing** from an answer, or of another shape, says that Claude
  Code did not say; the others are shown. When no answer comes the last
  numbers stay, with their time and the reason.

### The status box

`agent/status_box.rs`, `agent_status.rs` in `glyph-ui`, change
[386](../plans/changes/386-agent-status-box.md). A small box in the top right
corner of each view of a conversation, on by default (`agent-status`,
`toggle_agent_status`).

- **What it says**: how the agent stands and the account, where accounts are
  told apart; model and mode, and how many tasks run in the background unless
  [their box](#the-box-with-the-tasks) is shown; a bar with the share
  used and the time until the reset for the five hours, the week and a weekly
  limit of the model in use; a bar for the context. `Editor::agent_status_box`
  gives the rows, `glyph-ui` draws them.
- **How it stands**: `working 1:12` (time the user was waited for not
  counted), `needs you`, `stopping`, `done in 2:40`, `stopped`, `limit
  reached`, `failed`, `ready`, and for an earlier conversation `reads the
  earlier text` and `cannot be resumed`.
- **Bars** are in `info`, from 75 % or when Claude Code says the limit is near
  in `warning`, from 90 % in `error`. They are muted with their numbers when
  the last question got no answer. Without a plan the box says `paid by use`
  or `not signed in` instead.
- **Time until a reset**: `1 day, 5 hours`, `2 hours, 10 min`, `45 min`, under
  30 min a timer, then `reset` and no share until the new one is told. It is
  read from the system's clock for each frame, so neither a clock set anew nor
  a computer that slept leaves a wrong one.
- **Room**: it takes at most three quarters of the view's width and half its
  height. With less it leaves out the row of the model, then the bars and long
  times, then all but the status and the limit used most, then itself.
- **A question** that waits is never under it: while a row of one would be,
  the box is not drawn.
- **The pointer**: a click opens the usage page, the wheel scrolls the
  conversation.
- **Waking up**: `activity_deadline` is the next change of a time in a box in
  view, each second only for a turn or a timer.

### The box with the tasks

`agent/tasks_box.rs`, drawn by `agent_status.rs` in `glyph-ui`, change
[393](../plans/changes/393-agent-tasks-box.md). What runs [in the
background](#in-the-background) in one box half a row under the status box and
as wide, at least 20 cells, or in its place when there is none. On by default
(`agent-tasks-box`, `toggle_agent_tasks_box`).

- **The first row** counts those that run, then those `done`, `failed`,
  `stopped`, `paused`, and `ended` when nobody said how.
- **A task** has a dot in the color of how it stands, its purpose, the calls
  of a helper agent and its time, the running ones first, the oldest first. A
  second, muted row says what a helper agent does now: the last
  `Event::TaskStep`, read from `task_progress`.
- **Those that ended** stay with the time they took until the user sends the
  next prompt or the process ends. Paused ones stay over a prompt.
- **Room**: both boxes together take at most half the height of the view, the
  status box first. With less room those that ended go, then the second rows,
  then all but the oldest with `+3 more`, then the box.
- **A question** that waits is never under it, as with the status box.
- **The pointer**: a click on a task goes to its row in the conversation, on
  the first row or on `+3 more` it opens `agent_tasks`. `Hit::AgentTasks`
  carries the number of the task, not its row, so a task that ended since the
  last frame is still the one meant. The wheel scrolls the conversation.
- **Waking up**: each second only while a running task is in a box in view.

## Rows of calls

- **Words**: a command is named by the purpose the agent sent with it, by
  its code only without one. Files are named with the lines that change,
  searches by the pattern, web calls by the address or query, a helper
  agent by its task and the number of its calls; any other tool is `use
  <name>`. `Action::purpose` in `glyph-agent` knows the tools.
- **How it stands**: `asks`, `running`, `done` or `failed` with the time,
  `stopped`, `may have run`, or how it goes [in the
  background](#in-the-background). No row says `running` once its turn is
  over, but for the calls of a helper agent in the background.
- **An answered question** leaves the text, and the row says `allowed`,
  `refused` with the reason typed, or `not answered`. The agent writes the
  purpose, so before a yes the question shows the whole command. One with
  a comment on it stays. A cursor in it goes to the row.
- **Details**: `ret` on the row shows under it all the call was given, the
  whole command first, and what it gave back; `ret` again hides them, not
  while a comment is on them. They are part of the text: searched, copied
  and commented on like the rest. Output comes when the call ended, the
  messages have none before. Rows of conversations taken up again have
  the same, but for times.
- **Shown unasked** under the row (change
  [376](../plans/changes/376-changes-under-agent-rows.md)), each line cut to
  400 chars: the first 3 lines of a command once it runs, unless the row
  shows all of it; the [changes](#changes-to-files); the last 5 lines of a
  command's output, 10 when it failed. Calls of helper agents, refused ones
  and other tools keep to their row; one in the background shows no output.
- **Limits**: an output keeps its first 100 and last 400 lines and at most
  256 KiB; a conversation 16 MiB of outputs, arguments and changes, commands
  not counted. The oldest are given up first, but for those shown, and the
  row says `output no longer kept`, its details `Changes: no longer kept`.
  The command itself and what is shown unasked are always kept.
- **Control characters**: color codes are taken out, tabs stay, all others
  are named as in a question.
- **The end of a turn** is a line with its time and calls, those of helper
  agents not counted: `Done in 1:23 · 4 calls`.

### Changes to files

`agent/changes.rs`, change
[376](../plans/changes/376-changes-under-agent-rows.md). What `Edit`,
`Write` and commands changed, as Claude Code [reports](#reading) it with
the result. Glyph compares nothing itself.

- **In the row**: `+3 -2` of an edit in place of the lines it was asked to
  change; of a command ` · 2 files +3 -2`, or only `7 files` when not all
  were reported.
- **Under it**: 24 lines over all files of a call, 10 of a file the agent
  wrote anew, then how many more there are. Files without room stand there
  by name, at most 5. The details show all. A number is that of the line
  after the change, of a line that is gone the one before it.
- **What a command changed** is all that changed while it ran, also by the
  user or another agent: Claude Code compares the project before and after.
- **No changes** are shown for a command that failed or goes on in the
  background: Claude Code 2.1.358 reports none.
- **Lines held back** by Claude Code (`Changes::shown`) leave the names of
  the files.
- **Colors** are [looks](#looks-of-blocks) of the lines. Signs are never
  read out of the text: an output that looks like a diff has no colors.
- **Colors of code** (`agent/code.rs`, change
  [385](../plans/changes/385-conversation-in-blocks.md)): those of the
  language the file's name has, as for opened files. Each piece of a file is
  read on its own, its lines before and after the change apart, without
  numbers and signs, as far as it is shown and up to 64 KiB for a call. Past
  that, or without a known language, the lines have one color. A piece that
  starts inside a string or a comment may have a few wrong ones. Commands
  have none: there is no shell grammar. On red and green a color under
  3.5 : 1, as that of comments, moves towards the text color until it has
  that much (`Theme::code_on_change` in `glyph-ui`).

### Looks of blocks

`agent/look.rs`, changes
[382](../plans/changes/382-blocks-told-apart.md) and
[385](../plans/changes/385-conversation-in-blocks.md). Each kind of block has
its own look, in [colors](config.md#colors) that can be set, and most lie in
a box as the code blocks of source files do:

| Block | Look |
|---|---|
| Prompt | a box in its tint and a bar 3 px left of it |
| Answer | none of its own: rendered on the plain background, its code fences, quotes and tables in boxes |
| Call | a box around its row and all under it; calls of one line that follow each other share one. A red bar along the box of one that failed, or only beside its row in a shared box |
| Row of a call | a dot in the color of its state in place of the `-`, a cell right of the edge of the box, further rows under the words after it; what it does in the text color, the rest muted; `running`, `done`, `failed` with its reason and `asks` each in its color |
| Command | a darker box inside that of the call, its `$` muted |
| Output | a box inside that of the call, muted |
| Changes | a box for each file, red and green with the colors of its language, the file's name bold |
| Question | its first line bold; in a box, while it waits with a yellow bar and a tint. The one whether to trust the folder too |
| Note of Glyph | muted, a failure red |
| End of a turn | muted, a thin line above it |

- **Where they come from**: what Glyph knows when it writes the block,
  never its text, so nothing an agent or an output writes takes the look of
  another block. Each item has a `Block` beside its key, which also says
  who speaks. The text of a call comes with looks of lines and tones of
  parts of them (`Marked`), which the transcript keeps by the line in its
  item (`Transcript::mark`), so they move and go with it. Whether a question
  waits is asked of the open ones.
- **Boxes** (`AgentBox`) come the same way: `Transcript::shape_in` gives
  those over some lines and the lines of prose, in which alone the Markdown
  grammar adds its own. One of its blocks that runs out of an answer is cut
  there, and an answer that begins inside one of them has none, so an open
  fence in an output changes nothing. They are
  [code blocks](editing-model.md#editor-state) then: gaps, the rule beside
  the cursor's and `[ i` / `] i` work as in source files, and no row or char
  is added. With `code-blocks` off the tints go across the view and only the
  output of a failed call has the bar.
- **Drawing** ([ui.md](ui.md)): the pane asks for the lines in view on each
  frame (`Editor::agent_looks`). The colors of the Markdown grammar are
  drawn on prompts and answers only. The dot is a stand-in as those of
  rendered Markdown: the text keeps its `-`, in search and copy too.
- **No meaning by color alone**: each state keeps its word. What a yes
  allows is never muted: comments and markup in the code of a question have
  the text color.

## Plans

`agent/plan.rs`, change [354](../plans/changes/354-agent-plans.md). In the
mode `plan` the agent changes nothing and offers a plan (`Event::Plan`).

- **The document**: read-only, Markdown, one for each conversation, shown
  in its place, rendered but with link targets after their text, as a yes
  accepts them. It holds the plan, and below it any other argument a yes
  would allow. `ret` in the conversation or the prompt opens it, as does
  `agent_plan`. When one arrives it opens as a question does, but the
  keys stay in the prompt when they were there.
- **Accepting in another mode** (`A`, `agent_plan_accept_in`): a list
  (`PickerKind::AgentPlanMode`) of the modes that act unasked, but for
  refused ones. `ret` accepts, `esc` goes back to the plan. Glyph tells
  `manual`, then the mode, then the yes, so a refusal leaves `manual`. The
  guards are those of `a`; the list closes when its plan is replaced or
  taken back.
- **Accepting** (`a`, `agent_plan_accept`): Glyph first sets the mode
  `manual`, then says yes, so that no other mode can hold in between. The
  agent starts the work, and asks before edits and commands. The
  conversation says so, since an agent may also ask to leave the mode
  `plan` for work that was no plan. The command shows a plan that is not
  in view instead of accepting it. With comments on the plan not sent, the
  first yes only says so. As for other questions, `a`, `A` and `s` do
  nothing in the first 0.3 s.
- **Asking for changes**: while a plan waits, comments (`s`,
  `agent_send`) and a prompt go as the no to it. The message of the
  comments has a head of its own: not to start, and to offer the changed
  plan. Files opened in a review are not marked as reviewed by it.
- **Versions**: another plan replaces the text, and comments follow their
  lines as in a file. `d` (`agent_plan_changes`) shows what changed
  since the version before with the inline changes
  (`ChangesBase::Review`). Versions count from 1 again after an accepted
  plan.
- **Leaving it**: a plan without an answer waits. Closing its document
  keeps it and its comments, and it can be opened again; closing the
  conversation closes both. Glyph keeps no plan on the disk; Claude Code
  writes each to its own folder, which Glyph neither reads nor cleans.

## Choices

`agent/choice.rs`. A choice (`Event::Choice`) has one or more questions.
They are asked one after another in a list (`PickerKind::AgentChoice`):
the options in the agent's order with their descriptions, then `something
else…` for an answer of your own, which can stand beside marked options.
Text that fits no option is offered as such an answer. The preview and the
conversation show the question whole. The answers are sent after the last
question; `esc` leaves the choice for later, and it starts over then.

The list is ranked at once and not on a worker: `ret` must never answer
with a row of an older query. No key but `esc` and `C-c` counts in its
first 0.3 s.

## Several conversations

`agent/list.rs`, change
[355](../plans/changes/355-several-conversations.md). `Agents::open` is
the **current** conversation: the one last looked at or written to.
Commands and files added go to it. The others are parked, each with its
review. What concerns one of them runs in `in_conversation`, which makes it
the current one meanwhile.

- **States**: `ready`, the [step](#what-it-does) while it works, `waits
  for you` (a question, or whether to trust the folder), `failed`. The status line of the focused view
  names the one that waits while another document is looked at, cut to the
  room there is; language, encoding and line ending make room for it.
- **`agent_list`** (`PickerKind::Agents`) lists the state, first
  prompt, files Claude reported to have changed and age: open ones first,
  those that wait on top, then earlier ones of this project: `closed`,
  `from a terminal`, `cannot be resumed`. An open list keeps up with them.
- **`agent_next_waiting`** goes to the next that waits and opens its
  question. When none of this editor waits, all other editors are asked once,
  for at most 500 ms, and the one that has waited longest is gone to as with
  `ret` on the [page](#of-all-running-editors). One that did not answer is
  told when nothing else waits.
- **Showing** one takes the place of the conversation shown in the window.
- **Two that write** in the same folder: the second is told so in its
  text, with the other's name, once a turn. Commands that ask count, those
  that run without asking do not: Glyph cannot know what they write.
  Nothing is locked.

### Resuming

An earlier conversation chosen in the list opens after the question about
the folder, with what was said. Its process starts with the next prompt,
as `claude … --resume <id>`.

- **What Glyph keeps** ([files.md](files.md)): id, folder, the config
  folder of its [account](#accounts), first prompt cut to 200 chars, time
  and the state of the review, never the text. So a review goes on where it
  was.
- **The text** is read from the file Claude Code keeps, `<config
  folder>/projects/<folder, chars other than letters and digits as
  ->/<id>.jsonl`, `<config folder>` being that of its [account](#accounts),
  else `CLAUDE_CONFIG_DIR` or `~/.claude`. It is not documented, so
  `History` in `glyph-agent` passes over what it does not know; Glyph never
  writes it. The last 2 000 items are shown. Without the file the
  conversation takes no prompt, its review still works; with one that
  cannot be understood it goes on and says that the earlier text cannot be
  shown. It is rendered and [looks](#looks-of-blocks) as it did live.
- **From a terminal**: the newest 200 begun at the project's root in the
  interactive `claude` are listed too, those begun by `claude -p` outside
  Glyph are not.
- **Of several accounts**: the list has the conversations of all, and each
  goes on with its own. One Glyph kept without an account is looked for in
  every account and in the folder of Glyph's environment; there, and for
  those from a terminal, the file written last decides. Those kept with an
  account no longer named stay, those from a terminal there go.
- **A step without a known end**, cut off by a crash or by the end of the
  process, is marked `may have run`. Glyph compares the project with the
  last state saved and names what changed since, whoever did it. It
  repeats nothing.
- **Open in another Glyph**: refused. Open in a terminal at the same time:
  not noticed, both write to one file and neither knows what the other was
  told meanwhile.

### Of all running editors

`agent/report.rs`, `agent/board.rs`, and `agent/peers.rs` in `glyph`, change
[387](../plans/changes/387-agents-of-all-editors.md). `agent_dashboard`
(`space i L`) opens the page `Claude in all projects`, a read-only generated
document, or goes to it. It follows every running Glyph of the user while it
is in view.

- **What it says**: how many work and need the user; the limits of each
  account in use, as told last by any editor, with their time when older than
  15 min or when the last question got no answer; for each project its
  conversations with how they [stand](#the-status-box), first prompt, account
  (with several), model, mode and context, and below the question, or the step
  and the tasks in the background.
- **Order**: projects with a conversation that needs the user first, then by
  name; in each those that need the user, those that work, the last used. Two
  projects of one name are shown with their folders.
- **`ret`** goes to the conversation. One of another editor is shown there in
  a [linked window](editing-model.md#windows), which takes the focus with a
  token of this one: on Wayland an open window cannot be raised. On the name
  of another project it opens a window of that project. A conversation closed
  meanwhile is told, and no window opens.
- **What it asks opens** with that (change
  [389](../plans/changes/389-acting-from-the-agents-page.md)), to be answered
  there. It takes no key for 0.3 s, counted again from when the new window
  first has the focus. Without a token the window may open without the focus,
  so a message names its project.
- **`tab`** shows the whole question below the row, as in the conversation,
  a plan with its text; `tab` again hides it, and so does an answer. It is in
  the report while it waits, at most 64 KB and 256 KB for all of an editor, so
  that a report stays under the 1 MiB a reader takes; one that is cut says so.
- **`x`** stops what the agent does, as `agent_stop`, after a question with
  the conversation and its project. The turn under way at the `y` is named, by
  a count the report has: when it is over meanwhile, nothing is stopped, and
  that is said.
- **Nothing is answered from the page**: all the user starts can write to the
  socket, also a command of an agent, so an answer sent over it could be its
  own. The socket can show, stop and watch, never allow.
- **Answered in one window**, a question closes in all others.
- **The cursor** stays on its conversation when rows move, or goes to the
  nearest when it is gone.
- **What an editor tells** is an `AgentReport`, whole each time: never answers
  or what files hold. Times are points in time, so a timer needs no messages;
  the page wakes only for a time it shows. Nobody is asked for limits, and no
  report is made while nobody follows.
- **How it is told**: over the socket of each editor ([files.md](files.md),
  [concurrency.md](concurrency.md)). One without a socket is not seen.
- **Over ssh** the page and `agent_next_waiting` work too, as the only agent
  commands: it shows
  the editors of this computer.

### Open in no editor

`agent/elsewhere.rs`, and `agent/terminals.rs` and `agent/records.rs` in
`glyph`, `running.rs` in `glyph-agent`, change
[388](../plans/changes/388-agents-not-open.md). The page of all editors also
has:

- **Claude in a terminal**, below the conversations of its project, which gets
  a heading when no Glyph has it open: `works` or `rests` with the time since,
  the first prompt, and `in a terminal`, or `in the background` when a program
  started it (`claude -p`). `ret` only says so: two writing to one
  conversation would not know of each other.
- **Where that is from**: Claude Code writes `<config
  folder>/sessions/<pid>.json` for each process, seen with 2.1.358 and not
  documented. A file counts when its process runs in the pid namespace of
  Glyph with the start time in the file; files of ended processes stay there.
  A status not known is shown as `runs`; a file that cannot be read is passed
  over, and the first one is logged.
- **Those of an editor** are there too. They are told by what started them,
  the process id in the `AgentReport` of an editor, or by their conversation.
  The parent of the first process of the group counts, so that a script around
  `claude` changes nothing. A prompt is needed before the conversation has a
  name, and agents only asked for the limits never get one.
- **Accounts**: those named in `config.toml` and the one of Glyph's
  environment.
- **`Earlier`**: the 30 conversations used last of all projects that Glyph
  kept something of and that are open nowhere, with project, first prompt,
  files changed and age. They are read when the page opens and again once one
  that was open in an editor is not. Older ones are in `agent_list` of their
  project.
- **`ret` on a closed one** takes it up again: here when it is of this
  project, else in the Glyph of its project, over its socket, or in a new one
  started in its folder with [`--resume`](files.md#command-line). The
  conversation is looked for there as for `agent_list`, and whether to trust
  the folder is asked as always. It shows in the window opened for it, or is
  gone to when it was opened meanwhile. A folder that is gone is said.

## Reviewing what changed

`agent/review.rs`, change
[351](../plans/changes/351-changes-since-review.md). An agent changes
files by commands too, which it does not report. So Glyph saves the state
of the project ([git.md](git.md#saved-states)) before a prompt that starts
a turn and after each answer. The prompt, and what is sent after it, waits
for that, at most 10 s; the status line says so. When saving fails, the
prompt is sent all the same.

- **`agent_review`** lists the files that differ between the last
  review (the first prompt, before one) and now. `A-o` there goes on to
  the last answer, then the whole conversation. A row says who is known to
  have changed the file since: `you` (saved or moved in Glyph), `Claude`
  (an edit it reported), `you and Claude`, or `agent or another program`.
- **Opening** one shows its changes against the state the list starts
  from (`ChangesBase::Review`, [git.md](git.md#inline-changes)), a deleted
  file as it was. Staging and reverting hunks stay on the index and
  `HEAD`.
- **`agent_reviewed`** marks the opened files as reviewed, as they
  were when listed: a later edit comes back in the next review. Files not
  opened stay. So does one whose changes were shown only in part, because
  the last answer did not start from the last review.
- **A state that is missing** is named, never passed over: when the first
  one could not be saved, the review starts at the next and says so; when
  its objects are gone (`git gc` can remove some it borrows), files are
  compared with `HEAD`.
- **Each conversation has its own review.** Its states are kept when it is
  closed, for [resuming](#resuming). A file opened from a review is
  compared with the state of that one, the last review it was opened from.

Limits: a git repository is needed; ignored files are not seen (the
picker's title says so), nor files changed inside a submodule; untracked
files over 10 MB and unreadable ones are left out and named. Prompts sent
during a turn save no state: their answer starts where the turn before
ended. Filters of the project run as for `git add`.

## Comments

`agent/comments.rs`, change
[352](../plans/changes/352-comments-to-the-agent.md). Comments are
collected while reading and sent together. Each is a **change** or a
**question**; the kind is chosen and shown, never guessed from the text.

- **Writing**: `agent_comment` and `agent_ask` take the selected
  lines, `agent_comment_file` the file. They work on a file, on the
  conversation, on a plan, on the last text of a deleted file opened from a review,
  and in the base view of a [side-by-side diff](git.md#side-by-side-diff):
  a removed line there is commented on as removed, a line still there in
  the file's own view. Generated texts and files without a name are
  refused.
- **The box** (`agent/comment_box.rs`) opens under the lines; its keys are
  in [keymap.md](../keymap.md#comment-for-an-agent). When something else
  closes it (another prompt, a closed window), what was typed is kept.
- **Showing**: rows under the lines (`BlockSource::Comments`), those on
  the file or on lines that are gone above the first line. The Comments
  panel (`agent_comments`, bottom dock) lists them all by file. `agent_comment_next`, `_prev`,
  `_edit` and `_delete` work at the cursor and on the panel's row.
- **Sending**: `agent_send` sends every comment not sent as one
  message (`agent/message.rs`) and marks the files opened in a review as
  reviewed. During a turn they are queued, and `not sent` again if the
  agent ends before it came to them. Files with unsaved changes have to be
  saved first: the agent reads the disk. Comments sent stay until the next
  ones are sent in their conversation or it closes; each conversation
  counts its own numbers.
- **Keeping**: comments not sent survive a restart
  ([files.md](files.md)).

**Places** (`agent/place.rs`). A comment keeps its lines, the text it was
written on and the text there now. It is followed or lost, never put on a
guess:

| What happens | The comment |
|---|---|
| Lines added or removed elsewhere | Moves with its lines |
| Its line edited | Stays, `changed since`; the message quotes both texts |
| Its lines replaced by as many | Stays on the line with the same position among them, up to 20 lines |
| Its lines deleted | On the file, `line is gone`, the quote kept |
| The same text, as written on or as last there, comes with that change or a later one, once, within 200 lines (moved, undone) | Goes there |
| The file closed and opened, or changed meanwhile | On the same line if the text is the same, else on the only place near it with the text, else gone |
| The file renamed in Glyph, or as a review lists it | Goes along; an open document stays where it is |
| The file deleted | In the list only |

A text without a letter or digit, such as a lone brace, is looked for
nowhere: it is everywhere.

**The message** says what the numbers and kinds mean, then one entry per
comment: number, kind, path and lines, the quoted text (`> `), the
comment. All lines of an entry are set in, so that no text can pass for
another entry. A quote over 20 lines keeps its first and last five; one
that is in the file more than once is followed by the lines around it. The
head and the entries of lines and removed lines passed three runs of ten
comments (change
[339](../plans/changes/339-research-agents.md)); those of files, answers,
lines that are gone, changed and repeated texts were not in them. The head
for a plan passed one run with a change and a question.

## Files for the agent

`agent/files.rs`, change [353](../plans/changes/353-files-for-the-agent.md).
Files are added to the next prompt; adding sends nothing. A message names
what was added.

- **From where**: `agent_add` takes the current file, or its selected
  lines when more than the cursor's char is selected, to the current
  conversation; with several open the message names it. `A-i` takes the marked
  rows of files, tabs, project search and Git status (each file once, a
  folder row of Git status its files); `i` those of the explorer.
  `agent_new_with`, `A-I` and `I` add them to a new conversation, or
  one without a prompt yet, and go there. With none open, each of them
  starts one, after the question about the folder;
  a `no` there forgets the files. Over ssh these keys are neither there nor listed.
- **The prompt**: a line above it (`BlockSource::AgentFiles`) names the
  files; `up` on the first row opens a row for each, with what is sent and
  its size ([keymap.md](../keymap.md#conversation-with-an-agent)). Files
  alone are not sent. Once sent, they are gone from the list; undo brings
  back the text only.
- **`@`** at the start of a word picks a file (`PickerKind::AgentFile`),
  adds it and puts its name in place of the `@`. The name stands without
  the `@`: Claude Code reads `@path` by itself, and would take the older
  text on the disk of a file with unsaved changes.

| File | What is sent |
|---|---|
| Saved, any size | Its path; the agent reads it |
| Selected lines, up to 256 KB | Their text as it was when added, path and line numbers; whole lines, an entry for each range |
| With unsaved changes, up to 256 KB | Glyph offers to save it first; else its text when the prompt is sent, and that the file on the disk is older and not to be edited. Saved meanwhile: its path |
| With more unsaved or selected | Refused, with what to do instead |
| Image or other binary | Its path; the latter marked `binary` |
| Ignored by git | Its path, marked `ignored` |
| Folder | Its path |
| May hold secrets (`.env*`, `*.pem`, `*.key`, `id_*`, `credentials*`), also behind a link | Asked about each time, `no` first; the question says that the agent can read it by itself |
| Outside the project, also through a link | Asked about with its full path |
| Missing, neither file nor folder, or a name that is no UTF-8 | Left out, and named |

Paths are told from the project's root, one to a line. One with chars
other than letters, digits and a few signs stands in quotes as in JSON, so
that a line break in a name cannot start another entry. Texts are fenced
with more backticks than they hold.

What the disk holds is found off the UI thread (`AgentRequest::LookAt`,
`agent/look.rs` in `glyph`): kind, a NUL in the first 8 KB, the real path,
and `git check-ignore`. The wording of the message has not been tried with
the real `claude` yet.

## Talk at the lines

`agent/talk.rs`, change [369](../plans/changes/369-talk-at-the-lines.md).
A question about lines is asked and answered under them. A talk is a
conversation of its own, in the list like the others; what shows at the
lines is a second view of it.

- **Asking**: `agent_talk` with more than the cursor's char selected
  opens a box under the selection; else it opens the box of the talk on
  the cursor's line for a reply, or one for a new question about that
  line. `ret` sends. Before the first `ret` there is no conversation, and
  `esc` in an empty box leaves nothing. After it the selection is let go,
  so that the same command replies there. The keys of the box:
  [keymap.md](../keymap.md#talk-at-the-lines).
- **In the background**: the first question always starts a new
  conversation in the mode `auto` (`open_aside`), never one without a
  prompt yet. It is not shown, has no tab and does not become the current
  one, so files and comments keep going where they went. Opened in full it
  is one like any other (`Shown::AtLines`). The account is found as for
  each new conversation.
- **What is sent**: the text, then each selection as whole lines with path
  and numbers, in the form of [the files](#files-for-the-agent) and with
  the same questions about files that need care, at most 256 KB. For a
  part of the lines the exact text follows as `The selected part:`. A
  reply takes the lines along only when their text is another than the
  agent last read, or says that they are gone.
- **Before it is sent** (`Asking`) come the account, the trust, with what
  a yes allows in the rows, and the question about the file. A no to any
  of them, and a file that cannot be read, sends nothing and puts the text
  back into the box. A question waits until its window shows the lines and
  nothing but the empty box has the keys.
- **Rows** (`BlockSource::Talks`, `agent/talk/rows.rs`): the head with
  account, mode and state, the last question on one row, and the last text
  of the agent since then as Markdown, all at most half of the view. A
  row names how many more there are; `pageup` and `pagedown` in the box
  scroll. Calls have no rows, the head names the step. A failed turn says
  why. While the rows grow, the first shown line stays, unless the cursor
  or the open box would leave the view.
- **When the agent asks**, the head says `asks: …`; nothing in the box
  answers it, and no text is sent until it is answered. `A-o` goes there.
- **The whole conversation**: `A-o` in the box or `agent_talk_open`.
  It takes the place of a conversation shown in the window, else it opens
  beside the code when both get 60 columns, else below. What was typed
  goes to its prompt.
- **`agent_talk_fold`** shows one row, or all again. `A-d` in the box
  takes the talk off its lines, the conversation stays in the list and
  goes on; closing the conversation removes the talk.
- **Places** follow the table of the [comments](#comments); once all lines
  are gone the rows stand above the first line, marked `lines are gone`.
  They are not kept over a restart.
- **A `/`** at the start: a command of the agent is sent with the lines
  after it. Glyph's own `/clear` is refused with a hint, one the
  conversation does not know is sent by a second `ret`.

## Trust

`claude -p` runs the hooks of a project without asking, so Glyph asks
before the first start in each folder. Only a yes starts anything and is
written down ([files.md](files.md)); a folder inside a trusted one is
asked about again, and a link counts as the folder it leads to. The user's
and the project's settings are loaded as in a terminal.

## The process

`agent/task.rs` runs `claude` from `PATH` in the project's root, in a
process group of its own, one for each conversation. It starts with the
first prompt, or with a [`/`](#commands-after-a-slash) before it. After 30 minutes without a key or a message in the
conversation it ends, and the next prompt resumes it; not while it works,
asks, or has any task in the background, an `ambient` one included. Ending it,
by this, by closing the conversation, leaving the project or quitting:

1. With a turn under way: interrupt it, at most 2 s.
2. List the processes below it, close its stdin, wait at most 2 s.
3. List them again, kill its group and all that were listed.

Claude Code runs commands in groups of their own, so killing its group is
not enough. The list is made while the agent lives: a process whose parent
ended can no longer be traced to it. So a command that detached itself on
purpose goes on, as does one left by an agent that crashed. When Glyph
itself is killed, the agent finishes the command under way and then ends. Processes are
compared by id and start time before they are killed.

## The format

Claude Code is run as `claude -p --input-format stream-json
--output-format stream-json --verbose --permission-prompt-tool stdio
--include-partial-messages --permission-mode manual`: one JSON message a
line, both ways. `--include-partial-messages` adds texts in pieces.

The messages on stdin and the questions over stdout are not documented.
They were recorded with **Claude Code 2.1.358** and compared with the
types of `@anthropic-ai/claude-agent-sdk` 0.3.355; any release can change
them. So reading is lenient: only the fields Glyph uses are declared,
others are ignored.

The process of a conversation gets `CLAUDE_CODE_BASH_EDIT_DIFF=1`, unless
the environment sets the variable, so that results of commands report
changed files. It is not documented either; without the reports rows have
no changes.

## Reading

`Reader::feed` takes any split of the stream, `Reader::finish` a last line
without a break. `event.rs` names nothing after Claude's words, so that
another agent can give the same events.

- **Text** has a block number. A `Piece` goes after the pieces before it,
  a `Whole` takes the place of them all. Claude Code sends both, and the
  end of a turn repeats the last text, which is left out.
- **`parent`** is the tool call of the helper agent a text, call or result
  comes from.
- **`Plan` and `Choice`** come from the question alone. Their tool call
  gives no `ToolCall`: it can hold an older plan than the one asked about.
  Their `ToolResult` names a call no `ToolCall` came for.
- **`ToolResult::changes`** (`changes.rs`) come from `tool_use_result`
  (`toolUseResult` in a kept file): `bashEditDiff` of a command,
  `structuredPatch` of an edit, `content` of a new file. A report of
  another shape, marked `unavailable` or beside several results is passed
  over, never the result. Lines are dropped while reading unless `screened`
  is false, and when a plugin changed or hid something
  (`rewritten_by_plugin`, `screened_by_plugin`): Claude Code asks hosts to
  show names only then.
- **A command that printed nothing** gives an empty text, not the words
  Claude Code has for it.
- **A `Question`** about a command carries every argument, those without a
  name of their own in `more`, so that a view can show all that a yes
  allows. Its `reason` may hold control characters.
- **`Started`** comes at the start of every turn, not only of the session.
- **`End`** is `Stopped` after an interrupt, and `Failed` with `Login`,
  `Limit` or `Other`. The kind comes from the error on the message before
  it. Failed logins are recorded; a reached limit is read as the types say.
- **An error is given once.** Claude Code reports one as a made-up
  message (an `error` and the model `<synthetic>`, which is not
  documented) and repeats its text in the result. The made-up text is held
  back and dropped when the message of `Failed` has it; otherwise it comes
  as `Text` before `End`, or from `finish` when no end came. An `error` on
  an answer of a real model, such as one cut for its length, leaves the
  text in place.
- **`TakenBack`** names the blocks of text, the calls and the results that
  no longer count, each once. Claude Code names messages, in `supersedes`
  of the answer that replaces them and again in
  `system/model_refusal_fallback`, so the reader remembers what each
  message of a turn gave until the turn ends. Pieces without a whole text
  go with the message they were streamed for; they stay when no message
  of that answer is named. Unknown ids are passed over. Nothing is undone.
- **`Notice`** is what `model_refusal_fallback` and
  `model_refusal_no_fallback` say to the user.
- **`Unknown`** keeps the kind and raw text of anything else, `Malformed`
  the raw text of what cannot be read. When the agent waits for an answer,
  both carry the id for `refuse`.
- **`Step`** comes from the start of a block, `status` and
  `thinking_tokens`, for the main agent only. `Runs` tells that a call
  is still under way (`tool_progress`). Those are not documented and not
  all are in a recording, so one that cannot be read is passed over.
  The text of the thinking is empty in every recording.
- **`Background`, `TaskEnded` and `Tasks`** come from `task_started`,
  `task_updated`, `task_notification` and `background_tasks_changed`. Only
  tasks in the background are told of. `Tasks` is every one alive, empty in
  a new process, which sends none at its start; its order against
  `Background` is not promised. A paused task is told as an end that may
  not last. A list that cannot be read is passed over.
- **`TaskStep`** says what a helper agent does now, in the background or not,
  from `task_progress`, which is not documented. One without a text is passed
  over.
- **`Usage`, `Context` and `Login`** answer `usage`, `context` and `login`.
  The ids of those requests start with a fixed word each
  (`glyph-usage-`, …), by which `usage.rs` knows the answers; the events
  have the id without it. Each part is read alone, since Claude Code marks
  `get_usage` as experimental.
- **`Commands`** answers `commands`, and comes by itself with
  `system/commands_changed`; it takes the place of the list before. Each
  command is read alone and needs its name only. It is empty when Claude
  Code did not say.
- **`Reset`** is `conversation_reset`: a new session begins, of which the
  next `Started` tells the id.
- **`Window::state`** says of which window a `Limits` warns.
- **A line over 64 MiB** is skipped with `TooLong`. If it was a question,
  `TooLong` carries the id for `refuse`, read from the first 4 KiB of the
  line: `type` and `request_id` of the outermost object, in any order, up
  to the first value that is cut. Without both there, or with one of them
  twice, there is no id: a guessed one could answer another question.
- **Half a surrogate pair**, left where long output was cut, becomes
  U+FFFD; `serde_json` would refuse the whole message.

## Writing

`prompt`, `set_mode` (answered by `Answered`, then `Mode`, in the order
told), `allow`, `allow_from_now_on` (with rules offered, for the process or
where they can be kept), `deny` (the agent reads the message and goes on),
`choose` (the choice's input goes back with the answers, several labels
joined by a comma), `refuse`, `interrupt` (answered by `Answered`, then
the turn ends), `stop_turn` (the same, but helper agents in the background
go on: `spare_background_tasks`, which the types leave out; a version
without it does as for `interrupt`), `stop_task` (a task in the background;
its end comes before `Answered`, which has no error either when the task
has ended or never was), `usage` (with or without what used the limits), `context`
and `login` (`initialize`, for the account's kind only), and `commands` (`initialize`
too, for the commands). Each returns one
line with its break. `allowed_tools` gives the argument with the rules for a
new process.

## Recordings

`crates/glyph-agent/tests/fixtures/<session>.out.jsonl` is what Claude
Code printed, `.in.jsonl` what it was sent: text, an edit with and without
pieces, commands run, refused, failing and interrupted, a rule taken for
the conversation (`rule`) and one kept in the project (`rule-kept`), a plan
refused once, a choice, the mode set twice, a turn without a login and one with a
wrong API key, and the answers about usage, context and login (`usage`,
`context`, `usage-none`), put together from several sessions, commands
after a slash (`commands`, without a login), and tasks in the background:
two commands and a helper agent (`background`), and a helper agent whose
question waits through another turn (`background-asks`). Two more stop
things: a command, a helper agent, a task that has ended and one that never
was (`stop-task`), and a turn while tasks run in the background
(`interrupt-spare`). Commands that change, create and delete files
(`shell-changes`), and one that fails after a change
(`shell-changes-failed`), were recorded with the variable that asks for
[reports](#the-format).
Content is invented; ids and paths are replaced, usage and long lists cut.
Recording again uses the maintainer's plan and needs their approval,
except for the two failed logins and `commands`: they need no account, only an empty
`HOME` and `CLAUDE_CONFIG_DIR` and, for the second, an invented
`ANTHROPIC_API_KEY`.

`kept-crash.jsonl` and `kept-terminal.jsonl` are files Claude Code kept of
a conversation: one killed during a command and resumed, one begun in the
interactive terminal.

No recording of a refused answer exists: `TakenBack` and `Notice`
are read as the types say and tested on made-up messages. When one turns
up, it goes first.

No recording of a reached limit exists, since provoking one would use up
the plan. When one happens, keep what Claude Code printed, replace ids and
paths as above, save it as `limit.out.jsonl` with its `.in.jsonl`, and add
a test that it ends in `Failed` with `Limit`.
