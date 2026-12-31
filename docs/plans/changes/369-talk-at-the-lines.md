# Change 369 Implementation Plan — Talk about lines where they are

Select some code, ask about it, and read the answer under those lines,
without leaving the text. The talk is a conversation like any other, so it
can be opened in full whenever the small view is not enough.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md) and
[editing-model.md](../../architecture/editing-model.md) (virtual rows), and
on changes [352](352-comments-to-the-agent.md),
[353](353-files-for-the-agent.md), [355](355-several-conversations.md) and
[364](364-see-what-the-agent-does.md).

## What is there today

| Way | What it does with a selection | What is missing |
|---|---|---|
| `exp_agents_new_with` | Adds the selected lines to a new conversation and goes to its prompt | The conversation takes the place of the code in the focused view (`show_agent`). An unused conversation is taken, with the files and text already in it. A part of a line is sent as the whole line, without saying which part was meant |
| `exp_agents_add` | Adds the lines to the current conversation | Mixes a side question into the work under way there |
| `exp_agents_ask` | Opens a box under the lines | Made for a review: it is collected, sent with all other comments to the current conversation under the words "I reviewed your changes", and the answer comes in the conversation, not at the lines |

What can be used again: the box over rows kept free, places that follow
their lines (`agent/place.rs`), lines sent as text with the questions about
files that need care (`agent/files.rs`), Markdown laid out in rows
(`markup.rs`), and `in_conversation`, which runs a conversation that is not
the current one.

## Scope recap

```text
 22 │     if self.count > MAX {
 23 │         self.count = 0;
 24 │     }
    │ Claude · manual · done in 0:09
    │ > Why is the count reset here and not by the caller?
    │ The reset belongs to the **limit**, not to the call: `send` is
    │ entered again after a reconnect, and …
    │ 6 more rows
    │ ┌ reply ─────────────────────────────────────────────────┐
    │ │ And if two of them run at once?█                       │
    │ └ ret send · A-o whole conversation · esc back to text ──┘
 25 │     self.send()
```

- **`exp_agents_talk`** on a selection, or the cursor's line, opens a box
  under it. `ret` sends the question with the lines to a new conversation.
- **The answer** comes in under the lines while the keys can be anywhere.
- **A reply** goes to the same conversation from the same place.
- **The whole conversation** opens beside the code with `A-o` in the box or
  `exp_agents_talk_open` at the lines.
- **Folding** to one row, and taking a talk off its lines.
- Several talks, in one file or many.

Out of scope: answering permission questions, plans and choices at the
lines; talks on the conversation, on plans, on removed lines and on deleted
files; lines of several files in one talk; keeping the place of a talk over
a restart; putting code of an answer into the file.

## Sources of truth

- `crates/glyph-editor/src/agent.rs` (`open_agent`, `agent_trust`,
  `show_agent`), `agent/comment_box.rs`, `agent/files.rs`,
  `agent/list.rs`, `agent/place.rs`, `agent/progress.rs`.
- `crates/glyph-editor/src/rows.rs`, `markup.rs`;
  `crates/glyph-ui/src/comment_box.rs`.
