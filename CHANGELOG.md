# Changelog

All notable changes to this project are documented here. Format:
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions:
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.14.14] - 2027-01-02 (untagged)

### Fixed

- The colored dot of a call in a conversation with an agent keeps a cell of gap
  to the left edge of its box, and the further rows of a long call start under
  its words.

## [0.14.13] - 2027-01-02 (untagged)

### Fixed

- Text stays inside its box, in conversations with an agent and in the code
  blocks of source files: lines wrap before the right edge of the box, and their
  further rows start at the indent of the line. Tables in answers are fitted to
  their box.
- Without `soft-wrap` a long line is cut at the right edge of its box, and
  scrolling sideways shows the rest.
- The bars beside prompts, questions and failed calls and the dashed rule of the
  cursor's block keep a gap to the block, and the rule shows on a bar too.

## [0.14.12] - 2027-01-02 (untagged)

### Added

- A box over a conversation with Claude, under the one with the status, lists
  the commands and helper agents it runs in the background: what each is, how
  long it runs, what a helper agent does now, and until the next prompt which
  were done, failed or stopped. A click on one goes to its row.
  `toggle_agent_tasks_box` (`space t t`) hides or shows it, and
  `agent-tasks-box = false` in `config.toml` turns it off.

## [0.14.11] - 2027-01-02 (untagged)

### Fixed

- The test of the picker's preview that failed on `CI`, and the one on scrolling
  that preview, compare its text, not how a rope is printed.

## [0.14.10] - 2027-01-02 (untagged)

### Fixed

- The test on moving a file while it is saved no longer depends on which of the
  two workers ends first, and a test's wait that fails says how the picker and
  its preview stand.

## [0.14.9] - 2027-01-02 (untagged)

### Fixed

- `make pkg` no longer stops with "the installed glyph did not start" though it
  did: its check takes the usage line with any options.

## [0.14.8] - 2027-01-02 (untagged)

### Added

- On the page `space i L` `tab` shows the whole question of a conversation that
  waits, and `x` stops what its agent does, in any running editor, after a `y`.
  Editors started before this version cannot be told to stop.
- `ret` there also opens the question of the conversation it goes to, which
  takes no key for the first 0.3 s.
- `space i w` goes on to conversations that wait in other running editors when
  none of this one does, also over ssh.

### Fixed

- A question of Claude answered in one window closes in the others too.

## [0.14.7] - 2027-01-01 (untagged)

### Added

- The page `space i L` also shows Claude running in terminals, in its project
  with whether it works or rests and since when, and under `Earlier` the 30
  conversations of all projects closed last. `ret` takes a closed one up again:
  in this editor, in the one that has its project open, or in a new one.
- `glyph --resume ID` starts with a conversation with Claude of the project
  taken up again.

## [0.14.6] - 2027-01-01 (untagged)

### Added

- `space i L` (`agent_dashboard`) shows the conversations with Claude of all
  running editors on one page, which keeps up with them: how each stands, its
  question or step, account, model, mode and context, and how much of the
  limits of each account is used. `ret` goes to the conversation, in a window
  its editor opens when it is another one. Editors started before this version
  are not shown, and a start of this version in a project they have open runs
  alone.

## [0.14.5] - 2027-01-01 (untagged)

### Added

- A small box in the top right corner of a conversation with Claude says
  whether it works, waits for you or ended and how, its account, model and
  mode, and shows in bars how much of the limits and of the context is used,
  with the time until each limit resets. A click on it opens the usage page.
  `space t s` (`toggle_agent_status`) hides it, `agent-status = false` in
  `config.toml` for good.
- The status line of the prompt to Claude ends with the price and the tokens
  of the conversation so far.
- Color key `agent-status-background`.

### Changed

- While the whole box is shown, the status line of the prompt leaves out what
  the box says.
- Limits are asked for after each turn and when a conversation is shown, not
  only for the usage page. Asking uses nothing of the plan.

## [0.14.4] - 2027-01-01 (untagged)

### Added

- A conversation with Claude is shown in boxes, as source code is: one for
  each prompt, call and question, with the command, each changed file and the
  output in boxes inside, and gaps between them. `[ i` and `] i` go to their
  edges. With `code-blocks` off there are no boxes.
- The code of changes and of questions about them has the colors of its
  language.
- The row of a call begins with a dot in the color of its state, and a red bar
  goes along all of a call that failed.
- Color key `agent-call-background`.

### Changed

- The default colors `agent-prompt-background`, `agent-question-background`
  and `agent-command-background`; commands lie on a darker ground.

## [0.14.3] - 2027-01-01 (untagged)

### Added

- While Claude works, a row at the end of the conversation says what it does
  and for how long, with a dot that changes each second.

## [0.14.2] - 2027-01-01 (untagged)

### Added

- In a conversation with Claude each kind of block has its own look: your
  prompts, the calls and how they went, commands, outputs, changes, questions
  that wait, notes and the ends of turns.
- Color keys for them: `agent-prompt`, `agent-prompt-background`,
  `agent-question-background`, `agent-command-background`, `agent-done` and
  `agent-muted`.

### Fixed

- Earlier prompts and answers of a conversation taken up again show rendered,
  as live ones do.
- Commands and outputs in a conversation no longer take the colors of Markdown
  headings, lists and emphasis.

## [0.14.1] - 2027-01-01 (untagged)

### Added

- The coverage report names the 20 files with the most lines no test runs.

### Changed

- The part of Glyph between its windows and the editor is tested without a
  display: windows, keys, the pointer, files, sessions, Git, searches and
  remote projects. Nothing changes in use.

## [0.14.0] - 2027-01-01 (untagged)

### Added

- `S-tab` goes to Claude's next mode from normal mode of the prompt too.

### Changed

- **Breaking:** Conversations with Claude Code, those taken up again and talks
  at the lines begin in the mode `auto`: Claude Code edits files and runs
  commands, and decides itself what to ask. `S-tab` in the prompt goes to
  another mode, such as `manual`, which asks before edits and commands. The
  question whether to trust a folder says so; folders you trusted earlier are
  not asked about again.
- **Breaking:** The prompt to Claude opens in normal mode each time it is
  shown; `i` writes. `space i /` still goes there in insert mode.
- **Breaking:** `/clear`, `/new`, `/reset` and `agent_clear` close the
  conversation before the fresh one and end its process. `agent_list` takes it
  up again. Glyph asks first when Claude still works or waits there, runs
  something in the background, or has not kept the conversation yet. The mode
  goes along to the fresh one.
- **Breaking:** A file opened from a conversation with Claude, its prompt, a
  plan or the usage page takes their place when the window has no other view,
  instead of splitting it. The tab of the conversation brings it back with the
  text typed. `C-v` and `C-s` in a picker still split.
- A conversation with Claude scrolls along with new text until you scroll up,
  move the cursor up or select text; a click in its text no longer stops it.
- Leaving a panel or list without a choice brings back the conversation with
  Claude a preview took the place of.

## [0.13.133] - 2027-01-01 (untagged)

### Added

- Conversations with Claude Code show under each call the files it changed,
  commands included, as a diff with line numbers and colors. `ret` on the row
  shows all of a long one.
- Conversations taken up again have the details of their calls too.

### Changed

- Under the row of a command stand the command as it ran and the last lines
  of its output, without pressing `ret`.

## [0.13.132] - 2027-01-01 (untagged)

### Changed

- A conversation with Claude Code and its prompt are one item in the window.
  `C-w q`, `:q` and `C-w o` close both or keep both, `C-w H/J/K/L` moves them
  together, `C-w =` keeps the height of the prompt, `C-w n` opens both in the
  new window. `C-w v` and `C-w s` in either open a view of the conversation
  beside or below both, which closes alone.
- Closing the buffer of a conversation (`:bc`, a middle click on its tab, the
  buffer picker) also closes its place when the window shows something else.
  Alone in the window it gives way to the file used last, or the dashboard.
- `:bc` on a plan or the usage page above the prompt brings the conversation
  back.

### Fixed

- A conversation goes along with what Claude Code writes whenever its end is in
  sight, also after a click in its text or after scrolling up and back down.
  With the keys in it, its cursor decides as before; a selection stays.
- A question that waits for an answer no longer scrolls out of sight when more
  text comes after it.
- A file beside a conversation is no longer shown twice after the conversation
  is closed.

## [0.13.131] - 2026-12-31 (untagged)

### Fixed

- The Markdown benches read a fixed copy of the changelog instead of the live
  one, so that results of two commits compare.

## [0.13.130] - 2026-12-31 (untagged)

### Added

- The start dashboard has a row for Claude Code: `a` starts a conversation.
  It is not there over ssh.

### Changed

- `space i i` and `space i I` on an empty document without a file, as under
  the dashboard, open the conversation instead of asking for a file.
- The tab of a conversation, `g n` / `g p` and the buffer picker go to where
  the conversation is shown. One in no view comes with its prompt.

### Fixed

- A file opened from the prompt to Claude Code, a conversation, a plan or the
  usage page no longer takes its place. It opens in the view used last for
  files, or in a new one on the left, in normal mode. Without room for one it
  takes the conversation's place, whose tab brings it back with its prompt.
- Closing a file no longer shows a conversation a second time in its view: the
  view shows another file, or closes when none is left.

## [0.13.129] - 2026-12-31 (untagged)

### Added

- Markdown can be shown formatted instead of with its marks: headings,
  bold, italic and code without delimiters, links as their text, lists
  with bullets and task boxes, quotes, tables in columns. `space t m`
  (`toggle_markdown_view`) switches the focused view; from the prompt to
  Claude Code, the conversation above. Only what is drawn changes: a line
  you edit shows as written, and copying gives the source.

### Changed

- Conversations with Claude Code and its plans open formatted. Questions,
  commands and outputs still show char by char, and a plan shows its link
  targets. Files open as they are written.

## [0.13.128] - 2026-12-31 (untagged)

### Added

- Default keys for the conversations with Claude Code, under `space i`:
  `space i n` starts one, `space i l` lists them, `space i r` reviews what
  changed, `space i c` comments on the selected lines, `space i t` asks
  about them in place. `] m` / `[ m` go to the next / previous comment.
  All of them are in `docs/keymap.md`.

### Changed

- Working with Claude Code is no longer experimental: it is always there
  and `agents` under `[experimental]` in `config.toml` does nothing (`true`
  is a warning, `false` is removed). Nothing starts Claude Code until you
  ask for a conversation and trust the folder.
- Its commands are named `agent_…` instead of `exp_agents_…`; a
  `keymap.toml` binding to an old name is a warning and is ignored.
- The Comments panel is always in the bottom dock, and the explorer
  (`i` / `I`) and the pickers (`A-i` / `A-I`) always offer to add files to
  a conversation, except over ssh.

## [0.13.127] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, stop what Claude does. `C-c` in the prompt or
  the conversation stops the turn under way, and the prompt's hints say so.
  `exp_agents_tasks` lists the commands and helper agents that run in the
  background: `ret` goes to the row of one, `A-d` stops it after a question.

### Changed

- **Experimental:** `agents`, helper agents in the background go on when
  the turn is stopped, also with `exp_agents_stop`; before, they ended with
  it.

## [0.13.126] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, what runs in the background. The prompt's
  status line and the list of conversations say how many commands and
  helper agents Claude Code runs there, also after the turn: `ready · 2 in
  background`. Their rows say how they ended.

### Fixed

- **Experimental:** `agents`, a command moved to the background or a helper
  agent there is no longer ended after 30 minutes without use, and the
  process ends again once nothing runs. A helper agent in the background no
  longer makes a finished turn look unfinished, and its question stays open
  when a turn ends; before, the helper waited for ever.

## [0.13.125] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, ask about lines where they are.
  `exp_agents_talk` opens a box under the selection or the cursor's line;
  the question goes with the lines to a conversation of its own, and the
  answer shows under them. The same command replies there. `A-o`, or
  `exp_agents_talk_open`, opens the whole conversation beside the code,
  `exp_agents_talk_fold` folds the answer to one row, and `A-d` takes it
  off the lines. The current conversation is left alone.

## [0.13.124] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, commands after a `/` at the start of the
  prompt. `/clear` (or `/new`, `/reset`) goes to a fresh conversation, the
  one before stays in the list and takes up again; files not sent and the
  mode `plan` go along. The commands of Claude Code, the project and
  plugins complete as you type. An unknown one is sent only by a second
  `ret`, and for one that does not work here a line names Glyph's own way.
  `exp_agents_clear` and `exp_agents_commands` do the first two from a key
  you bind.

## [0.13.123] - 2026-12-31 (untagged)

### Fixed

- **Experimental:** `agents`, an answer the model refused half-way and
  another model began again no longer shows twice. Text taken back goes;
  calls that ran or may have run stay, marked `taken back`, since what
  they changed is not undone. What Claude Code says about a refusal shows
  as a line. Made after its types, not yet seen with the real `claude`.

## [0.13.122] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, allow a command from now on. When Claude
  offers a rule with a question, `a` shows it whole, such as `Bash(mkdir
  blue *)`; then `y` takes it until the conversation is closed, and `p`
  keeps it in the project's settings of Claude Code. Claude Code decides
  what a rule covers: when it asks although one holds, the question says
  so.

