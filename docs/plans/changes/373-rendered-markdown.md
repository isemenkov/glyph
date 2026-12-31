# Change 373 Implementation Plan — Rendered Markdown

Show Markdown formatted instead of with its marks: headings without `#`,
`**bold**` as bold, lists with bullets, tables in columns. A conversation
with an agent and its plans open rendered; files open as they are written,
as today. A key switches the view between the two.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#editor-state) (soft
wrap, inlays), [syntax.md](../../architecture/syntax.md) (the Markdown
grammars of [123](123-markdown.md)),
[agents.md](../../architecture/agents.md#in-the-editor) and
[keymap.md](../../keymap.md).

## Scope recap

```text
as written                          rendered
## Why it fails                     Why it fails
The **limit** is in `send`, see     The limit is in send, see the docs.
[the docs](https://example.com).
- [x] read                          ☑ read
- retry                             • retry
> Not on reconnect.                 │ Not on reconnect.
| Key | What |                      Key    │ What
|---|---|                           ───────┼───────
| `ret` | Send |                    ret    │ Send
```

(Colors, bold and italic are those the theme already gives.)

In scope:

- A rendered view of Markdown documents. The text, the cursor's offsets,
  undo, search, comments and what is copied stay those of the source; only
  what is drawn differs.
- Rendered by default: conversations and plans. As written by default:
  every other Markdown document.
- `toggle_markdown_view` on `space t m`, for the focused view.
- What is formatted:

  | Element | Rendered |
  |---|---|
  | ATX heading | Without its `#`s, in its heading color and face |
  | Setext heading | Its underline as a line |
  | Bold, italic, strikethrough, code span | Without delimiters |
  | Inline and reference link, image | Its text in the link color; the target hidden, but not in plans |
  | Bare URL, `<url>` | The URL |
  | `-`, `*`, `+` | `•`; numbers stay |
  | `[ ]`, `[x]` | `☐`, `☑` in place of bullet and box |
  | `>` | `│`, one for each level |
  | `---` | A line across the text |
  | Fence | The opening row shows only the language, the closing one is empty; the code as today |
  | Table | Columns padded to one width, `│` between them, a line under the head |
  | Backslash escape | The char it escapes |

Out of scope: text in larger sizes, images, following links, the text of
the prompt to an agent, the usage page, a config key for the default,
folding, HTML and math as anything but their source. Popups and the
answers of talks at the lines are formatted already (`markup.rs`).

## Sources of truth

- [CommonMark](https://spec.commonmark.org/) and the
  [GFM](https://github.github.com/gfm/) tables, task items and
  strikethrough, as `tree-sitter-md` 0.5.4 parses them.
- `crates/glyph-editor/src/wrap.rs` (`breaks`, `x_at`, `offset_at`),
  `rows.rs` (`Wrap`, `ViewRows`), `editor/rows.rs` (`layout_of`),
  `editor/highlight.rs`, `lsp/inlays.rs`, `edit/label.rs` (`Columns`),
  `lsp/inline_diagnostics.rs`.
- `crates/glyph-ui/src/inlay_map.rs`, `pane.rs` (`Screen`, `lines_in`),
  `panes.rs` (hit testing).
- `crates/glyph-editor/src/agent/conversation.rs` (`Transcript`, `Key`)
  and the rule of [agents.md](../../architecture/agents.md#in-the-editor)
  that a question shows all that a yes allows.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | The request wants it on by default for agents and bound to a key, which an experiment may not be |
| How it is drawn | Ranges of a line are drawn as another text, or not at all, over the unchanged source ("stand-ins") | Comments, search, selections, jumps and the agent's text updates all work on chars of the source. A second, generated document (as the popups' rows) would lose them or need every place mapped back; replacing lines by virtual rows would leave nothing for the cursor to stand on |
| Relation to inlays | A stand-in is a range with a text, an inlay the case of an empty range. One map from chars to drawn text serves both; stand-ins belong to the view, inlays to the document | One place decides columns. Two views of a file can differ, so source and rendered text can stand side by side |
| Where the elements come from | A new query `conceal.scm` for `markdown` and `markdown_inline`, read from the document's tree | The tree is there, kept up to date off the frame and by edits, and colors and stand-ins then always agree. `pulldown-cmark` would parse the whole text again for each edit |
| What may be hidden | Markup only. Never HTML, comments, entities, unknown syntax, or a link's title | A reader must not miss content because the view is rendered |
| Questions, calls, outputs | Always as written. In a conversation only the agent's answers and the user's prompts (`Key::Text`, `Said`, `Asked`) are rendered | A yes needs everything in view: a command with `**` or `[a](b)` in it must be seen as it will run |
| Plans | Rendered, but link targets stay in view after the text, and arguments below the plan stay as written | A plan is accepted with a yes, so a target different from its text must be seen |
| Line being edited | In a document that can be edited, every line touched by a selection is drawn as written, in all modes | One sees what one changes, and `h` / `l` never step over chars that are not there |
| Read-only text | Stays rendered under the cursor. `h` / `l` step over hidden chars; when a search or jump lands on hidden text, that line is drawn as written | Reading a conversation must not make lines change width with each `j`; a view that follows the end would else always show its last line raw |
| Copying | `y` gives the source with its marks | It is what is selected, and Markdown is what one pastes on |
| Tables | Aligned when all columns fit the view's width, else as written. Width by `unicode-width`, from the rendered cells, alignment of the delimiter row kept | Aligned rows that wrap are harder to read than the source |
| Rows left over (closing fence, table line, setext underline) | Keep their row | Every line keeps at least one row: scrolling, line numbers and `ViewRows` rely on it |
| Inline changes and side-by-side diffs | A view that shows them draws its lines as written | Removed lines are shown as source, and marks inside words must point at what changed |
| Scope of the switch | The focused view and its document, kept while the view lives, copied by a split; in the prompt it switches the conversation above | As the inline changes (`View::changes_shown`). A switch for all Markdown at once would undo one of the two defaults |
| Name and key | `toggle_markdown_view`, `space t m` | Rule 1 of the keymap: `space t` toggles what views show. `m` is free and one key serves files and agents alike |
| Messages | `Markdown rendered`, `Markdown as written`, `not a Markdown document` | As the other toggles |
| Before the first tree, and lines over `HIGHLIGHT_LINE_LIMIT` | As written | As highlights |
| Dependencies | None | |
| Version | Next patch, untagged | A new feature before 1.0. Conversations look different by default, but no key, command or setting changes, and one key gives the old view back |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-syntax/queries/markdown/conceal.scm`, `markdown_inline/conceal.scm` (new) | The elements |
| `crates/glyph-syntax/src/conceal.rs` (new), `grammar.rs`, `lib.rs` | `conceals(syntax, text, bytes)`: kind and bytes of each element |
| `crates/glyph-editor/src/markdown_view.rs` (new), `markdown_view/table.rs` (new) | Elements to stand-ins, which lines stay as written, tables |
| `crates/glyph-editor/src/line_map.rs` (new) | The map from chars to drawn text, moved out of `glyph-ui`'s `inlay_map.rs` and given ranges |
| `crates/glyph-editor/src/{wrap,rows,view,commands,mouse,lib}.rs`, `editor/{rows,caches,documents,spots}.rs` | Wrapping and x with stand-ins, state of the view, command, motions |
| `crates/glyph-editor/src/edit/label.rs`, `lsp/inline_diagnostics.rs`, `git/diff_split.rs` | Columns through the same map |
| `crates/glyph-editor/src/agent.rs`, `agent/{conversation,plan}.rs` | Defaults, which ranges may be rendered |
| `crates/glyph-ui/src/{inlay_map,pane,panes}.rs` | Drawing, selections, caret and hit testing with ranges |
| `crates/glyph-config/src/default_keymap.toml` | The key |
| Tests | `glyph-syntax` (`conceal.rs`), `glyph-editor/tests/markdown_view.rs` (new), `tests/agents/rendered.rs` (new), `tests/wrap.rs`, `tests/commands.rs`, `glyph-ui/tests/{scene,hit,agent}.rs` with snapshots |
| `crates/glyph-bench/benches/frames.rs` | Scrolling and typing in a rendered file |
| `docs/architecture/{editing-model,syntax,ui,agents,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Elements

The queries and `conceals`, over a line range, layers included. No change
to be seen.

## Phase B — Lines with stand-ins

`line_map.rs`, then wrapping, x and back, labels, diagnostics columns,
drawing, selection, caret and mouse through it. First with inlays alone:
every existing test and snapshot passes unchanged. Then with stand-ins set
by tests.

## Phase C — Markdown in files

Stand-ins of all elements but tables, lines as written at the selection,
`toggle_markdown_view`, the key. Files still open as written.

## Phase D — Agents

Conversations and plans rendered by default, with the parts that stay as
written; motions over hidden chars and landing on hidden text in read-only
documents; the switch from the prompt.

## Phase E — Tables

Column widths, alignment, the fallback to the source, kept per table until
its text or the view's width changes.

## Phase F — Docs and release

Docs, changelog, version, bench numbers, `make lint`, incremental cache
cleared.

## Tests

- **Elements**: each row of the table above, nested (`**a `b` c**`, a list
  in a quote, a task in a numbered list), escaped, unclosed, with CRLF,
  wide chars and emoji; nothing inside code spans, fences, HTML and front
  matter.
- **Nothing lost** (proptest): for any text, source chars that are not
  drawn all belong to an element's marks or to a link target.
- **Map** (proptest): char to x and back gives the same char for every
  char drawn, with and without wrapping, with inlays and stand-ins mixed;
  no row is wider than the view.
- **Defaults**: a `.md` file, a `README.md` preview and a commit message
  as written; a conversation and a plan rendered; prompt and usage page as
  written.
- **Switch**: from file, conversation, plan and prompt; two views of one
  file differ; a split copies it; another document in the view and back
  keeps it; a message in a Rust file; the key in normal and select mode.
- **Editing a rendered file**: the lines at every cursor are as written,
  others change back when left; typing, undo and paste give the text they
  give today; the cursor's row stays on screen when its line changes
  width.
- **Safety**: a question whose command holds `**`, backticks, `[a](b)` and
  `<!-- -->`, a call's details and an output with the same are drawn char
  by char, also after an answer with a fence left open; a plan shows its
  link targets.
- **Conversation**: an answer in pieces, cut inside `**` or a fence, ends
  up drawn as one that came whole; a view following the end keeps
  following; comments sit under the same lines in both views; a search hit
  in a hidden target can be seen.
- **Tables**: alignment, wide chars, a cell with code and a link, missing
  cells, wider than the view, the view made narrower.
- **UI**: snapshots of a conversation and a file in both views, selection
  across hidden marks, block and bar cursor, a click on each kind of
  stand-in.
- Bench: a frame of a rendered `CHANGELOG.md` against the same as written.
- By hand in the window: read a conversation with the real `claude`, and
  edit a rendered file. Uses the maintainer's plan, asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-syntax -p
  glyph-editor -p glyph-ui`, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- Conversations and plans open rendered, files as written, and `space t m`
  switches each view.
- No question, call or output is drawn other than as written.
- A document without stand-ins is drawn as before: no existing snapshot
  changes but those of conversations and plans.
- The bench shows no more than 10 % on a frame of a rendered file, or the
  number and its cause are in Status.
- `CHANGELOG.md` entry (**Added** the view and its key, **Changed** the
  look of conversations and plans), `Cargo.toml` at the next patch,
  untagged; docs, `keymap.md`, roadmap row and status filled.

## Open risks to watch during implementation

- The move of the map in phase B touches wrapping, drawing and hit testing
  of every document. It lands with inlays alone first, so that a fault
  shows in the existing tests.
- Today `x_at` and `offset_at` leave inlays out (`j` / `k` keep the
  grapheme column). Stand-ins have to count, or `j` drifts sideways;
  whether inlays then count too is a change of behaviour: ask, do not
  change it silently.
- Lines that change width when the cursor enters them move the rows below.
  If that disturbs in a wrapped file, holding the cursor's height
  (`set_blocks_holding_cursor` does so for lenses) is the way.
- The conversation is parsed as one text, so a fence left open in an
  answer also takes the answers after it as code, in their colors today
  already. Those would then stay as written. If it happens in practice,
  parsing item by item is a change of its own.
- Between an edit and its new tree, stand-ins come from the moved old
  tree. A range that no longer holds the marks it was made for must be
  dropped, not drawn.
- The glyphs `☐`, `☑`, `•`, `│` and `─` have to be one cell in the bundled
  font, or tables and lists shift.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `☐` and `☑` for task boxes | `□` and `✓` | The bundled font has neither `☐` nor `☑`; a fallback font's are not one cell wide |
| The fence's opening row shows only the language | It shows the whole info string | What follows the language is content, and only markup may be hidden |
| Links and images show their text | Those without text, with a target over a line end, or naming a label without a definition (footnotes too) show as written. In plans `[text][ref]` shows `text [ref]` and a label alone shows as written | Nothing would be left to read, or it is no link |
| Tables as written when wider than the view | Also over 1 000 rows, and when the grammar finds an error in them (`\|\|`) | An edit measures every row again; cells would land in the wrong column |
| `inlay_map.rs` moved to `line_map.rs` | The map moved; `inlay_map.rs` keeps putting texts into a row (`insert_texts`) | That part needs colors, which `glyph-editor` does not have |
| Files as listed | Also `line_spans.rs` (its store of lines by number, `LineStore`, shared), `document.rs`, `command.rs`, `edit/motion.rs`, `editor/{highlight,spots,views}.rs`; not `git/diff_split.rs`, `editor/caches.rs` nor `agent/conversation.rs`; stand-ins in wrapping are tested in `wrap.rs`, `line_map.rs` and `tests/markdown_view.rs` rather than `tests/wrap.rs` | Lines read from a tree are kept and moved like highlights; diffs draw as written |
| Read-only: `h` / `l` step over hidden chars | Word and paragraph motions also go on to a char that shows | Else `w` over a link would turn its line to the source |
| A click on hidden text | Lands on the nearest char that shows | A click must not change the line under it |

## Status

Done in 0.13.129 (untagged). Not tried in the window: reading a
conversation with the real `claude` uses the maintainer's plan and waits
for an OK. The tests of `glyph-syntax`, `glyph-editor`, `glyph-ui` and
`glyph-config` and `make lint` pass; the full check is left to `CI`. No
snapshot without Markdown changed but the three of the command palette,
which count the new command.

Whether inlays count in `j` / `k` is as it was: they do not.

Bench, a 4K frame of `CHANGELOG.md` with soft wrap (`frames -- markdown`,
medians):

| Frame | As written | Rendered |
|---|---|---|
| Still | 193 µs | 310 µs (+61 %) |
| One line scrolled | 467 µs | 517 µs (+11 %) |
| A char typed or deleted | 705 µs | 918 µs (+30 %) |

Over the 10 % aimed at. A still frame builds the text of each row again
(as it does as written, where the row is a borrowed slice): about 1 µs for
each of the 107 rows to put the stand-ins' texts in and move the colors.
A typed char also makes the lines of the screen again. Keeping rows
between frames would save it for all views and is a change of its own; at
under 1 ms the frame is far from its budget.

| Deferred | Why | Where it would go |
|---|---|---|
| A config key for the default of files | Not asked; the key switches each view | Follow-up if asked |
| Keeping the switch over a restart | The inline changes a view shows are not kept either | Follow-up with sessions |
| Headings in larger sizes, images | Rows have one height | Research first |
| Rows kept between frames | It concerns every view, not only rendered ones | A change of its own if frames get tight |
| Following a link from its text | Only the web page of a diagnostic can be opened today (`open_diagnostic_docs`) | A change of its own |
