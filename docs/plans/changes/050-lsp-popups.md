# Change 050 Implementation Plan — LSP popups

Step S32 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
the language server's answers show up next to the cursor. `space k`
opens a hover popup with the diagnostics under the cursor (full
messages, not the minibuffer's first line) and the server's hover
documentation; typing in insert mode opens a completion menu that
filters as the word grows and inserts the chosen item; typing `(` or
`,` in a call shows the signature with the current parameter marked.
All three are one `Popup` layer anchored at a document position.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (sans-io `Client`,
server tasks, position conversion, generations),
[editing-model.md](../../architecture/editing-model.md#language-servers)
(sync, diagnostics, `diagnostic_at_cursor`),
[ui.md](../../architecture/ui.md) (compositor stack, `Overlay`,
picker box, `caret`, hit testing; the `Popup` row of the components
table), [render.md](../../architecture/render.md#text) (`ColorSpan`,
shaped lines), [syntax.md](../../architecture/syntax.md) (parse and
highlight a text), [config.md](../../architecture/config.md) and
changes [034](034-lsp-foundation.md), [037](037-fuzzy-picker.md) and
[049](049-mouse.md).

## Scope recap

In scope:

- **Requests in `glyph-lsp`**: `textDocument/hover`,
  `textDocument/completion`, `completionItem/resolve`,
  `textDocument/signatureHelp`, and `$/cancelRequest`. The `Client`
  returns a `RequestId` for each, and answers come back as events
  tagged with it: `Hover { id, contents }`, `Completion { id,
  incomplete, items }`, `Resolved { id, item }`, `SignatureHelp { id,
  help }`, `RequestFailed { id, message }`. `RequestCancelled`
  (-32800) and `ContentModified` (-32801) answers are dropped and
  never reported. Requests made before the handshake are refused
  (`None`), because their positions would be stale by the time the
  server could answer.
- **Capabilities**: the client offers `hover.contentFormat` (markdown,
  plaintext), `completion` (`completionItem.snippetSupport: false`,
  `documentationFormat`, `insertReplaceSupport`,
  `labelDetailsSupport`, `resolveSupport.properties: ["documentation",
  "detail"]`, `contextSupport`) and `signatureHelp`
  (`documentationFormat`, `parameterInformation.labelOffsetSupport`,
  `activeParameterSupport`, `contextSupport`). `Ready` gains
  `Features`, read from the server's answer: `hover`, `completion {
  triggers, resolve }`, `signature { triggers, retriggers }`; a
  feature the server does not have is never requested.
- **Markup** (`glyph_editor::markup`): `MarkupContent` and the
  deprecated `MarkedString` forms become `Markup`, styled lines with
  role spans (`Heading`, `Code`, `Link`, `Emphasis`, `Syntax(name)`).
  Markdown is parsed with `pulldown-cmark` (0.13.6, no default
  features) once per answer into blocks: paragraphs, headings, bullet
  and numbered lists (nested, indented two cells a level), block
  quotes (`│ ` prefix), rules, tables as their cells joined by two
  spaces, inline code, links as their text, hard and soft breaks.
  Code fences whose info string names a language of `languages.toml`
  by its name or one of its `file-types` (`rust`, `rs`) are
  highlighted by `glyph-syntax`; other fences and indented code are
  shown in `Code`. HTML is shown as text. Plain text is shown as is,
  its line breaks kept.
- **Wrapping**: the blocks are laid out into rows for a width in
  cells, counted as the picker counts them (one char, one cell, cut
  on grapheme boundaries): prose wraps at word boundaries (a word
  wider than the row is cut by grapheme), list items hang under their
  text, code is not wrapped but cut with `…`. The compositor reports
  the room the popup has (`Compositor::popup_size`, as `picker_rows`)
  and the binary passes it to `Editor::set_popup_size(columns, rows)`,
  so wrapping, the row count and the scroll clamp live in the editor
  and are tested without a window; the layout is cached per width.
- **Hover**: `hover` (normal and select mode, `space k`) at the
  primary cursor. The popup shows first the diagnostics covering the
  cursor, most severe first, each as its severity name in its color,
  its full message and `(source code)`, then a rule, then the hover
  documentation. Without a server or hover capability it shows the
  diagnostics alone; with neither, the message `no hover information`.
  The diagnostics part opens at once, the hover part is added when it
  arrives (one redraw, the box grows). `C-d` / `C-u` scroll a popup
  taller than its box by half a box; any other key closes it and then
  does what it does.
- **Completion** in insert mode:
  - **Trigger**: after typed text when the server has completion and
    `auto-completion` is on: typing a server trigger character
    requests at once (`triggerKind = TriggerCharacter`); typing a word
    char (the `w` object's word class) with at least
    `completion-trigger-len` word chars before the cursor requests
    after `completion-delay` ms without another key (`Invoked`). `C-x`
    requests at once, whatever the word length. Only the primary
    cursor asks.
  - **Menu**: up to 10 rows under the cursor line (above it when
    there is no room below), as wide as the longest label plus kind
    and detail up to 60 cells, left edge at the start of the word
    being completed. A row: a two-letter kind (`fn`, `st`, `md`, `kw`,
    …, from `CompletionItemKind`), the label with the chars the
    filter matched in `picker-match`, `labelDetails` / `detail` in the
    dimmed color, cut at the right with `…`; a deprecated item (tag
    `1` or `deprecated: true`) has its label dimmed too. Beside it (right, else
    left, else not shown) a box with the selected item's
    documentation, asked with `completionItem/resolve` 100 ms after
    the selection settles when the item has none and the server
    resolves.
  - **Filter**: the word before the cursor (from the server's edit
    range start, else the word start) is matched against `filterText`
    (else the label) with `nucleo-matcher`, as the picker does; items
    are ranked by score, then `sortText` (else the label), then server
    order. `preselect` items go first while the filter is empty. A
    list marked `isIncomplete` is asked again on each typed char
    (`TriggerForIncompleteCompletions`), the old rows kept and
    filtered locally until the answer comes. No match closes the menu.
  - **Keys while the menu is open** (fixed, like the picker's):
    `down` / `C-n` select the next row, `up` / `C-p` the previous,
    wrapping; `tab` accepts the selected row; `ret` accepts it once a
    row was chosen with a key, else closes the menu and inserts the
    line break (so an auto-opened menu never eats `ret`); `esc` closes
    the menu and leaves insert mode as always; every other key closes
    or refilters it (typing, `backspace`) and does what it does.
    Moving the cursor out of the word, leaving insert mode, a click
    and a document change from elsewhere close it.
  - **List defaults**: `CompletionList.itemDefaults` (`editRange`,
    `insertTextFormat`, `data`, offered in
    `completionList.itemDefaults`) fill what an item leaves out. Each
    item's `data` is kept as raw JSON and sent back unchanged in
    `completionItem/resolve`.
  - **Accept**: one transaction, in the insert's undo step. The
    item's `textEdit` (an `InsertReplaceEdit` uses its `insert`
    range), else `insertText` (else the label) over the word before
    the cursor. The range's start is the answer's, mapped to the
    current text ([positions](#scope-recap) below); its end is the
    primary cursor, so chars typed while the answer was on its way
    are replaced, not left after the insertion. Other cursors whose text before them matches the
    primary's replaced text get the same edit at the same offsets
    (Helix rule), others get nothing. `additionalTextEdits` (imports)
    are applied in the same transaction. An item the server marks as
    snippet (`insertTextFormat = 2`, sent despite
    `snippetSupport: false`) is turned into plain text: tabstops
    dropped, placeholders replaced by their default text, the cursor
    at `$0`, else at the end.
- **Signature help** in insert mode: typing a server trigger char
  requests it (`TriggerCharacter`); while shown, a retrigger char or
  any edit inside the call asks again (`isRetrigger`, the shown help
  passed as `activeSignatureHelp`). The box sits above the cursor line
  (below when there is no room), left edge at the cursor: the active
  signature's label with the active parameter (a string, its first
  match in the label, or a `[start, end]` offset pair in code units
  of the negotiated encoding) in `signature-active`, `n/m` when there
  are several signatures, then its documentation and the parameter's.
  `A-n` / `A-p` step through signatures. The completion menu, when
  open, takes the space below and the signature box goes above.
  Leaving insert mode, `esc` or a null answer closes it;
  `signature_help` asks by hand (no default key, in the palette).
- **Stale answers**: every request carries the document's version, a
  sequence number per kind and the rope it was made on (a cheap
  clone). An answer whose sequence is not the latest of its kind is
  dropped, and the earlier request is cancelled with
  `$/cancelRequest` when a newer one replaces it. Hover and signature
  answers are dropped when the document changed since. A completion
  answer is kept while the primary cursor is still in the word the
  request was made in and every edit since lies in that word (typing
  and `backspace` while waiting); otherwise it is dropped.
- **Positions**: the editor turns the primary cursor into an LSP
  position in the negotiated encoding (`glyph_core::position`, as
  `TextChange`s do). The server task turns answer ranges into char
  ranges against the request's rope with `char_at`, off the UI
  thread; the editor maps them through the transactions applied since
  (composed while a completion is open), as it maps diagnostics.
- **`Popup` component** in `glyph-ui`, an `Overlay` above the panes
  and under the picker: a box on `popup-background` with a 1 px
  `popup-border`, 4 px padding, anchored at the cursor's pixel place
  from the focused pane's last frame (the same rows hit testing
  uses), flipped above or below to fit and pushed left to stay in the
  window; at most 60 % of the window height and 80 cells wide, wider
  content wrapped (markup) or cut with `…` (menu rows). It draws only
  for the focused view, and nothing when the anchor is scrolled out of
  view. The completion menu, its doc box and the signature box are
  three boxes of the same component. `caret` stays the pane's.
- **Pointer**: a click anywhere closes every popup (and then does what
  it does); the wheel over a popup scrolls it instead of the pane;
  `Hit::Popup` over a box.
- **Config**: `auto-completion` (`true` / `false`, default `true`),
  `completion-trigger-len` (1 to 10, default 2), `completion-delay`
  (0 to 2000 ms, default 250).
- **Colors**: `popup-background`, `popup-border`, `markup-heading`,
  `markup-code`, `markup-link`, `signature-active`.
- **Bench**: a completion refilter over 5 000 items and a hover popup
  of 200 markdown lines laid out, next to the picker bench (expected
  under 1 ms each; recorded in Status).

Out of scope:

- Hover on pointer rest (needs a delay and a pointer-to-position
  rule of its own; the click and wheel rules above are all).
- Snippets with tabstops (Phase 4); items are taken as plain text.
- `commitCharacters`, completion item `command`s, `insertTextMode`
  (`adjustIndentation`), word completion from the buffer without a
  server.
- Inlay hints, code lens, semantic tokens, a diagnostics picker
  (`space d`), inline diagnostic text at line ends.
- Go-to-definition, references, formatting, code actions, rename
  (S33).
- Mouse in the completion rows (clicking a row to accept).

## Sources of truth

- [LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/):
  `textDocument/hover` (`Hover`, `MarkupContent`, `MarkedString`),
  `textDocument/completion` (`CompletionParams`, `CompletionContext`,
  `CompletionList`, `CompletionItem`, `InsertReplaceEdit`,
  `CompletionItemKind`, `InsertTextFormat`), `completionItem/resolve`,
  `textDocument/signatureHelp` (`SignatureHelpContext`,
  `SignatureInformation`, `ParameterInformation`), `$/cancelRequest`,
  `ErrorCodes.RequestCancelled` / `ContentModified`, and the
  snippet syntax (to strip it).
- Helix `helix-term/src/ui/{completion,menu,popup,markdown,lsp}.rs`
  and `helix-term/src/handlers/{completion,signature_help}.rs`:
  `space k`, `C-x`, `completion-trigger-len = 2`, a 250 ms idle
  delay, multi-cursor accept rule, popup flip, `C-d` / `C-u` in the
  hover popup, `A-n` / `A-p` in signature help. Behaviour copied
  where named; `ret` accepting only a chosen row, the doc box and the
  diagnostics-in-hover part from VS Code.
- VS Code `editor.suggest.insertMode = insert` (insert range of an
  `InsertReplaceEdit`) and its hover (diagnostics above the
  documentation).
- `rust-analyzer` answers captured from the dev image for the protocol
  tests (hover markdown with ` ```rust ` fences, completion with
  `textEdit`, `additionalTextEdits` and `isIncomplete`, signature help
  with offset labels).
