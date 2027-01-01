# Change 382 Implementation Plan — Tell the blocks of a conversation apart

In a conversation with Claude everything but a diff looks alike: prompts,
answers, calls, commands, outputs and questions are text of one color on one
background. Give each kind of block its own look, so that one sees at a
glance who speaks, what ran, how it went and what waits for an answer.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#rows-of-calls),
[config.md](../../architecture/config.md#colors) and changes
[373](373-rendered-markdown.md), [376](376-changes-under-agent-rows.md).

## What is known

- The conversation is one Markdown document. Answers and prompts are drawn
  rendered, all else as written (`Within::Conversation`).
- The colors of the Markdown grammar go over all of it, so an output or a
  command may take the color of a heading, a list or emphasis.
- The only marks of Glyph's own are the lines of a diff (`Marked`,
  `Transcript::mark`), drawn as backgrounds (`Editor::agent_changes`).
- In a conversation taken up again, earlier prompts and answers are written
  as `Key::Note` (`show_past`). Nothing tells them from Glyph's own notes,
  and they are not rendered, though `agents.md` says that the conversation
  shows answers and prompts rendered.
- There is no shell grammar among those of `glyph-syntax`.

## Scope recap

| Block | Look |
|---|---|
| The user's prompt | A tint across the pane and a bar at its left edge |
| Claude's answer | As today: rendered Markdown on the plain background |
| Row of a call | What it does in the text color; time, counts and other parts muted |
| State in the row | `running` blue; `done` green; `failed` and its reason red; `asks` yellow; `refused`, `stopped`, `not answered`, `may have run`, in the background muted |
| Command under the row | The text color on a tint |
| Output under the row | Muted; a red bar at the left edge when the call failed |
| Changes under the row | Red and green as today; the file's name bold |
| Question that waits | A yellow bar and a tint, its first line bold; the rest in the text color |
| Question answered but kept | No bar and no tint |
| Notes of Glyph | Muted, but for a failure, which is red |
| End of a turn | Muted, a thin line across the pane above it |

In scope: the above in live conversations and in those taken up again, and
color keys for it. Earlier prompts and answers are rendered as live ones.

Out of scope: the text itself, which does not change by a char; colors of a
shell or of other languages in commands and diffs; folding; icons; plans,
the usage page, the prompt's own view, the boxes of talks at the lines; the
list of conversations.

## Sources of truth

- `glyph-editor`: `agent/conversation.rs` (`Key`, `Item`, `Transcript`,
  `given`, `asked`), `agent/changes.rs` (`Marked`), `agent/progress.rs`
  (`Call::row`, `in_short`, `details`), `agent/list.rs` (`show_past`),
  `markdown_view.rs` (`Within`).
- `glyph-ui`: `pane.rs` (`lines_in`, `Rows::changes`), `theme.rs`.
- `glyph-config`: `config.rs` (`Colors`), `settings.rs`, `theme.rs`,
  `themes/dark.toml`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, proposed to the maintainer, who then asked for this plan | Only the look of a core feature changes, and each color can be set |
