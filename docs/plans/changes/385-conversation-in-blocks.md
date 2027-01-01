# Change 385 Implementation Plan — The conversation in blocks, as source code

A conversation with Claude still reads as a wall of text, though each kind
of block has had its own look since change [382](382-blocks-told-apart.md).
Show it in boxes as source code is shown: a box for each call, boxes in it
for its command, each changed file and its output, gaps between them, and
the code of changes in the colors of its language.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#looks-of-blocks),
[editing-model.md](../../architecture/editing-model.md) (code blocks),
[ui.md](../../architecture/ui.md), [config.md](../../architecture/config.md#colors)
and changes [132](132-code-blocks.md), [153](153-sibling-block-gaps.md),
[376](376-changes-under-agent-rows.md).

## What is known

- The tints of change 382 are about 1.06 to 1.09 : 1 against the
  background of the `dark` theme, hardly to be seen.
- Rows of calls follow each other without a gap, and begin with `- ` as the
  lists in answers do. Calls that went well have no edge of any kind.
- A conversation already goes through the code blocks of source files
  (`Editor::code_blocks`), but as Markdown: only code fences, quotes, tables
  and HTML become boxes. Calls, their commands, changes and outputs do not.
- That drawing has what is wanted: nested boxes with rounded corners, gaps
  of a quarter line between them, no row added to the text.
- Lines of a diff have one text color. `markup::highlight` already colors a
  piece of code by its grammar, for hovers and completion.
- There is no shell grammar among those of `glyph-syntax`.

## Scope recap

| Part | Shown as |
|---|---|
| Call with something under it | A box; its row is the head, the rest inside |
| Command, each changed file, output | A box of its own inside that of the call |
| Calls of one line in a row, as reads and searches | One box around all of them |
| State of a call | A dot in its color in place of the `-` of the row; the word stays |
| Call that failed | A red bar along its whole box, not only its output |
| Prompt | A box in the color of prompts |
| Question that waits | A box in its color, with the yellow bar |
| Answer | As today on the plain background, its code fences and tables in boxes |
| Code in changes | The colors of the file's language over the red and green |
| `$` before a command | Muted |

In scope: the above in live conversations and in those taken up again, with
details shown by `ret` or not, and stronger default tints.

Out of scope: the text, which does not change by a char; showing less of it
or joining calls into one row; colors of a shell in commands (see the
deferral table); plans, the usage page, the list of conversations, the boxes
of talks at the lines.

## Sources of truth

- `glyph-editor`: `code_block.rs` (`Edges`, `BlockEdges`, `Chunk`),
  `rows.rs` (`ViewRows::gap`), `agent/look.rs` (`Marks`, `Marked`),
  `agent/conversation.rs` (`Transcript`), `agent/changes.rs`,
  `agent/progress.rs`, `markup.rs` (`highlight`), `line_map.rs` (`StandIn`).
- `glyph-ui`: `code_block.rs` (`tints`, `rule`), `pane.rs`
  (`agent_backgrounds`, `agent_marks`, `agent_colors`), `theme.rs`.
- `glyph-config`: `Colors`, `themes/dark.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, proposed; the maintainer confirms it with this plan | Only the look of a core feature changes |
| How boxes are drawn | By the code blocks of source files, which get the blocks of a conversation from its transcript | One look and one set of rules for gaps, corners, clicks and scrolling |
| Where blocks come from | From what Glyph knows when it writes the item, as the looks do. In answers and prompts from Markdown, as today | Nothing an output writes may open or close a box |
| Blocks of one line | Allowed in a conversation, not in source files | Most commands are one line |
| Gaps | Those of code blocks, at most a quarter line for each side and one between siblings | No row is added, so text, clicks and comments stay as they are |
| With `code-blocks` off | The flat tints and bars of today, colors of code stay | The setting says that no boxes are wanted |
| Cursor's block | The dashed rule beside it, and `[ i` / `] i` go by these blocks | As in source files |
| Language of a change | By the file's name, as for opened files; none known, one color as today | |
| How a change is colored | Lines before and lines after each parsed as one piece, without numbers and signs. Only what is shown, up to the limit of `markup::highlight`; past it one color | A piece is not a whole file, so a few colors may be wrong, as in any diff viewer |
| What a yes allows | Colors of code, but comments keep the full text color | A muted part could be missed before a yes |
| Meaning by color alone | None: the word of each state stays | |
| Color keys | New: `agent-call-background`. `agent-prompt-background`, `agent-question-background` and `agent-command-background` get stronger defaults | Themes that set them keep their values |
| Default values | Chosen from a picture shown to the maintainer before they are final. Text and muted text keep at least 4.5 : 1 on every tint, over red and green too | |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible: no key, command or setting changes its meaning |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/code_block.rs`, `code_block/tests.rs` | Blocks given by a conversation, of one line too |
| `crates/glyph-editor/src/agent/{look,conversation,changes,progress}.rs`, `agent.rs` | Blocks and colors of code kept with each item; the dot |
| `crates/glyph-editor/src/agent/code.rs`, `agent/code/tests.rs` | The colors of pieces of files |
| `crates/glyph-bench/benches/frames.rs`, `Cargo.toml` | The bench of a conversation |
| `crates/glyph-editor/src/{markdown_view,markup}.rs` | The dot as a stand-in; coloring a piece of code |
| `crates/glyph-ui/src/{code_block,pane,theme}.rs` | Colors of boxes by kind, the bar along a box, colors of code |
| `crates/glyph-config/src/{config,settings,theme}.rs`, `themes/dark.toml`, `crates/glyph/src/app.rs`, `app/tests.rs` | The color key |
| `crates/glyph-editor/tests/agents/`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,config,ui,editing-model,code-map}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Blocks in the editor