- [CommonMark 0.31](https://spec.commonmark.org/0.31.2/) through
  `pulldown-cmark` for what markdown parses to.
- `crates/glyph-lsp/src/{client,protocol}.rs`,
  `crates/glyph/src/lsp.rs` (`char_at`, server tasks),
  `crates/glyph-editor/src/{diagnostic,picker,sync,object}.rs`,
  `crates/glyph-ui/src/{picker,panes,hit,compositor}.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| One change for the four popups | Hover, diagnostics, completion and signature help together, as step S32 names them, in phases that review alone | They share the request plumbing, the stale-answer rule, the markup renderer and the `Popup` component; split into two changes, the first would build the shared parts without the user of them that tests their design (completion's late answers and multi-box placement) |
| Diagnostics popup | The diagnostics part of the hover popup, shown without a server too | One key for "what is here", as VS Code; a second popup with the same anchor and rules would only add a key |
| Hover key | `space k` | Helix's binding; `space` menu has it free |
| Request ids | `Client` returns a `RequestId`, answers are events carrying it; the editor's sequence number is mapped to it in the server task | Keeps `glyph-lsp` free of editor types; the task is where both are known |
| Stale answers | Sequence per kind plus document version; superseded requests get `$/cancelRequest` | A late answer must never land on changed text; cancelling saves rust-analyzer work on every keystroke |
| Requests before the handshake | Refused | The position would describe text that changed by the time the server answers |
| Where position conversion runs | Editor → LSP in `glyph-editor` (it knows the encoding since `sync`); LSP → chars in the server task with `char_at` against the request's rope, then mapped by the editor through later transactions | Answer positions describe the text the request was made on; converting them against the current text (as diagnostics can, being versioned and replaced) would misplace every edit after a keystroke. The task keeps thousands of conversions off the UI thread |
| Late completion answers | Kept while the cursor stays in the requested word; the edit's end becomes the cursor | Typing faster than the server is the normal case; dropping those answers would show no menu for fast typists, keeping them unmapped would leave the typed chars after the insertion |
| `itemDefaults` | Offered and applied | Servers that use it (TypeScript, Pyright) leave `editRange` out of every item; without it they fall back to larger answers or wrong ranges |
| Popup size | Compositor reports columns and rows, `Editor::set_popup_size` | Same pattern as `set_picker_height`; wrapping and scroll clamping stay pure and in one place |
| Cells | One char, one cell, as the picker and tab bar count | One rule across the UI; shaped widths would need the shaping pass before layout. A wide char makes a row look a cell longer, clipped by the box |
| Snippets | `snippetSupport: false`; snippet items sent anyway are turned into plain text | Tabstops are Phase 4; servers that ignore the capability still insert usable text |
| Resolve | `resolveSupport.properties` lists `documentation` and `detail` only | Servers then send `additionalTextEdits` (imports) up front, so accepting never waits for a round trip; documentation stays lazy |
| Edit range | `insert` range of an `InsertReplaceEdit` | VS Code's default; replacing the rest of the word by default deletes text the user typed after the cursor |
| Multi-cursor accept | Same edit at cursors whose preceding text matches | Helix rule; applying it blindly at other cursors corrupts unrelated text |
| `ret` in the menu | Accepts only after a row was chosen with a key | An auto-opened menu must not turn a line break into an insertion; `tab` always accepts |
| `esc` in the menu | Closes it and leaves insert mode | `esc` means normal mode in a modal editor; eating it is the common annoyance of completion plugins (Helix behaves the same) |
| Menu and popup keys | Fixed in code, not in `keymap.toml` | Same as the picker's keys; a keymap layer for popups is not designed yet |
| Auto-completion defaults | On, trigger length 2, 250 ms | Helix's defaults; rust-analyzer answers in that time on a warm workspace |
| Filtering | Local with `nucleo-matcher` unless `isIncomplete` | Already a dependency and used by the picker; asking the server on every key is slower and many servers return a fixed list |
| Markdown parser | `pulldown-cmark` 0.13.6 (MIT, MSRV 1.71), new dependency, `default-features = false` (drops `getopts` and the HTML writer), approved by the maintainer | Hover and docs are CommonMark from every server; a hand-written subset gets fences, nesting and escapes wrong, and the crate is small, maintained and used by Helix and rustdoc. Its only dependencies without the defaults are `bitflags`, `memchr` and `unicase` |
| `esc` alternative weighed | Closing only the menu (VS Code) | Rejected: needs two `esc` to reach normal mode only while a menu happens to be open, so the key's effect depends on timing of a server answer |
| Code fences | Highlighted with `glyph-syntax` when a grammar exists | rust-analyzer's hover is mostly a ` ```rust ` block; plain gray code loses the type at a glance |
| Styles | Color only (headings, code, links, emphasis in colors) | `ColorSpan` carries color only; bold and italic need font variants in the renderer, a change of its own |
| Popup placement | Anchored at the cursor's pixel place of the last frame, flipped to fit | Same frame the user sees, same source as hit testing |
| Where the markup lives | `glyph_editor::markup`, roles not colors; `glyph-ui` maps roles to theme colors | Pure and tested without a window; highlighting needs `glyph-syntax`, which the editor already uses |
| New colors | `popup-background` (mantle `#181825`), `popup-border` (surface1 `#45475a`), `markup-heading` (blue `#89b4fa`), `markup-code` (peach `#fab387`), `markup-link` (sapphire `#74c7ec`), `signature-active` (yellow `#f9e2af`) | Catppuccin Mocha roles matching the picker's box; a border tells the popup from a pane of the same color |
| Config keys | `auto-completion`, `completion-trigger-len`, `completion-delay` | Helix's names for the first two; the delay is the one knob users of slow servers ask for |
| `signature_help` key | None by default, in the palette | It opens by itself on `(`; insert mode has few free keys |
| No `[experimental]` | Planned Phase 3 step, on by default | `auto-completion = false` is the way out |
| Version | 0.3.3, patch, untagged | New backwards-compatible feature before 1.0: new commands, keys and config keys only; nothing existing changes |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.3.3; `pulldown-cmark` in `[workspace.dependencies]` |
| `crates/glyph-lsp/src/protocol.rs` | Hover, completion, resolve, signature help and cancel types; client and server capabilities |
| `crates/glyph-lsp/src/client.rs` | `RequestId`, `hover`, `completion`, `resolve`, `signature_help`, `cancel`; `Pending` kinds; answer events; `Features` in `Ready` |
| `crates/glyph-lsp/src/client/tests.rs` | Scripted answers, captured rust-analyzer bodies |
| `crates/glyph-editor/Cargo.toml` | `pulldown-cmark` |
| `crates/glyph-editor/src/markup.rs` | New: `Markup`, `Role`, markdown and plain text to blocks, rows for a width (cached), fence highlighting by language name or file type |
| `crates/glyph-editor/src/popup.rs` | New: popup state (`Hover`, `Completion`, `Signature`), anchor, scroll, close rules, key handling |
| `crates/glyph-editor/src/completion.rs` | New: triggers, delay deadline, filter and rank, accept (edits, other cursors, snippet stripping), `C-x` |
| `crates/glyph-editor/src/signature.rs` | New: trigger and retrigger, active signature and parameter |
| `crates/glyph-editor/src/request.rs` | `Request::{Hover, Completion, Resolve, SignatureHelp}` with document, version, sequence, position |
| `crates/glyph-editor/src/editor.rs` | Popup routing in `dispatch_key` and `insert_text`; `hover_result`, `completion_result`, `resolve_result`, `signature_result`; `set_popup_size`; `deadline`, `tick`; transactions since a request composed for mapping answers |
| `crates/glyph-editor/src/diagnostic.rs` | Diagnostics covering a position, full form for the popup |
| `crates/glyph-editor/src/commands.rs`, `lib.rs` | `hover`, `completion`, `signature_help` commands; module exports |
| `crates/glyph-config/src/config.rs`, `color.rs`, `default_keymap.toml` | Three keys, six colors, `space k` and insert `C-x` |
| `crates/glyph-ui/src/popup.rs` | New: `Popup` component, placement, menu rows, markup lines, scroll, hit |
| `crates/glyph-ui/src/compositor.rs`, `panes.rs`, `hit.rs`, `theme.rs`, `lib.rs` | Stack order, `popup_size`, cursor anchor from the last frame, `Hit::Popup`, colors |
| `crates/glyph-ui/tests/` | Scene harness popups |
| `crates/glyph/src/lsp.rs` | Commands for the new requests (with the request's rope), sequence ↔ id map, cancel, answers to chars in the task, `Features` per server |
| `crates/glyph/src/app.rs` | Requests routed, editor deadline in `about_to_wait`, popup wheel and click, colors and config |
| `crates/glyph/src/lsp/tests.rs` | Script server answering hover, completion and signature help |
| `crates/glyph-bench` | Refilter and markup layout cases |
| `docs/architecture/lsp.md` | Requests, capabilities, events, features list |
| `docs/architecture/editing-model.md` | New "Popups" section: hover, completion, signature help, stale rule; command table; keymap table |
| `docs/architecture/ui.md` | `Popup` component, placement, stack, `Hit::Popup` |
| `docs/architecture/config.md` | Three keys, six colors |
| `docs/architecture/workspace.md` | `pulldown-cmark`: why |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Protocol and client

Types, capabilities, `Features`, the four requests and cancel,
answer events, dropped cancellation errors. Tests against
specification shapes and captured rust-analyzer bodies.

## Phase B — Markup

`pulldown-cmark` added (workspace, `cargo deny`), `markup` module:
blocks, inline styles, wrapping by cells, fences highlighted. Unit
tests.

## Phase C — Editor: hover and diagnostics

Requests and results with the stale rule, popup state, `space k`,
scroll and close rules, diagnostics part without a server. Tests.

## Phase D — Editor: completion and signature help

Triggers and delay deadline, filter and rank, menu keys, accept with
edits, other cursors and snippet stripping, resolve; signature
trigger, retrigger and stepping. Tests.

## Phase E — Popup component

Placement against the last frame, boxes, menu rows, markup lines,
scroll, hit. Scene harness tests.

## Phase F — Binary wiring

Server commands, sequence ↔ id, cancel, answers to chars, editor
deadline, pointer rules, config and colors. Script-server process
tests; the real rust-analyzer test gains a hover and a completion.

## Phase G — Bench, docs and release

Bench numbers; lsp.md, editing-model.md, ui.md, config.md,
workspace.md; changelog, version, roadmap, status.

## Tests

- `glyph-lsp`:
  - capabilities serialise to the specification's field names;
  - `Features` from `hoverProvider` as `true`, as options and absent;
    completion and signature trigger lists;
  - each request is framed with its params and id, answered by id;
    an answer of another kind's id is not mixed up; `cancel` frames
    `$/cancelRequest`; -32800 and -32801 give no event, other errors
    `RequestFailed`;
  - hover `contents` as `MarkupContent`, `MarkedString` string, the
    `{ language, value }` form and an array of them; null hover;
  - completion as an array and as a `CompletionList`; items with
    `textEdit` (both edit kinds), `additionalTextEdits`,
    `labelDetails`, unknown kinds; captured rust-analyzer bodies;
  - signature help with string and offset parameter labels,
    `activeParameter` on the signature and on the help;
  - a request before `Ready` returns `None`.
- `glyph-editor`:
  - markup: paragraphs wrapped at word boundaries and at a word wider
    than the width (cut by grapheme, a combining mark kept with its
    base), headings, nested lists hanging under their text, quotes,
    rules, a table, inline code, links, hard and soft breaks, `rust`
    and `rs` fences highlighted, an unknown fence and indented code
    in `Code` and cut not wrapped, HTML as text, CRLF input; the same
    markup at two widths; width 0 and 1;
  - popup size: `set_popup_size` re-wraps, clamps the scroll, and a
    shrink keeps the first shown row in view;
  - hover: diagnostics part sorted by severity and opened at once;
    hover part appended; no server and no diagnostics gives the
    message; a stale answer (newer sequence or changed version) is
    dropped; `C-d` / `C-u` scroll and clamp; any other key closes
    and runs;
  - completion triggers: trigger char at once, word char only from
    the trigger length and only after the delay (deadline returned,
    `tick` before it does nothing), `C-x` at once, `auto-completion =
    false` asks only on `C-x`, a server without completion never asked;
  - filter and rank: score, then `sortText`, then order; `preselect`
    with an empty filter; no match closes; backspace past the word
    start closes; `isIncomplete` asks again and keeps old rows until
    the answer; `itemDefaults` fill `editRange` and
    `insertTextFormat`, an item's own value wins; deprecated flagged;
  - late answers: chars typed and deleted inside the word while
    waiting keep the answer, its edit start mapped and its end at the
    cursor (accept replaces the typed chars); a cursor moved out of
    the word, an edit elsewhere, or an undo drops it;
  - keys: next and previous wrap, `tab` accepts, `ret` before and
    after a move, `esc` closes and leaves insert mode, a motion out of
    the word closes;
  - accept: `textEdit` insert range, `insertText`, label; additional
    edits in the same transaction, one undo step with the typing;
    three cursors, two with matching prefixes; snippet stripping
    (`$1`, `${2:x}`, `$0`, escaped `\$`, nested placeholders);
  - signature: opens on a trigger, retrigger passes the active help,
    `A-n` / `A-p` step and wrap, active parameter from UTF-8 and
    UTF-16 offsets around a non-ASCII char and from a string label,
    closes on `esc` and on a null answer.
- `glyph-ui` (scene harness): hover below the cursor and flipped
  above at the bottom row; pushed left at the right edge; scrolled
  popup; completion rows with matched chars and cut details; doc box
  right, left and dropped; signature above with the menu below; anchor
  scrolled out draws nothing; `Hit::Popup` over each box; picker
  above a popup.
- Binary: the script server answers hover, completion with
  `additionalTextEdits`, and signature help in UTF-16; answers land
  on the right chars; a completion answer delayed until after two
  typed chars lands mapped; a hover answer after an edit is dropped;
  a superseded completion is cancelled on the wire; `completionItem/resolve`
  sends the item's `data` back byte for byte. The rust-analyzer
  test hovers a function (markdown with a `rust` fence) and completes
  a method name.
- Manual on the host and on Locus with rust-analyzer: hover with and
  without diagnostics, completion while typing fast, import added on
  accept, signature box on `(`, popups near window edges and in a
  split.

## Definition of done

- Scope implemented; tests above pass; `make ci` green; `cargo deny`
  passes with `pulldown-cmark`.
- Version 0.3.3 in `Cargo.toml` and `Cargo.lock`; `## [0.3.3] -
  YYYY-MM-DD (untagged)` in `CHANGELOG.md`: Added (hover popup with
  diagnostics on `space k`; completion menu in insert mode with
  `C-x`, `tab`, `ret`, `C-n` / `C-p`, imports added on accept;
  signature help on `(` and `,` with `A-n` / `A-p`; the
  `auto-completion`, `completion-trigger-len` and `completion-delay`
  keys; six colors).
- lsp.md, editing-model.md, ui.md, config.md, workspace.md updated.
- Bench numbers in Status.
- Diff mutation run of the new `glyph-editor` and `glyph-lsp` modules
  when the maintainer asks; until then marked pending in the roadmap
  row.
- Roadmap row and this plan's status filled; checked on Locus or
  marked pending.
- Incremental cache cleared.

## Open risks to watch during implementation

- **Completion latency**: rust-analyzer can take seconds on a cold
  workspace; the menu must never block typing and late answers must
  land only when the word still matches. Watch the refilter on lists
  of several thousand items (rust-analyzer's flyimport).
- **Answer size**: a completion list can be megabytes; decoding and
  range conversion run in the server task, but moving thousands of
  items to the UI thread and mapping their ranges there may show.
  Map only the selected item's ranges, on accept, if it does.
- **Composing transactions for late answers**: only while a request
  is out or a completion is open; an undo or a reload in between
  drops the answer rather than mapping through history.
- **Undo grouping on accept**: the accepted edit and the additional
  edits must join the insert's undo step, or one `u` reverts half of
  it.
- **Markdown in the wild**: servers send HTML and very long lines;
  HTML stays text, long code lines are cut. Record any other gap in
  Deviations.
- **`pulldown-cmark` under `cargo deny`**: `unicase` and `bitflags`
  may duplicate versions already in the tree; check with `make deny`
  in Phase B before building on it.
- **Fence highlighting cost**: parsing a fence on the UI thread is
  fine for hover sizes; a doc of thousands of lines is highlighted
  only up to the popup's height plus its scroll.
- **Popup anchor after edits**: the anchor is a char offset mapped
  through transactions like diagnostics; the box must follow the
  cursor's line when typing wraps nothing but moves the column.
- **Key conflicts**: `tab` while the menu is open no longer inserts a
  tab; `C-x` and `A-n` / `A-p` in insert mode were free. Check the
  palette's key column shows the new bindings.
- **Servers without `labelDetailsSupport` or with `MarkedString`
  only** (older servers): covered by the decode tests; check on one
  more server than rust-analyzer if one is in the dev image.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Filter from each item's edit range start | One query per list, from the first item's mapped edit start (else the word start); each item's own range is still used on accept | Items of one answer share their start in practice; one query keeps the refilter one pass over the list |
| "Every edit since lies in that word" keeps a late completion | Edits at other cursors of the same transaction (multi-cursor typing) are allowed besides the edit inside the word; an edit crossing the word's edges, from another view, or an undo drops it | Typing with several cursors edits at every cursor in one transaction; read literally, no completion would survive multi-cursor typing |
| Roles `Heading`, `Code`, `Link`, `Emphasis`, `Syntax(name)` | Also `Dim` (quote bars, a diagnostic's source, details), `Severity` and `Active` (signature parameter); emphasis drawn in `mark`; unpainted text of a highlighted fence in `foreground` | The hover's diagnostics part and signature help need them; no seventh color for emphasis; a fence all in `markup-code` with a few syntax colors on it reads worse than plain code colors |
| Fences highlighted only up to the popup's height plus its scroll | Fences over 64 KiB are not highlighted | A fence is parsed once per answer, not per frame; the cap bounds the one parse |
| Rule across the width | A rule as wide as the widest other row | A full-width rule made every hover with diagnostics as wide as the popup room |
| Resolve sends the item | `Request::Resolve` names the list's sequence and the item's index; the server task keeps the last list's protocol items and resolves from them | `glyph-editor` stays free of protocol types and `data` is never copied to the UI thread |
| Retrigger passes the shown help | The editor sends a `retrigger` flag; the task sends back the last help it delivered | Same: the protocol form of the help stays in the task |
| Failed requests | Logged at `warn` and answered empty (no hover, closed menu, closed signature box) | The popup's state then ends the same way as for an empty answer |
| Detail in the menu row only | The selected item's `detail` also heads its documentation box | VS Code does the same; `labelDetails` takes the row, `detail` would otherwise not show |
| Wheel scrolls a popup | Over the hover it scrolls the text; over the menu its rows, the selection kept | The menu is the only other popup longer than its box |
| `glyph-editor/src/diagnostic.rs`, `editor.rs` carry the results and covering diagnostics | Results, keys and the covering diagnostics are an `impl Editor` in `popup.rs`; `editor.rs` only routes keys, typing and transactions to it | Keeps `editor.rs` from growing by the popup logic |
| Bench next to the picker bench | A new `popups` bench target in `glyph-bench`; there was no picker bench | — |
| Refilter as planned | `completion::sort_order` computed once per answer; ranking compares numbers, not sort texts | The first run took 1.09 ms for 5 000 items; ties on score compared strings |
| Popup tests in `glyph-editor` unit tests | `crates/glyph-editor/tests/popups.rs` through the public API, plus unit tests in `markup.rs`, `completion.rs`, `signature.rs`, `popup.rs` | Same coverage, against the API the binary uses |

## Status

Implemented in 0.3.3 (untagged). `make ci` green. Diff mutation run of
the new `glyph-editor` and `glyph-lsp` modules pending until the
maintainer asks; the manual check on Locus with rust-analyzer pending.

Bench (`glyph-bench`, `popups`, dev image, median): refilter of 5 000
items 0.41 ms for `i`, 0.72 ms for `it`, 0.29 ms for `iter_ma`; a
200-line markdown hover parsed and laid out at 80 cells 0.91 ms
without fences, 2.27 ms with its 21 Rust fences highlighted (each a
tree-sitter parse). Hover layout runs once per answer and per width,
not per key; real hovers have one or two fences.

| Deferred | Why | Where it would go |
|---|---|---|
| Hover on pointer rest | Needs a delay and a pointer-to-position rule | Follow-up, with mouse in popups |
| Clicking completion rows, mouse in the picker | Keyboard-first; the click rule closes popups | Follow-up after this change |
| Snippet tabstops | Phase 4 | Snippets step |
| `commitCharacters`, item `command`s, `insertTextMode` | Rare in practice and each needs a rule of its own | When a server needs it |
| Buffer-word completion without a server | Not LSP | Its own change, when asked |
| Bold and italic in markup | Renderer draws one font face | A renderer change for font variants |
| Diagnostics picker, inline diagnostic text, inlay hints, semantic tokens | Not popups | Later steps |
| Navigation requests | S33 | S33 |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
