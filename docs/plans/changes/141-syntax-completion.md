# Change 141 Implementation Plan — Syntax-colored completion items

The completion menu shows each item the way it reads in code, colored
by the document's grammar and the theme's syntax table. A method reads
`push(&mut self, value: T)` with the name in the function color and
the types in the type color. Today it reads as a plain label `push(…)`
with `fn(&mut self, T)` dimmed on the right. For a server Glyph has a
rule for, the item's label and detail become a short line of code. That
line is highlighted with tree-sitter and the shown part is cut out of
it. Every other item has its label colored by its kind. The idea comes
from colorful-menu.nvim. It is on by default and turned off with
`syntax-completion = false`.
Roadmap row: [docs/roadmap.md](../../roadmap.md#change-requests).
Builds on the completion menu of change [050](050-lsp-popups.md)
([ui.md](../../architecture/ui.md#popup),
[lsp.md](../../architecture/lsp.md)), the fence highlighting of hover
markup (`glyph-editor/src/markup.rs`, `highlight`) and the syntax
table of change [032](032-tree-sitter-highlighting.md)
([syntax.md](../../architecture/syntax.md)).

## Scope recap

In scope:

- **Shown text** (`glyph-editor`, new `completion_style.rs`): each item
  gets a `Shown { text, label: Range<usize>, code: Option<Code> }`
  built when the answer lands. Only string work happens here, with no
  parse. `text` is what the row shows in place of the label. `label`
  is where the item's label (the text the matched chars index) sits
  inside `text`. `code` is the line of code to highlight, with the
  byte offset where `text` starts inside it.
- **Rules** are chosen by server command name (`rust-analyzer`) and
  the item's kind. They are written for rust-analyzer, after
  colorful-menu's `rust.lua`:
  - function and method: the label's `(…)` is replaced by the
    parameters from `detail` (`fn(&mut self, T)`), with the return
    type kept after ` -> `. Highlighted as `fn <text> {}`. A `self.`
    or `iter().` prefix in the label stays outside the code.
  - field: `name: Type` from label and detail, highlighted inside
    `struct S { <text> }`.
  - variable and constant: `let <label>: <detail>;`, showing
    `<label>: <detail>`.
  - enum member: inside `enum E { <label> }`.
  - snippet patterns (`Some(…)`, `Ok(…)`, `None`): as a match pattern
    `match x { <label> => {} }`.
  - `(use …)`, `(as …)`, `(alias …)` and other parenthesized
    `labelDetails.description` parts stay as dimmed detail.
  - The servers of change [120](120-go-python-lua-php-js-ts.md)
    (gopls, Pyright, lua-language-server, typescript-language-server,
    Intelephense) get rules in this change only if 120 has landed by
    the time this one is implemented. Otherwise they use the kind
    colors, and their rules are a deferred follow-up.
- **Kind colors**: an item with no rule, an item whose rule cannot read
  the detail, and every item of a server without rules gets its label
  colored by its `CompletionItemKind`. The kind maps to a capture name
  resolved by `Theme::syntax_color`, falling back by dotted prefix as
  the editor does. The map: function `function`, method
  `function.method`, constructor `constructor`, field and property
  `property`, variable `variable`, constant `constant`, enum member
  `constant`, class, struct, interface, enum and type parameter
  `type`, module `namespace`, keyword `keyword`, operator `operator`,
  snippet and text plain. The detail stays dimmed on the right, as
  today.
- **Highlighting is lazy and cached**: `Menu` parses a `code` line only
  when its row is shown, through the same `highlight(grammar, code)`
  the hover fences use (moved to a shared spot in `glyph-editor`). It
  keeps the spans per item index, so scrolling and refiltering
  re-parse nothing. The spans are computed in the editor when the menu
  opens, refilters or scrolls (`Menu::refilter`, the scroll and select
  paths), for the rows `menu_rows` shows, so `Popup::lines` stays a
  read of `&Editor`. A code line over 256 bytes, or one that parses
  with an error node over the shown part, falls back to kind colors.
- **Grammar**: the document's language's grammar
  (`Document::syntax().grammar()`). A document without a grammar gets
  kind colors only.
- **Row drawing** (`glyph-ui/src/popup.rs`, `menu_row`): the row shows
  `shown.text` in place of the label, colored by its syntax spans
  (`Role::Syntax` via `theme.syntax_color`). The matched chars are
  mapped into `shown.label` and stay `picker-match`, over the syntax
  color, as the current overlap merge does. A deprecated item stays all
  dim. Cutting with `…` works on `shown.text`. When a rule moved the
  detail into the text, the right column shows only what is left (the
  return type when it did not fit, the `labelDetails.description`).
- **Width**: `Menu::width` measures `shown.text` plus the remaining
  detail, still capped at 60 cells. When the cap cuts a function's
  parameters, the return type is kept and the parameters are cut with
  `…` (colorful-menu's `max_width` behaviour).
- **Items without a language** (buffer words of change
  [133](133-buffer-words.md), paths of change
  [135](135-path-completion.md)) stay plain: `Shown` is the label
  alone with no code and no kind color for text kind.
- **Config**: `syntax-completion` (bool, default `true`) in
  `config.toml`, applied on reload (change 117). With `false`, rows are
  drawn exactly as today.
- **Docs**: `ui.md` (popup menu row), `lsp.md` (shown text from
  items), `config.md`, `CHANGELOG.md`.

Out of scope:

- Bold or underlined matched chars. `ColorSpan` carries color only, so
  the match stays a color.
- User-written rules or rules in `languages.toml`.
- Coloring the documentation box (already markup with fence colors)
  or the signature box.
- Semantic tokens from the server.

## Sources of truth

- colorful-menu.nvim (`lua/colorful-menu/languages/rust.lua`, the
  generic kind fallback, `max_width` cutting): the rules and fallback
  are adapted from it. No code is copied: it is Lua against Neovim
  APIs.
- rust-analyzer's completion answers: `label`, `labelDetails`,
  `detail`, `kind` as sent by the installed server, captured in Phase
  B as test fixtures.
- LSP 3.17 `CompletionItem`, `CompletionItemLabelDetails`,
  `CompletionItemKind`.
- `crates/glyph-editor/src/completion.rs` (`CompletionItem`,
  `shown_detail`), `popup.rs` (`Menu`, `refilter`, width), `markup.rs`
  (`highlight`), `crates/glyph-ui/src/popup.rs` (`menu_row`,
  `role_color`), `theme.rs` (`syntax_color`), `crates/glyph/src/lsp.rs`
  (item conversion, server command).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Scope | Per-server rules plus kind colors for every other server | Maintainer's answer: rules give the full signature look, and kind colors make every server look better at no upkeep |
| Default | On, `syntax-completion = false` restores today's rows | The look changes for everyone, so a switch back is kept; colored code is the point of the change |
| Rule key | Server command name | Two servers for one language (Pyright and others) format details differently, so the rule belongs to the server and not the language |
| Text built eagerly, parse lazy and cached | `Shown` at answer time, spans for shown rows only | rust-analyzer can send thousands of items. A tree-sitter parse per item at answer time would break the typing budget. String work is cheap, and the width needs the text of every item |
| Spans computed in the editor | On open, refilter and scroll | `Popup::lines` takes `&Editor`; computing on the edges that change the shown rows keeps drawing a plain read |
| Matched chars | `picker-match` color over the syntax color | Only color exists in `ColorSpan`; the existing overlap merge already lets the match win |
| Fallback on parse error or long code | Kind colors | A broken guess must not mis-color the row; kind colors are always right |
| Reuse the fence highlighter | Move `highlight` from `markup.rs` to a shared `glyph-editor` module | One path from code to syntax spans for hover and menu |
| Version bump | Next patch, untagged | New feature, backwards compatible: same items, order, keys and accept; only colors and the signature text change, and `syntax-completion = false` restores the old rows |

## Files created / modified

Created:

- `crates/glyph-editor/src/completion_style.rs` (`Shown`, rules, kind
  map, span cache)
- `crates/glyph-editor/tests/completion_style.rs`
- `docs/plans/changes/141-syntax-completion.md` (this file)

Modified:

- `crates/glyph-editor/src/completion.rs`, `popup.rs`, `markup.rs`,
  `lib.rs`
- `crates/glyph-ui/src/popup.rs`, `crates/glyph-ui/tests/popups.rs`
- `crates/glyph/src/lsp.rs` (pass the server command into the menu)
- `crates/glyph-config` (key, reload)
- `crates/glyph-bench/benches/popups.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/ui.md`, `lsp.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Shown text and kind colors

1. `Shown` and the kind map, the menu's `shown` per item built when the
   answer lands, `Menu::width` from it.
2. `menu_row` draws `shown.text` with kind colors and the matched
   chars mapped through `shown.label`. With no rule, every row looks
   as today except for the label's color.
3. `syntax-completion` key and reload.

## Phase B — rust-analyzer rules and lazy highlighting

1. Capture real rust-analyzer answers (method on `Vec`, a field, a
   local, a constant, an enum variant, `Some(…)`, a macro, an item with
   `(use …)`) as JSON fixtures.
2. The rules, the shared `highlight`, and the per-item span cache
   filled for the shown rows on open, refilter and scroll.
3. Width cutting that keeps the return type.

## Phase C — Other servers, bench, docs

1. If change 120 has landed: rules for its servers from captured
   fixtures, one at a time. If not: recorded as deferred.
2. Bench and docs.

## Tests

- `glyph-editor`:
  - each rust-analyzer rule against its fixture: shown text, label
    range and highlighted names (the name as `function.method`, the
    types as `type`);
  - a detail a rule cannot read falls back to kind colors;
  - a code line over 256 bytes, or with an error node, falls back;
  - the cache: a scroll down and back, and a refilter, parse no row
    twice (a counting test hook);
  - a document without a grammar, and word and path items, stay
    uncolored;
  - `syntax-completion = false` gives the change-050 rows.
- `glyph-ui`: `menu_row` maps matched chars into the shown label,
  keeps `picker-match` over syntax colors, keeps deprecated rows dim,
  cuts parameters and keeps the return type at the 60-cell cap.
- `glyph-config`: the key parses and reload applies it.
- `glyph-bench`: building `Shown` for 5 000 rust-analyzer items
  (expected under 1 ms), and highlighting 20 shown rows (expected
  under 1 ms); both recorded in Status.

## Definition of done

- In a Rust file, `v.` on a `Vec` shows `push(&mut self, value: T)`
  with the theme's function and type colors, and accepting it inserts
  the same text as before.
- With a server without rules, labels are colored by kind.
- `syntax-completion = false` shows today's rows.
- `make ci` passes.
- `Cargo.toml` version one patch up, a `CHANGELOG.md` entry under
  Added, roadmap row `done`, and the ui, lsp and config docs updated.

## Open risks to watch during implementation

- rust-analyzer's `detail` and `labelDetails` formats change between
  releases. The fixtures pin today's format, and the fallback keeps
  rows readable when a rule stops matching.
- Rows longer than today's labels may push the documentation box to
  the left or hide it in narrow windows. Check at 80 columns.
- Highlight names from wrapper code (`fn … {}`, `struct S { … }`) can
  leak into the shown part. The cut must take only spans inside the
  shown range.
- A grammar's highlight query may give the name in a call and in a
  declaration different captures; pick wrappers so the shown name gets
  the same color it gets in the editor.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `push(&mut self, value: T)` | `push(&mut self, T)` | rust-analyzer's `detail` and `labelDetails.description` carry the parameter types alone (`fn(&mut self, T)`), so no names can be shown; the scope's rule already read that detail |
| Change-120 servers get rules from fixtures | Rules for gopls, lua-language-server and Intelephense; Pyright and typescript-language-server get kind colors | Captured answers: Pyright and typescript-language-server send no `detail` or `labelDetails` before resolve, so there is nothing to read; gopls, lua-language-server and Intelephense send signatures |
| Fixtures of rust-analyzer | Trimmed JSON answers of all six servers in `crates/glyph-editor/tests/fixtures/completion/`, captured from the installed servers | The rules of every server are tested against real answers, as Phase C asked |
| Variables and constants as `let <label>: <detail>;` | Locals with `let`, constants and statics with `const` | `const` gives the name the color it has in the editor; also the kind color goes over a label the grammar leaves plain (a `let` local) |
| Move `highlight` to a shared spot | Kept in `markup.rs`, crate-visible, also returning whether the parse found an error | One path for hover fences and menu rows without a new module |
| Fall back on an error node over the shown part | Fall back on any error in the parse | The wrapper is fixed text that parses, so an error lies in the shown part anyway |
| `lsp.rs` passes the server command into the menu | `ServerFeatures::server`, set with the features on `Ready` | The menu reads it when built; `completion_result` keeps its signature |
| `labelDetails` joined | `label_detail` and `label_description` kept apart, joined only for the plain detail | Rules read the two parts separately |
| `Code` holds the line | Static wrapper text around a part of the row text, joined at highlight | `Shown` for 5 000 items took 3.4 ms with a line each; 1.27 ms without |
| `Theme::syntax_color` | `role_span` with `Role::Syntax` (`Theme::syntax_span`) | No `syntax_color` exists; the hover fences use this path |
| `CompletionSettings` default | `syntax: false` in the editor's settings, `true` in the config | Like `words` and `paths`: the app always sets it from the config |
| The right column shows the return type when it did not fit | Parameters cut first, then the end of the row | The return type stays in the row text; a return type too long for the row is cut like any text |

## Status

Done in 0.11.13 (untagged).

- Benches (`glyph-bench`, `popups`): `shown_text_5000` 1.27 ms median
  (expected under 1 ms; once per answer), `highlight_20_rows` 0.61 ms
  median (expected under 1 ms; the first call compiles the highlight
  query, 58 ms, once per process).
- Not checked in the running app: the 80-column look and accepting
  `push` in a live rust-analyzer session; the menu rows, the cut and
  accept text are covered by tests (accept is unchanged: the shown
  text is never inserted).

| Deferred | Why | Where it would go |
|---|---|---|
| Rules for Pyright and typescript-language-server | They send the detail only on resolve; reading it would restyle a row once resolved | A follow-up change resolving shown rows or reading resolved details |
| Bold or underline for matched chars | `ColorSpan` has color only | A render change adding text styles |
| User-defined rules | Not asked | `languages.toml` per server, when asked |