The transcript gives the blocks of its items; `Editor::code_blocks` and the
gaps take them, joined with those of Markdown in answers.

## Phase B — Drawing

Boxes in the color of their kind, the bar of a failed call, the dot, the
color key. Then a picture of a conversation with every block, shown to the
maintainer before the defaults are final.

## Phase C — Colors of code

Changes, in short and in the details, and in questions.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Blocks**: each kind of item; a call with and without a command, changes
  of several files, an output; a run of calls of one line, broken by an
  answer; details after `ret` and back; calls of helper agents.
- **Not to be faked**: an output holding code fences, quotes, tables, `- `
  or diff signs opens no box and ends none.
- **Moving**: blocks stay on their text when a row above grows, a question
  goes away, an item is taken back, and while an answer streams in.
- **Gaps**: clicks, scrolling by keys and by the pointer, staying at the
  end, comments under a line in a box, the row of a turn under way.
- **Colors**: a language known and unknown, a change that starts inside a
  string or a comment, wide chars, a line cut at 400 chars, the limit, a
  comment in a question.
- **Text**: the same as before this change, in search and copy too.
- **Settings**: `code-blocks` off and on again in a conversation; a theme
  without the new key; source files drawn as before.
- **UI**: snapshots of every block, a narrow view with wrapped lines, a box
  that starts above the view, cursor line, selection and search hit in a box.
- **Contrast** of text and muted text on each default tint.
- The bench of a frame, on a long conversation at its end and far up.
- By hand in the window with the real `claude`. Uses the maintainer's plan,
  so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph-config -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- One sees without reading where each call begins and ends, what is its
  command, its changes and its output, and which call failed.
- Code in changes has the colors it has in its file, but for pieces cut
  where their start is not known.
- No text of the agent or of an output can open, close or color a box.
- Text, search, copy, comments, clicks and source files work as before.
- `CHANGELOG.md` entry (**Added** boxes, colors of code and the color key,
  **Changed** default tints); `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The edges of blocks are kept over edits by rules for source code. Those of
  a conversation change with its items, not only its text: they must be
  found anew when the transcript changes, and never be read between the edit
  of the text and that of the marks.
- Finding them anew with each piece of an answer that streams in must not
  grow with the length of the conversation.
- Boxes, tints, red and green, and colors of code together may be too much.
  If the picture looks busy, the boxes inside a call lose their tint first
  and keep their gaps.
- Blocks of one line reach code that so far saw two lines or more: corners
  and the order of gaps.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Boxes inside a call have a tint | A command lies on a darker ground, files and outputs on the plain background | Lighter boxes in each other left muted text under 4.5 : 1, and looked busy |
| Boxes start at the indent of their text, as in source files | Those of a conversation have no indent | Wrapped lines begin at the edge of the view and stuck out of them |
| A red bar along the whole box of a failed call | In a box shared by calls of one line, only beside the row of the one that failed | The others did not fail |
| Text and muted text at least 4.5 : 1 over red and green too | Checked for the text; muted is checked on all but changed lines. Colors of the language have at least 3.5 : 1 there | Nothing muted stands on a changed line. More than 3.5 : 1 would take most colors their hue; only comments are moved, which had 2.4 to 2.7 : 1 |
| Lines before and after a change parsed as one piece | Each piece of a file on its own | Code between two pieces is missing, so the one before would spoil the next |
| Comments in a question keep the text color | Markup too | It is set back by themes as well |

## Status

Done, but for trying it in the window with the real `claude`. The maintainer
left the default colors to the implementation.

A 4K frame of a conversation takes 0.17 ms with 20 calls and 0.23 ms with
2 000, at its end as at its start. A piece of an answer with its frame takes
0.44 ms and 1.14 ms; boxes are 0.16 ms of both, the rest grew with the
conversation before too.

| Deferred | Why | Where it would go |
|---|---|---|
| Colors of a shell in commands | Need `tree-sitter-bash` (0.25.1, MIT), a new dependency with its audit or an exemption; it would color `.sh` files and fences too | The change right after this one |
| Less text: outputs of commands that went well hidden until `ret`, runs of reads as one row | Changes the text, and part of what change 376 added; better judged with the boxes there | A follow-up change if still wanted |
| Trying it with the real `claude` | Uses the maintainer's plan, so it is asked for first | After approval |
| The same boxes in talks at the lines | They draw their text in another way | A follow-up change if wanted |