- The table of places in
  [agents.md](../../architecture/agents.md#comments).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it | It is another way into the same conversations |
| Where the answer shows | Rows under the lines, the question and the last answer only | The code and what is said about it are seen together. A popup would hide code and close with the next key; a split alone is what `exp_agents_new_with` does |
| What a talk is | A conversation of its own, in `exp_agents_list`, with its review, resumed like the others | Opening it in full is then only another view of it: nothing is copied or sent again |
| A new conversation each time | Never an unused one, never the current one | A side question must neither take along files added for something else nor disturb work under way |
| The current conversation | Stays the current one while one writes at the lines; the talk becomes it once opened in full | Files added and comments sent keep going where they went |
| Which talk the command means | Selected more than the cursor's char: a new one. Else the talk on the cursor's line, if there is one: its box opens for a reply. Else a new one on the line | One command to bind for asking and replying |
| When it starts | With the first `ret`. Before that there is no conversation, and `esc` in an empty box leaves nothing | Opening the box by mistake costs nothing |
| What is sent | The question, then the lines as text with path and numbers, in the form of 353; for a part of a line also `The selected part:` with the exact text | An expression inside a long line is a fragment too |
| Several selections | An entry for each, the box under the last | As in 353 |
| Lines that need care | The questions of 353 (may hold secrets, outside the project), and its limit of 256 KB. A no sends nothing and puts the question back into the box | The same rules everywhere |
| Unsaved files | The lines go as they are in Glyph, with the note of 353 not to edit the file | As in 353 |
| Lines changed before a reply | Go along again when their text is another than the one last told | The answer would be about code that is no longer there |
| How much shows | The question on one row, the answer in rows at most 100 cells wide, all together at most half of the view, from its start; then `N more rows`. `pageup` / `pagedown` in the box scroll it | The start is what one reads first, and the code has to stay in view |
| Growing rows | Never move the rows above them; a view whose first line is below the talk keeps its lines | Text must not jump while one reads or types |
| Tool calls | Not as rows: the step in the head says what runs. A failed or stopped turn says so there | The small view is for the answer; the calls are in the full one |
| When Claude asks for something | The head says `asks: <deed>`, `A-o` opens the conversation with the question. Nothing is allowed at the lines | A yes needs all that it allows in view ([agents.md](../../architecture/agents.md#in-the-editor)) |
| Folder not trusted | Its question comes on the minibuffer as today, after the first `ret`; a no puts the text back into the box | Nothing starts without it |
| Mode | `manual`, as for each new conversation | It answers freely and asks before it edits |
| `esc` in the box | Keys go back to the text, the answer stays, what was typed is kept for the next time | One reads the answer while moving in the code |
| Folding | `exp_agents_talk_fold` at the lines: one row with the question and the state, again shows it | A read answer should not keep taking room |
| Taking it off | `A-d` in the box, and closing the conversation. After `A-d` the conversation stays in the list and goes on | `A-d` removes a row at the prompt too; nothing said is lost |
| Lines that move or go | The table of places of the comments; gone lines put the talk above the first line, marked `lines are gone` | One rule for both |
| Opening it in full | A conversation already shown in the window gives its place, as today. Else beside the code when both halves get 60 columns, else below it. Keys in its prompt, text typed in the box moves there | The code stays in view, which `show_agent` alone does not do with one view |
| `exp_agents_new_with` | Unchanged | It is for work that starts with files, there the full conversation is right |
| Files over ssh, documents without a file | Refused with a message | As in 353 |
| Keys | None by default; three commands: `exp_agents_talk`, `exp_agents_talk_open`, `exp_agents_talk_fold` | Experiments bind no key |
| Dependencies | None | |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-editor/src/agent/talk.rs` (new: talks, their places,
  commands, sending), `agent/talk/rows.rs` (new: the rows and the box),
  `agent/box_text.rs` (new: wrapping and cursor of a box, moved out of
  `agent/comment_box.rs`).
- `crates/glyph-editor/src/agent.rs` (opening a conversation without
  showing it, showing one beside the code), `agent/comment_box.rs`,
  `agent/files.rs` (the selected part, sending once added),
  `agent/list.rs`, `agent/place.rs`, `agent/progress.rs` (the clock counts
  a talk in view), `agent/prompt.rs` (sending to a conversation that is not
  focused), `rows.rs` (`BlockSource::Talks`), `prompt.rs`
  (`PromptKind::AgentTalk`), `editor/prompt.rs`, `lib.rs`.
- `crates/glyph-ui/src/comment_box.rs`, `compositor.rs` (the same box for
  both); `crates/glyph/src/app.rs`.
- Tests: `crates/glyph-editor/tests/agents/talk.rs` (new),
  `tests/agents.rs`, `tests/commands.rs`, `tests/experimental.rs`,
  `crates/glyph-ui/tests/comments.rs`, `crates/glyph/src/agent/tests.rs`.
- `docs/architecture/agents.md`, `docs/architecture/editing-model.md`,
  `docs/architecture/code-map.md`, `docs/keymap.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — A conversation in the background

Opening one without showing it or making it the current one, sending a
prompt to it, lines with their selected part. No change to be seen yet.

## Phase B — Asking

The shared box, `exp_agents_talk`, the first question with trust and the
questions about files, text put back after a no.

## Phase C — The answer

Rows from the last turn, state and time, height and scrolling, following
the lines, folding.

## Phase D — Going on

Replies, lines changed since, `A-o` and `exp_agents_talk_open` with the
place beside the code, `A-d`, what happens when Claude asks.

## Tests

- A selection, a part of a line, several selections and a lone cursor each
  send the expected message, exactly once.
- With a conversation under way: it stays the current one, gets neither
  text nor files, and `exp_agents_add` and `exp_agents_send` still go to
  it. An unused one with files keeps them.
- Folder not trusted, a file that may hold secrets, one outside the
  project: yes sends, no sends nothing and the text is back in the box.
- Focus moved, file closed or conversation closed between `ret` and the
  answer about the file: nothing goes to a wrong conversation, and no view
  takes the keys.
- Pieces, then the whole answer, show the text once; an answer longer than
  half of the view is cut and scrolls; a view too small for the rows still
  shows the head.
- The first shown line and the cursor stay in place while an answer grows,
  in two views of the file as well.
- Lines edited, moved, deleted and undone, by the user and by a reload:
  the table of places. A reply after an edit carries the new text, one
  without does not.
- A permission question, a plan and a choice: no key in the box answers
  them, `A-o` leads to them.
- `A-o` with one view, wide and narrow, with a conversation shown and with
  a second window: the code stays in view, and typed text moves along.
- Two talks on the same line, comments and diagnostics there too: order of
  the rows, and the box lies over its own.
- Fold, take off, find it in the list, resume it.
- With the experiment off no command is there and no row shows; turned off
  during a talk, all rows go.
- The tests of the comment box pass unchanged after the move.
- UI snapshots: box, answer with code and a list, folded, asking.
- By hand in the window with the real `claude`: ask about a part of a
  line, reply after an edit, open it in full. Uses the maintainer's plan,
  asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- From selected code to a sent question: one command, the text, `ret`.
- The answer can be read, and replied to, with the code in view.
- One key opens the whole conversation, with nothing lost or sent again.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- Much of `agent.rs` acts on the current conversation and on the focused
  view. Each function a talk uses has to be checked for both.
- An answer in pieces is laid out as Markdown again and again. At most once
  a frame; measure it with a long answer, and if it shows, lay out only
  what is in view while it grows.
- The form of the message has not been tried with the real `claude`; the
  run by hand of 353 is still to do and covers part of it.
- Each talk has a process of its own until 30 minutes without use. Many
  short ones add up; measure the memory of five.
- [365](365-agent-accounts.md), [366](366-agent-modes.md) and
  [368](368-agent-slash-commands.md) touch the account, the mode and what
  a `/` at the start of a text does. Whichever lands later settles them for
  the box too.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Not said what becomes of the selection | It is let go once the first question is sent, the cursor stays | A selection means a new talk; kept, the same command would never reply |
| Growing rows never move the rows above them | They do when the cursor or the open box would else leave the view, as little as shows it | The cursor's line and the box one types in must stay in sight |
| Not said how the background conversation shows | It has no tab until it is opened in full | With one file open the tab bar would appear with the first question and push the text down |
| Folder not trusted: its question on the minibuffer | The rows show what a yes allows too, which the conversation says otherwise, up to nearly the whole view | There is no conversation to read it in yet |
| 365, 366 and 368 left to whichever lands later | The account is found or asked for as for each new conversation; the mode is `manual`, shown in the head; `/clear` and its aliases are refused with a hint, an unknown command needs a second `ret`, others go with the lines after them | They landed first |
| A reply while Claude asks: no key answers it | `ret` sends nothing then, the text stays | While a plan waits, a prompt is the no to it |
| Lines gone before a reply | The reply says so once | The agent would go on about them |
| `crates/glyph-ui/src/comment_box.rs`, `compositor.rs`, `lib.rs`, `view.rs` | Not changed: `Editor::comment_box` gives whichever box is open | One box is open in a window |
| Not named | `agent/account.rs`, `agent/comments.rs`, `agent/conversation.rs`, `agent/slash.rs`, `editor/views.rs` changed too | The check given up, the places, the last answer, commands held back, the tabs |
| The rows beside a key of what they were built from | The rows are compared with those shown | Simpler, and an idle round takes under 0.4 ms in a debug build |

## Status

Done in 0.13.125 (untagged). Tests of `glyph-editor`, `glyph-ui` and
`glyph` and `make lint` pass locally; the full check is left to `CI`.
Measured in a debug build, one more piece of an answer takes 3 ms at 4 KB,
19 ms at 20 KB and 69 ms at 60 KB, the conversation's own text included.

| Deferred | Why | Where it would go |
|---|---|---|
| Keeping the place of a talk over a restart | The conversation itself is kept and in the list; first see whether the place is missed | A change of its own |
| Talks on removed lines and on answers | `exp_agents_ask` covers them, and the conversation that made the change knows more about it | None planned |
| Answering permission questions at the lines | Needs room to show all that a yes allows | None planned |
| Trying it by hand with the real `claude` (a part of a line, a reply after an edit, opening it in full), and the memory of five talks at once | Uses the maintainer's plan, asked for first | This change |
