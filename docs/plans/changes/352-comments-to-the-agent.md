# Change 352 Implementation Plan — Comments sent to the agent

Write comments on lines, files and the agent's answers, see them under
their lines and in a list, and send them all at once. The main feature;
from here on the experiment can be judged.

Step 5 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [351](351-changes-since-review.md) first.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- `exp_agents_comment` and `exp_agents_ask` on a line, a selection, a
  removed line in the side-by-side diff or the conversation;
  `exp_agents_comment_file` on the file.
- The box at the line: `ret` keeps, `A-ret` breaks the line, `tab`
  switches between change and question, `esc` drops after asking when
  there is text.
- Comments as rows under their line; a list in the bottom dock; next and
  previous, edit, delete.
- `exp_agents_send`: every comment not sent, in the message of A5;
  sending marks what was shown as reviewed.
- Comments follow their lines and survive a restart while not sent.

Out of scope: comments on a plan (354), answers shown at their comment,
comments by an agent.

## Sources of truth

- Findings A1 to A6 and B5 of change 339, the chosen mockups A2-1 and
  A2-3.
- `crates/glyph-editor/src/rows.rs` (`BlockSource`), `panels.rs`,
  `editor/spots.rs` for places that follow edits.
- `crates/glyph/src/recovery.rs` for writing to the state folder.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Kind of a comment | Change or question, chosen and shown, never guessed from the text | A forgotten `?` would turn a question into an edit |
| Rows | A new `BlockSource::Comments` right under the line, after diagnostics | Fits the virtual rows there are |
| The box | A small component of its own | Virtual rows are read-only and prompts have one line |
| A line that goes | The comment moves to the file, marked `line is gone`, quote kept | Never put on a guess |
| Finding a line after a reload | By the diff; else by its text when exactly one line near it matches | The same rule |
| Message | As in A5, wording unchanged | It passed three runs of ten; changing it needs a new run |
| Text of a comment in the message | Quoted lines start with `> `, the comment is indented | A comment cannot be read as another numbered one |
| Sending while the agent works | Queued and shown as queued | As A9 |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-editor/src/agent/comments.rs`, `agent/message.rs`,
  `rows.rs`, `panels.rs`, `panels/`, `commands.rs`.
- `crates/glyph-ui/src/` (box, rows, list);
  `crates/glyph/src/agent/store.rs`.
- `docs/architecture/agents.md`, `editing-model.md`, `ui.md`;
  `docs/keymap.md` (fixed keys of the box).
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Comments and their places

Data, following edits, reloads, renames and deletions.

## Phase B — Rows and list

Showing, going to, editing, deleting.

## Phase C — The box

Writing, kinds, long text.

## Phase D — Sending

The message, marking as sent and reviewed.

## Phase E — Keeping

Comments not sent across restarts.

## Tests

- Every row of the table in A3.
- Property: through random edits a comment stays on its text or is
  marked as gone.
- The message of ten comments as a snapshot, with a line that exists
  twice, a quote over 20 lines and a removed line.
- UI snapshots of rows, box and list, wrapped text included.
- By hand: ten real comments of the maintainer, sent to the real
  `claude` in a throwaway copy; nine of ten right, no edit for a
  question. Uses the plan, asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- The run by hand passes.
- The four weeks that decide the experiment start; the date is written
  in the status.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- In a message with changes, `question` is only a request: an edit made
  for a question shows in the next review and nowhere earlier.
- Many comments above the shown lines move the text; the scroll place
  has to hold.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Message as in A5, wording unchanged | The same head and entries of lines and removed lines; more forms for what A5 does not name: `, the whole file`; `, the line is gone, was line N`; `your answer`, `an answer in an earlier conversation`; a changed text as `It was written on:` and `The text there now:`; `This text is there more than once; with the lines around it:` | A3 asks for these cases; the run by hand has to cover them |
| `exp_agents_send` sends every comment not sent | Refused while a file with a comment has unsaved changes | The agent reads the disk; lines and quotes would not fit it |
| Next and previous, edit, delete without names | `exp_agents_comment_next`, `_prev`, `_edit`, `_delete`, and `exp_agents_comments` for the list | Commands need names |
| Queued while the agent works | Also `not sent` again when the agent ends before it came to them | They would be lost |
| Not planned | Comments sent leave with the next ones sent; numbers go on through a conversation | Answers are given by number, and a file would fill with old rows |
| Not planned | The Comments panel is always in the bottom dock, without a config key | Its side is part of the experiment |
| Not planned | A line still in the file, commented on in the base view, is commented on in the file's own view, which takes the focus | It is no removed line |
| Not planned | A box closed by another prompt or a closed window keeps its text | Nothing written is dropped without asking |
| Not planned | Comments kept that cannot be read are told, never written over, and new ones not kept in that run | They could be saved by hand |
| Finding a line by its text | A text without a letter or digit is not looked for | A lone brace is everywhere |
| Files as listed | Also new `agent/place.rs`, `agent/comment_box.rs` in `glyph-editor`; `agent.rs`, `agent/prompt.rs`, `agent/review.rs`, `editor.rs`, `editor/documents.rs`, `input.rs`, `prompt.rs`, `spots.rs`, `file_ops.rs`, `git/diff_split.rs`, `lib.rs`, `line.rs`, `prompt.rs`, `request/agent.rs`, `view.rs`, `window.rs`; in `glyph` `agent.rs`, `app.rs`, `app/agent.rs`, `paths.rs`; `docs/architecture/files.md`; no `commands.rs`: commands are in `agent/` | Wiring, and where the commands of the experiment are |

## Status

Implemented 2026-12-30, 0.13.114 (untagged), except for the run by hand.
Every row of the table in A3, the box, the list, sending, queueing and
keeping are tested without a window; the message of ten comments against
its whole text; a comment written, kept, read after a restart and sent to
a scripted agent. The tests of `glyph-editor`, `glyph-ui` and `glyph`
pass, `make lint` is clean. Not tried in the window or with the real
`claude`. The full check is left to `CI`, which has not run on it.

The four weeks that decide the experiment start with the run by hand; its
date goes here.

| Deferred | Why | Where it would go |
|---|---|---|
| The run by hand: ten real comments to the real `claude` | Needs the maintainer's comments and plan | Here, before the four weeks start |
| Comments on a plan | Out of scope | [354](354-agent-plans.md) |
| Answers shown at their comment, comments by an agent | Out of scope | None planned |
