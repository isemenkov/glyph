# Change 375 Implementation Plan — The agent's page is one item

The conversation with Claude and the prompt below it are two views that
close one by one. They should be one item: neither closes without the
other, and closing the buffer closes both. The conversation should also
scroll along with what Claude writes.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#in-the-editor),
[editing-model.md](../../architecture/editing-model.md#tabs) and changes
[349](349-agent-conversation.md), [372](372-agents-core.md),
[374](374-agent-views-of-their-own.md).

## What is known

Read in the code, not yet reproduced; each phase begins with failing tests.

- **Views.** `show_agent` splits the focused view. After that nothing ties
  the two views together: `C-w q`, `:q`, `:wq` and `C-w o` close one of
  them, `C-w H/J/K/L` moves one away, `C-w =` gives the prompt half the
  height, `C-w n` in the prompt opens a window with the prompt alone.
- **Buffer.** `:bc` in either part already closes both documents
  (`closes_with`, `close_agent_prompt`) and ends the agent. But the
  conversation's view stays and shows another file, also when that file is
  in view beside it. `:bc` on a plan or the usage page shows the tab used
  last, which may be a file, above the prompt.
- **Scrolling.** A view goes along only while its cursor is on the last
  line and in sight (`at_end`). Scrolling up with the wheel drags the cursor
  up; scrolling back down leaves it above the last line, so the view stands
  still though the end is in sight. A click in the text does the same. A
  conversation shown again by its tab lands where it was left, not at what
  was written since. This is the likely cause of the report.

## Scope recap

- Conversation and prompt are one item in the window's layout: closed,
  moved, split off and sized together.
- Closing the buffer closes both documents and both views.
- The conversation scrolls along whenever its end is in sight, and starts
  again when one scrolls back to the end.

Out of scope: keeping conversations in the session, the boxes of talks at
the lines, a key or setting to turn scrolling along off, a mark for new
text below.

## Sources of truth

- `layout.rs` (`Node`, `split_in`, `remove_in`, `equalize`,
  `move_to_edge`, `Shape`), `editor/views.rs` (`remove_view`,
  `close_view`, `close_other_views`, `split_view`), `window.rs`
  (`new_window`, `window_view_count`, `close_focused_or_window`),
  `editor/documents.rs` (`close_buffer_of`, `close_document`).
- `agent.rs` (`show_agent`, `write_conversation`, `at_end`, `go_to_end`,
  `close_agent_prompt`), `agent/plan.rs` (`show_plan`, `leave_plan`),
  `agent/usage.rs`; `mouse.rs` (`scroll_view_top`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, as the maintainer answered | A fix of how a core feature behaves |
| How the two are tied | A new kind of leaf in the layout, `Node::Pair { upper, lower }` with the share of each. Both stay views with focus, cursor and size of their own | The tree itself then cannot hold one without the other. Checks in each command that closes or moves views would miss the next one added |
| `C-w q`, `:q`, `:wq` in either part | Close both views. The agent goes on, the tab brings both back | "Closing only the views keeps it" stays true |
| The pair is all the window shows | It counts as one view: `C-w q` says that the last view cannot be closed; `:q` closes the window, or asks to quit in the last one | As with a single file |
| `C-w o` | In the pair: both stay, the others close. Elsewhere: both close | One item |
| `:bc`, the tab's middle click, the buffer picker's close | Close both documents and end the agent, as today. Their place closes too when the window shows something else; else it shows the last other file, or the dashboard | Today a file beside it may end up in view twice |
| `:bc` on a plan or the usage page shown above the prompt | The conversation comes back in its place | A file above a prompt to Claude is half a page |
| `C-w v`, `C-w s` in either part | A new view of the conversation right of, or below, the whole pair. It is a plain view and closes alone; `:bc` closes it too | Reading above while the pair goes along stays possible, a second prompt is of no use |
| `C-w n` in either part | The new window shows the pair | Else a window with half a page |
| `C-w H/J/K/L` | Move the pair | One item |
| `C-w =` | The pair gets the size of one view; the share of the prompt stays | The prompt is not to grow to half |
| Line between the two; `C-w A-j`, `C-w A-k` | Still change the share of each | The height of the prompt is the user's choice |
| `C-w j`, `C-w k`, `C-w w`, clicks | Go between the parts, as today | Text of the conversation is read and copied |
| When the conversation scrolls along | The last row was in sight before the new text, nothing is selected, and the keys are not in this view or its cursor is on the last line | What one sees decides, not a cursor one does not look at. With the keys in the conversation `k` still gets away from the end, and a selection is never lost |
| Scrolling back to the end | Wheel or scrollbar bringing the last row of a conversation into sight puts a bare cursor on the last line | It goes along again without a key, also with the keys in it |
| Scrolled up | Stays on what it shows, as today; sending a prompt goes to the end | Reading is not disturbed |
| Shown again (tab, list, `space i n`) | At the end | One wants what is new; the list does so today |
| Order | After [374](374-agent-views-of-their-own.md) | Until files stay out of the agent's views, opening one can replace the prompt and break the pair |
| Changed in 374 | Its case without room, where the file takes the conversation's place and the prompt's view closes, replaces the pair by one view | The same result through the pair |
| Dependencies | None | |
| Version | Next patch, untagged | Fixes of the page; no command, key or setting changes its name |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/layout.rs` | `Node::Pair`: areas, edges, least sizes, split, remove, move, equalize |
| `crates/glyph-editor/src/editor/{views,documents}.rs`, `window.rs`, `session.rs` | Removing both views, counting the pair as one, new window, saved layouts |
| `crates/glyph-editor/src/agent.rs`, `agent/{plan,usage,list}.rs` | Showing and closing the pair, scrolling along |
| `crates/glyph-editor/src/mouse.rs` | Scrolling back to the end |
| `crates/glyph-editor/tests/agents/page.rs` (new), `tests/agents.rs`, tests in `layout.rs` | Tests |
| `docs/architecture/{agents,editing-model,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Scrolling along

`at_end` by the rule above, back to the end by the wheel, shown again at
the end. Independent of the pair.

## Phase B — Pairs in the layout

`Node::Pair` in `layout.rs` alone, with its tests. Nothing uses it yet.

## Phase C — The agent's page as a pair

`show_agent` makes a pair; closing, `C-w o`, splitting, moving and new
windows go through it. Plans and the usage page replace the upper part.

## Phase D — Closing the buffer

The place closes with the documents; the conversation comes back after a
plan or the usage page.

## Tests

- **Layout** (proptest, the existing one extended): after any row of
  splits, removals, moves, resizes and equalizing, both views of a pair are
  there and adjacent, or neither is; areas cover the window.
- **Closing views**: `C-w q`, `:q`, `:wq`, `C-w o` from each part and from
  a file beside it; no request ends the agent; the tab brings both back
  with the text typed in the prompt.
- **Pair alone**: `C-w q` refused, `:q` asks to quit, or closes the window
  when there is another.
- **Closing the buffer**: from each part, by tab and by picker; beside a
  file, alone with another file open, and as the last one (dashboard); in
  two windows at once; the agent ends once.
- **Plan and usage page**: `:bc` brings the conversation back; accepting a
  plan does as today.
- **Splits, moves, sizes**: a split is outside the pair and closes alone;
  `C-w =` and moving keep the prompt's share; `C-w n` shows both parts.
- **Scrolling along**: from the prompt after wheel up and back down, after
  a click in the text, after a resize, with a wrapped last line longer than
  the view; with the keys in the conversation, `k` stops it and `G`-like
  motions to the end start it; a selection stays; scrolled up stays; shown
  again after text came is at the end.
- The existing `closing_the_views_keeps_the_agent` and
  `a_reader_at_the_end_follows_and_one_above_stays` keep passing.
- By hand in the window, with the real `claude`: a long answer, wheel up
  and down, each way of closing.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- No command, key or click leaves one part of the page without the other.
- Closing the buffer in either part closes both and leaves no file in view
  twice.
- With its end in sight and nothing selected, the conversation shows new
  text as it comes.
- `CHANGELOG.md` entry (**Changed** closing, **Fixed** scrolling along);
  `Cargo.toml` at the next patch, untagged; docs, roadmap row and status
  filled; `CI` green.

## Open risks to watch during implementation

- `remove_view` takes one view and names one heir. With a pair both go;
  jumps, previews and side-by-side diffs that name either view must be
  dropped for both.
- Places that count or list `leaves()` (sessions, jump labels, comment
  boxes, talks) see two views in one leaf; each has to be read.
- A question that waits must not scroll out of sight because text comes
  after it. If tests show that it can, the view stands still while the
  question is open.
- Phase A touches following and landing, as
  [373](373-rendered-markdown.md) does; its code is unfinished in the
  working tree. Whichever lands second adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `:wq` closes both views | It closes nothing, as before: the conversation is read-only and the prompt has no file, so there is nothing to write | `:wq` stops at the failed save; a test holds it |
| The view stands still while a question is open, if tests show the need | It stands still only once following would hide the question, and goes along again after the answer (`Conversation::stood`) | Without the second half the view stayed behind after each answer |
| With the keys in the conversation its cursor is on the last line | The last line with text counts too when the text ends with a line break | `g e` goes there, and is to start it again |
| After a resize the view goes along | Its end is also brought back into sight when the new size hides it | Else the next text would find the end out of sight |
| Not planned | A plan gone to by its tab, and a conversation opened in a split from the buffer picker, come with the prompt; the tab adds the prompt to a conversation shown without one | Each showed one part without the other |
| Not planned | Closing one of several conversations shows the file used last before another conversation | "The last other file", for all closes alike |
| Tests `closing either part`, `only the prompt in view` of earlier changes | Their setup closed one part alone, which is no longer possible; they close both, or put the usage page above the prompt | |
| By hand in the window, with the real `claude` | Not done | Left to the maintainer |

## Status

Done as 0.13.132 (untagged), but for the try by hand. `CI` is still to run.

| Deferred | Why | Where it would go |
|---|---|---|
| A mark that new text is below while scrolled up | Not asked | Follow-up if missed |
| Trying it in the window with the real `claude` | Needs the maintainer's screen and account | Before the next tag |
| Scrolling along in the boxes of talks at the lines | Another kind of view, not the agent's page | Follow-up if asked |