## [0.13.121] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, see usage and limits. The status line of the
  prompt shows how much of Claude's five-hour and weekly limits is used and
  how full the conversation's context is (`5h 42% · week 18% · context
  31%`), and a message says once when a limit is near.
  `exp_agents_usage` opens a page with the limits of each account and when
  they reset, the time, tokens and estimated price of the conversation,
  and what used the limits in the last day and week. `r` there asks
  again. Asking uses nothing of the plan.

## [0.13.120] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, several Claude accounts. Name their config
  folders under `[agent-accounts]` in `config.toml` (`work =
  "~/.claude-2"`) and pick one with `exp_agents_account`: conversations of
  different accounts can be open together. A new conversation takes the
  account last chosen in the project and asks when there is none. The
  status line of the prompt and the list name the account; the list has the
  earlier conversations of all, and each goes on with its own. Without the
  table nothing changes.

### Changed

- **Experimental:** `agents`: a conversation kept with an account is not
  listed by older versions of Glyph.

## [0.13.119] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, let Claude work without asking. `S-tab` in
  the prompt, or `exp_agents_mode`, now goes through `manual`, `edits
  unasked`, `auto` and `plan`. In `edits unasked` Claude edits files and
  may run some commands without asking, in `auto` it decides itself what to
  ask. Either is told to it after a second without another `S-tab`, or with
  the next prompt; the status line shows `…` until it holds, and the
  conversation says when it begins and ends. `A` on a plan, or
  `exp_agents_plan_accept_in`, accepts it in one of the two. Every
  conversation starts in `manual`.

### Changed

- **Experimental:** `agents`: a mode Claude Code refuses is left out by
  `S-tab` until the agent starts again.

## [0.13.118] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, see what Claude does. The status line of the
  prompt says the step and its time (`thinking 0:08 · 297 tokens`, `Run
  the tests again 0:17`), as does the list of conversations. `ret` on the
  row of a call shows the whole command and what it gave back, `ret` again
  hides it; a failed command shows its last 10 lines unasked. Calls of a
  helper agent are counted on its row, and a turn ends with its time and
  calls.

### Changed

- **Experimental:** `agents`: the row of a command says what it is for
  instead of its code, those of other tools are in words instead of JSON.
  Each row says how the call stands: running, done or failed with the time
  it took, stopped, started in the background. An answered question
  becomes part of the row of its call (`allowed`, `refused`).

## [0.13.117] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, plans and choices. `S-tab` in the prompt, or
  `exp_agents_mode`, switches Claude between `manual` and `plan`, where it
  changes nothing and offers a plan first. The plan opens as a document:
  comment on its lines, `s` sends the comments and asks for another
  version, `d` shows what changed since the version before, `a` accepts
  it. After that Claude still asks before edits and commands.
  `exp_agents_plan` shows the last plan again. A choice Claude asks for is
  a list of its options with an answer of your own; several where it
  allows them.

### Fixed

- **Experimental:** `agents`: key hints in the status line no longer run
  into the text on their left in a narrow pane.

## [0.13.116] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, several conversations. `exp_agents_new`
  opens another one, `exp_agents_list` lists them with state, first
  prompt, changed files and age, and `exp_agents_next_waiting` goes to the
  next that waits for you; the status line names it. Earlier
  conversations of the project, those from the terminal too, are listed
  and go on with your next prompt, their review where it was. A command
  cut off by a crash shows as `may have run`, with what changed since.
  When a second conversation changes files in the same folder, it says
  so.

### Changed

- **Experimental:** `agents`: Claude starts with the first prompt and ends
  after 30 minutes without use; the next prompt goes on. Closing a
  conversation keeps its review for 30 days. `exp_agents_new_with`, `A-I`
  and `I` add files to a new conversation instead of the open one.

## [0.13.115] - 2026-12-31 (untagged)

### Added

- **Experimental:** `agents`, files for Claude. `exp_agents_add` adds the
  current file, or its selected lines, to the conversation, and
  `exp_agents_new_with` goes there too; `A-i` / `A-I` do so for the marked
  rows of files, tabs, project search and Git status, `i` / `I` in the
  explorer. With no conversation yet, both start one. Nothing is sent
  until you send a prompt: a line above it names the files, `up` shows
  what is sent of each, `A-d` removes one. `@` in the prompt picks a file.
  A file with unsaved changes is saved first or sent as its text; one that
  may hold secrets or is outside the project is asked about.

## [0.13.114] - 2026-12-30 (untagged)

### Added

- **Experimental:** `agents`, comments for Claude. `exp_agents_comment`
  writes one on the selected lines, `exp_agents_ask` a question,
  `exp_agents_comment_file` one on the file; also on lines of an answer
  and on removed lines in the side-by-side diff. They show under their
  lines and in the Comments panel (`exp_agents_comments`), follow the text
  through changes, and say so when their line is gone.
  `exp_agents_comment_next`, `_prev`, `_edit` and `_delete` go through
  them. `exp_agents_send` sends them all at once and marks the changes you
  opened as reviewed. Those not sent are kept over a restart.

## [0.13.113] - 2026-12-30 (untagged)

### Added

- **Experimental:** `agents`, a review of everything that changed since
  your last one, also by commands Claude ran or by other programs.
  `exp_agents_review` lists the changed files, each opened with its
  changes, and says who is known to have changed it; `A-o` there shows the
  last answer or the whole conversation instead. `exp_agents_reviewed`
  marks what you opened as reviewed. For this Glyph saves the state of the
  project before each prompt and after each answer, in a folder of its
  own; it needs a git repository, and ignored files are not seen.

## [0.13.112] - 2026-12-30 (untagged)

### Added

- **Experimental:** `agents`, a conversation with the Claude Code
  installed on this machine. `exp_agents_new` opens it in the project,
  with the prompt below: `ret` sends, `A-ret` breaks the line. Glyph asks
  before the first start in a folder. Every command and change Claude asks
  about is shown whole and runs only after `y`; `n` takes a reason.
  `exp_agents_stop` stops the turn, closing the conversation ends Claude
  and the commands it runs. Not available over ssh.

## [0.13.111] - 2026-12-30 (untagged)

### Fixed

- `glyph-agent`: a question over 64 MiB, which is skipped, keeps its id,
  so that it can be refused instead of leaving the agent waiting.

## [0.13.110] - 2026-12-30 (untagged)

### Fixed

- `glyph-agent`: the error of a failed turn, such as a missing login, no
  longer comes a second time as an answer of the agent. Failed logins are
  tested on recordings.

## [0.13.109] - 2026-12-30 (untagged)

### Added

- Crate `glyph-agent`, which reads and writes the messages of Claude Code
  (`claude -p`) as events of Glyph's own. Nothing uses it yet.

## [0.13.108] - 2026-12-28 (untagged)

### Removed

- `make install`, `make install-system`, `make uninstall`,
  `make uninstall-system` and `make release`. Glyph installs as the Arch
  package: `make pkg`, then the `sudo pacman -U` command it prints.
  Remove an older copy, or it may start instead of the package:
  `rm ~/.local/bin/glyph ~/.local/share/applications/glyph.desktop`,
  or the same under `/usr/local` with `sudo`; the README lists every
  file.

## [0.13.107] - 2026-12-28 (untagged)

### Changed

- Mutation runs start a job per two CPUs instead of four, which took a
  fifth less time when measured, and print the most memory they used.

## [0.13.106] - 2026-12-28 (untagged)

### Changed

- A test of semantic tokens that took up to 19.7 s of the 20 s a mutation
  run gives a test takes about one.
- Mutation runs name the tests that took over half their time limit.

## [0.13.105] - 2026-12-27 (untagged)

### Fixed

- A file changed by another program shows in Glyph at once, also while
  Glyph has the focus; over ssh still on the next focus.
- A reload with several changed places keeps the cursors between them on
  their text.
- `<name> changed on disk` is said once per change, not on every focus.
- An unmodified file that was deleted and came back, as after switching
  git branches back and forth, no longer stays modified.

## [0.13.104] - 2026-12-27 (untagged)

### Changed

- Typing in a large file with the breadcrumbs on moves only the symbols
  the edit reaches one by one; the others stay or shift.

## [0.13.103] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of rows, wrapping, layout, highlighting,
  diagnostics of several servers, panels, the mouse and tags that the
  full mutation run of 2026-12-24 found unchecked: 40 of its missed
  mutants are killed by tests and 11 are excluded as equivalent.

## [0.13.102] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of prompts, views, jumps, the Markdown layout,
  going to a place, searching, sessions, windows and shell commands that
  the full mutation run of 2026-12-24 found unchecked: 68 of its missed
  mutants are killed by tests, one is gone with a message written twice
  and 15 are excluded as equivalent.

## [0.13.101] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of the explorer, file operations, visit ranking,
  the pickers, their previews and replacing in files that the full
  mutation run of 2026-12-24 found unchecked: 62 of its missed mutants
  are killed by tests, one is gone with a title nothing read and 13 are
  excluded as equivalent.

## [0.13.100] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of blame, commit and reword messages, conflicts,
  hunks, side-by-side diffs, the git log, the status picker and sync
  questions that the full mutation run of 2026-12-24 found unchecked:
  63 of its missed mutants are killed by tests, one is gone with a value
  computed twice and 6 are excluded as equivalent. An exclusion no
  longer covers a second mutant that tests catch.

## [0.13.99] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of jump labels, comments, moving text, text
  objects, snippets and word completion that the full mutation run of
  2026-12-24 found unchecked: 58 of its missed mutants are killed by
  tests, one is gone with a value nothing read and 30 are excluded as
  equivalent.

## [0.13.98] - 2026-12-27 (untagged)

### Fixed

- Searching for words of different lengths (`aa|a`, `Tests?`, or `ask`,
  whose `s` and `k` also match longer letters) no longer finds a match
  that is too long, too short or starts too late in rare places of a
  text. Replacing such a match could delete a char too many.

## [0.13.97] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of searches, saved histories, syntax layers and
  semantic tokens that the full mutation run of 2026-12-24 found
  unchecked: 22 of its missed mutants are killed by tests, two are gone
  with a value nothing read and 11 are excluded as equivalent. Four
  exclusions that were wrong or matched nothing are removed.

## [0.13.96] - 2026-12-27 (untagged)

### Changed

- Drawing a frame finds the line breaks of the shown lines with vector
  code instead of byte by byte: a scrolled 4K frame of long lines takes
  166 µs instead of 262 µs.

## [0.13.95] - 2026-12-27 (untagged)

### Changed

- Moving the cursor to another line, or editing outside insert mode, no
  longer looks at every diagnostic of the document when only the
  cursor's line shows them: with 10 000 diagnostics a move takes 40 µs
  instead of 4.9 ms, and 0.28 ms instead of 150 ms with soft wrapping.

## [0.13.94] - 2026-12-27 (untagged)

### Changed

- Tests for behaviour of the language server features and the popups that
  the full mutation run of 2026-12-24 found unchecked: 72 of its missed
  mutants are killed by tests, one is gone with a redundant check and 11
  equivalent ones are excluded.

## [0.13.93] - 2026-12-27 (untagged)

### Changed

- The `Profile` workflow times the benches and confirms changes before it
  records flamegraphs, and records the base only for benches with a
  confirmed change, so a run no longer ends before confirming anything.
  Benches that are new since the base are timed in head alone, without a
  warning.

### Removed

- Benches of candidates settled long ago: `remap_*` and `respan_*` in
  `typing`, and in `picker` `score_cpu_split` and every `typed_*` but
  `typed_a_now`.

## [0.13.92] - 2026-12-27 (untagged)

### Changed

- The `Mutants` workflow keeps the logs of a run in artifacts of their
  own, so its summary loads a few megabytes instead of 6 GB. Parts are
  kept 14 days instead of 3, and a part no longer fails for missed
  mutants.

## [0.13.91] - 2026-12-24 (untagged)

### Changed

- The `Mutants` workflow starts testing only when the servers of all
  parts are online. When one is missing it deletes the others and fails
  with the reason. A limit of the Hetzner project is no longer retried
  like a sold-out server type.

## [0.13.90] - 2026-12-24 (untagged)

### Security

- Push, fetch and switch no longer read a branch or remote name as an
  option. A cloned repository whose branch is named `-f` could turn the
  first push into a force push.

### Fixed

- A tag named like the current branch no longer hides the branch's
  upstream from pull and push, and the status line no longer shows
  `heads/<branch>`.

## [0.13.89] - 2026-12-24 (untagged)

### Added

- The `Mutants` workflow splits a run over up to 4 servers (`servers`)
  and joins the parts into one summary. `resume` starts servers only for
  the parts that are not finished.

## [0.13.88] - 2026-12-24 (untagged)

### Changed

- Mutation runs of the scope `changed` test the functions changed since
  the last run, not whole crates, with at least 10 controls. Full runs
  are due every 90 days.

## [0.13.87] - 2026-12-24 (untagged)

### Changed

- 103 mutants the tests of the editor core, sessions, windows, prompts,
  search and Markdown missed are now caught, 2 are gone with redundant
  code, and 13 that change nothing are excluded from mutation runs. One
  exclusion that hid a real gap is removed.

## [0.13.86] - 2026-12-24 (untagged)

### Changed

- 82 mutants the tests of rows, wrapping, layout, panels, mouse and tags
  missed are now caught, and 18 that change nothing are excluded from
  mutation runs.

## [0.13.85] - 2026-12-24 (untagged)

### Changed

- 56 mutants the tests of the git log missed are now caught.

## [0.13.84] - 2026-12-24 (untagged)

### Changed

- 71 mutants the tests of the pickers, grep and replacing in files
  missed are now caught, three are gone with redundant code, and 10 that
  change nothing are excluded from mutation runs.

## [0.13.83] - 2026-12-24 (untagged)

### Changed

- 84 mutants the tests of the text editing code (labels, text objects,
  snippets, moving lines, surround, word completion) missed are now
  caught, five are gone with redundant code, and 27 that change nothing
  are excluded from mutation runs.

## [0.13.82] - 2026-12-24 (untagged)

### Fixed

- The test of a far search before and after its answer is two faster
  tests, so it stays under the time limit that failed `CI`.

## [0.13.81] - 2026-12-24 (untagged)

### Changed

- 111 mutants the tests of the language server code and the popups of
  `glyph-editor` missed are now caught, two are gone with redundant
  code, and four that change nothing are excluded from mutation runs.

## [0.13.80] - 2026-12-24 (untagged)

### Changed

- 81 mutants the tests of the git code of `glyph-editor`, without the
  log, missed are now caught, and five that change nothing are excluded
  from mutation runs.

## [0.13.79] - 2026-12-24 (untagged)

### Changed

- 95 mutants the tests of the explorer, file operations, file icons and
  visit ranking missed are now caught, and five are gone with redundant
  code.

## [0.13.78] - 2026-12-24 (untagged)

### Changed

- 21 mutants the tests of `glyph-syntax` missed are now caught, eight
  that change nothing are excluded from mutation runs, and one in
  `glyph-core` is gone with redundant code.

## [0.13.77] - 2026-12-24 (untagged)

### Fixed

- The test of a real rust-analyzer no longer fails now and then: some
  versions never withdraw an error of their own, so it takes the errors
  of `cargo check` only.

## [0.13.76] - 2026-12-24 (untagged)

### Changed

- Mutation runs start the tests over a second last, so a mutant that
  a short test catches is done sooner.

## [0.13.75] - 2026-12-24 (untagged)

### Fixed

- A cut-off mutation run can be resumed after new commits: the `Mutants`
  workflow tests the commit of the run it resumes, not the newest one.

## [0.13.74] - 2026-12-24 (untagged)

### Fixed

- `CI` no longer runs out of disk: its cache keeps the builds of the
  dependencies only, not every old build of the workspace.

## [0.13.73] - 2026-12-23 (untagged)

### Fixed

- A property test of the searches no longer fails on some random cases:
  the reference search it compares with overflowed when a bound ended
  inside the text's first character.

## [0.13.72] - 2026-12-23 (untagged)

### Changed

- The release build and the Arch package carry their dependency list, so
  `cargo audit bin`, Trivy or osv-scanner can check an installed `glyph`
  for vulnerable crates.
- `CI` and `make ci` also scan the whole history for secrets (gitleaks)
  and check that every dependency is audited or listed as not audited
  (cargo-vet). `make hooks` scans staged changes before each commit.
- Every place in the code that starts a program says what it starts and
  where the arguments come from; clippy refuses a new one without it.
- `SECURITY.md` says how to report a vulnerability.

## [0.13.71] - 2026-12-23 (untagged)

### Changed

- `CI` and `make ci` also check the workflows (actionlint, zizmor), the
  Dockerfiles (hadolint), the TOML files (taplo), spelling (typos), the
  links between the docs (lychee) and unused dependencies (cargo
  machete).
- `make coverage` and a weekly workflow measure the tests' line
  coverage; `make fuzz` and a manual workflow fuzz the parsers that read
  text from language servers, SFTP servers, git and your files.
- `make bench-check` lists every case with its budget, and the `Profile`
  workflow shows them.

## [0.13.70] - 2026-12-23 (untagged)

### Changed

- Typing in a `/` or `?` prompt no longer waits for matches far from the
  cursor: a key searches 4 MiB and a worker the rest, and the view moves
  when the match is found. Until then it keeps what it shows. `ret`
  selects the same match as before.
- Patterns that match empty in too many places (`a*b*`) find their far
  matches while typed in `/` and `?`, and `ret` then takes them.

## [0.13.69] - 2026-12-23 (untagged)

### Changed

- `/` and `?` read the text once when they find nothing, not twice and
  almost five times: in 100 MB `/` took 75 ms and `?` 206 ms, and both
  now take 33 ms. Patterns that can match any length across lines
  (`(?s)a.*b`) take as long as before.

## [0.13.68] - 2026-12-23 (untagged)

### Changed

- Typing, pasting and workspace edits no longer apply each edit twice to
  check line breaks: a key at 10 000 cursors in 100 MB took 43 ms and
  now takes 16 ms.

## [0.13.67] - 2026-12-23 (untagged)

### Changed

- Typing in a long file with inlay hints, color swatches or code lenses
  no longer maps each of them through the edit, only those near it: at 50 000 lines
  with inlay hints a key took 3 to 4 ms and now takes 0.3 to 0.6 ms.

## [0.13.66] - 2026-12-23 (untagged)

### Changed

- Typing in a long file with code lenses no longer builds the row of
  every lens again: at 50 000 lines a key took 4 to 6 ms and now takes
  about 0.3 ms, a line break 0.6 ms.

## [0.13.65] - 2026-12-23 (untagged)

### Changed

- Typing in a long file with semantic tokens no longer renumbers the
  tokens of every line after the edit: at 50 000 lines a key took 3 to
  7 ms and now takes about 0.2 ms, as without tokens.

## [0.13.64] - 2026-12-23 (untagged)

### Fixed

- A search over a part of a text no longer reads chunks past that part's
  end, which could panic with an overflow in debug builds.

## [0.13.63] - 2026-12-23 (untagged)

### Fixed

- Search patterns that match empty text, such as `\b` or `foo|` on the
  way to a longer one, no longer freeze the window: most are found in one
  scan, the others stop with `search stopped: the pattern matches empty
  text`.

## [0.13.62] - 2026-12-23 (untagged)

### Changed

- The `typing` bench `highlight_type_char` times each step of a typed
  char alone (key, highlights, reparse, new tree, highlights again); its
  history starts anew.

## [0.13.61] - 2026-12-23 (untagged)

### Added

- Benchmarks of each char typed in a search prompt and of the parts of a
  key at many cursors (`search`, `large_file`).

## [0.13.60] - 2026-12-23 (untagged)

### Added

- A benchmark of typing with a language server's semantic tokens, inlay
  hints, code lenses, diagnostics and symbols held (`server_keys`).

## [0.13.59] - 2026-12-23 (untagged)

### Changed

- Diagnostics shown on rows under their lines, code lenses and inline
  git changes update with less work on the UI thread, most of all with
  thousands of diagnostics.

## [0.13.58] - 2026-12-23 (untagged)

### Changed

- Project search shows its matches with less work on the UI thread,
  while they arrive and when the search ends and sorts them.

## [0.13.57] - 2026-12-23 (untagged)

### Fixed

- Project search with many matches in one long line, as in minified
  files, no longer freezes the window or fills memory, and replacing
  them across files reads the line once.

## [0.13.56] - 2026-12-22 (untagged)

### Fixed

- `J` with a cursor on an empty line that the line above joins leaves
  that cursor on the last character of the line, not on its break.
- `[ i` and `] i` in select mode no longer end the selection inside a
  character when the block's line starts with a space and a combining
  mark.

## [0.13.55] - 2026-12-22 (untagged)

### Added

- Your own snippets: files in `~/.config/glyph/snippets/` in VS Code's
  format, `<language>.json`, `global.json` and `*.code-snippets` with a
  `scope`, show in the completion menu by prefix and expand with
  tabstops, `tab` and `S-tab` moving between them. Saving a file
  applies it, and a bad entry is reported with its line while the
  others load.

## [0.13.54] - 2026-12-22 (untagged)

### Added

- Call and type hierarchy: `space C` shows the calls into the function
  under the cursor as a tree and `space T` the supertypes of the type,
  from the language server. `A-o` switches to the calls out of it, or
  to the subtypes. `A-l` on a row asks for its own calls or types,
  `A-h` folds it, and `ret` goes to the call.
  `except-features = ["call-hierarchy", "type-hierarchy"]` leaves a
  server out.

## [0.13.53] - 2026-12-22 (untagged)

### Added

- Code lenses: the language server's lenses (`run test`,
  `3 references`) show in a dim row above their line, asked when a file
  opens and after each save. `space A` runs the lens of the cursor's
  line, or the nearest above, and lists them when there are several. A
  lens only an editor can carry out says that Glyph cannot run it.
  `[lsp] code-lens = false` turns them off, and
  `except-features = ["code-lens"]` leaves a server out.

## [0.13.52] - 2026-12-22 (untagged)

### Added

- Inlay hints: `space t i` shows the language server's type and
  parameter hints inside lines, for the lines near the screen, or stops
  showing them; the project's session keeps the choice.
  `[lsp] inlay-hints = true` shows them from the start (off by
  default), and `except-features = ["inlay-hints"]` leaves a server
  out. `space k` also shows the tooltips of the hints on the cursor's
  line. Some servers send hints only when their own settings ask for
  them.

## [0.13.51] - 2026-12-22 (untagged)

### Added

- Side-by-side diff: `space g D` shows the file's text at `HEAD`, or in
  the index when the changes show against it, read-only to the left of
  the file. Equal lines stay beside each other, changed lines and words
  are marked on both sides, and the two scroll together. `] g` / `[ g`
  work in both. The same key, or closing either view, closes it.

### Changed

- `C-v` in the git status picker opens one tracked file beside its base
  in the focused view, instead of in a split with its changes inline.

## [0.13.50] - 2026-12-22 (untagged)

### Added

- History of one file: `space g L` shows the git log of the focused
  file, through its renames. The details of a commit there (`ret`) show
  the file's diff in it, and `ret` again opens the file as it was in
  that commit. `space g l` goes back to the whole log.

## [0.13.49] - 2026-12-22 (untagged)

### Added

- The branch picker (`space g b`) deletes the selected local branch with
  `A-d`, asking first and again when it is not merged, with the number
  of commits that would be lost, and renames it with `A-r`.

### Changed

- The branch picker lists the current branch too, as its last row.

## [0.13.48] - 2026-12-22 (untagged)

### Added

- Git stash: `space g z` stashes the changes with an optional message,
  untracked files included unless `A-u` leaves them out. `space g Z`
  lists the stashes with their files and changes previewed: `ret`
  applies one, `A-P` pops it, `A-d` drops it after asking.

### Changed

- A branch switch stopped by local changes says how to stash them.

## [0.13.47] - 2026-12-22 (untagged)

### Added

- Splits have sizes: `C-w A-h` / `C-w A-l` make the view narrower /
  wider, `C-w A-k` / `C-w A-j` shorter / taller, by the count in columns
  or rows; `C-w =` makes the views equal again. The line between two
  views can be dragged with the mouse. Sizes come back with the session.
- `C-w H` / `J` / `K` / `L` move the view to the left edge, the bottom,
  the top or the right edge of the window.

### Changed

- A split among views of different sizes halves the focused view, and
  closing one gives its space to its neighbour; views of one size still
  share the space equally.

## [0.13.46] - 2026-12-22 (untagged)

### Added

- Undo history is kept across runs: `u`, `A-u` and `:earlier` reach
  edits from before a file was closed or Glyph quit, as long as the file
  was not changed elsewhere. Edits not saved then are a redo away. Kept
  for 90 days and up to 16 MiB a file in the state directory;
  `undo-history = false` in `config.toml` turns it off.

### Changed

- `:earlier 2h` and `:later 2h` count the time the machine slept.

### Fixed

- The time `:earlier` and `:later` show is right after a language
  server's edit or a replace across files.

## [0.13.45] - 2026-12-22 (untagged)

### Added

- `A-u` (`earlier`) and `A-U` (`later`) step through the undo history in
  the order the changes were made, a count at a time, so text on a
  branch `u` and `U` cannot reach comes back.
- `:earlier` / `:ear` and `:later` / `:lat` do the same by a number of
  changes or a time: `:earlier 3`, `:earlier 10m`, `:later 2h` (`s`,
  `m`, `h`, `d`). The status bar says how far it went or when that
  change was made.

### Fixed

- A text move (`A-j` and its kin) after undo and redo starts an undo
  step of its own instead of joining the move redone.

## [0.13.44] - 2026-12-22 (untagged)

### Added

- `] f` / `[ f` select the next / previous function, `] t` / `[ t`
  type, `] a` / `[ a` argument and `] c` / `[ c` comment, in every
  language with text objects; upper case selects the last / first one.
  A count goes that many on, `A-.` repeats the step, and in select mode
  the selection extends to it (`goto_next_function` and its kin).
- `[ i` (`goto_block_start`) and `] i` (`goto_block_end`) go to the
  first and last line of the code block around the cursor, also with
  code blocks not shown.

## [0.13.43] - 2026-12-22 (untagged)

### Added

- Shell commands over the selections, each asked for in a prompt with a
  history of its own: `|` (`shell_pipe`) replaces each selection with
  what the command prints given it as input, `A-|` (`shell_pipe_to`)
  runs it and keeps the text, `!` (`shell_insert_output`) and `A-!`
  (`shell_append_output`) insert its output before and after each
  selection. A failed command changes nothing and shows its first error
  line; `esc` or `C-c` stops a running one. In a remote project it runs
  on this machine, in the home directory.
- `shell` in `config.toml`: the program they run with, `["sh", "-c"]`
  by default.

## [0.13.42] - 2026-12-22 (untagged)

### Added

- `:set <setting> <value>` changes a `config.toml` setting until Glyph
  quits, without writing the file: `:set soft-wrap true`,
  `:set colors.cursor #ff0000`. `:set <setting>` shows the value in use
  and `:set! <setting>` goes back to the file's. While typed, the
  settings with what they do, then their values, are listed above the
  line; `tab` goes through them.
- `tab-width` in `config.toml`: the columns between tab stops, 1 to 16,
  4 by default as before.

## [0.13.41] - 2026-12-22 (untagged)

### Added

- `C-a` (`increment`) adds the count to the number at each selection,
  or to the next one on the line, and `C-x` (`decrement`) subtracts
  it. Hex, octal and binary prefixes, letter case, leading zeros and
  `_` separators stay.

## [0.13.40] - 2026-12-22 (untagged)

### Added

- `~` (`switch_case`) switches the case of each selected character,
  `` ` `` (`switch_to_lowercase`) makes the selections lower case and
  `` A-` `` (`switch_to_uppercase`) upper case, in every script: `ß`
  becomes `SS`.

## [0.13.39] - 2026-12-22 (untagged)

### Added

- `X` (`extend_line_above`) selects each cursor's whole line and,
  pressed again, extends the selection by the line above, as `x` does
  downwards. A count adds that many lines.

## [0.13.38] - 2026-12-16 (untagged)

### Added

- `CI` checks that every file and folder the code map names exists
  (`ci/code-map-paths.sh`).

## [0.13.37] - 2026-12-16 (untagged)

### Changed

- Tests keep `docs/keymap.md` equal to the code beyond the `[table]`
  sections: the typed commands with their aliases and whether they
  take an argument, each picker kind's action keys, the explorer's
  `?` key list and the dashboard's row keys.

## [0.13.36] - 2026-12-16 (untagged)

### Added

- `A-R` in the project search picker (`space /`) replaces across
  files: it asks for the replacement (`$1` and `${name}` for the
  groups of a regex search; a literal search takes it as typed) for
  the marked rows, else every row, then lists each change with the
  line as it becomes. `A-d` drops changes, `ret` applies the rest,
  `esc` cancels and `space .` reopens the list. Files not open are
  opened in the background, each document changes in one undo step
  and nothing is saved. A match whose line changed since the search
  is skipped and counted.

## [0.13.35] - 2026-12-16 (untagged)

### Added

- Language servers that send semantic tokens color the text over the
  grammar's colors: parameters, mutable and static variables, macros
  and other kinds the server knows better get their own color where
  the theme has a key for them, and keep the grammar's color
  otherwise. Themes set them as `"semantic.<type>"` or
  `"semantic.<type>.<modifier>"` under `[syntax]`; the built-in dark
  theme colors parameters, mutable and static variables and macros.
  `[lsp] semantic-tokens = false` in `config.toml` turns them off, and
  `semantic-tokens` can be left out of a server's features in
  `languages.toml`.

## [0.13.34] - 2026-12-16 (untagged)

### Added

- `space g a` shows who last changed the cursor's line: the commit's
  short hash, author, date and summary in a popup, read from the text
  as it is, so edited lines show as not committed yet. In the popup
  `ret` opens the commit in the git log and `y` copies its hash.
- `space t a` shows the author, age and summary of the cursor line's
  last commit after its text once the cursor rests there; off until
  turned on, for the rest of the run.

## [0.13.33] - 2026-12-15 (untagged)

### Added

- `Q` starts recording the keys pressed into a register (`@` unless one
  is named, `"a Q`) and `Q` again stops; the status bar shows
  `recording @` meanwhile. `q` replays them, a count times, each time
  one undo step, and stops at the first key that fails. The register
  holds the keys as text (`w d i f o o esc`), so it can be pasted,
  edited and yanked back. The jump label that needs no second key is
  now only `z`, as `q` is bound.

## [0.13.32] - 2026-12-15 (untagged)

### Added

- `J` joins the lines of each selection, or the cursor's line with the
  line below (a count: that many lines below), into one line: each line
  break and the indentation after it become one space, with none before
  an empty line or a closing bracket. `A-J` does the same and selects
  the inserted spaces.

## [0.13.31] - 2026-12-15 (untagged)

### Added

- `r` then a character replaces every character of each selection with
  it, line breaks kept; on a cursor, the character under it. `esc`
  cancels. The jump labels that need no second key are now `q` and `z`,
  as `r` is bound.

## [0.13.30] - 2026-12-15 (untagged)

### Changed

- Internal: the file read-then-save property test runs 32 cases
  instead of 256, as each case waits on disk syncs.

## [0.13.29] - 2026-12-15 (untagged)

### Changed

- Internal: the command palette scene tests expect the six commands
  added since they were written.

## [0.13.28] - 2026-12-15 (untagged)

### Added

- `space c` comments out the lines of each selection, or uncomments
  them when all are comments already, with the comment marker of the
  language at the selection, injected languages included. CSS, HTML,
  Markdown and Vue get a block comment around the lines.

## [0.13.27] - 2026-12-15 (untagged)

### Added

- In insert mode `C-w` deletes the word before each cursor and `C-u`
  everything back to the line's first non-blank character, then to the
  line's start; at a line's start both delete the line break.

## [0.13.26] - 2026-12-15 (untagged)

### Added

- `>` indents the lines of each selection by one indentation unit and
  `<` takes up to one unit off them; a count shifts by more. Blank
  lines stay empty. In insert mode `S-tab` dedents the cursor's line.

## [0.13.25] - 2026-12-15 (untagged)

### Added

- `.` repeats the last change at the selections: the editing command
  run from a key, with its count, register and characters, and the
  text typed in the insert it started (completions, auto-pairs and
  register insertions as the text they left). A count given to `.`
  replaces the change's own. One undo step per repeat.

## [0.13.24] - 2026-12-15 (untagged)

### Fixed

- Code blocks found by indentation in a large file with no line at
  indent zero (a wrapper indented throughout) no longer slow typing
  and scrolling: in 10 MB such a key or scrolled frame took about
  8 ms more than in a file with such lines, now about the same.

## [0.13.23] - 2026-12-15 (untagged)

### Changed

- Internal: a fixed test for the highlight cache with the text and
  edit that once kept a stale comment color on a line after an edit
  before a lone CR; the fault no longer occurs.

## [0.13.22] - 2026-12-12 (untagged)

### Added

- Pascal: Free Pascal, Lazarus and Delphi files (`.pas`, `.pp`, `.p`,
  `.lpr`, `.dpr`, `.dpk`, `.inc`) highlight, indent (dedenting on
  `end`, `until`, `except`, `finally` and a `case`'s `else`), outline
  units, types, members and routines, select routines, types,
  arguments and comments as text objects, show code blocks and get a
  file icon. `pasls` is their language server, started with the Free
  Pascal and Lazarus source paths of Arch's packages.
- `env` for a language server in `languages.toml`: variables set in
  its environment; changing them restarts it on reload.

## [0.13.21] - 2026-12-12 (untagged)

### Fixed

- A language server started again on the same project, after a
  configuration reload or a project switch stopped it, is no longer
  taken for stopped when the old process exits.
- Language servers started together show as one `starting a, b` entry
  in the loader even when one is ready before the next starts.

## [0.13.20] - 2026-12-11 (untagged)

### Changed

- Mutation runs take only a server that may run at least 12 hours within
  the cost cap (`min-hours` in the `Mutants` workflow), and fail before
  creating one when none can. The default `max-cost` rises from 0.80 to
  1.20 EUR net.

## [0.13.19] - 2026-12-11 (untagged)

### Fixed

- Git signs, and going to, reverting and staging hunks, use the lines
  `git diff` gives when blank lines at the end of a file are added or
  removed. The sign was often one or more lines too high.

## [0.13.18] - 2026-12-11 (untagged)

### Changed

- Tests for 24 mutants the mutation run of 2026-12-10 missed, in line
  diffs, code blocks, breadcrumbs, page motions, the explorer and the
  dashboard; 17 that change nothing are excluded with their reasons.

## [0.13.17] - 2026-12-11 (untagged)

### Added

- A cut-off mutation run can be resumed: `resume` in the `Mutants`
  workflow, `make mutants ARGS="--iterate"` locally.
- The summary of a mutation run says whether its verdicts hold and
  whether it is complete, and names tests that may fail without a
  mutant. Mutants known to change nothing run as controls.

### Fixed

- Tests in a mutation run can no longer write to the tree that later
  mutants are tested in, and property tests use one seed for the whole
  run. Saved failing seeds had made most `glyph-editor` mutants count as
  caught.

## [0.13.16] - 2026-12-11 (untagged)

### Fixed

- A block comment of several lines changes color on all its lines when
  an edit turns it into a doc comment or back (`/*` to `/**`), and so
  does other code whose color depends on an edited part elsewhere: a
  line comment cut from `///` to `//`, the text of a Markdown fence
  when its first line gets a language.

## [0.13.15] - 2026-12-11 (untagged)

### Fixed

- An injected block whose whole text was just deleted, such as the code
  of a Markdown fence, no longer counts as lying at the top of the file
  when a selection there shrinks.

## [0.13.14] - 2026-12-11 (untagged)

### Fixed

- `^` and `$` words with a capital letter in pickers, the explorer
  filter, the symbol outline and the git tree match the start or end of
  the text, not only the whole text: `^README` finds `README.md`.

## [0.13.13] - 2026-12-11 (untagged)

### Changed

- Internal: `Profile` runs compare with the last profiled commit, time a
  change again before calling it one, and list the confirmed changes
  first.

### Fixed

- Internal: benches read fixed copies of their input files, so their
  results no longer move with unrelated edits.
- Internal: `Profile` runs no longer profile the same code twice when
  base and head differ only in docs, tooling or the version.

## [0.13.12] - 2026-12-10 (untagged)

### Fixed

- Internal: `ci/hetzner.sh` uses an SSH key of its own, so the `Profile`
  and `Mutants` workflows can create their server again.

## [0.13.11] - 2026-12-10 (untagged)

### Changed

- Internal: editor tests share one setup builder.

## [0.13.10] - 2026-12-10 (untagged)

### Changed

- Internal: request handling split into one module per domain.

## [0.13.9] - 2026-12-10 (untagged)

### Changed

- Internal: editor requests grouped by domain.

## [0.13.8] - 2026-12-10 (untagged)

### Changed

- Internal: language server client split by concern.

## [0.13.7] - 2026-12-10 (untagged)

### Changed

- Internal: `popup.rs` and `explorer.rs` split by concern.

## [0.13.6] - 2026-12-10 (untagged)

### Changed

- Internal: `editor.rs` split by concern.

## [0.13.5] - 2026-12-09 (untagged)

### Changed

- Internal: `Editor` state grouped by owner.

## [0.13.4] - 2026-12-09 (untagged)

### Changed

- Internal: `glyph` sources grouped into `git` and `files` folders.

## [0.13.3] - 2026-12-09 (untagged)

### Changed

- Internal: `glyph-editor` sources grouped into `git`, `lsp`, `panels`
  and `edit` folders.

## [0.13.2] - 2026-12-09 (untagged)

### Fixed

- `make deps-check` lists each pin's workflow files without a leading
  comma.

## [0.13.1] - 2026-12-09 (untagged)

### Changed

- `serde` 1.0.230 and `pin-project-lite` 0.2.19 replace yanked
  releases.

### Security

- `serde_json` 1.0.157 fixes RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659: deeply nested JSON in a project's `tsconfig.json`
  or `jsconfig.json`, or in a language server's message, could
  overflow the stack and crash Glyph.

## [0.13.0] - 2026-12-09 (untagged)

### Removed

- **Breaking:** Databases moved to Querion, a separate application
  (https://github.com/isemenkov/querion). Glyph no longer has the
  database helper `glyph-db`, connections and `databases.toml`,
  database passwords in the keyring, SQL consoles, result grids, the
  Database panel and its schema tree, completion from a schema, export,
  ssh tunnels and Docker containers for databases, the `database_*`
  commands and their `space q` keys. `databases.toml` is no longer read
  and is left in place; the `[panels]` key `database` and the
  `[database-grid]` and `[database-tree]` keymap tables are reported as
  unknown. `.sql` files keep their highlighting, indentation and
  folding.

## [0.12.30] - 2026-12-04 (untagged)

### Added

- `database_export` (`space q e`): writes the rows of the focused
  grid's statement, or of the table selected in the Database panel, to
  a file as CSV, TSV, JSON, JSONL or SQL `INSERT`s. The statement runs
  again whole in a read-only session of its own, as one snapshot; the
  file is written by the helper through a temporary file, with
  progress in the message, and `database_cancel` stops it.

## [0.12.29] - 2026-12-04 (untagged)

### Added

- Databases in Docker containers: `docker = "<container>"` or
  `compose = "<project>/<service>"` in `databases.toml` and the
  connection form, in place of `host`, with `docker-context` to pin a
  context and `docker-password = false` to keep the container's
  variables unread. The container is looked up at every connect, so a
  recreated one is found, and reached by the host network, its address
  on a bridge, a published port or a relay through `docker exec` (with
  `bash`, `socat` or `nc` in the image), the next one tried when one
  stays silent. The password of the official images' variables (also
  `_FILE`) is used when the server asks for one. With `ssh`, docker
  runs on the ssh host through the tunnel's master. Keyring items of a
  container carry its name and context.
- `database_docker` (`space q o`) picks a running container that holds a
  database and connects with the user and database its image names;
  `database_docker_save` (`space q O`) opens that connection in the form
  to keep it, bound to the project. Such connections show as
  `<name> (docker)`. A `.env` import whose host is a service of the
  project's compose containers takes `compose` in its place.

## [0.12.28] - 2026-12-03 (untagged)

### Added

- Database connections through ssh: `ssh = "host"` (or `user@host`,
  `ssh://[user@]host[:port]`) in `databases.toml` and the connection
  form reaches `host` and `port` as seen from that machine, `127.0.0.1`
  when `host` is left out. Glyph opens a private OpenSSH master per ssh
  host and a forward from a Unix socket per server, shared by every
  session and closed 30 s after the last one; the user's `LocalForward`,
  `RemoteCommand` and `ControlMaster` are left out. ssh's questions
  come in the minibuffer and are not kept. TLS names are checked against
  `host`; MySQL goes through a port of this machine only Glyph's own
  helper may use, as its driver has no TLS over a socket. When ssh ends
  the sessions are lost, and the next statement opens the tunnel and
  the session again. `tab` completes the form's `ssh` host, and in a
  remote Glyph `.env` sets it to the project's target.

## [0.12.27] - 2026-12-03 (untagged)

### Added

- Schema-aware completion in consoles and documents bound to a
  connection: tables, views and CTEs after `FROM`, `JOIN`, `INTO`,
  `UPDATE` and `TABLE`; an alias's or table's columns after `name.`,
  a schema's tables after `schema.`; in an expression the columns of
  the statement's tables (aliases, subqueries, CTEs and outer queries
  resolved), then functions, then keywords; after `JOIN … ON` the
  foreign-key condition when exactly one key fits; the columns not yet
  listed in `INSERT INTO t (`. Names are quoted and schema-qualified
  where needed; columns show their type and comment. The schema is read
  when a document is bound and again on refresh, after DDL and on
  reconnecting.

## [0.12.26] - 2026-12-03 (untagged)

### Added

- The Database panel (`database_tree`, `space q t`; left dock,
  `[panels] database`): the project's connections as a tree of
  schemas, tables, views, routines and their columns, indexes, keys and
  triggers, each level read when first opened, at most 5 000 entries a
  level. Its own keys (`[database-tree]`): `o` the rows in a grid, `c`
  the console, `y` copies the quoted name, `d` shows the statement that
  makes the object, `r` reads it again, `s` shows system schemas, `A`
  every connection; `a`, `e`, `D` and `B` add, edit, remove and bind
  the selected connection. The tree reads in a read-only session of
  its own, closed after 10 idle minutes, and reads again after a
  console statement creates, alters or drops something.

## [0.12.25] - 2026-12-03 (untagged)

### Fixed

- Connections of `databases.toml` open again: connecting by name
  (`database_connect`, `database_console`) never reached the database
  helper and did nothing.

## [0.12.24] - 2026-12-03 (untagged)

### Added

- Database connections belong to projects: `projects` in
  `databases.toml` binds a connection to directories or `ssh://`
  projects (every project without it, none with `[]`). The connections
  pickers list the project's connections first, then the shared ones;
  `A-o` shows all with their projects. `database_bind` (`space q b`,
  `A-b`) binds a connection to this project or unbinds it.
- Connections are added, changed and removed from inside Glyph:
  `database_add` (`space q N`, `A-n`), `database_edit` (`space q C`,
  `A-e`) and `database_remove` (`space q D`, `A-d`). The form shows
  every field with its default and its problem; `A-s` saves into
  `databases.toml`, keeping its comments and layout; `A-t` tests the
  values with a read-only session; `A-u` fills it from a connection
  URL, typed unseen; `A-v` fills it from the project's `.env`
  (`DATABASE_URL` or Laravel's `DB_` values), connecting nowhere.
- A password typed in the form (`A-k`), from a URL or `.env`, or
  accepted by a test is kept in the keyring on save when asked to, and
  never written to a file. Removing a connection deletes its stored
  password; changing its host or user offers to forget the old one.
  An open session of a changed connection shows `(changed)`.

## [0.12.23] - 2026-12-03 (untagged)

### Changed

- Mutation runs limit the data memory of each test process to 2 GiB
  (`MUTANTS_TEST_MEM` to change it). A mutant that loops while
  allocating now fails on its own once it holds 2 GiB instead of
  filling the container until the kernel kills a process, possibly
  another worker's build or test.
- Mutation runs terminate the tests still running once one test fails,
  so a caught mutant no longer waits for a slow or leaking test and
  can't turn into a timeout.

## [0.12.22] - 2026-12-03 (untagged)

### Changed

- The mutants the 2026-11-30 mutation run missed in the editor are
  covered where a test can show them: new tests for kept code block
  edges (chunks kept or dropped through edits and new trees, line
  signatures, turning blocks off and a new tab width), color swatches
  (function length, server colors at the text's end, views far apart,
  a new language, the server's debounce), the loader of restored views
  and previews, breadcrumbs of commit messages and result grids, row
  moves on wrapped lines and completion styles; the paste size check
  uses the whole-file limit's own check. The equivalent ones are
  excluded from mutation runs with their reasons.

## [0.12.21] - 2026-12-01 (untagged)

### Changed

- The mutants the 2026-11-30 mutation run missed in syntax handling
  are covered where a test can show them: new tests for layer edits and
  lookups over many layers, host and layer ranges, injected ranges cut
  at host gaps, indentation after block headers, imports and Vue
  component tags, selection shrinking into injected layers, changed
  ranges and grammar flags; the equivalent ones are excluded from
  mutation runs with their reasons.

## [0.12.20] - 2026-12-01 (untagged)

### Added

- `A-J` / `A-K` move to the next / previous file: in the git status
  and commit files pickers to the next file row, past group headers and
  folders; in project search and Locations to the first row of the next
  file, or back to the start of the previous one.

## [0.12.19] - 2026-12-01 (untagged)

### Changed

- The mutants the 2026-11-30 mutation run missed in the SSH remote,
  database helper protocol, language server client and config readers
  are covered: new tests for packet framing and its limits, SFTP
  extensions and file types, remote targets, row and error limits and
  error texts; a buffer reset no input reached removed, and the
  equivalent ones excluded from mutation runs with their reasons.

## [0.12.18] - 2026-12-01 (untagged)

### Changed

- The mutants the 2026-11-30 mutation run missed in the SQL reader are
  covered: new tests for numbers, dollar quotes, MySQL executable
  comments and `DELIMITER`, danger checks and statement splitting; code
  no input could steer removed, and the equivalent ones excluded from
  mutation runs with their reasons.

## [0.12.17] - 2026-12-01 (untagged)

### Fixed

- Git signs mark the same lines as `git diff` when a change sits in or
  next to a long run of equal lines, such as a line removed from 300
  blank lines in a large file.

## [0.12.16] - 2026-12-01 (untagged)

### Changed

- The mutants the 2026-11-30 mutation run missed in the text core are
  covered: new tests for diff trimming, long grapheme clusters and line
  spans, and the equivalent ones excluded from mutation runs with their
  reasons.

## [0.12.15] - 2026-12-01 (untagged)

### Fixed

- Code formatting that failed the CI check.

## [0.12.14] - 2026-11-30 (untagged)

### Changed

- Inline diagnostic rows are built about 1.7× faster after a language
  server publishes many diagnostics.

## [0.12.13] - 2026-11-30 (untagged)

### Changed

- Profile runs compare head with its parent by default instead of
  `master`, which is the dispatched commit itself; when base and head
  are one commit, head is profiled once and the summary says so.
- Profile timings run twice per tree, base and head taking turns per
  bench; the divan table shows each tree's mean, a noise column and
  marks changes within twice the noise.

### Fixed

- Hot-function tables name libc's functions (`memcpy`, `malloc`
  internals) instead of one `[libc.so.6]` row, and show JIT-compiled
  shaders as `[JIT code]`.

## [0.12.12] - 2026-11-30 (untagged)

### Fixed

- `move_text_down` of a selection ending in an empty line, past a last
  line without a break, no longer leaves the normal-mode cursor on a
  line break: the block sits on the line's content.

## [0.12.11] - 2026-11-30 (untagged)

### Fixed

- Profile runs no longer fail after profiling a bench with many hot
  functions: the hot-function table takes its rows without `head`,
  whose early exit killed `sort` and stopped the run before base was
  profiled.

## [0.12.10] - 2026-11-30 (untagged)

### Fixed

- Mutation runs no longer pay for a Hetzner server on a commit whose
  tests fail: the `Mutants` workflow first waits for `CI` on the commit
  and stops before creating a server unless it passed. Mutation runs
  give each test 20 s instead of 5 s, which failed tests that pass, and
  `CI` fails when a test of a pure crate takes over 10 s. The grid row
  and byte cap test takes 0.3 s instead of 12 s.

## [0.12.9] - 2026-11-30 (untagged)

### Fixed

- Hetzner mutation and profile runs, and the full check on push, no
  longer fail when the GitHub Actions cache cannot be written; the
  next build is only slower. The profile run's default `max-price`
  rises from 0.10 to 0.15 EUR/h net, so a default dispatch finds the
  cheapest type with 4 dedicated vCPUs.

## [0.12.8] - 2026-11-30 (untagged)

### Changed

- Hetzner mutation and profile runs only take servers at or under an
  hourly price cap (`max-price`), retrying when those are sold out
  instead of taking a dearer type. Mutation runs go on until done,
  capped by cost per run (`max-cost`) instead of fixed hours, and the
  job summary shows what the server cost.

## [0.12.7] - 2026-11-30 (untagged)

### Added

- The status bar shows the project's name after the mode, and window
  titles read `<project> — Glyph`, so windows on different projects
  can be told apart.

## [0.12.6] - 2026-11-30 (untagged)

### Fixed

- A language server that exits at start is reported by its exit
  status, without a broken pipe error before it.

## [0.12.5] - 2026-11-30 (untagged)

### Fixed

- The rust-analyzer tests wait for each answer before asking again and
  retry the rename itself, so they pass on slow machines.

## [0.12.4] - 2026-11-30 (untagged)

### Fixed

- The rust-analyzer rename and format test retries both steps until
  the server is ready, so it passes on slow machines.

## [0.12.3] - 2026-11-29 (untagged)

### Added

- Cloud CI: the full check runs on Ubicloud for every push to `master`
  (or by hand on a branch), with formatting checked instead of applied.
- Mutation runs (`Mutants` workflow: changed crates, all, or a diff)
  and benchmark profiling runs (`Profile` workflow: base against head,
  flamegraphs, differential flamegraphs, hot functions and divan
  timings) on Hetzner Cloud servers created for one run and deleted
  after it; a reaper deletes servers left past their deadline.
- A weekly check opens a "Mutation run due" issue when a run is due.
- `make bench-profile` records `glyph-bench` benches with perf into
  flamegraphs, hot-function tables and divan timings.
- `make mutants ARGS="--changed-since <rev|last>"` mutates only the
  pure crates changed since a revision or the last run.

### Changed

- A mutation run is due when the last one is 14 or more days old and a
  pure crate changed since its commit; `Last run:` records the commit.
- `make deps-check` also reports the pinned GitHub Actions, `hcloud`
  CLI and Actions runner against their newest tags.
- `make ci` also runs shellcheck over the scripts and the CI scripts'
  tests.

## [0.12.2] - 2026-11-29 (untagged)

### Fixed

- No crash when drawing an image of certain odd sizes, such as the
  start dashboard's logo at some window sizes.

## [0.12.1] - 2026-11-28 (untagged)

### Fixed

- `tab` in insert mode inserts one indentation step: a tab in
  tab-indented files, else spaces up to the next indent stop; before,
  it inserted nothing. An open completion menu and a snippet's tabstops
  still take `tab` first.

## [0.12.0] - 2026-11-28 (untagged)

### Changed

- **Breaking:** a database connection without `read-only = true` in
  `databases.toml` opens read-write, as does a file opened with
  `database_open`; before, every connection was read-only. Writes are
  kept in a transaction until `database_commit`; `commit = "auto"` on a
  connection commits each statement instead.
- `database_statement` runs in the focused console's connection when
  there is one, and asks first before a dangerous statement.
- `database_cancel` and `database_disconnect` act on the focused
  console's connection too; disconnecting with uncommitted changes asks
  first.

### Added

- SQL consoles: `database_console` (`space q q`) opens a connection's
  console file, connected; `database_attach` (`space q a`) binds any
  document to a connection. Each console has a connection of its own.
- `database_run` (`space q r`) runs the selected statements, else the
  statement under the cursor; `database_run_all` (`space q R`) runs the
  whole document one statement at a time, stopping at the first error.
  Results open as grids in a split below the console, replacing the
  last run's unless pinned with `database_pin` (`space q p`); an error
  is marked at its place in the statement.
- Transactions: `database_commit` (`space q w`), `database_rollback`
  (`space q u`) and `database_commit_mode` (`space q m`); the status
  bar shows an open or failed transaction and auto mode.
- Questions before an `UPDATE` or `DELETE` without a `WHERE`, `DROP`,
  `TRUNCATE`, `ALTER … DROP`, and on MySQL a statement that commits the
  open transaction; before closing a console, disconnecting or quitting
  with uncommitted changes, which are rolled back, never committed.
- The `database messages` document collects the servers' notices and
  the consoles' errors.

## [0.11.60] - 2026-11-27 (untagged)

### Fixed

- The dashboard's logo is sharp: it is drawn from a copy resized to
  exactly the screen pixels it covers, made again when the window, the
  font or the scale changes, instead of a smaller copy the GPU blurred.

### Changed

- The dashboard's logo is a little larger: up to 16 lines high instead
  of 12, and up to 35 % of the window's lines instead of 30 %.

## [0.11.59] - 2026-11-27 (untagged)

### Fixed

- A file opened from the git status picker's Changes rows shows its
  inline changes against the staged file, as the row's preview did: a
  file added and then edited shows its removed lines, and a file with
  staged changes shows only what is not staged yet. Staged rows and
  `git_diff_toggle` show the changes against `HEAD` as before.

## [0.11.58] - 2026-11-27 (untagged)

### Fixed

- Inline changes shown in a file come back after going to another file
  (a declaration, the buffer picker, a tab) and returning; the file
  gone to keeps its own setting instead of losing or taking over the
  first one's.

## [0.11.57] - 2026-11-27 (untagged)

### Added

- SQL files (`.sql`, `.psql`, `.mysql`, `.pgsql`, `.ddl`, `.dml`)
  highlight, indent and outline: one grammar for PostgreSQL, MySQL and
  SQLite, with statements, column lists, arguments and comments as
  text objects, `--` comments joined, tables with their columns, views,
  functions, procedures, triggers and indexes in the symbol picker and
  breadcrumbs, and a database file icon. Statements the grammar does
  not know keep their keywords colored.

## [0.11.56] - 2026-11-27 (untagged)

### Changed

- The git log's commit files picker (`d`) shows the commit's files as
  a tree under their folders, like the git status picker: each folder
  shows `+a −d` summed over its files, `ret` on a folder and
  `A-h` / `A-l` / `A-H` / `A-L` fold, and folds stay for the next
  commit of the same repository while Glyph runs.

## [0.11.55] - 2026-11-27 (untagged)

### Fixed

- A commit message no longer starts from an earlier commit's message
  after more commits, a pull or a branch switch.
- An open commit message's heading and staged files follow the
  repository: a branch switch, staging and unstaging, `git_commit` and
  `git_commit_amend` update them, the text above left as typed.

## [0.11.54] - 2026-11-26 (untagged)

### Added

- Results show as a grid: cells in aligned columns, numbers to the
  right, the column names in a row that stays as the rows scroll, key
  columns marked, `NULL` dimmed, rows numbered from 1. More rows are
  read as the view nears the end, `g e` reads to the last row (`esc`
  stops), and the status line counts the rows (`1 200+ rows`).
- Grid keys: `tab` / `S-tab` and `J` / `K` select cells, `x` rows,
  `X` the column; `y` / `Y` copy the selected cells whole as
  tab- or comma-separated values, `A-y` / `A-Y` with the column names;
  `ret` shows the whole value, JSON indented; `=` fits a column, `>`
  and `<` widen and narrow it.

### Fixed

- With breadcrumbs on, the status line no longer covers the last text
  row of a pane.

## [0.11.53] - 2026-11-26 (untagged)

### Added

- MySQL and MariaDB connections, read-only: `engine = "mysql"` in
  `databases.toml`, with `host` and `port` (3306) or `socket`, and the
  TLS keys of PostgreSQL. Passwords come from `~/.my.cnf`, the keyring
  or the prompt; `caching_sha2_password`, `mysql_native_password` and
  MariaDB's `ed25519` log in, a clear-text password is refused, and the
  server cannot ask for a file of this machine.
- Rows read as the server sends them, a page at a time; a later
  statement, closing the result or cancel stops the statement on the
  server.

## [0.11.52] - 2026-11-26 (untagged)

### Changed

- Popups (hover, completion menu and its documentation, signature
  help) have rounded corners; the completion menu and its
  documentation read as one box.

## [0.11.51] - 2026-11-26 (untagged)

### Added

- **Experimental:** `laravel`: in a project with `artisan`, PHP files
  get Laravel's language server (`laravel-lsp`) as a second server
  after Intelephense, with completion, hover, go to definition and
  diagnostics for routes, views, config and env keys, translations and
  Inertia pages. Install it yourself: download
  `server-<version>-x64-linux` from the laravel/lsp releases, rename it
  to `laravel-lsp` and put it on `PATH`. When the project has a compose
  file with a service that mounts it, PHP runs in that service; else
  the server finds PHP itself. `:lsp-restart` looks for the service
  again.
- **Experimental:** `exp_laravel_routes`: a picker of the project's
  routes (method, URI, name, action) that opens the route's controller
  method. No key is bound.
- `roots-required = true` on a language server entry: it runs only
  where one of its root markers is found.

## [0.11.50] - 2026-11-25 (untagged)

### Fixed

- The rust-analyzer tests check their crate in its own target
  directory instead of the workspace's, so they no longer wait on its
  build lock.

## [0.11.49] - 2026-11-25 (untagged)

### Added

- `tree-guide` color key.

### Changed

- Tree guides in the git status and outline pickers and the inline
  diagnostics' connectors are drawn as thin lines with rounded corners
  instead of box-drawing characters.

## [0.11.48] - 2026-11-25 (untagged)

### Added

- Git status groups drawn as section bars with their icon, color and
  count; the group scrolled into stays pinned at the top; `A-j` / `A-k`
  jump between groups; a selected group header shows the actions that
  apply to it.
- `picker-group` color key.

## [0.11.47] - 2026-11-25 (untagged)

### Added

- `git_log_reword` (`R` in the git log) changes the message of a commit
  on the current branch; later commits are rewritten, the work tree and
  staged changes stay.

## [0.11.46] - 2026-11-25 (untagged)

### Added

- `git_log_files` (`d` in the git log) lists the files a commit changed
  and opens each read-only as it was in that commit, its changes marked
  against the parent.

## [0.11.45] - 2026-11-25 (untagged)

### Added

- `git_log_switch` (`c` in the git log) switches to the branch or tag
  on the commit under the cursor, or detaches `HEAD` there. Several
  refs on the row open a picker of them; a row without one asks
  `detach HEAD at <hash>? (y/n)`.

### Changed

- Switching to a remote branch whose local branch is checked out says
  `already on <branch>` instead of switching to it again.

## [0.11.44] - 2026-11-25 (untagged)

### Added

- PostgreSQL connections, read-only. Named connections live in
  `databases.toml` in the config dir, reloaded as it is saved; `space q
  ,` (`database_config`) opens it, made with a commented example, and
  `space q c` (`database_connect`) picks one to open. Passwords come
  from `~/.pgpass`, the keyring or the prompt, never from the file.
- TLS to servers, checked against the system's or a given CA by
  default; `prefer` for loopback hosts, client certificates.
- The status line of a result shows its connection: `<name> RO`,
  `connecting to <name>…`, or `<name> disconnected`. A lost connection
  connects again on its next statement.
- Rows read as the server prints them, a page of 200 at a time; a
  result not read on for 5 minutes is closed.

## [0.11.43] - 2026-11-25 (untagged)

### Added

- Passwords of database connections, for the engines to come: read from
  `~/.pgpass` (or `$PGPASSFILE`) and `~/.my.cnf`, from the desktop
  keyring where a connection turns it on, else asked for in the
  minibuffer as a secret. `space q k` (`database_forget_password`)
  deletes one from the keyring. No Glyph file holds a password.

### Fixed

- With two windows, a second question of git or ssh waits until the one
  another window shows is answered; it took the answer of the first.

## [0.11.42] - 2026-11-25 (untagged)

### Added

- SQLite files, read-only: `space q f` (`database_open`) opens one,
  `tab` completing the path, `space q i` (`database_statement`) runs a
  statement, its rows shown as tab-separated text; `space q n`
  (`database_more`) reads the next page, `space q x`
  (`database_cancel`) cancels, `space q d` (`database_disconnect`)
  closes the file.
- The drivers run in a helper program, `glyph-db`, installed beside
  `glyph` and started on the first use. Its loss closes the connections
  with one message and touches no document; `space q X`
  (`database_restart`) stops it.

## [0.11.41] - 2026-11-25 (untagged)

### Added

- Default keys: `space t h` toggles the hex view, `space O` starts a
  Glyph on an `ssh://` target, `space R` connects to it again.

### Changed

- The hex view and ssh projects are no longer experimental: they are
  always on. A binary file up to 32 MiB opens as its read-only hex dump
  in place of lossy text, `glyph ssh://…` needs no setting, and recent
  projects on ssh hosts are recorded and listed. `[experimental] hex`
  and `ssh` now warn that no such experimental feature exists.
- Their commands lost the `exp_` prefix: `hex_toggle`, `ssh_connect`,
  `ssh_reconnect`. A `keymap.toml` binding to an old name warns and is
  ignored.

## [0.11.40] - 2026-11-25 (untagged)

### Added

- Language server errors are shown. A go to, hover, rename, code
  action, format or completion you asked for says why it got no answer
  (`typescript-language-server: definition failed: …`, `vls ended
  before answering`); what a server shows, its crash and its failed
  start are said in the minibuffer.
- `space L` (`lsp_messages`, `:lsp-messages`) lists the language
  servers with their state and everything they said: errors, warnings,
  crashes with the last lines of their stderr. `ret` copies a message.
- A mark in the status bar (`LSP!` with `icons = false`) while a
  language server of the file is missing, failed, crashed or stopped,
  or has an error not seen in the list yet.
- Commands that need a language server say what it is doing in place of
  `no language server for this file`: starting, not found, failed,
  crashed or stopped.
- A definition that comes 1 s or more after it was asked, the cursor
  moved, says so.

### Fixed

- A request a server drops because the text changed, or gives up, no
  longer waits for ever, nor does one out as its server ends or is
  restarted.
- With several servers one's empty answer no longer hides another's
  error, nor `no definition found` that Volar's TypeScript server
  failed or ended.
- A `window/showMessageRequest` is answered instead of refused.
- A server writing bytes that are not UTF-8 to its stderr no longer
  stops Glyph from reading it.

## [0.11.39] - 2026-11-25 (untagged)

### Added

- The loader shows the work language servers report, such as indexing,
  loading a project or `cargo check`, with its message and percentage:
  `rust-analyzer: Indexing  3/41 (core)  7%`. A go to definition, hover
  or other request made meanwhile says what it waits for:
  `definition: Initializing JS/TS language features…  12s`.

## [0.11.38] - 2026-11-24 (untagged)

### Added

- A loader at the right end of the minibuffer, in every window and
  over the dashboard and pickers: a spinner, what runs, its seconds
  from 3 s on and `+N` for the others, once background work you wait
  for takes 300 ms. It covers opening, saving, checking and restoring
  files, pasting, formatting, file operations (`copying 3/12`), git
  commands with the progress of push, pull and fetch, project starts
  and switches, language servers starting and what they are asked, and
  a quit or switch waiting for a save.
- Over ssh: the loader and the dashboard show the connection; a failed
  connect keeps its reason on the dashboard; a host that does not
  answer for 5 s is named in the loader and the status bar; a question
  of ssh hidden by an open picker or explorer says so.
- Empty pickers, explorers and previews say `loading…`, and panes of a
  restored session `opening <name>…`, with the file's name in their
  status line.

### Changed

- The messages `push…`, `pull…`, `fetch…`, their progress,
  `committing…`, `switching to <name>…` and `loading history…` are in
  the loader, where no key clears them.
- The `…` after a picker's count is a spinner.

### Fixed

- Over ssh, the file explorer and the file picker opened before the
  connection was there stayed empty or stopped with an error; they
  list once the project is known.

## [0.11.37] - 2026-11-24 (untagged)

### Added

- Paste into the `:` line, search and every other text prompt, git's
  password questions included: `C-v` or `C-V` (Ctrl+Shift+V) pastes
  the system clipboard at the cursor, `C-r` then a register name
  inserts that register, as in insert mode. Pasted text becomes one
  line: a trailing line break is cut, other line breaks and tabs
  become spaces.

## [0.11.36] - 2026-11-24 (untagged)

### Changed

- `git_status` (`space g g`) opens on the row it was last closed on,
  at the same place in the list, for each repository root while Glyph
  runs. A file no longer listed selects its nearest folder or group;
  the query and marks start empty as before.

## [0.11.35] - 2026-11-24 (untagged)

### Added

- **Experimental:** with `[experimental] ssh = true`, projects worked
  in over ssh join the recent projects in `space o` and on the
  dashboard, labelled with their `ssh://` target after a remote icon.
  Picking one starts a new Glyph on that target; a host being down
  never hides it, and `A-d` forgets it. A recent projects file holding
  one is refused by older Glyph builds, which replace it on their next
  write.
- **Experimental:** `tab` in the `exp_ssh_connect` prompt completes
  the host from the `Host` lines of `~/.ssh/config` and
  `/etc/ssh/ssh_config` (following `Include`), the recent remote
  projects and the targets typed before.

## [0.11.34] - 2026-11-24 (untagged)

### Added

- **Experimental:** with `[experimental] ssh = true`, `glyph
  ssh://[user@]host[:port]/path` opens a Glyph whose files live on that
  host, through the system's OpenSSH client and its `~/.ssh/config`.
  Opening, saving, the check for changes on focus, the file picker and
  the explorer work over SFTP; nothing is installed on the server.
  Passwords, passphrases and host-key questions are asked in the
  minibuffer and never stored. Git, language servers, formatting,
  project search and file operations are not available over ssh yet.
- **Experimental:** `exp_ssh_connect` starts a Glyph on an `ssh://`
  target typed in a prompt, and `exp_ssh_reconnect` connects a remote
  Glyph again after its connection was lost.

## [0.11.33] - 2026-11-24 (untagged)

### Added

- **Experimental:** with `[experimental] hex = true`, binary files up
  to 32 MiB open as a read-only hex dump, and `exp_hex_toggle`
  switches a file between text and hex.

## [0.11.32] - 2026-11-24 (untagged)

### Added

- The dashboard names the open project under the version, with its
  git branch when it is in a repository; the branch follows switches
  made in Glyph or outside it while the dashboard is open.

## [0.11.31] - 2026-11-24 (untagged)

### Changed

- Typing in files with many injected parts (long Markdown files, PHP
  and HTML templates with many scripts and styles) is faster: an edit
  moves only the embedded code around it at once, the rest when it
  is next shown or read.

## [0.11.30] - 2026-11-24 (untagged)

### Added

- Markdown: `.md` and `.markdown` files show headings by level, bold,
  italic, strikethrough, code spans, links and their URLs, images,
  quotes, list markers, task boxes and tables in color, bold headings
  and strong text, italic emphasis and quotes. Fenced code is colored
  in its own language (```` ```rust ````, ```` ```ts ````,
  ```` ```rust,ignore ````, ```` ```{.python} ````), HTML blocks and
  tags as HTML, `+++` front matter as TOML. The outline lists the
  headings nested by level, the function text object selects a
  heading's section, the comment one an HTML comment, and the code
  block boxes cover fences, quotes and tables, all without a server.
  `marksman` is the language server when installed (links,
  references, heading completion and rename, broken-link
  diagnostics).

### Changed

- Finding the injected code of a file with thousands of injections is
  faster: 0.4 s became 0.15 s for 1 MB of Markdown.

## [0.11.29] - 2026-11-24 (untagged)

### Fixed

- Go to definition on a Vue component tag such as `<UserAccountBalance`,
  its name in `components:`, its import or its import path reaches the
  component's file when the server cannot: Vetur in Vue 2, and the
  TypeScript server while a Vue 3 project loads. Paths relative to the
  file and `@/`-style aliases of `jsconfig.json` or `tsconfig.json` are
  followed, through folders with an `index` file and barrel files.
- Go to definition, references and workspace symbols no longer jump to
  or list places in files that do not exist; with nothing left the
  editor says `no definition found` (or the kind's message).

## [0.11.28] - 2026-11-24 (untagged)

### Fixed

- Vue 2 files served by Vetur no longer show `Property 'x' does not
  exist` errors in the template for computed properties and methods of
  a component using Vuex's `mapGetters`, `mapState` or `mapActions`:
  Vetur's template expression check is off. Template hover, go to
  definition and the other checks stay.

## [0.11.27] - 2026-11-24 (untagged)

### Fixed

- `make ci` passes again: the dashed underline code no longer trips
  clippy's cast lints and two test asserts are formatted. No change in
  behaviour.

## [0.11.26] - 2026-11-24 (untagged)

### Added

- A `[[language.language-server]]` entry takes `roots`, file names
  marking its own project root in place of the language's, found the
  same way; without a match the server keeps the language's root.

### Fixed

- Vetur (`vls`, Vue before 2.7) starts in a Vue app nested in a larger
  project, where its `vue.config.js`, `jsconfig.json` or
  `tsconfig.json` is, so imports through the app's path aliases such
  as `@/` resolve.

## [0.11.25] - 2026-11-24 (untagged)

### Changed

- Diagnostic underlines are dashed, one dash per character cell like
  the rule beside the cursor's code block, in the severity color.
  Snippet tabstops keep their solid line.

## [0.11.24] - 2026-11-24 (untagged)

### Fixed

- The dashed rule beside the cursor's code block is drawn left of the
  block's box instead of inside it, so it no longer covers the first
  character of a top-level block's rows; there it shows in the gap
  between the gutter's diff column and the text.

## [0.11.23] - 2026-11-23 (untagged)

### Added

- Vue: `.vue` files are highlighted in every block, with the template's
  `{{ … }}` and directive values (`v-if`, `v-for`, `:prop`, `@event`,
  `#slot`) as TypeScript, `<script>` as JavaScript or (`lang="ts"`,
  `"tsx"`) TypeScript, and `<style>` as CSS or (`lang="scss"`) SCSS;
  text objects, outline and indentation follow the blocks. Projects with
  Vue 2.7 or 3 get Volar (`vue-language-server`) together with
  `typescript-language-server`, which reads `.vue` files through
  `@vue/typescript-plugin` and is the same process as the project's
  JavaScript and TypeScript files; Volar's TypeScript requests are
  passed to it. Projects with an older Vue get Vetur's `vls`.
- Several language servers per language: `[[language.language-server]]`
  lists them in priority order (the single table still works).
  Diagnostics, completion and code actions come from all of them;
  hover, signature help, go to, references, rename and symbols from
  the first that has an answer; formatting from the first that formats.
  An entry takes `features` or `except-features` to limit what it is
  used for, and `when-package` / `unless-package` to run only where an
  npm package is, or is not, installed in a matching version (such as
  `vue = "<2.7"`). `:lsp-restart` restarts all of a file's servers.

## [0.11.22] - 2026-11-23 (untagged)

### Added

- Move text: `A-j` / `A-k` (`move_text_down` / `move_text_up`) move
  the lines of each selection down / up, reindented from the syntax
  tree; `A-h` / `A-l` (`move_text_left` / `move_text_right`) move a
  selection inside its line, or dedent / indent the lines of a cursor
  or of selected lines. Selections move with the text, a count repeats
  the move, and a run of moves undoes in one step.

## [0.11.21] - 2026-11-23 (untagged)

### Added

- Search labels: with `search-labels = true` in `config.toml` (off by
  default), `/` and `?` label the visible matches while the pattern is
  typed, and typing a label accepts the search at that match. Labels
  skip the characters that follow a visible match, so those keep
  extending the pattern.

## [0.11.20] - 2026-11-23 (untagged)

### Added

- Node labels: `m n` labels every syntax node around the selection at
  once, smallest first, and typing a label selects that node. `A-i`
  then shrinks back one node at a time, as after pressing `A-o` that
  often. In select mode the other selections stay.

## [0.11.19] - 2026-11-23 (untagged)

### Added

- Breadcrumbs: a row over each pane shows the file's directories, its
  type icon, name and modified mark, then the symbols around the
  cursor with their kind icons. They follow the cursor as you type and
  refresh once typing pauses. Clicking a symbol opens the outline on
  it; clicking the file or a directory opens the explorer there. The
  outline opens at once when the symbols are up to date.
- `breadcrumbs` in `config.toml`: `full` (default), `file` (no
  directories), `symbols` (symbols only) or `off` (no row).

## [0.11.18] - 2026-11-23 (untagged)

### Added

- Colors in a file show a swatch before them: hex, CSS color functions
  and, per language, CSS color names, and colors from the language
  server. `color-preview` in `config.toml` and `color-formats` in
  `languages.toml` set them, `toggle_color_preview` (`space t c`)
  flips them. CSS and SCSS files find every form, HTML all but names.

## [0.11.17] - 2026-11-23 (untagged)

### Added

- Themes and `[colors]` take `inlay-foreground` and
  `inlay-background`, for text shown inside lines that is not part of
  the file.

## [0.11.16] - 2026-11-23 (untagged)

### Added

- `open_diagnostic_docs` (`space K`) opens the documentation link a
  language server gives with a diagnostic; `copy_diagnostic`
  (`space D`) copies the diagnostic under the cursor; the hover popup
  shows the link.

## [0.11.15] - 2026-11-23 (untagged)

### Added

- Diagnostics show inline: the cursor line's on rows under it pointing
  at their column, other lines' after their text; `[diagnostics]` in
  `config.toml` sets each placement's lowest severity,
  `toggle_inline_diagnostics` (`space t d`) flips them.

## [0.11.14] - 2026-11-22 (untagged)

### Added

- **Experimental:** snippets from language servers, behind
  `[experimental] snippets = true` in `config.toml`. Glyph then tells
  servers it takes snippets: completing a function with rust-analyzer
  inserts its arguments as placeholders, the first one selected.
  Typing replaces a placeholder, `tab` and `S-tab` move between them
  (from the last one to the snippet's end), mirrored placeholders
  change together, a choice opens a menu of its options, and variables
  such as `$TM_FILENAME` or `$CURRENT_YEAR` are filled in. Lines after
  the first take the indentation of the line the snippet goes on.
  Leaving the snippet, leaving insert mode or an undo ends it.
  `exp_snippets_next`, `exp_snippets_prev` and `exp_snippets_end` do
  the same from a key of your own. Tabstops are underlined in the new
  `snippet-tabstop` color. Turning the experiment on or off restarts
  running language servers on reload.

## [0.11.13] - 2026-11-22 (untagged)

### Added

- Completion items read like code, colored by the theme's syntax
  colors: with rust-analyzer a method shows `push(&mut self, T)` and a
  field `x: i32`, with the name in the function or property color and
  the types in the type color; gopls, lua-language-server and
  Intelephense items show their signatures the same way. Items of other
  servers have their label colored by kind (function, field, type,
  keyword…). Long signatures cut their parameters first and keep the
  return type. `syntax-completion = false` in `config.toml` restores
  the plain rows.

## [0.11.12] - 2026-11-22 (untagged)

### Added

- Path completion: in insert mode, after `./`, `../`, `~/` or `/dir/`
  the completion menu lists that directory's entries, relative paths
  taken from the document's directory. Picking a folder inserts
  `name/` and lists the next level; dot files show once the name
  starts with `.`. Handy in imports, Markdown links, shell scripts and
  config files. `path-completion = false` in `config.toml` turns it
  off.

## [0.11.11] - 2026-11-22 (untagged)

### Added

- The completion menu also offers words from the open documents, after
  the language server's items, so completion works in files without a
  server too (Markdown, config files, logs, plain text): typing two
  word chars and pausing, or `C-x`, shows them. A word from another
  document shows its file name. `word-completion = false` in
  `config.toml` turns it off.

## [0.11.10] - 2026-11-22 (untagged)

### Fixed

- Editing a file with a lone `\r` line break no longer loses syntax
  colors, until the next parse, on lines the edit did not touch.

## [0.11.9] - 2026-11-22 (untagged)

### Fixed

- Typing, scrolling and cursor blinks spend far less time preparing
  text: Glyph now draws text itself, keeping each line's glyphs
  between frames and updating only what changed (a typed char at 4K
  takes about a fifth of the time it did). What is drawn stays the
  same.

## [0.11.8] - 2026-11-22 (untagged)

### Added

- Benchmarks of drawing text after a typed char, a cursor move, a
  cursor blink, scrolling, two panes and the command palette, with
  four ways of preparing it: as today, skipping text that did not
  change, splitting it finer, and keeping each line's glyphs between
  frames.

## [0.11.7] - 2026-11-19 (untagged)

### Fixed

- Typing with code blocks on is fast again: each document keeps where
  its blocks start and end across edits, finding again only the part
  an edit or a new parse can change, and text without a grammar keeps
  each line's indent, so the frame after a key no longer rescans the
  screen's lines. What is drawn stays the same.

## [0.11.6] - 2026-11-19 (untagged)

### Fixed

- Code block boxes, row backgrounds and the current line cost the GPU
  about a third less to draw: the renderer blends them into one
  opaque color per area before drawing, so each pixel is written once
  instead of once per box over it. A 4K frame on a low-end GPU draws
  in about 1.6 ms instead of 2.4 ms; nothing looks different.

## [0.11.5] - 2026-11-19 (untagged)

### Added

- Benchmarks of what code blocks cost a typed key and the frame
  after it, and of ways to keep them across edits instead of
  finding them again (`code_blocks_edit_*`, `edges_*` in the `frames`
  bench); no change to the editor.

## [0.11.4] - 2026-11-19 (untagged)

### Added

- Benchmarks of what code block boxes cost the GPU to draw and of
  ways to draw them cheaper (`blocks_4k`, `blocks_1080p` in the
  `typing` bench); no change to the editor.

## [0.11.3] - 2026-11-19 (untagged)

### Fixed

- Drawing a frame takes about half the CPU time it did, and a wheel
  notch with soft wrap on about a sixth: each pane works out its rows
  once per frame instead of nine times, reading its lines' lengths in
  one pass over the text and measuring each wrapped line once.

## [0.11.2] - 2026-11-19 (untagged)

### Changed

- The git status picker shows the changed files as a tree per group:
  `Conflicts`, `Staged`, `Changes` and `Untracked` header rows with
  their counts, the files under their folders with file type icons, a
  chain of single folders as one row (`crates/glyph-editor/src`). A
  file with staged and unstaged changes has a row in `Staged` and one
  in `Changes`, each with its own letter and diff preview; a rename's
  old path shows after its name. `A-h` / `A-l` / `A-H` / `A-L` and
  `ret` on a folder or header fold it, kept per repository while Glyph
  runs. `A-s`, `A-u` and `ret` on a folder or header row act on every
  file under it. A query matches the files' paths and shows their
  folders dim.

### Fixed

- A tree picker (the outline, the git status picker) resumed with a
  query no longer shows `…` after its rows came.

## [0.11.1] - 2026-11-19 (untagged)

### Added

- File type icons with `icons = true`: the explorer shows a folder
  icon for directories and an icon per file type (Rust, TOML, YAML,
  JSON, Markdown, shell, Python, JavaScript, TypeScript, Go, C, git,
  Docker, Makefile, images, archives, lock files, licenses, …) in its
  language's color; the Files, Buffers, Grep, Jumps, Marks, Git
  status and references / definitions pickers show the same icon
  before each path. The colors are the new theme keys `file-icon` and
  `file-icon-<group>` (`file-icon-rust`, `file-icon-config`, …). With
  `icons = false` rows look as before.
- The bundled icon face adds the Nerd Fonts Seti-UI and Devicons
  blocks (MIT), about 400 KB more in the binary.

## [0.11.0] - 2026-11-19 (untagged)

### Changed

- **Breaking:** theme keys `picker-border` and `popup-border` are
  replaced by one `border` key (default `#43454a`), the 1 px line
  around the picker, the docks and the popups. Configs and themes
  setting the old keys must use `border`.
- Docks are framed by a 1 px `border` line on all four sides, with
  8 px rounded corners towards the panes, instead of a 1 px
  `separator` line on the pane side. A dock is 1 px larger per axis,
  so its list keeps its rows and columns.

## [0.10.1] - 2026-11-19 (untagged)

### Added

- Theme key `picker-border` (default `#43454a`): the 1 px line around
  the picker's box.

### Changed

- The picker box is 80 % of the window's width and height, with no
  cap on wide windows, and is drawn with 8 px rounded corners inside a
  1 px `picker-border` line.

## [0.10.0] - 2026-11-19 (untagged)

### Changed

- **Breaking:** picking a project on the dashboard or in the project
  picker (`space o`) switches this Glyph to it in the same window
  instead of starting a second Glyph: the session of the project left
  is saved, its files and other windows close, and the picked
  project's session comes back (or the dashboard shows). Modified
  files refuse the switch, as they refuse a quit. When the project is
  already open in another Glyph, that one opens a window and this one
  quits.
- `C-o` on a project (dashboard and project picker, hint `new window`)
  and a `ctrl`+click on a dashboard project open it in a new window as
  before; this Glyph now stays open after that.

## [0.9.8] - 2026-11-19 (untagged)

### Changed

- Code blocks nested deeper than four walk the tints back instead of
  starting over: depths go 1 2 3 4 3 2 1 2 …, so a fifth-level block
  is one step from its parent instead of dropping to the faintest tint.

## [0.9.7] - 2026-11-19 (untagged)

### Changed

- The gray code block tints in Dark are further apart, so each depth
  stands out from the next: `code-block-1` to `code-block-4` default
  to `#a8adb8` at 4, 9, 15 and 22 % (were 5, 9, 12 and 16 %).

## [0.9.6] - 2026-11-19 (untagged)

### Changed

- Code blocks in Dark are tinted in cool grays, each depth lighter
  than the one around it, instead of blue, yellow, mauve and teal:
  `code-block-1` to `code-block-4` default to `#a8adb8` at 5, 9, 12
  and 16 %. Nesting reads as elevation and no longer competes with
  syntax colors.

## [0.9.5] - 2026-11-19 (untagged)

### Changed

- Sibling code blocks no longer touch: consecutive blocks of one depth
  (two functions in a row) and an `if` block with its `} else {` block
  are parted by a quarter line in the tint of the block around them,
  or the background at the top level, each box with its own rounded
  corners. The `if` block now ends above the `} else {` line. Files
  with many sibling blocks show a few rows fewer per screen.
- The rule beside the cursor's block has longer dashes with shorter
  gaps, and `code-block-scope` defaults to `#868a91` (was `#6f737a`),
  lighter on the block tints.

## [0.9.4] - 2026-11-19 (untagged)

### Fixed

- Code block boxes show rounded corners: the radius is 8 px (it was 4,
  which read as square), smaller only on small fonts. Boxes that end
  with the document round their bottom corners, and a box scrolled
  partly out of the text area keeps the rounded part that shows.

## [0.9.3] - 2026-11-19 (untagged)

### Added

- Calls have their own highlight names: `function.call` for a called
  function and `function.method.call` for a called method, apart from
  definitions (`function`, `function.method`), in Rust, Go, Python,
  Lua, PHP, JavaScript, TypeScript, TSX, CSS and SCSS. Themes without
  these keys color calls as before.
- The `dark` theme draws calls in the text color and declarations in
  blue, as the JetBrains scheme.

## [0.9.2] - 2026-11-19 (untagged)

### Added

- Theme `[syntax]` entries can set bold and italic: a value is a color
  or an inline table `{ color, bold, italic }`, for example
  `constant = { color = "#c77dbb", italic = true }`. Styled text draws
  in the bundled JetBrains Mono Bold, Italic and Bold Italic faces, or
  in the faces of the configured `font-family`.
- The `dark` theme draws constants and doc comments in italic.

## [0.9.1] - 2026-11-19 (untagged)

### Security

- `trash` 5.4.0 writes the trash's deletion date with `jiff`, dropping
  the unmaintained `chrono` (RUSTSEC-2026-0543).

## [0.9.0] - 2026-11-19 (untagged)

### Changed

- **Breaking:** The default theme is `dark`, after the JetBrains New
  UI Dark editor scheme: background `#1e1f22`, text `#bcbec4`, keywords
  `#cf8e6d`, functions `#56a8f5`, strings `#6aab73`, numbers
  `#2aacb8`, fields and constants `#c77dbb`. Types, modules, operators,
  punctuation and parameters draw in the text color. A theme file or
  `[colors]` table missing a key takes Dark's color for it.

### Removed

- **Breaking:** The built-in `catppuccin-mocha` theme. A config naming
  it gets `dark` with a message; a copy of the old file in `themes/`
  brings it back.

## [0.8.4] - 2026-11-18 (untagged)

### Changed

- Code blocks have room above their first line and below their last:
  a gap a quarter line high per block where blocks start and end, at
  most half a line between two rows. With code blocks on, a screen
  shows a few rows fewer, and lines below shift a little when typing
  opens or closes a block. Scrolling keeps the cursor and its
  scroll-off on screen with the gaps counted; a click in a gap goes to
  the line below.

## [0.8.3] - 2026-11-18 (untagged)

### Changed

- Code blocks run to the text area's right edge, one cell in per
  depth, instead of ending past the code; on a presented frame they
  cost about as much either way.
- Code block boxes have more room around the code (a cell before the
  indent, half a cell inside the box around them) and rounded
  corners.
- New default code block tints that tell depths apart: blue
  `#89b4fa24`, yellow `#f9e2af17`, mauve `#cba6f724`, teal `#94e2d517`
  (was blue, mauve, teal and peach at 7 %). Themes that set
  `code-block-1` to `code-block-4` keep their colors.
- The rule beside the cursor's block is a 2 px dashed line instead of
  a solid 1 px one.

## [0.8.2] - 2026-11-18 (untagged)

### Added

- `gutter-background` theme key: the gutter of every view, the git
  log's graph included, has its own fill, Mocha mantle `#181825` by
  default. Themes that leave it unset get the default.

### Changed

- The gutter has room between its parts: 8 px, the sign, one cell,
  the line numbers, one cell, the diff bar, one cell before the text.
  It is about two cells wider; with line numbers off, one cell wider.
- Line numbers are brighter (overlay0 `#6c7086` instead of surface1
  `#45475a`), so they read on the tinted gutter.

## [0.8.1] - 2026-11-16 (untagged)

### Added

- Injections: code of one language inside another is parsed and
  highlighted in its own language. PHP files color their HTML, and
  HTML its `<script>` (JavaScript, TypeScript with `lang="ts"`, JSON
  for JSON types), `<style>` (CSS, SCSS with `lang="scss"`) and
  `style` attributes. Text objects, `expand` / `shrink`, indentation
  and the outline work inside the injected code. Typing reparses only
  the injected blocks it touches.
- HTML (`html`, `htm`), CSS (`css`) and SCSS (`scss`) out of the box:
  highlighting, text objects, indentation, outline and code blocks,
  with `vscode-html-language-server` and `vscode-css-language-server`
  as their language servers.

## [0.8.0] - 2026-11-16 (untagged)

### Changed

- **Breaking:** `toggle_soft_wrap` moves from `space w` to `space t w`
  and `toggle_code_blocks` from `space i` to `space t b`, under the
  new toggle prefix `space t`.

## [0.7.11] - 2026-11-16 (untagged)

### Added

- Go, Python, Lua, PHP, JavaScript (with JSX) and TypeScript (with
  TSX) out of the box: highlighting, indentation (Python's `:` blocks,
  Lua's `then` … `end`), text objects including `k` / `v`, the outline
  without a server and code blocks. Built-in languages `go`, `python`,
  `lua`, `php`, `javascript`, `javascriptreact`, `typescript` and
  `typescriptreact` start `gopls`, `pyright-langserver`,
  `lua-language-server`, `intelephense` and
  `typescript-language-server` when they are installed.
- Theme keys `module` and `tag` in Catppuccin Mocha.

### Changed

- Languages with the same language server settings share one server
  process per project: JavaScript, JSX, TypeScript and TSX files of a
  project talk to one `typescript-language-server`. Changing one
  language's server settings moves its files to a server of their own.

## [0.7.10] - 2026-11-16 (untagged)

### Added

- More text objects after `m i` / `m a`: `i` indentation block (around
  adds the header line and a closing `}` or `end` line), `q` the nearest
  quote pair of any kind, `s` subword (a part of `camelCase`,
  `snake_case` or `kebab-case`; around keeps one `_` or `-`), `n`
  number literal (around adds the sign and type suffix), `u` URL, `x`
  HTML/XML element. Repeating `i`, `q` or `x` on its result selects the
  enclosing one.
- Syntax objects `k` and `v`: the key and value of a pair, assignment,
  `let`, `const` / `static`, struct field or field initializer (Rust)
  and of JSON and TOML pairs. Around takes the key up to the value, or
  the value with the `,` or `;` after it.

## [0.7.9] - 2026-11-16 (untagged)

### Added

- Label jump: `g w` and the first two characters of a place on screen
  mark every match in the window's views with a label; typing the label
  jumps there (`space` / `backspace` show more labels). The labels show
  dimmed after the first character, the nearest match is jumped to at
  once when the rest fit in keys that do nothing on their own, and
  `g w ret` repeats the last pair. In select mode it extends the
  selection; `C-o` goes back.
- `jump-labels` in `config.toml` sets the label characters, home row
  first; theme colors `jump-label`, `jump-label-background`,
  `jump-label-preview` and `jump-target`.

## [0.7.8] - 2026-11-16 (untagged)

### Added

- Page moves: `C-f` / `pagedown` and `C-b` / `pageup` scroll a page
  (two rows of overlap), `C-d` and `C-u` half a page; the cursors move
  with the text and a count multiplies. `pagedown` and `pageup` work in
  insert mode too.
- Screen motions: `g t`, `g c` and `g b` go to the top, middle and
  bottom line on screen (a count on `g t` / `g b` counts lines from
  that edge), `g s` to the first non-blank character of the line.
- `A-.` (`repeat_last_motion`) repeats the last `f` `t` `F` `T`,
  `] p` `[ p`, `m i` or `m a` with its character and count.

## [0.7.7] - 2026-11-15 (untagged)

### Changed

- Code block boxes end two cells past the widest line on screen (at
  least 100 columns) instead of at the window's right edge, so they
  cost far less to draw on wide screens. In windows narrower than 100
  columns they look as before.

## [0.7.6] - 2026-11-15 (untagged)

### Added

- Code blocks: every multi-line block of a document (a function body,
  an `impl`, a `match`, a long argument list) is tinted by its nesting
  depth, four colors cycling, and the block holding the cursor gets a
  thin rule down its left edge in the focused view. Rust, JSON and
  TOML take their blocks from the syntax tree, other files from
  indentation. On by default: `code-blocks` in `config.toml`, and
  `space i` (`toggle_code_blocks`) turns them off or on; the colors
  are `code-block-1` to `code-block-4` and `code-block-scope`.

## [0.7.5] - 2026-11-15 (untagged)

### Added

- Soft wrap: with `soft-wrap = true` in `config.toml` or after
  `space w` (`toggle_soft_wrap`), a line wider than its view shows on
  several rows, broken after the last space that fits, else at any
  grapheme. `j` / `k` and the wheel move by rows, keeping the cursor's
  x; the gutter numbers a line on its first row and the scrollbar
  counts lines. Off by default; sideways scrolling is off while on.

## [0.7.4] - 2026-11-15 (untagged)

### Added

- Horizontal scroll: a view follows its cursor sideways with 3 cells
  of room, so a cursor past the right edge of a long line is shown.
  A tilt wheel, Shift with the wheel and touchpads scroll sideways; a
  horizontal scrollbar shows over the text's bottom while a drawn line
  is wider than the pane, and its thumb drags. A drag held past the
  left or right edge scrolls sideways.

## [0.7.3] - 2026-11-15 (untagged)

### Added

- Install: `make install` puts Glyph in `~/.local`, `make release` and
  `sudo make install-system` in `/usr/local`, with a desktop entry and
  icon; `make uninstall` and `make uninstall-system` remove it.
- An Arch package, `glyph-git`, from `packaging/arch/PKGBUILD`.
- The window's Wayland app id is `glyph`, so task bars show its icon.

## [0.7.2] - 2026-11-15 (untagged)

### Added

- `line-height` in `config.toml`: the height of a line as a factor of
  `font-size`, 1.0 to 2.0, default 1.2.

## [0.7.1] - 2026-11-15 (untagged)

### Added

- Config reload: saving `config.toml`, `keymap.toml`, `languages.toml`
  or the theme file applies it at once, and `:config-reload` reloads
  them; a bad file keeps the last good settings. Language servers whose
  settings changed restart.
- `:theme <name>` switches the theme until the next config reload;
  `tab` completes theme names.

### Fixed

- `:lsp-restart` on a running server left the old server process
  running and a worker thread busy.

## [0.7.0] - 2026-11-15 (untagged)

### Added

- `dashboard-on-last-close` in `config.toml`; `false` keeps the empty
  scratch after closing the last buffer.

### Changed

- **Breaking:** closing the last open buffer (`:bc`, a tab's middle
  click, the buffer picker, a commit closing its message) shows the
  start dashboard instead of an empty scratch.

## [0.6.1] - 2026-11-15 (untagged)

### Added

- Linked windows: several windows on one project share the open
  documents, their text and undo, language servers, git, registers,
  marks and histories; each window keeps its own views, mode, prompt,
  picker, explorer and docks. `new_window` (`C-w n`, `C-w C-n`,
  `:new-window`) opens one showing the focused document.
- Starting `glyph` in a project a running Glyph owns opens a window in
  that Glyph instead, with the files given; so does picking a project
  that is open in another Glyph.
- With two or more windows the minibuffer shows a windows icon and this
  window's number of the count (`[1/2]` with `icons = false`).
- Sessions save and restore every window.

### Changed

- Closing a window, or `:quit` on its last view, closes only that
  window while another is open; on the last window both quit as
  before.
- Picking this Glyph's own project in the project picker opens a
  linked window instead of starting another Glyph; with only the
  scratch open it just closes the dashboard.
- The saved workspace has a new shape; one saved by an earlier version
  is not restored, is reported once and is replaced on the next save.

## [0.6.0] - 2026-11-15 (untagged)

### Added

- Every built-in command has a default key. Git sits under
  `space g`: `c` / `C` commit / amend, `f` fetch, `p` / `P` pull /
  push, `x` stop the sync, `b` / `B` switch / create a branch, `s` /
  `u` / `r` stage / unstage / revert hunks, `d` show changes inline,
  `o` `t` `O` `T` `m` resolve conflicts (ours, theirs, both, both
  reversed, base), `ret` / `A` continue / abort; `m g` selects hunks.
- A `[git-log]` keymap table for the git log's own keys, looked up
  first while the focused view shows the log: `ret` details, `y` copy
  hash, `r` refresh, `p` / `P` go to / filter by a branch or tag, `o`
  order. The command palette shows them marked `(git log)`.
- `] x` / `[ x` next / previous conflict, `] b` / `[ b` next /
  previous tab, `space x` close the document, `space Y` copy its
  location, `space =` format the document, `space h` dashboard,
  `space J` add the selection to the jump list, `C-w` with arrows
  moves between views.
- Insert mode: `C-space` asks for completions (`C-x` stays), `C-k`
  shows the signature.
- `C-n` / `C-p` move in panels, the panel filter and the dashboard,
  as in pickers.
- `docs/keymap.md` lists every default key and the fixed keys of
  pickers, the explorer, popups and prompts.

### Changed

- **Breaking:** `space g` is the git prefix: the status picker moved
  from `space g` to `space g g`, the git log from `space G` to
  `space g l`.
- **Breaking:** next / previous location moved from `] q` / `[ q` to
  `] l` / `[ l`, matching `space l`.

## [0.5.32] - 2026-11-15 (untagged)

### Added

- The file explorer shows each file's and directory's git state,
  opened or not: an icon (or with `icons = false` a letter: `M`
  changed, `R` renamed, `A` added, `?` untracked, `D` deleted, `U`
  conflicted) after the name, which takes the state's color. A
  directory shows the strongest state of the files under it. The
  marks follow saves, file operations, focus and git commands.

## [0.5.31] - 2026-11-15 (untagged)

### Added

- Default keys for the explorer, the symbol pickers and git, as in
  Helix: `space e` the file explorer at the project root, `space E` in
  the focused file's directory, `space s` the symbol outline, `space S`
  workspace symbols, `space g` the git status picker, `space G` the git
  log, `] g` / `[ g` the next / previous change, `] G` / `[ G` the last
  / first.

### Changed

- The file explorer, git (status, commit, push, pull, fetch, branches,
  conflicts), git diff signs, hunks and inline changes, the git log and
  the symbol pickers are no longer experimental: they are always on, the
  branch shows in the status line, the diff column in the gutter, the
  dashboard has its File explorer row and the `@` and `#` prefixes work
  in the file picker. `[experimental] explorer`, `git`, `git_diff`,
  `git_log` and `symbols` now warn that no such experimental feature
  exists.
- Their commands lost the `exp_` prefix and take Helix's name where
  Helix has the command: `file_explorer`,
  `file_explorer_in_current_buffer_directory`, `symbol_picker`,
  `workspace_symbol_picker`, `goto_next_change`, `goto_prev_change`,
  `goto_first_change`, `goto_last_change`, `git_select_hunk`,
  `git_stage_hunk`, `git_unstage_hunk`, `git_revert_hunk`,
  `git_diff_toggle`, `:explorer-move`, `:explorer-copy`,
  `:explorer-delete`, `:explorer-new`, `:git-add`, `:git-unstage`, and
  the other `exp_git_…` commands without `exp_` (`git_status`,
  `git_commit`, `git_log`, …). Commit, push, pull, switch, conflict and
  hunk staging commands stay without a default key. A key bound to an
  old `exp_` name warns and is ignored.

## [0.5.30] - 2026-11-15 (untagged)

### Added

- Project grep: `space /`, the palette or `:grep [text]` search the
  text of every file the file picker lists, again as you type. Plain
  text with smart case by default; `A-r` regex, `A-c` case sensitive,
  `A-w` whole word, shown in the title. Rows show the path, line and
  column and the line with the match marked; the preview shows the
  match in its file. Unsaved changes of open files are searched, binary
  files skipped, at most 10 000 matches. `ret` goes there with one jump
  back, `C-v` / `C-s` in splits, marked rows open several, `C-q` sends
  them to Locations. `A-f` freezes the results to narrow them by fuzzy
  matching on path and text, and back. `space .` searches again.
- Quick-open prefixes in the file picker (`space f`): `>` commands, `/`
  grep, `:` go to a line of the focused file, `?` the list of prefixes,
  and `@` outline and `#` workspace symbols while their experiments are
  on. `backspace` at the start goes back to files; `\>name` finds a
  file starting with `>`.
- Field filters in every picker: a query word `%path:src` matches one
  column only, `!%path:test` drops its matches, so `%doc:register`
  finds palette commands by their doc. An unknown column says which
  exist.

## [0.5.29] - 2026-11-15 (untagged)

### Changed

- **Experimental:** `exp_symbols` opens the outline in the centered
  picker box with a preview pane of the selected symbol, as the other
  pickers; `A-p` toggles it. Moving through the list no longer moves
  the view behind; `ret` goes to the symbol with one jump back.

## [0.5.28] - 2026-11-15 (untagged)

### Added

- **Experimental:** `exp_symbols` (experiment `symbols`): the focused
  file's symbols as an outline in a box at the right, with guides,
  fold markers, kind icons in their syntax colors, details such as
  signatures and types, and line numbers. The view behind shows each
  symbol as you move through the list; `esc` puts it back, `ret`
  stays there with one jump back. `A-h` / `A-l` fold and unfold,
  `A-H` / `A-L` all; typing keeps the matches' parents as dim rows,
  and words like `@fn` or `!@field` filter by kind. The symbols come
  from the language server, else from the file's syntax tree (Rust,
  JSON, TOML).
- **Experimental:** `exp_symbols_workspace`: searches the symbols of
  the whole workspace through the language server as you type, with
  a preview of each place.

## [0.5.27] - 2026-11-14 (untagged)

### Fixed

- Each redraw no longer moves every shaped line on screen in and out of
  the text renderer: lines are drawn from where they are kept, which
  takes about a fifth off the time to prepare a typing frame at 4K.

### Removed

- The benchmark of ways of handing the shaped lines to the text
  renderer, now that the renderer uses the way it measured fastest.

## [0.5.26] - 2026-11-14 (untagged)

### Added

- Benchmarks of the renderer's per-frame upload: scenes of a single
  item, the typing frame split by kind of item, one buffer write, and
  ways of handing the shaped lines to the text renderer.

## [0.5.25] - 2026-11-14 (untagged)

### Fixed

- Moving, deleting or selecting inside a grapheme cluster longer than
  4 KiB (thousands of combining marks on one letter) no longer stalls:
  such a cluster is stepped through in pieces of about 4 KiB, and a long
  run of flag letters past its first 4 KiB in single letters (a step in
  a 10 MB cluster: about 0.1 ms instead of 100 ms). Ordinary text keeps
  its clusters as before.

## [0.5.24] - 2026-11-14 (untagged)

### Fixed

- Typing in a picker over a long list ranks each key about three times
  faster: a query that extends the last one scores only its matches and
  the items listed since, and lists from 20 000 items are scored on up
  to 8 threads (one key on 100 000 files: about 4 ms instead of 14 ms;
  on 1 000 000: about 35 ms instead of 130 ms).

## [0.5.23] - 2026-11-14 (untagged)

### Fixed

- A typed char redraws a 4K editor pane in about half the time: its
  visible lines are read from the text in one pass instead of looked up
  one by one, and search hits, selections and diagnostics find their
  lines without a lookup (the panes' text lines in about 40 µs instead
  of 190 µs; 100 000 search hits in the document add at most 40 µs to
  the frame instead of 190 µs).

## [0.5.22] - 2026-11-14 (untagged)

### Fixed

- Typing with search hits shown no longer maps every hit on each key:
  the edits are kept and applied only to the hits a pane draws (one
  typed char with 100 000 hits: 14 µs instead of 2.1 ms).

## [0.5.21] - 2026-11-14 (untagged)

### Changed

- Formatting results are diffed about 1.4x faster (`similar` 3.2.1:
  3.4 ms instead of 4.9 ms for 100 changed lines in 10 000); the
  changed words of git hunks take about as long as before.

## [0.5.20] - 2026-11-14 (untagged)

### Fixed

- GPU: a texture leak when the window surface returns no frame, and a
  use after free of a mapped buffer when the GPU device is lost
  (`wgpu` 30.0.2).
- Syntax trees: error nodes, cursor walks over large nodes and symbol
  lookups follow `tree-sitter` 0.27.2's fixes.

### Changed

- Dependencies updated within their versions: `toml` 1.2.1,
  `toml_edit` 0.25.19, `trash` 5.3.0 and their transitive packages.

## [0.5.19] - 2026-11-14 (untagged)

### Changed

- Glyph is built with Rust 1.100.0 and needs it as its minimum Rust
  version.

## [0.5.18] - 2026-11-14 (untagged)

### Fixed

- Typing in a highlighted file no longer highlights every visible line
  again on each key and again when the new syntax tree arrives: only
  the edited lines and the lines whose syntax changed are highlighted
  anew, and the replaced tree is freed off the frame.

## [0.5.17] - 2026-11-14 (untagged)

### Fixed

- Text inside two highlighted nodes that start above the screen, such
  as a string spanning lines in an attribute, keeps its colors when
  scrolled to the top line instead of taking the outer node's.

## [0.5.16] - 2026-11-14 (untagged)

### Added

- Benchmarks for typing with many search hits, highlighting after a
  typed char, picker ranking as a query is typed over up to a million
  rows, the typing frame split by component, and grapheme steps that
  look a bounded number of chars ahead.

## [0.5.15] - 2026-11-14 (untagged)

### Fixed

- Frames with two or more panes showing highlighted text no longer
  compute the highlights again for every pane on every frame.
- Frames with thousands of cursors or selections no longer cost time
  for the ones off screen, and each line's cursor positions are worked
  out once instead of once per cursor or selection on it.

## [0.5.14] - 2026-11-14 (untagged)

### Added

- `:profile` shows how long frames took from key to present, with the
  frame count and build kind, and writes per-phase and per-job timings
  to the log.
- `make profile` records a release build of Glyph under `perf`;
  `make profile-report` opens the recording.
- `make bench-check` runs the typing latency bench against budgets and
  fails when a case is over.

## [0.5.13] - 2026-11-14 (untagged)

### Added

- **Experimental:** merge conflicts are shown inline with commands to
  take ours, theirs, both or the base (`exp_git_conflict_*`); saving a
  file without conflicts stages it; `exp_git_continue` and
  `exp_git_abort` finish or abort a merge, rebase, cherry-pick or
  revert.

## [0.5.12] - 2026-11-14 (untagged)

### Fixed

- The rename prompt takes text from an input method.

## [0.5.11] - 2026-11-14 (untagged)

### Added

- **Experimental:** `exp_git_switch` and `exp_git_branch_create`; the
  status line shows the current branch.

## [0.5.10] - 2026-11-14 (untagged)

### Added

- **Experimental:** `exp_git_push`, `exp_git_pull` (fast-forward only)
  and `exp_git_fetch`, with password and passphrase prompts in the
  minibuffer; `exp_git_cancel` stops them. A password is typed hidden,
  behind a lock, as on a terminal.

## [0.5.9] - 2026-11-14 (untagged)

### Added

- `make test-health` times the checks, runs the tests ten times under
  load and reports flaky and slow tests.

### Changed

- `make ci` formats the code before checking it, fails on a stale
  `Cargo.lock`, and builds dependencies optimized, so the tests run
  faster.

## [0.5.8] - 2026-11-14 (untagged)

### Fixed

- A formatter timeout test no longer fails at random under load.

## [0.5.7] - 2026-11-14 (untagged)

### Fixed

- **Experimental:** staging or unstaging hunks could leave lines
  behind, or take a neighbour's, when the file repeats lines near the
  change; a hunk's staged state and revert could be wrong there too.

## [0.5.6] - 2026-11-14 (untagged)

### Added

- **Experimental:** `exp_git_commit` and `exp_git_commit_amend` open a
  commit message; saving it commits.

## [0.5.5] - 2026-11-14 (untagged)

### Added

- **Experimental:** `[experimental] git = true` adds `exp_git_status`,
  a picker of changed files with their diff previewed that stages and
  unstages them (`A-s`, `A-u`, on marked rows too), and `:exp_git_add`
  / `:exp_git_unstage` by glob.

## [0.5.4] - 2026-11-14 (untagged)

### Added

- **Experimental:** `exp_git_diff_stage_hunk` and
  `exp_git_diff_unstage_hunk` stage and unstage the changes under the
  selections.

## [0.5.3] - 2026-11-14 (untagged)

### Added

- **Experimental:** `exp_git_diff_toggle` shows the file's changes
  inline: old lines above the new, changed words marked. Theme keys
  `diff-added-background`, `diff-added-word`,
  `diff-deleted-background` and `diff-deleted-word` color them.

## [0.5.2] - 2026-11-14 (untagged)

### Changed

- Views can show read-only rows between lines (used by the upcoming
  inline git changes).

## [0.5.1] - 2026-11-14 (untagged)

### Added

- **Experimental:** `git_diff` adds commands to go to, select and revert
  changed hunks (`exp_git_diff_next_hunk`, `exp_git_diff_prev_hunk`,
  `exp_git_diff_first_hunk`, `exp_git_diff_last_hunk`,
  `exp_git_diff_select_hunk`, `exp_git_diff_revert_hunk`).

## [0.5.0] - 2026-11-14 (untagged)

### Changed

- **Breaking:** the default `font-size` is 11.5 (was 14) and line height
  is 1.2 × the font size (was 1.43).

## [0.4.16] - 2026-11-13 (untagged)

### Added

- `copy_location` copies `path:line` of each selection, relative to the
  repository root.

## [0.4.15] - 2026-11-13 (untagged)

### Added

- **Experimental:** `git_diff` shows added, changed and deleted lines in
  the gutter and on the scrollbar, hollow when staged; colors
  `diff-added`, `diff-changed`, `diff-deleted`.

## [0.4.14] - 2026-11-13 (untagged)

### Added

- **Experimental:** `git_diff` computes the changed lines of each file
  against `HEAD` and the index.

## [0.4.13] - 2026-11-13 (untagged)

### Added

- **Experimental:** `[experimental] git_log = true` adds a read-only
  git log with a drawn commit graph (`exp_git_log`), a branch and tag
  picker to jump to or filter by a ref, a details popup and copying
  hashes.

## [0.4.12] - 2026-11-13 (untagged)

### Added

- Commit graph layout for the upcoming git log: commits read from
  `git log`, laid out in lanes with the current branch straight on the
  left, one color per branch and long lines cut with arrows.

## [0.4.11] - 2026-11-13 (untagged)

### Added

- The renderer draws anti-aliased lines, curves, circles, rings and
  rounded boxes, crisp at any scale, for the upcoming git log graph.

## [0.4.10] - 2026-11-13 (untagged)

### Added

- **Experimental:** `[experimental] git_diff = true` reads the git
  repository of opened files in the background, also after git
  commands run outside Glyph, for upcoming diff signs; a message says
  when `git` is missing.

## [0.4.9] - 2026-11-13 (untagged)

### Fixed

- `make ci` passes again: the clippy warnings in the file operations
  and panels code are fixed, with no change in behaviour.

## [0.4.8] - 2026-11-13 (untagged)

### Added

- Panels and docks: a left, a right and a bottom dock beside the
  views, each holding panels as tabs. `space [`, `space ]` and
  `space -` show or hide them, `C-w h` / `C-w j` / `C-w l` at the
  window's edge move into an open dock and back, `C-w >` / `C-w <` /
  `C-w +` / `C-w -` resize the focused or last focused dock, and a drag
  on a dock's edge resizes it. Open docks, their sizes and the
  focused panel come back with the session.
- The Problems panel (`space d`, `:problems`): every diagnostic of the
  open files, grouped by file, live; moving the selection shows the
  place, `ret` goes there.
- The Locations panel (`space l`, `:locations`): `C-q` in the jumps,
  marks and references-style pickers keeps the marked rows, else every
  matched row; `] q` and `[ q` step through them and they follow
  edits.
- Panel keys in a `[panel]` keymap table (`j`, `k`, `g g`, `G`, `C-d`,
  `C-u`, `l`, `h`, `ret`, `/` to filter, `tab`, `q`, `esc`); keys it
  leaves unbound run only commands that do not edit text.
- A `[panels]` table in `config.toml`: `left-size`, `right-size`,
  `bottom-size`, `problems` and `locations` (the dock each panel is
  in) and `preview-panel-selection`.
- The `panel-background` color.

## [0.4.7] - 2026-11-13 (untagged)

### Added

- **Experimental:** with `[experimental] explorer = true`, the file
  explorer creates, renames, copies, moves and trashes files and
  directories, `exp_explorer_move`, `exp_explorer_copy`,
  `exp_explorer_delete` and `exp_explorer_new` do the same for the
  focused file, open buffers follow their files and language servers
  are told about renames. The `explorer-error` color draws a name that
  cannot be used.

## [0.4.6] - 2026-11-13 (untagged)

### Added

- **Experimental:** with `[experimental] explorer = true`, the start
  dashboard lists `e` File explorer.

## [0.4.5] - 2026-11-13 (untagged)

### Added

- **Experimental:** with `[experimental] explorer = true`,
  `exp_explorer` and `exp_explorer_root` open a file explorer over the
  panes: one directory at a time, `/` to filter, `tab` to search below
  it, `v` to preview, marks for open files and diagnostics. The
  `explorer-dir` color draws its directories.

## [0.4.4] - 2026-11-13 (untagged)

### Added

- Nerd Font icons for diagnostics, modified and read-only marks,
  completion kinds and recent projects, from a bundled icon font;
  `icons = false` keeps the text marks.

## [0.4.3] - 2026-11-13 (untagged)

### Changed

- The picker previews a closed file at once and colors it when its
  parse ends; moving to another row or closing the picker stops the
  parse, so the next preview no longer waits behind a big file.

## [0.4.2] - 2026-11-13 (untagged)

### Changed

- Benchmarks of the picker preview: decode, rope, parse and first-frame
  highlights of Rust, JSON and TOML files from 16 KiB to 1 MiB, a parse
  that can be stopped while it runs, and a replay of walking down a
  picker list under six ways of answering previews.

## [0.4.1] - 2026-11-13 (untagged)

### Added

- Glyph lists every experimental feature in `config.toml`: at start it
  creates the file when there is none and adds each experiment missing
  from `[experimental]` as `name = false` with a one-line description
  above it, keeping the rest of the file as it is. A removed experiment
  set to `false` is dropped; one set to `true` stays with its warning.
  A file with errors is never rewritten.

## [0.4.0] - 2026-11-13 (untagged)

### Changed

- **Breaking:** in pickers `tab` marks the selected row and moves down,
  `S-tab` marks and moves up; marking a marked row unmarks it. In the
  command palette, the project picker and code actions they still move.
- Picker rows are drawn in columns: buffers show `[+]` and their error
  and warning counts, jumps, marks and references the place and the
  line's text, code actions why they are disabled.

### Added

- A preview of the selected row beside the picker list: open documents
  with their unsaved text, closed files read in the background with
  their syntax colors, the row's line and range marked, commands with
  their doc and keys. `S-up` / `S-down` and `S-pageup` / `S-pagedown`
  scroll it, `A-p` hides or shows it; it needs a box of 80 cells.
  `picker-preview = false` in `config.toml` turns it off.
- A row of each picker's keys at the bottom of the box;
  `picker-hints = false` hides it.
- Marked rows: `A-a` marks every row shown or unmarks them all; `ret`
  opens every marked file, the selected one in the view and the others
  as tabs, `C-v` / `C-s` in splits while there is room and the rest as
  tabs.
- Picker actions: `A-d` closes buffers without unsaved changes, removes
  jumps, deletes marks or forgets a recent project, `A-w` saves
  buffers; the picker stays open.
- `picker_resume` (`space .`, `:picker-resume`) opens the last closed
  picker again with its query, selection and marks, its list up to
  date.
- Each picker kind keeps its accepted queries across runs; `C-up` /
  `C-down` step through them.
- The file picker lists recently and often opened files first and the
  current file last, and lets them win close matches.
- Mouse in pickers: a click selects a row, a double click opens it, the
  wheel scrolls the list or the preview, a click outside closes the
  picker.

## [0.3.11] - 2026-11-13 (untagged)

### Fixed

- A line break with several cursors in one run of spaces or tabs gives
  each cursor its own new line instead of failing with an overlapping
  edit error.

## [0.3.10] - 2026-11-13 (untagged)

### Changed

- The mutants the 2026-11-08 mutation run missed are covered: new tests
  for the behaviour they changed, code without effect simplified in
  four places, and the equivalent ones excluded from mutation runs
  with their reasons.

## [0.3.9] - 2026-11-08 (untagged)

### Changed

- `glyph-editor`'s integration tests build as one test binary instead
  of 27: a test build after an edit to the crate takes about 43 % less
  CPU time, and an incremental one about half the time.

## [0.3.8] - 2026-11-08 (untagged)

### Fixed

- The big-file search test builds its 256 MiB text from shared rope
  nodes: it runs in milliseconds instead of seconds and no longer times
  out the mutation run's baseline.
- `make mutants` mutates only the pure crates and runs parallel jobs,
  each building its mutant in its own target dir under the nextest
  `mutants` profile, with jobs picked from CPUs, memory and free disk,
  memory capped at 90 % of the host's and the run stopped when disk
  runs low.

## [0.3.7] - 2026-11-07 (untagged)

### Changed

- The start dashboard is no longer experimental: Glyph shows it
  whenever it starts with no file and no session to restore, or when
  every file of the restored session fails to open, without
  `[experimental] dashboard = true`. That setting now warns that no
  such experimental feature exists.
- `exp_dashboard` is now `dashboard` (palette and `:dashboard`), bound
  by no default key; a key bound to `exp_dashboard` warns and is
  ignored.

### Removed

- The built-in sample text shown at a bare start.

### Fixed

- The dashboard's Quit row quits Glyph with splits open instead of
  closing one view; it shows `:qa`.

## [0.3.6] - 2026-11-07 (untagged)

### Added

- Go to the definition, declaration, type definition and
  implementation of the symbol under the cursor with `g d`, `g D`,
  `g y` and `g i`; several places open a picker. `g r` lists the
  references.
- `space r` renames the symbol in every file through the language
  server. Files that are not open are opened in the background and
  left modified; nothing is saved.
- `space a` lists the language server's code actions at the selection,
  the preferred ones first.
- `:format` (`:fmt`) formats the document, `=` each selected range.
- `formatter = { command, args }` in `languages.toml` formats a
  language with an external program instead of its language server;
  `%{path}` in an argument is the document's path.
- Format on save: `auto-format = true` in `config.toml`, or per
  language in `languages.toml`; off by default. A save waits at most
  5 s for the formatting.
- `:write-all` (`:wa`) saves every modified document with a file.

## [0.3.5] - 2026-11-07 (untagged)

### Added

- **Experimental:** a start dashboard (`[experimental] dashboard =
  true`). When Glyph starts with no file and no session to restore, it
  shows the Glyph logo, the version, a menu (find file, recent
  projects, command palette, new file, quit) with each command's keys,
  and up to nine recent projects, over an empty document instead of
  the sample. `j` / `k` choose, `ret` or a row's key runs it, `esc`
  closes it; any other key works as usual and the dashboard goes away
  once the view under it changes. Rows follow the mouse and run on a
  click. `exp_dashboard` shows it at any time.

## [0.3.4] - 2026-11-07 (untagged)

### Added

- Glyph remembers the projects it worked in (a file's git repository,
  or the directory it was started in), across runs and instances.
- `space o` (`project_picker`) lists the recent projects, newest
  first; choosing one starts Glyph there in a new window. A Glyph with
  no file open closes itself, so it feels like switching.
- A window started by a launcher or by Glyph takes the focus.

## [0.3.3] - 2026-11-06 (untagged)

### Added

- `space k` shows a popup with the diagnostics under the cursor, in
  full, and the language server's documentation there; `C-d` / `C-u`
  scroll it, any other key closes it.
- A completion menu in insert mode: it opens as you type (after a
  server's trigger character, or after a pause once two word chars
  are typed) or with `C-x`, filters as the word grows and shows the
  selected item's documentation beside it. `C-n` / `C-p` or the
  arrows choose, `tab` accepts, `ret` accepts a chosen row. Imports
  the server adds come with the accepted item, in the same undo step.
- Signature help on `(` and `,` with the current parameter marked;
  `A-n` / `A-p` step through the signatures.
- `auto-completion`, `completion-trigger-len` and `completion-delay`
  in `config.toml`.
- The colors `popup-background`, `popup-border`, `markup-heading`,
  `markup-code`, `markup-link` and `signature-active`.

## [0.3.2] - 2026-11-06 (untagged)

### Added

- Mouse: a click in a view's text places the cursor and focuses the
  view, `shift` + click extends the selection, `alt` + click adds a
  cursor; a double click selects a word, a triple click the line.
  Dragging selects, and scrolls the view while held above or below
  it. A click on the line numbers selects the line, dragging there
  selects lines.
- The wheel and the touchpad scroll the view under the pointer; the
  cursor stays in view.
- The scrollbar thumb can be dragged; a click beside it jumps there.
- A click on a tab shows its file, a middle click closes it; a click
  on a `…` shows the first hidden tab there.
- The pointer is an I-beam over text.
- `mouse = false` in `config.toml` turns pointer buttons and the
  wheel off; `scroll-lines` (1 to 100, default 3) sets the lines one
  wheel notch scrolls.

## [0.3.1] - 2026-11-06 (untagged)

### Fixed

- Search, select-all-matches and replace find a match that starts right
  where the previous one ends; in some texts with combining marks it
  was skipped.

## [0.3.0] - 2026-11-06 (untagged)

### Added

- A gutter left of every view's text with line numbers and a sign
  cell: the most severe diagnostic starting on the line shows `●` in
  its color, else a mark on the line shows its letter.
  `line-numbers = "absolute" | "relative" | "off"` in `config.toml`
  (default `absolute`); relative numbers count from the cursor line
  outside insert mode.
- A scrollbar over the right edge of each view when its file is taller
  than the view, with ticks where diagnostics and search hits are.
- A tab bar over the views with one tab per open file: same-name files
  show the directories that tell them apart, `[+]` marks modified ones.
  `tab-bar = "multiple" | "always" | "never"` (default `multiple`, shown
  with two or more tabs).
- `g n` / `g p` and `:bn` / `:bp` (`:buffer-next`, `:buffer-previous`)
  show the next or previous tab's file; a count steps that many.
- `:bc` (`:buffer-close`) closes the file in the view, which then shows
  the file shown before it; `:bc!` closes a modified one.
- A file shown again comes back with the cursor and scroll where it was
  left.
- The status line shows the file's language before the encoding.
- Colors `line-number`, `line-number-current`, `mark`, `scrollbar`,
  `scrollbar-focused`, `scrollbar-hit`.

### Changed

- **Breaking:** opening another file in a view keeps the one it
  replaces open as a tab; only an unmodified scratch without a file
  still closes. `:bc` closes a file.
- The diagnostic sign cell is always there, so a first diagnostic no
  longer moves the text; the text starts after the gutter.
- The current-line highlight covers the gutter too.

## [0.2.5] - 2026-11-06 (untagged)

### Added

- Sessions: started without a file in a project it was quit in before,
  Glyph comes back with the same files in the same splits, each view
  at its selection and scroll with its jump list, and the marks. Files
  that are gone close their views, with one message counting them.
  Started with a file, the saved layout is neither restored nor
  replaced. `restore-session = false` in `config.toml` turns this off.
  The layout is also kept a few seconds after typing stops, so a
  logout keeps it.
- The `:` and search history, the registers `a`–`z` and `"` (values up
  to 64 KiB) and the commands run from the palette are kept across
  runs, in any project; two Glyphs merge their history. Registers are
  kept as typed in `$XDG_STATE_HOME/glyph/history.json` (mode `0600`),
  passwords included.
- The command palette lists the commands run from it first, newest
  first, until something is typed.

## [0.2.4] - 2026-11-06 (untagged)

### Added

- A jump list per view: going to the file start or end, a line, a
  search hit (`n`, `N`, `/` and `?` accepted with `ret`), a diagnostic
  or a mark, or showing another document, remembers the place left.
  `C-o` goes back through those places and `C-i` / `tab` forward again,
  with a count; places on the present line are skipped. A place in a
  file that was closed since opens the file again. `save_selection`
  (no default key) adds the present place, and `space j` lists the
  places in a picker. Splits start with a copy of the list.
- Marks: `M` then a letter keeps the selection under that letter
  (`a`–`z` and `A`–`Z`, one set for the editor), `'` then the letter
  goes back to it from any view, opening its file if it was closed.
  Marks follow edits to their text. `space '` lists them in a picker.

## [0.2.3] - 2026-11-06 (untagged)

### Fixed

- Leaving select mode with a lone line break selected (`esc`, `v`,
  `y`, `space y`, or a paste or `:s` that changes nothing) no longer
  leaves the normal-mode cursor on the break of a line with content; it
  moves to the line's last character, as `esc` from insert mode does.
  `d` and `R` still act on the selected break.

## [0.2.2] - 2026-11-06 (untagged)

### Added

- An `[experimental]` table in `config.toml` turns features still
  being tried on by name (`[experimental] <name> = true`); each is off
  by default, and changing or removing one is never a breaking
  change. A name that is no experiment is logged as a warning and the
  rest of the file applies; a `keymap.toml` binding to an experimental
  command (`exp_…`) that no longer exists is a warning and leaves the
  key's default binding. An experimental command whose feature is off
  is left out of the command palette and `:` completion and says so
  when run. No experiment exists yet.

## [0.2.1] - 2026-11-05 (untagged)

### Added

- Surround: `m s <c>` wraps every selection in the pair of `<c>`,
  `m d <c>` deletes the `<c>` pair around every selection and
  `m r <c> <d>` replaces it with the `<d>` pair, each one undo step.
  `<c>` is a bracket, a quote or other punctuation, `m` for the
  nearest bracket pair, or `t` for an HTML or XML tag, whose name and
  attributes are read in the minibuffer (`m r t t` renames a tag). A
  count picks the pair further out. Wrapping whole lines in a bracket
  or tag puts it on lines of its own around the indented lines, and
  deleting a pair alone on its lines removes those lines.

## [0.2.0] - 2026-11-05 (untagged)

### Added

- Auto-pairs in insert mode: typing `(`, `[`, `{`, `"`, `'` or a
  backtick before the end of the line, whitespace or a closing
  character also types its closer, with the cursor between; a quote
  after a letter, digit, `_` or the same quote stays single. Typing a
  closer in front of the same character steps over it, backspace
  between an empty pair deletes both, and `ret` between a pair opens
  an indented line between them also in files without a grammar.
- Typing `)`, `]` or `}` with only whitespace before it on its line
  moves it to the indentation of the line holding its opening bracket.
- `auto-pairs = false` in `config.toml` turns pairing off;
  `auto-pairs` in a `[[language]]` of `languages.toml` turns it off for
  the language (`false`) or gives its own pairs
  (`{ "(" = ")", "<" = ">" }`). The built-in `rust` language does not
  pair `'`, so lifetimes stay single.

### Changed

- **Breaking:** typing an opening bracket or quote in insert mode now
  inserts its closer too by default; `auto-pairs = false` restores
  plain typing.

## [0.1.34] - 2026-11-05 (untagged)

### Added

- Splits: `C-w v` splits the view side by side, `C-w s` one above the
  other, showing the same document with its own cursor and scroll;
  `C-w h` / `j` / `k` / `l` move to the neighboring view, `C-w w` to
  the next one, `C-w q` closes the view, `C-w o` closes the others.
  Each key also works with Ctrl held (`C-w C-v`). A split that would
  leave a half under 2 rows or 10 columns is refused.
- `:vsplit` / `:vs` and `:hsplit` / `:hs`, with an optional file to
  show in the new view; `:quit-all` / `:qa` quits whatever the views.
- In the file and buffer pickers `C-v` opens the selected row in a new
  view to the right, `C-s` in one below.
- Every view has its own status line; the one of an unfocused view
  shows the file and its cursor position, dimmed. Unfocused views draw
  their cursors as steady blocks and no current line.
- Colors `separator` (the line between side-by-side views) and
  `status-inactive-foreground`, in themes and `[colors]`.

### Changed

- `:quit` and `:write-quit` close the focused view while other views
  are open, and quit on the last one as before. Closing the window
  quits as `:quit-all`.
- The picker box is centered over the panes with their status lines.

## [0.1.33] - 2026-11-05 (untagged)

### Added

- Command palette (`space ?`): every command with its key bindings in
  the current mode and a one-line description, then every `:` command
  with its aliases. Typing narrows the list by fuzzy matching on the
  name; `ret` runs the selected command with the count and register
  typed before `space ?`. A `:` command that needs an argument opens
  the `:` line with its name typed.

## [0.1.32] - 2026-11-05 (untagged)

### Added

- File picker (`space f`): the files under the project root (the
  nearest directory with `.git` above the working directory, else the
  working directory), as `.gitignore`, `.ignore` and git's exclude
  files allow, hidden files left out, at most 200000. Typing narrows
  the list with fuzzy matching (fzf syntax: `'` exact, `^` prefix, `$`
  suffix, `!` negation, smart case); `ret` opens the selected file.
- Buffer picker (`space b`): the open documents, the most recently
  shown first, `[+]` on modified ones; `ret` shows the selected one.
- In a picker: `down` / `C-n` / `tab` and `up` / `C-p` / `S-tab` move
  the selection, `pagedown` / `pageup` by a page, the query edits as
  in the `:` line, `esc` / `C-c` close. The count of matches and
  items shows on the right, with `…` while the list may still change.
- Colors `picker-background` and `picker-match` in themes and
  `[colors]`.

## [0.1.31] - 2026-11-05 (untagged)

### Changed

- The end-to-end language server test against `rust-analyzer` runs in
  every `make ci` instead of only by hand.

## [0.1.30] - 2026-11-05 (untagged)

### Fixed

- `m i (` and the other text objects, expand and shrink no longer leave
  a block on a line break when the object is a lone line break, as in
  `(` at a line end and `)` on the next line; the cursor goes to the
  line's last character instead.

## [0.1.29] - 2026-11-05 (untagged)

### Added

- Language servers: a language in `languages.toml` names one under
  `[language.language-server]` (`command`, `args`,
  `initialization-options`) and the files marking its project root
  under `roots`; Rust runs `rust-analyzer` by default. One server runs
  per language and project, the highest directory with a root marker
  below the repository; every open file of the language is kept in
  sync with it.
- Diagnostics from the server: underlined in the text, a sign in a new
  one-column gutter in the color of the most severe one on the line,
  error and warning counts in the status bar (`E2 W1`), and the message
  of the diagnostic under the cursor in the minibuffer. `] d` and `[ d`
  select the next and previous one, wrapping.
- Theme and `[colors]` keys `error`, `warning`, `info` and `hint`.
- A crashed server starts again after 1, 2, 4, 8 and 16 s and stops
  after five crashes within three minutes; `:lsp-restart` starts it
  again. Quitting stops every server and the processes it started.

## [0.1.28] - 2026-11-05 (untagged)

### Added

- `A-o` / `A-up` grow each selection to the syntax node around it and
  `A-i` / `A-down` shrink it back, step by step, or to its first node.
- `m i <c>` and `m a <c>` select inside or around a text object: `f`
  function, `t` type, `a` argument, `c` comment from the syntax tree in
  Rust, JSON and TOML files; `w` word, `W` WORD, `p` paragraph, bracket
  pairs (`(` `[` `{` `<`), quotes (`"` `'` `` ` ``) and `m` the nearest
  bracket pair in any file.
- `ret` and `o` indent the new line: one level inside blocks, lists and
  arguments from the syntax tree, `{|}` splits into three lines, and
  elsewhere the line's indentation is copied. Tabs or the space width
  are detected from the file.

## [0.1.27] - 2026-11-05 (untagged)

### Added

- Syntax highlighting for Rust, TOML and JSON files with compiled-in
  Tree-sitter grammars. Files are parsed in the background and
  re-parsed incrementally after edits, undo and redo; highlights move
  with the text until the new parse arrives. Lines over 4 KiB and
  files over 256 MiB are not highlighted.
- `languages.toml` in the config dir maps file extensions and file
  names to the built-in grammars; entries replace built-in languages of
  the same name or add new ones.
- Theme files: `theme` in `config.toml` names `themes/<name>.toml` with
  `[ui]` colors (the keys of `[colors]`) and `[syntax]` colors by
  highlight name, such as `"function.method"`, falling back to the
  shorter name. The built-in `catppuccin-mocha` theme has syntax
  colors; `[colors]` still applies over the theme.

## [0.1.26] - 2026-11-05 (untagged)

### Added

- Regex search: `/` and `?` with a live preview while typing, `n` and
  `N` (in select mode they add the match), wrapping once around the
  text. Patterns are case-insensitive unless they have an uppercase
  letter.
- `*` searches for the selected words, `A-*` for the selected texts.
- Regex selections: `s` selects the matches inside each selection, `S`
  splits on them, `K` keeps and `A-K` drops the selections that match.
- `c` and `A-c` delete the selections and insert in their place, one
  undo step with the typing; `% s foo ret c bar esc` replaces every
  `foo`.
- `:replace` / `:s` `/pattern/replacement/` replaces inside every
  selection in one undo step, any delimiter, `$1` and `${name}` for
  groups.
- The `/` register holds the last search pattern.
- Every match of the last search is highlighted, found in the
  background, with a hit count in the status bar.
- `[colors] search-hit` sets the highlight color.

### Changed

- `esc` in normal mode hides the search highlights until the next
  search.

## [0.1.25] - 2026-11-05 (untagged)

### Added

- Word motions `w` `b` `e` and WORD motions `W` `B` `E`: in normal mode
  they select the word they move over (`w d` deletes a word), in select
  mode they extend.
- Find and till a character: `f`, `t`, `F`, `T`, then the character;
  `ret` finds a line break, `esc` cancels.
- Paragraph motions `] p` and `[ p`.
- Goto: `g g` (first line, or line count), `G` (line count, or the last
  line), `g e` (last line) and `:goto <line>` (`:g`).
- `m m` goes to the matching bracket.

### Changed

- `j` and `k` keep the column across shorter lines.

## [0.1.24] - 2026-11-04 (untagged)

### Added

- Select mode (`v`, status bar `SEL`): motions extend each selection
  from its anchor to the cursor; `v` or `esc` returns to normal mode
  with the selections kept, and `d`, `y`, `p`, `P`, `R` and the
  clipboard keys act on them and return to normal mode.
- Selection commands: collapse (`;`), flip (`A-;`), keep or remove the
  primary selection (`,` / `A-,`), rotate the primary (`)` / `(`), copy
  each selection to the next or previous line (`C` / `A-C`), split
  each selection into its lines (`A-s`).
- `R` replaces each selection with the register without yanking it.
- `[select]` table in `keymap.toml`: select mode uses the normal-mode
  bindings with the `[select]` entries over them; an empty command
  unbinds an inherited key there.
- The status bar shows the primary selection and the selection count
  (`2/5`) when there is more than one selection.

### Changed

- A paste from a register holding as many values as there are
  selections pastes one value into each selection (`p`, `P`, `R`,
  `C-r`); the system clipboard and primary selection hold one value.

## [0.1.23] - 2026-11-04 (untagged)

### Fixed

- An edit next to a lone `\r` no longer joins it with a `\n` into one
  line break (paste, `enter`, typing, delete): the `\r` becomes the
  document's line ending, so the line the command meant to keep stays.
- A yanked line ended by a lone `\r` pastes as a whole line with `p`
  and `P`, like a line ended by `\n`.

## [0.1.22] - 2026-11-04 (untagged)

### Added

- Typing benchmark (`make bench ARGS="--bench typing"`): a key typed,
  a cursor move and a one-line scroll through the editor, compositor
  and renderer at 1080p and 4K, drawn in full and with a row-damage
  prototype, with each part of the frame timed.

## [0.1.21] - 2026-11-04 (untagged)

### Added

- Recovery files: modified documents are copied to
  `$XDG_STATE_HOME/glyph/recovery/` 4 s after the last key (at most
  every 60 s while typing), at once when Glyph panics on its UI thread
  or stops on a fatal error, and removed on quit.
- Panics are logged at `error` with the thread, place, message and a
  backtrace, without hanging when the logger itself panicked.
- On start, and with `:recover`, Glyph offers what a crashed session
  left: `y` restores (the document reads modified, `u` shows the file's
  text), `n` discards, `esc` keeps the files for later.
- Opening a file reports a copy an interrupted save left beside it.

## [0.1.20] - 2026-11-04 (untagged)

### Added

- Registers: `y` yanks the selection, `p` / `P` paste after / before
  it (whole lines when the text ends in a line break), with a count;
  `"` and a name picks the register (`"a`–`"z`, `"_` discards),
  `C-r` and a name inserts one in insert mode.
- `x` selects the line (again or with a count: more lines), `%` the
  whole text.
- The system clipboard as `+` (`space y`, `space p`, `space P`) and the
  primary selection as `*`, through `ext-data-control-v1`; keys typed
  while a paste is read apply after it, a silent app times out after
  2 s. Without data-control both stay registers inside Glyph.
- A selection made in Glyph becomes the primary selection other apps
  paste with a middle click; `primary-selection = false` in
  `config.toml` turns it off.
- `A-d` deletes without yanking.

### Changed

- `d` also yanks what it deletes into the register.
- `"` in normal mode and `C-r` in insert mode are register prefixes;
  `keymap.toml` bindings starting with them are refused.

## [0.1.19] - 2026-11-04 (untagged)

### Added

- A minibuffer row under the status bar; `:` in normal mode opens a
  command line there with readline-style editing keys, `tab`
  completion of command names and session history on `up` / `down`.
- `:open` / `:o <path>` (relative or `~/` paths; an open file is shown
  instead of read again), `:write` / `:w [path]` (save as; an existing
  file is kept unless `!`), `:write!` (save over a file changed on
  disk), `:quit` / `:q`, `:quit!`, `:write-quit` / `:wq` and `:log`;
  every command name also runs from the line (`:undo`).
- Quitting with unsaved changes, by `:quit` or by closing the window,
  asks first (`y` saves all, `n` discards, `esc` cancels) and waits
  for running saves; closing the window again quits at once.
- The first config problem found at start shows in the minibuffer,
  with how many more the log has.

### Changed

- Messages show in the minibuffer row instead of the status bar; the
  text area is one row shorter.

## [0.1.18] - 2026-11-04 (untagged)

### Added

- `glyph FILE` opens the file; a missing file opens empty and is
  created on the first save.
- `C-s` (command `write`) saves atomically through a temporary file,
  keeping owner and mode, symlinks and hard links; a file changed on
  disk since it was read is not overwritten.
- When the window gains focus, unmodified documents whose file changed
  reload with only the changed region moving; modified or deleted
  ones are reported.
- Files with a byte order mark keep it; invalid UTF-8 and binary files
  open read-only.
- The status bar shows `[+]` for unsaved changes, `[RO]`, the
  encoding and messages such as refused edits and save results.

### Changed

- Newlines and `o` insert the document's line ending (`\r\n` in CRLF
  files) instead of always `\n`.

## [0.1.17] - 2026-11-04 (untagged)

### Added

- A `[colors]` table in `config.toml` sets any of the eight UI colors
  as `"#rrggbb"` or `"#rrggbbaa"`.

### Changed

- The default colors are Catppuccin Mocha.

## [0.1.16] - 2026-11-03 (untagged)

### Changed

- Glyph is licensed under MIT only; the Apache-2.0 option is dropped.

## [0.1.15] - 2026-11-03 (untagged)

### Added

- A background worker pool for jobs that would block the editor.

### Changed

- Fonts load in the background while the window opens.

## [0.1.14] - 2026-11-03 (untagged)

### Added

- Keys run commands through the keymap, so the built-in bindings and a
  user `keymap.toml` take effect in the window.
- A count before a normal-mode key repeats its command (`3j`); counts
  stop at 100 000.
- Key sequences such as `g h` wait for their next key; a key that
  completes no binding cancels them.
- The status bar shows the pending count and keys.
- Arrow keys move in normal and insert mode; `home` and `end` work in
  insert mode.
- Non-Latin layouts reach normal-mode bindings and `C-` keys through
  the key at the same place on a US layout.
- Text committed by an input method is typed in insert mode, and the
  input method is told where the cursor is.

### Changed

- A normal-mode binding that starts with a digit is rejected, since
  digits there are the count.

## [0.1.13] - 2026-11-03 (untagged)

### Added

- An editor pane draws a document's text with the current line
  highlighted, selections, a block cursor in normal mode and a bar in
  insert mode; other cursors show in a second color.
- A status bar shows the mode, the file name (`[scratch]` without
  one), the cursor's line and column and the line ending.
- Views scroll with their cursor and keep 3 lines of context above
  and below it.
- Documents detect their line ending (LF or CRLF) from the first line
  break.

### Changed

- The sample text is shown as a scratch document: `j` and `k` move the
  cursor instead of scrolling, `i` enters insert mode and typing
  inserts text, `Esc` returns to normal mode.

## [0.1.12] - 2026-11-03 (untagged)

### Added

- `config.toml` keys `font-family` (default `JetBrains Mono`),
  `font-size` (6 to 72 logical pixels, default 14; line height follows
  it) and `ligatures` (default `true`; `false` turns off ligatures and
  contextual alternates). A `font-size` out of range is reported with
  its line.
- JetBrains Mono Regular is built into Glyph (SIL Open Font License
  1.1), so the default font is there on any system.
- Text and shapes stay sharp at fractional scale factors, and the
  window follows a scale change when it moves to another output.
- The window highlights the top line and shows a blinking block cursor
  on its first character.

### Changed

- The blink now shows and hides the cursor instead of dimming the
  background.

## [0.1.11] - 2026-11-02 (untagged)

### Added

- The window shows text: a built-in sample (part of Glyph's own source
  plus a line each of tabs, ligatures, emoji and Arabic) in JetBrains
  Mono 14 px, or the system's monospace font when JetBrains Mono is
  not installed, with color emoji and font fallback for other scripts.
  `j` and `k` scroll it one line. Only the lines on screen are shaped,
  and each line once until it changes.

### Removed

- The background no longer changes color on each key press; the blink
  stays.

## [0.1.10] - 2026-11-02 (untagged)

### Added

- Glyph opens a window on Wayland and draws it with the GPU (Vulkan),
  for now a plain color that changes on each key press and blinks
  until 10 s without input. It redraws only when something changes,
  draws nothing while on a hidden workspace, follows resizes and scale
  changes, and closes cleanly. Present mode is Fifo by default; set
  `GLYPH_PRESENT_MODE=mailbox` to force Mailbox. Fifo on a hidden
  workspace needs Locus 0.5.28 or newer (`fifo-v1`); on an older Locus
  use Mailbox.
- Startup fails with a clear message and exit code 1 when there is no
  Wayland display or no GPU adapter that can draw to the window.

### Changed

- Log records from other crates (`wgpu`, `naga`, `winit`, …) are kept
  only at `warn` or worse unless the log level is `trace`.

## [0.1.9] - 2026-11-02 (untagged)

### Added

- `config.toml` with `log-level` (`off` to `trace`), and `keymap.toml`
  with one table per mode and one binding per line, such as
  `"g h" = "goto_line_start"`; `""` unbinds a default. Both are read
  from the config dir at start over built-in defaults. Unknown keys,
  modes and commands, bad key names and overlapping sequences are
  logged with file and line, and a bad file keeps the previous
  settings.
- Default bindings for the phase 1 commands: `h` `j` `k` `l`, `g h` /
  `home`, `g l` / `end`, `i`, `a`, `o`, `d`, `u`, `U` and `esc` in
  normal mode; `esc`, `backspace`, `del` and `ret` in insert mode. Keys
  do not reach them until input handling lands.

### Changed

- An invalid `GLYPH_LOG` value is now ignored in favour of `log-level`
  instead of falling back to `info`.

## [0.1.8] - 2026-11-02 (untagged)

### Added

- Phase 1 commands: grapheme-safe moves left, right, up and down, line
  start and end, insert and append, open a line below, back to normal
  mode, delete the selection, delete before and after the cursor,
  newline, undo and redo with a count, and typed text at every cursor.
  Normal mode has a block cursor on one grapheme, insert mode a gap.
  No key bindings yet.

## [0.1.7] - 2026-11-02 (untagged)

### Added

- Editor state: documents with their own undo history and version,
  several views of one document each with its own selection, normal
  and insert modes, and a registry of named commands run with a count,
  a register and the time of the key press. Edits from one view move
  the selections of the others. File effects are queued as requests.
  Documents over 256 MiB are flagged for no whole-file features.

## [0.1.6] - 2026-11-02 (untagged)

### Added

- Large-file benchmarks of the text core (`make bench`): open, full
  pass, edits with one and many cursors, undo, positions, grapheme
  steps and viewport on 1 MB to 1 GB of text, one 1 GB line and one
  huge grapheme cluster, plus resident memory of rope and history.

## [0.1.5] - 2026-11-02 (untagged)

### Added

- Undo tree: undo, redo and jumps to any revision, with older branches
  kept after an edit following an undo. Undo restores the selection the
  edit was made from. Consecutive edits merge into one step until the
  cursor moves, a pause of one second passes or the step is sealed.
  Steps can also be walked in creation order or found by time.

## [0.1.4] - 2026-11-02 (untagged)

### Added

- Selections: one or more ranges with a primary, kept sorted with
  overlapping ranges merged.
- Transactions: change sets of retain / delete / insert built from
  edits or one edit per selection range; apply, compose, invert and
  map positions and selections through them. Bad edits are errors, not
  panics.

## [0.1.3] - 2026-11-02 (untagged)

### Added

- Text core: rope buffer; conversions between char index,
  line/column, byte offset and UTF-8 / UTF-16 / UTF-32 columns, with
  errors instead of panics on bad input; grapheme cluster stepping that
  never splits a visible character. Lines break at `\n`, `\r\n` and
  `\r` only.

## [0.1.2] - 2026-11-02 (untagged)

### Added

- Log file at `$XDG_STATE_HOME/glyph/glyph.log` (default
  `~/.local/state/glyph/`), rotated to `glyph.log.1` at 1 MiB; stderr
  when the file cannot be used.
- `GLYPH_LOG` environment variable sets the log level (`error` to
  `trace`, or `off`; default `info`).
- XDG config, state and cache dirs resolved at start.

## [0.1.1] - 2026-11-02 (untagged)

### Changed

- New pure crate `glyph-editor` for editor state, modes and commands,
  between the text core and the UI; `glyph-core` keeps rope,
  selections, change sets and history.

### Fixed

- `make ci` failed `cargo fmt --check` on the empty crate sources.

## [0.1.0] - 2026-11-01 (untagged)

### Added

- Cargo workspace with core, config, syntax, lsp, render, ui and binary
  crates.
- Docker dev and GUI containers, Makefile targets, lint and deny config.