| Where looks come from | From what Glyph knows when it writes the block, kept with the item. Never read out of the text | An output or a purpose written by the agent that says `failed` or looks like a diff must not get that look |
| Marks | `Marked` carries two kinds: a look for a whole line (diff, command, output, output of a failed call) and a look for a range of chars in a line (state, muted part, file name). The looks of whole items (prompt, question, note, end of a turn) follow from the item | One way for all, moving with the text as the diff marks do |
| Who spoke | A field of the item beside its `Key`: user, Claude, Glyph. `show_past` sets it, and `Within` asks it | `last_answer` and `last_note` go by `Key` and must not take earlier text for new |
| Colors of the Markdown grammar | Only on prompts and answers; dropped on all other lines | They mean nothing in a command or an output |
| What a yes allows | Always in the full text color, never muted | It has to be read whole |
| Bold | For file names and the first line of a question, by the face the theme's styles already use | Same cell width, so no line wraps otherwise |
| Meaning by color alone | None: every state keeps its word, every question its first line | Readable without telling red from green, and in a copy |
| The line above the end of a turn | Drawn on the edge of its first row; no row is added | Rows, clicks and scrolling stay as they are |
| Order of backgrounds | Looks of blocks below the cursor's line, search hits and the selection | Those must stay visible on a tint |
| Color keys | New: `agent-prompt`, `agent-prompt-background`, `agent-question-background`, `agent-command-background`, `agent-done`, `agent-muted`. Taken from existing ones: `info` (running), `error` (failed), `warning` (asks, the bar of a question) | New keys only where no existing one has the meaning. A theme without them takes the defaults |
| Default values | Chosen from the palette of the `dark` theme in Phase C and shown to the maintainer as a picture. Text keeps at least 4.5 : 1 on every tint | Muted text is still read, as an output is |
| Shell colors in commands | Not here, though proposed in the discussion | They need a new grammar dependency with its audit, which is a change of its own |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0: no key, command or setting changes its meaning |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/look.rs` (new) | The looks of lines and ranges |
| `crates/glyph-editor/src/agent/{changes,conversation,progress,list,prompt}.rs`, `agent.rs`, `lib.rs` | Marks with looks, who spoke, the question for the looks of the lines in view in place of `agent_changes` |
| `crates/glyph-editor/src/markdown_view.rs` | `Within` by who spoke |
| `crates/glyph-ui/src/{pane,theme}.rs` | Tints, bars, the line, colors and faces of ranges |
| `crates/glyph-config/src/{config,settings,theme}.rs`, `themes/dark.toml` | Color keys |
| `crates/glyph/src/app.rs`, `app/tests.rs` | Color keys to the theme |
| `crates/glyph-editor/tests/agents/{looks.rs (new),changes.rs,rendered.rs}`, `tests/agents.rs`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,config,ui,code-map}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

`app.rs` and `app/tests.rs` have changes of another session that are not
committed; this change starts on them after those are.

## Phase A — Looks in the editor

Looks and who spoke, kept by the transcript and set for every block, live
and taken up again; the diff marks become one of them. Earlier prompts and
answers render. Nothing else to be seen yet.

## Phase B — Color keys

The six keys in config, settings, theme and docs.

## Phase C — Drawing

Tints, bars, the line, colors and faces. Then a picture of a conversation
with every block, shown to the maintainer before the defaults are final.

## Phase D — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Looks**: each kind of block and each state of a call; details after
  `ret` and back; calls of helper agents; a question before and after its
  answer, and one with a comment that stays.
- **Not to be faked**: a purpose holding ` · failed`, an output holding
  `- x · done`, `> `, `# `, `**` and diff signs, a prompt holding a row's
  text: each keeps the look of its own block.
- **Moving**: looks stay on their text when a row above grows, a question
  goes away, an item is taken back, and while an answer streams in.
- **Ranges**: wide chars, emoji and names with control characters before
  the state; a row that wraps inside a range.
- **Text**: the conversation's text is the same as before this change.
- **Taken up again**: the looks are those of the live conversation, earlier
  text rendered; `last_answer` and `last_note` do not return it.
- **UI**: snapshots of every block, a narrow view with wrapped lines, the
  cursor's line, a selection and a search hit on a tint, `space t m` both
  ways, a block that starts above the view.
- **Config**: the keys in a theme and in `[colors]`; a theme without them.
- **Contrast**: text and muted text on each default tint.
- By hand in the window with the real `claude`. Uses the maintainer's plan,
  so it is asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph-config -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- Without reading, one can tell prompts, answers, calls, commands, outputs,
  changes and a waiting question apart, and see which call failed.
- No text of the agent or of an output can take the look of another block.
- Text, search, copy, comments and clicks work as before.
- `CHANGELOG.md` entry (**Added** looks and color keys, **Fixed** earlier
  text not rendered); `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Too much color is as hard to read as none. If the picture of Phase C looks
  busy, tints go first and the colors of states last.
- Long conversations: looks are asked for on every frame, for the lines in
  view only. The search for the first item in view goes from the end, as
  that of the diff marks does; watch its time when scrolled far up.
- An answer with a code fence left open still gives the answers after it
  the color of code ([373](373-rendered-markdown.md)). The calls between
  them no longer take it.
- Rendering earlier text changes how its lines wrap; the place a view is
  opened at has to hold.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A field of the item for who spoke: user, Claude, Glyph | `Block` beside the key: prompt, answer, call, question, note, failure, end of a turn | It says who spoke and gives the look of the whole item; notes, failures and ends of turns share one key |
| `in the background` muted | `done` and `failed` in `done in the background`, `failed in the background` have the colors of those states, the rest is muted | One sees which call failed there too |
| Notes of Glyph muted | The question whether to trust the folder looks like a question that waits | It says what a yes allows, which is never muted |

## Status

Done as 0.14.2 (untagged), but for the try by hand. The maintainer was given the
picture of Phase C and left the choice of the default colors open to the
implementer: they stay as proposed. `CI` is still to run.

| Deferred | Why | Where it would go |
|---|---|---|
| Shell colors in commands | Need a shell grammar, a new dependency | A follow-up change |
| Syntax colors inside diffs | Need a parse of each piece in its own language | A follow-up change |
| The same looks in the boxes of talks at the lines | They draw their text in another way | A follow-up change if wanted |
| Trying it in the window with the real `claude` | Needs the maintainer's screen and account | Before the next tag |
