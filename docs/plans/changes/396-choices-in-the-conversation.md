# Change 396 Implementation Plan — Choices answered in the conversation

When Claude asks the user to choose, Glyph opens a picker that cuts the
question and the explanations of its options, and covers the conversation,
where both stand in full. Answer in the conversation itself: all questions
and options whole, wrapped, with the keys at the bottom.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#choices),
[looks of blocks](../../architecture/agents.md#looks-of-blocks) and changes
[349](349-agent-conversation.md), [354](354-agent-plans.md),
[382](382-blocks-told-apart.md), [394](394-wrapped-text-inside-boxes.md).

## What is wrong today

- **The question** is the picker's title, cut after 60 chars (`TITLE_CHARS`).
- **An explanation** is a cell of a row of one line, cut at the box's edge.
- **The preview** holds both whole, but its lines are cut too
  (`PreviewBody::Plain`), and under 80 cells of box it does not show.
- **The conversation** has the whole text, wrapped, mostly under the picker.
- **Several questions** come one after another. Answers given cannot be seen
  or changed, and `esc` throws them away.

## Scope recap

Two questions, the second with several answers possible:

```text
┃ Claude asks you to choose
┃
┃ 1 of 2 · Where should the retry count come from when
┃ the settings name none?
┃
┃   1 ● Three
┃       As it is now. Nothing changes for users who
┃       never set it, but the number stays hidden.
┃   2 ○ An error
┃       Says which setting is missing and stops.
┃   3 ○ something else…
┃
┃ 2 of 2 · Which files may change? (several answers possible)
┃
┃ ▸ 1 [x] The parser
┃   2 [ ] The tests
┃         Only those of the parser.
┃   3 [ ] something else…
┃
┃   send the answers
──────────────────────────────────────────────────────────
choose: space mark, ret next, ←→ question, esc later
```

- **Nothing is cut**: questions, labels and explanations wrap, with further
  rows under the start of their text. Line breaks in them are kept.
- **The chosen row** has `▸` and a tint over all its lines. Moving brings the
  whole option into sight, its first line when it is taller than the view.
- **One question**: `ret` answers and sends, as today. With several answers
  possible, those marked, else the chosen row.
- **Several questions**: `ret` takes the answer and goes to the next question,
  after the last to `send the answers`. Until then each can be changed. With
  an answer missing, `ret` there goes to that question and says so.
- **An answer of one's own**: `something else…` asks for it at the bottom. It
  then stands in its row, and `ret` there edits it.
- **`esc`** leaves the choice for later and keeps what was answered.
- **Answered**: the block becomes the question, the options and `You
  answered: …`, as today.

| Keys | What they do |
|---|---|
| `down` `j` `C-n` / `up` `k` `C-p` | Next, previous option, on into the next question |
| `1` to `9` | Go to that option of the question; never answers |
| `right` `l` / `left` `h` | Next, previous question |
| `space`, `tab` | Mark or unmark, where several answers are possible |
| `ret` | Answer; go on; send |
| `pageup` / `pagedown` | Scroll the conversation |
| `esc`, `C-c` | Leave it for later |
| Any other | Nothing |

A click chooses an option or marks it, and never sends. The wheel scrolls.

Out of scope: other questions of the agent and the list of modes for a plan;
the preview of pickers in general; answering on the page of all editors or in
a talk at the lines, from where the conversation is opened as today.

## Sources of truth

- `glyph-editor`: `agent/choice.rs`, `agent/prompt.rs` (`AgentQuestion`, the
  first 0.3 s), `agent/conversation.rs` (`Transcript::replace`, `mark`),
  `agent/look.rs`, `agent.rs` (`write_conversation`, `go_along_to`).
- The recording `crates/glyph-agent/tests/fixtures/choice.out.jsonl`: two
  questions, one of them with several answers possible.
- Claude Code 2.1.358 takes questions, labels and descriptions of about 2,000
  characters each, so one option can be taller than a view.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | It repairs what is there |
| Where to answer | In the conversation, decided by the maintainer | A box of its own would cover what the question is about; wrapped rows in the picker would keep that and the one-way questions |
| Several questions | All whole below each other, in one form | Nothing is hidden, later questions help to answer earlier ones, and the form is its own summary before sending |
| Who takes the keys | A prompt `AgentChoice` at the bottom, as for `y` / `n` questions | One way to answer all questions; the view keeps its mode and cursor |
| How marks are shown | In the text, by `Transcript::replace` of this one item | They wrap, scroll and are copied with the text. Each state has a sign, none is told by color alone |
| The chosen row | `▸` in the text and a new look for its lines | As above |
| Digits | Only go to the option | A digit meant for a text must not answer |
| Filter by typing | Goes, also text that fits no option as an own answer | Few options, all in sight; letters would clash with `j`, `k`, `h`, `l` |
| `tab` | Still marks, beside `space` | Known from the picker |
| Sending several | A row of its own | With changeable answers, `ret` on the last question must not end the form |
| `esc` | Keeps the answers, in memory until the choice is answered or withdrawn | Reading elsewhere first is what `esc` is for |
| First 0.3 s without keys | Stays, on opening only, not on each question | `ret` on one question cannot send several; the last row needs a `ret` of its own |
| Two windows at one conversation | Share the chosen row and the marks | They share the text |
| Option previews | Shown under their option if Claude sends them, as code, never as markup. Glyph does not ask for them | The recording has none. Dropping text the user should compare is the same fault as cutting it |
| `PickerKind::AgentChoice` | Removed; `Target::AgentOption` stays | The list of modes for a plan uses the target |
| Dependencies | None | |
| Version bump | Next minor, untagged, **Breaking:** | Typing to filter goes, and digits and letters get another meaning |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-agent/src/{event,incoming}.rs`, `incoming/tests.rs` | `preview` of an option |
| `crates/glyph-editor/src/agent/choice.rs` | The form: answers, chosen row, keys, text with looks; the list goes |
| `crates/glyph-editor/src/agent/choice/tests.rs` (new) | Tests of text and moves |
| `crates/glyph-editor/src/agent/{prompt,look,conversation,report}.rs`, `agent.rs` | Opening, deaf time, the look of the chosen row, bringing it into sight, the question named on the page of all editors |
| `crates/glyph-editor/src/{prompt,pickers,mouse}.rs`, `editor/prompt.rs`, `picker/{mod,action,rank}.rs` | The new prompt, the click, the picker kind removed |
| `crates/glyph/src/app.rs` | The new prompt kind |
| `crates/glyph-ui/src/` (pane, where looks are drawn) | The tint of the chosen row |
| `crates/glyph-editor/tests/agents/{plans,board}.rs`, `tests/keymap.rs`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,editing-model,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The form

State and text without keys: answers by question, chosen row, marks, own
answers, and the block's text with its looks. `preview` is read.

## Phase B — Keys and pointer

The prompt `AgentChoice`, moving, marking, own answers, sending, leaving and
coming back, bringing the option into sight, the click. The picker kind goes.

## Phase C — Look

The tint of the chosen row, in both themes, with `code-blocks` on and off.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Text**: one and several questions; long question, label and explanation;
  line breaks, control characters and Markdown in them; no explanation; a
  preview; more than nine options.
- **One question**: `ret` on a row; several marked; none marked; own answer
  alone and beside marked ones; an empty own answer goes back.
- **Several**: answers in order; one changed before sending; one missing; the
  bytes sent are those of `glyph_agent::choose`, as in today's tests.
- **Leaving**: `esc` and back keeps answers, chosen row and marks.
- **No answer by accident**: keys in the first 0.3 s, digits, letters, click.
- **Withdrawn** while open, and while an own answer is typed.
- **In sight**: option below and above the view, taller than the view, view of
  three rows, new text of a helper agent meanwhile, resized window.
- **Two windows**, and a choice that waits behind another question.
- **Snapshots**: wide and narrow window; one and several questions; chosen row
  on the first line and across wrapped lines; `code-blocks` off.
- By hand in the window with the real `claude`. Uses the maintainer's plan, so
  it is asked for first.
- Tests of the touched crates, those that do not depend on each other at the
  same time, then `make lint`. The full check is left to `CI`.

## Definition of done

- In a window of any width every char of each question and option can be read
  while answering, without leaving the choice.
- Every answer can be seen and changed until it is sent; nothing but `ret`
  sends.
- No way into the old list is left in code or docs.
- `CHANGELOG.md` entries (**Changed** with **Breaking:**, **Fixed**);
  `Cargo.toml` at the next minor, untagged; docs, roadmap row and status
  filled; `CI` green.

## Open risks to watch during implementation

- Each move rewrites a part of the document. `replace` changes only what
  differs, but one span from the old `▸` to the new; with long options check
  that the view does not jump.
- While a question waits, `go_along_to` keeps its start in sight. Going to an
  option far below must win over that.
- The status boxes give way to a question that waits. A tall form may hide
  them all the time it is open.
- Claude Code may send more questions or options than in today's
  recording; the form sets no limit.
- Change 395 touches `agent/prompt.rs` too. Whichever lands second is adapted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waits for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| Asking Claude Code for option previews | Its setting for them is not tried yet | A change of its own, with a recording |
| Wrapped text in the preview of pickers | Other pickers show code there | A change of its own |
| Answering on the page of all editors | That page only reads questions | A change of its own |
