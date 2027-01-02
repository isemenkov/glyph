# Change 395 Implementation Plan — Queued messages to Claude

A message sent while Claude works waits in a queue inside Claude Code. Glyph
knows nothing of that queue: the message stands in the conversation as if it
was read. Show which messages wait, and let the user edit or remove one
before Claude reads it.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#in-the-editor),
[files for the agent](../../architecture/agents.md#files-for-the-agent) and
changes [349](349-agent-conversation.md),
[353](353-files-for-the-agent.md), [355](355-several-conversations.md).

## What is known

Tried on 2027-01-02 with Claude Code 2.1.358, Glyph's arguments and a small
model. None of it is documented.

- **Only a message with a `uuid`** is told of: `command_lifecycle` with
  `queued`, `started`, then `completed` or `cancelled`. Glyph sends none. Any
  text works as the id.
- **The events hold no text**, and no request that lists the queue was found.
  Glyph has to keep the texts itself.
- **When messages are read**: after the next result of a call, in the middle
  of the turn, all that wait at once; without a call, after the turn, all
  together in one further turn. A `/` command waits for the end of the turn
  while later messages are read before it.
- **`started` comes before the answer** to the message, `completed` before or
  after the `result` of the turn.
- **`cancel_async_message`** takes a waiting message out. The answer came
  after 1 to 33 ms, also while a question waited or a command ran.
  `cancelled: false` means it was read: in a run of 12 withdrawals across the
  moment of reading, each answer agreed with the events.
- **An id counts once**: a message sent again under a used id is dropped
  without an error, also after `--resume`.
- **The place can be kept**: withdrawing the messages behind and sending all
  again in order gave that order.
- **After a stop** the waiting messages start a turn at once.
- **`system/init`** lists `msg_lifecycle_v1` under `capabilities`.

What is wrong in Glyph today:

- A queued message stands in the conversation where it was sent, above
  answers given without it.
- Comments say `queued` until the turn ends, though they may have been read in
  the middle of it (`Comments::turn_ended`).
- Messages not read are lost when the process ends; only comments come back.
- A resumed conversation lacks every message read during a turn. Claude Code
  keeps those as `attachment` rows with `queued_command`, which `History`
  passes over.

## Scope recap

```text
│ ● Running the tests 0:42                                  │
├───────────────────────────────────────────────────────────┤
│ queued  Also update the changelog                         │
│ queued  Then look at the parser · with parser.rs          │
│ queued  3 comments                                        │
│ > _                                                       │
```

- **Rows above the prompt**, one for each waiting message, in the order Claude
  reads them, over the line of the added files. One row each, cut at the edge.
  Not chosen from, at most three, then `+2 more`.
- **Read**: when Claude takes a message in, its row goes and the message stands
  in the conversation at that place.
- **Choosing**: `up` on the prompt's first row, as for files: first through the
  files, then the messages. `agent_queue` (`space i Q`) goes to the last
  message from anywhere.
- **Edit**: `ret` on a row withdraws it at once and puts its text and files
  into the prompt. Sending puts it back in its old place.
- **Remove**: `A-d` on a row.
- **Comments**: `ret` or `A-d` on their row makes them comments not sent
  again; `ret` also opens the Comments panel, where each can be edited.
- **Too late**: a message reads `Claude has read it already`; it stands in the
  conversation and nothing is changed.
- **Process gone**: texts not read go back to the prompt, comments to not sent.
- **Resumed conversations** show messages read during a turn.

Out of scope: moving a message in the queue; sending one at once by stopping
the turn; the queue on the page of all editors; messages other programs or
Claude Code itself queue; keeping the queue over a restart of Glyph.

## Sources of truth

- The installed Claude Code 2.1.358 and new recordings of it, see Phase A.
- `glyph-agent`: `outgoing.rs`, `incoming.rs`, `history.rs`.
- `glyph-editor`: `agent/prompt.rs` (`tell_agent_shown`), `agent/files.rs` (rows
  and keys copied from there), `agent/comments.rs`, `agent/talk.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | |
| Who keeps the queue | Claude Code; Glyph keeps a copy of the texts by id | Held back in Glyph, editing would be simpler, but Claude could no longer read a message during a turn, which is what many are sent for |
| What a message counts as read by | `started` alone | The end of a turn says nothing about messages read earlier |
| Place of the rows | Above the prompt, not in the conversation | Answers go on above them; the keys of the files are there already; the conversation then has each message where it was read |
| Editing (left to this plan by the maintainer) | Withdraw at once, edit in the prompt | Left in the queue, the old text could be read while the new one is written. Nothing is lost by leaving: the text is in the prompt |
| Place after editing | The old one: those behind it are withdrawn and sent again in order. One read meanwhile is not sent again | `Then …` messages depend on their order; withdrawal takes milliseconds |
| The text goes into the prompt | After the answer `cancelled: true`, above what is typed there, with an empty line between, as one step to undo | No text is in two places, no draft is lost |
| A second message edited before the first is sent | Both texts in the prompt, sent as one in the earlier place | No hidden state beyond what the prompt shows |
| Removing asks first | No | As `A-d` on a file; `ret` then emptying the prompt can be undone |
| Ids | A new version 4 UUID for each message and each time it is sent; the function of `edit/snippet.rs` moves to a place both use | A used id drops the message silently, also after resuming |
| `C-c` with messages waiting | Stops the turn, the messages are read next, as today | The rows now show that; removing them is two keys away |
| Closing | The question before closing also names the messages not read | They would be lost |
| Claude Code without `msg_lifecycle_v1` | As today: the message goes into the conversation when sent, comments follow the turn, no rows | No row may claim what is not known |
| A message sent before the first `init` | Has a row until `init` decides | The version is not known earlier |
| Talk at the lines | The head says `queued` until the reply is read; edit and remove in the whole conversation | The box at the lines has no rows to choose from |
| The end after 30 minutes unused | Not while messages wait | They would be lost |
| Dependencies | None | |
| Version bump | Next patch, untagged | New and backwards compatible before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-agent/src/outgoing.rs` | `prompt` takes an id; `withdraw` |
| `crates/glyph-agent/src/{event,incoming}.rs`, `incoming/tests.rs` | Events for a message queued, read, over; the answer to a withdrawal; `Session` says whether messages are told of |
| `crates/glyph-agent/src/history.rs`, `history/` tests | `queued_command` typed by the user as a prompt |
| `crates/glyph-agent/tests/fixtures/queue*.jsonl` (new) | Recordings |
| `crates/glyph-editor/src/agent/queue.rs` (new) | The copy of the queue, withdrawing, sending again, rows, keys, `agent_queue` |
| `crates/glyph-editor/src/agent/{prompt,files,comments,talk,slash}.rs`, `agent/talk/rows.rs`, `agent.rs` | Sending through the queue, shared `up` and `down`, state of comments, hints, closing, the end after 30 minutes |
| `crates/glyph-editor/src/rows.rs` | `BlockSource::AgentQueue` |
| `crates/glyph-editor/src/edit/snippet.rs` | The UUID moved out |
| `crates/glyph-config/src/default_keymap.toml` | `space i Q` |
| Tests beside each, snapshots in `crates/glyph-ui/tests/` | Tests |
| `docs/architecture/{agents,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Messages

Recordings with the real `claude`: read during a turn, read after it,
withdrawn, withdrawn too late, a stop, a process that is resumed. Then the
ids, the events, `withdraw`, and the kept rows in `History`.

## Phase B — The queue

The copy in each conversation. A message goes into the conversation when read.
Comments, talks, closing and the end of the process follow it. Without the
capability everything stays as today.

## Phase C — Rows, edit and remove

Rows, keys, hints, `agent_queue`, withdrawal, sending again in place.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Reading**: each recording; a state not known; an id not known; kept rows of
  the user, of a task and of another agent, of which only the first is shown.
- **Ids**: no message is sent twice under one id, also when sent again.
- **Order in the conversation**: read during the turn, after it, several at
  once, a `/` command overtaken by a later message.
- **Edit**: text and files back in the prompt; with a draft there; place kept
  with messages before and behind; one behind read meanwhile; turn over
  before sending; two edited; undo.
- **Too late**: `started` before the answer, and the answer first.
- **Remove**: first, middle, last; the chosen row after it.
- **Comments**: `sent` as soon as read; back to not sent by both keys; their
  number counted down.
- **Ends**: process gone with messages waiting, also during a withdrawal;
  stop; `/clear`; closing; several conversations, one in the background.
- **Saving first**: messages held until files are saved keep their order and
  can be withdrawn.
- **Without the capability**: text, comments and talk as today.
- **Rows**: none, one, three, more; cut text, line breaks and control
  characters; with and without files; snapshots.
- By hand in the window with the real `claude`. Uses the maintainer's plan, so
  it is asked for first.
- The tests of the touched crates in one run, then `make lint`. The full
  check is left to `CI`.

## Definition of done

- At any time the rows are the messages Claude has not read, in its order.
- A message withdrawn is never read, one that was read is never said to be
  withdrawn, and no text of the user is lost on the way.
- `CHANGELOG.md` entry (**Added**, and **Fixed** for comments, lost messages and
  resumed conversations); `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The events and the request are not documented and may change. The capability
  guards their absence, not another meaning.
- Between withdrawing and sending again a turn can end. The messages then
  start the next turn, in the same order.
- Files with unsaved text are told as they were when the message was first
  sent; after editing they are read again, which may give a newer text.
- The small model once took messages read during a turn for part of a command's
  output and did not follow them. That is how Claude Code hands them over;
  Glyph cannot change it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waits for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| Moving a message in the queue | Not asked for; editing keeps the place | A change of its own |
| Sending one at once | Needs a stop of the turn | A change of its own |
| A click on a row | The rows of files have none either | One change for both |
| Keeping the queue over a restart | The prompt is not kept either | With keeping the prompt |
