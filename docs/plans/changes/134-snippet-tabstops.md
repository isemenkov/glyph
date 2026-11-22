# Change 134 Implementation Plan — Snippet tabstops (experiment)

Language servers can send completion items as snippets, such as
`foo(${1:a}, ${2:b})$0`. Today Glyph tells servers it takes no
snippets and flattens any it gets anyway into plain text (change
[050](050-lsp-popups.md)). With the `snippets` experiment on:

- Glyph tells servers it supports snippets.
- Accepting a snippet item starts a snippet session: the first
  placeholder is selected, `tab` / `S-tab` jump between tabstops,
  mirrored tabstops are edited together, and a choice opens a menu.

User-written snippet files are not part of this change. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#popups)
(completion accept), [lsp.md](../../architecture/lsp.md) (client
capabilities), the experiments of
[config.md](../../architecture/config.md#experimental-features), and
the menu sources of change [133](133-buffer-words.md).

## Scope recap

In scope:

- **Experiment** `snippets`. While it is on:
  - Glyph sends `completionItem.snippetSupport: true` to servers.
  - Snippet items start a session when accepted.
  - Flipping the experiment restarts running language servers on
    reload (change 117 already restarts servers whose settings
    changed), since capabilities are sent once at `initialize`.
  - Off, nothing changes from today.
- **Parse** (`glyph-editor`, `snippet.rs`): the LSP snippet grammar
  turns into the text to insert plus its tabstops. Each tabstop has an
  index, one or more char ranges (mirrors) and an optional choice list.
  - `$0` / `${0}` is the final stop; without one, the final stop is
    the end.
  - Nested placeholders keep their ranges.
  - Variables known at accept time are resolved: `TM_FILENAME`,
    `TM_FILENAME_BASE`, `TM_DIRECTORY`, `TM_FILEPATH`,
    `TM_LINE_INDEX`, `TM_LINE_NUMBER`, `TM_CURRENT_LINE`,
    `TM_CURRENT_WORD`, `TM_SELECTED_TEXT` (empty), `CLIPBOARD`
    (register `+`), `CURRENT_YEAR` and the other `CURRENT_*` date
    fields, `UUID`.
  - An unknown variable becomes a placeholder with its name, as the
    LSP spec says.
  - Transforms (`${1/re/fmt/}`) insert their tabstop's or variable's
    text untransformed.
  - The parser replaces `plain_snippet` for both paths: off, the
    parsed text is used with the cursor at the final stop, as today.
- **Indentation**: each line of a multi-line snippet after the first
  gets the indentation of the line the item is accepted on. A tab in
  the snippet's text becomes the document's indent unit.
- **Session** (`Editor` per window, one at a time):
  - Accepting places the text at every cursor `accept_edits` picks,
    then selects tabstop 1 (or the lowest index) at each copy. A
    tabstop's mirrors become one selection each, so typing edits them
    all through multi-cursor editing.
  - A tabstop with placeholder text is selected over that text. The
    first edit while it is still selected replaces it (typing,
    `backspace`, `del`, paste); a motion keeps the text and moves the
    cursor.
  - Tabstop ranges are mapped through every transaction while the
    session lives.
  - `tab` (completion menu closed) goes to the next tabstop, `S-tab`
    to the previous one. `tab` on the last tabstop goes to `$0` and
    ends the session.
  - The session ends when:
    - the cursor leaves the snippet's whole range;
    - insert mode is left;
    - an undo or redo runs;
    - a change from another view overlaps a tabstop;
    - a new snippet is accepted (the new one replaces it; no nesting).
- **Choices**: going to a choice tabstop opens the completion menu
  with its options (source `Choice`, from change 133's menu sources).
  Accepting one replaces the tabstop's text. Without 133 landed, the
  first option stays and no menu opens.
- **Look**: the active tabstop's ranges and the others' are drawn with
  a new theme color, `snippet-tabstop` (an underline of the
  placeholder range, the `[colors]` key defaulting to the theme's
  `info` hue).
- **Commands**:
  - `exp_snippets_next` and `exp_snippets_prev` (go to the next /
    previous tabstop) and `exp_snippets_end` (end the session),
    bound by no default key.
  - `tab` / `S-tab` reach the session the way they reach the
    completion menu: a popup-layer key taken only while a session is
    active and the experiment is on. With no session, `tab` types a
    tab as today.
- **Docs**: `editing-model.md` (popups, the session), `lsp.md`
  (capability under the experiment), `config.md` (experiments table,
  the color key), `docs/keymap.md` (popups table), `CHANGELOG.md`.

Out of scope:

- User snippet files (LuaSnip, VS Code `.code-snippets`), snippets
  without a completion item, and a snippet picker.
- Regex transforms applied to text.
- Nested sessions (a snippet accepted inside a running one replaces
  it).
- `insertTextMode` other than the indentation rule above (change 050
  defers it).

## Sources of truth

- [LSP 3.17 snippet syntax](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#snippet_syntax),
  `insertTextFormat`, `completionItem.snippetSupport`.
- `crates/glyph-editor/src/completion.rs` (`plain_snippet`,
  `accept_edits`), `popup.rs` (`accept_completion`, `popup_key`,
  `popups_land`).
- `crates/glyph-lsp/src/client.rs` (`snippet_support`),
  `crates/glyph/src/lsp.rs` (item conversion).
- `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS`), theme
  colors.
- Prior art: Neovim `vim.snippet` (`tab`/`S-tab` while active, the
  session ending when the cursor leaves), VS Code snippet sessions
  (the first edit replaces the placeholder, mirrors).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | Yes, `snippets` | Maintainer's answer |
| Experiment `about` | `Snippets from language servers: placeholders to fill, tab and shift-tab to move between them.` | Written above the key in `config.toml` |
| What decides keeping it | Daily use with rust-analyzer and one more server: argument placeholders save typing more than `tab` taken by the session costs; no stuck sessions or lost text | Experiment rule |
| Sessions keys | `tab` / `S-tab` in the popup layer while a session is active, plus unbound `exp_snippets_*` commands | The experiment rule says the default keymap binds no `exp_` command; the popup layer is not the keymap, just as the menu's `tab` is not. A session without keys cannot be tried in daily use, which is what decides keeping it. Maintainer approved the best option over unbound keys alone |
| Placeholders | Selected; the first edit replaces | VS Code and LuaSnip behaviour; in Helix-style insert mode typing would otherwise insert beside the selection |
| Mirrors | One selection per mirror | Reuses multi-cursor editing instead of a second sync mechanism |
| Session end | Leaving the range, leaving insert mode, undo or redo, an overlapping foreign change | Predictable; Neovim's rule plus the mode rule (no tabstop jumps from normal mode) |
| Unknown variables, transforms | A placeholder with the name; untransformed text | LSP spec for variables; transforms need a regex engine on snippet text and are rare in server items |
| Server restart on toggle | Yes, through change 117's restart | Capabilities are fixed at `initialize` |
| Version bump | Next patch, untagged | New experiment, off by default |

## Files created / modified

Created:

- `crates/glyph-editor/src/snippet.rs` (parse, variables, indentation,
  session)
- `docs/plans/changes/134-snippet-tabstops.md` (this file)

Modified:

- `crates/glyph-editor/src/completion.rs` (`plain_snippet` moves onto
  the parser), `popup.rs`, `editor.rs`, `commands.rs` (`exp_snippets_*`
  commands), `lib.rs`
- `crates/glyph-lsp/src/client.rs` (capability from a client option)
- `crates/glyph/src/lsp.rs`, `app.rs` (option, restart on flip)
- `crates/glyph-config/src/experimental.rs`, theme color key
- `crates/glyph-ui/src/pane.rs` (tabstop marks)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `lsp.md`, `config.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Parser

1. `snippet::parse(text, vars) -> Snippet { text, stops }`. Unit tests
   cover every grammar form, plus property tests: the ranges lie inside
   the text, mirrors have equal text, and the output matches today's
   `plain_snippet` text with the cursor at the final stop.
2. `plain_snippet` uses the parser. The change-050 tests pass
   unchanged.

## Phase B — Session

1. The experiment entry and the capability option. A flip restarts the
   servers.
2. Accept starts a session: indentation, tabstop selections at every
   copy, the first-edit-replaces rule, mapping through transactions,
   and the end rules.
3. `tab` / `S-tab` in the popup layer and the `exp_snippets_*`
   commands.

## Phase C — Choices, look, docs

1. Choice tabstops open the menu (source `Choice`) when change 133 has
   landed.
2. The `snippet-tabstop` color and the pane marks.
3. The docs.

## Tests

- `glyph-editor`:
  - parse: tabstops, nested placeholders, choices, escapes, variables
    known and unknown, transforms passed through;
  - indentation of multi-line snippets;
  - a session: `tab` through stops; typing replaces a placeholder;
    mirrors edit together; `S-tab` back;
  - the end rules, one test each;
  - snippets at three cursors;
  - a choice menu;
  - with the experiment off, accept matches the change-050 behaviour.
- `glyph-lsp`: the `initialize` capabilities with and without the
  option.
- `glyph` (integration): a fake server sends a snippet item, accepting
  it leaves a session, and toggling the experiment restarts the
  server.

## Definition of done

- With `[experimental] snippets = true` and rust-analyzer, completing
  a function call inserts its arguments as placeholders. `tab` walks
  them and ends at `$0`.
- With the experiment off, nothing differs from today.
- `make ci` passes.
- `Cargo.toml` version one patch up, a `CHANGELOG.md` entry under
  Added starting with **Experimental:**, roadmap row `done`, the
  experiments table in `config.md`, and the editing-model, lsp and
  keymap docs updated.

## Open risks to watch during implementation

- `tab` taken by the session when the user wants a literal tab inside
  a placeholder. `exp_snippets_end` or leaving the range frees it;
  watch in use.
- Auto-pairs (change 040) inside a placeholder: the first typed `(`
  replaces the placeholder, then pairs. Check that the order holds.
- Servers that send `$0` only, or the same tabstop index at different
  nesting depths: follow VS Code (the first occurrence with a
  placeholder defines the text).
- Mapping tabstop ranges through edits at their edges: an insert at a
  range's end must grow it (`Assoc::After` at the end,
  `Assoc::Before` at the start).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Parse output equals today's `plain_snippet` (property) | `snippet::plain` keeps today's flattening for the experiment off (later mirrors empty, variables by their default); the property holds it to the old code kept as a test oracle. `snippet::parse` (on) fills mirrors and resolves variables | Filled mirrors and equal-text mirrors cannot both match the old flattening; the experiment rule keeps "off" unchanged. Maintainer: take the best |
| No new dependency | `jiff` 1.0.1 declared in `[workspace.dependencies]` for `glyph-editor` (same features as `trash` pulls) | `CURRENT_*` needs the local zone; already built, no new crate. Maintainer approved |
| Index `$00` like today (not the final stop) | Indices parse as numbers: `$00` is `$0` | LSP grammar `int`; a property test draws single digits |
| Transforms skip to the first `}` | A transform's regex, format (with its `${…}`) and options are skipped as a whole | `${1/(.*)/${1:/upcase}/}` left `/}` behind before |
| "With no session, `tab` types a tab as today" | `tab` with no session does what it did: nothing in insert mode | Insert mode inserts no control text today; unchanged |
| Accepting a completion while a placeholder is selected | Inserts at the placeholder's start; typing first replaces it as planned | Mapping the menu's ranges through a deletion is a separate change if wanted |
| A mirror nested in its own placeholder | Dropped | Its text could never equal the placeholder's |

## Status

Done in 0.11.14 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| User snippet files | Needs a file format, loader and per-language scope | A change when asked, reusing this session |
| Regex transforms | Rare in server items | With user snippets |
| Nested sessions | Rare; replacing is predictable | A change when asked |
