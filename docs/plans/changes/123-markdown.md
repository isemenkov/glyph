# Change 123 Implementation Plan — Markdown

Markdown files (`.md`), which most projects carry (README, docs,
changelogs; Glyph's own `docs/` are Markdown), are drawn plain. This
change adds the Markdown grammar: block structure, inline markup,
fenced code highlighted in its own language through the injection
layers of change [121](121-injections.md), a heading outline, and the
`marksman` language server. Core functionality, not an experiment
(assumed from the call on change 120's languages; maintainer to
confirm). Planned after [120](120-go-python-lua-php-js-ts.md), 121
and [122](122-vue.md); it needs only 121.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md),
[config.md](../../architecture/config.md#languagestoml),
[lsp.md](../../architecture/lsp.md) and
[ui.md](../../architecture/ui.md#theme).

## Scope recap

In scope:

- Grammars `markdown` and `markdown_inline` from `tree-sitter-md`
  (block and inline parsers, one crate).
- Injections: `inline` nodes → `markdown_inline`; fenced code blocks
  by info string → that language (through the language table, so
  ```` ```rust ````, ```` ```ts ````, ```` ```php ```` work); HTML blocks
  and inline HTML → `html`; `+++` front matter → `toml`.
- Highlight queries: headings by level, emphasis, strong, code spans,
  links and their URLs, images, block quotes, list markers, task list
  boxes, tables, thematic breaks, fence delimiters and info strings.
- Theme keys for the `markup.*` captures (`markup.heading`,
  `markup.strong`, `markup.italic`, `markup.raw`, `markup.link`,
  `markup.link.url`, `markup.quote`, `markup.list`) in both bundled
  themes; colors only.
- Symbols: headings, nested by section (`#` holds `##`), kind
  `string` as marksman gives them; the outline works without a
  server.
- Text objects: `function` objects select a section (heading and its
  body), `comment` an HTML comment; others none.
- Built-in language `markdown` (`md`, `markdown`, `mdx` excluded;
  roots `.marksman.toml`; server `marksman server`).
- Tests, docs, changelog, version.

Out of scope:

- Bold and italic font styles: change 032 deferred styles for every
  language; Markdown shows emphasis by color until that change.
- Soft wrap, a rendered preview, table formatting, list continuation
  on Enter, heading folding: editor features, each its own change.
- YAML front matter (`---`): no YAML grammar; plain until one is added.
- MDX, reStructuredText, AsciiDoc.
- Popup Markdown (hover docs): `glyph-editor/src/markup.rs` keeps its
  own renderer; it already highlights fences by language name.

## Sources of truth

- `tree-sitter-md` 0.5.4 (MIT, tree-sitter-grammars, 2026-10-24;
  depends on `tree-sitter` ^0.27): `LANGUAGE`, `INLINE_LANGUAGE`,
  `HIGHLIGHT_QUERY_BLOCK`, `HIGHLIGHT_QUERY_INLINE`,
  `INJECTION_QUERY_BLOCK`, `INJECTION_QUERY_INLINE`, its
  `node-types.json`.
- CommonMark 0.31 and GFM for the constructs to test.
- marksman docs (MIT, Arch `extra`).
- Change 121's layers (`inject.rs`), `crates/glyph-syntax/src/symbol.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (confirmed by the maintainer) | Same reasoning as 120's languages |
| Grammar | `tree-sitter-md` block plus inline as an injected layer | How the grammar is built: the block parser leaves `inline` nodes for the inline one |
| Inline layers | One combined `markdown_inline` layer per document | One layer per paragraph would mean thousands of trees in a long doc; combined keeps one incremental tree |
| Emphasis | Colors only | Styles are 032's deferral; adding them is a theme and renderer change for every language |
| Server | `marksman server` | Links, references, heading completion, rename of headings, diagnostics for broken links; MIT, in Arch `extra`. Not installed: the grammar features work without it |
| Version | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `crates/glyph-syntax/queries/{markdown,markdown_inline}/` highlight,
  injection, symbol, text object queries.
- Fixtures: a README-like file with headings, lists, a table, code
  fences in three languages, inline HTML, a link.

Modified:

- `Cargo.toml`, `Cargo.lock`, `crates/glyph-syntax`.
- `crates/glyph-config/src/default_languages.toml`; both themes'
  `[syntax]`.
- `docs/architecture/syntax.md`, `config.md`, `ui.md` (theme keys),
  `workspace.md`, `docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — Grammars and queries

1. Crate, two `Grammar` variants, ABI check; `markdown_inline` is
   injection-only (no file type maps to it; `languages.toml` cannot
   name it as a file's grammar, which the config check enforces).
2. Highlight and injection queries; the crate's where they pass the
   precedence test, else Glyph's own.
3. Theme keys.

## Phase B — Outline and objects

Symbols nested by section; section and comment text objects; tests on
the fixture (outline of this plan file matches its headings).

## Phase C — Language, measurements, docs

1. `markdown` entry with marksman.
2. Bench: first parse and a typed char in a 1 MB Markdown file
   (`CHANGELOG.md` repeated), with the inline layer and fences.
3. Docs, `make ci`, roadmap row, changelog, version.

## Tests

- `glyph-syntax`: captures on the fixture (heading levels, emphasis,
  code span, link URL, fence code in Rust and TypeScript colored by
  their grammars), outline, objects.
- `glyph-config`: `markdown_inline` refused as a file's grammar.
- Theme coverage test of the new captures.
- Every existing test unchanged; `make ci` green.

## Definition of done

- `.md` files show headings, emphasis, code and links in color,
  fenced code in its language, an outline without a server, and
  marksman's features when it is installed.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with an Added entry for Markdown.
- Docs updated; roadmap row `done`; `make ci` passes; incremental
  cache cleared.

## Open risks to watch during implementation

- The inline parser over a combined layer of a large file: typing in
  one paragraph must not reparse the whole inline tree from scratch;
  measured in Phase C.
- Fence info strings with attributes (```` ```rust,ignore ````,
  ```` ```{.python} ````): the language is the first word without
  punctuation; tested.
- Under the 4 KiB line limit long Markdown lines (no wrap) get no
  highlights; common in prose. Noted, not changed here.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| One combined `markdown_inline` layer per document | One layer per `inline` node and table cell | Measured on 1 MB: combined let an unclosed `*` in a heading pair with one in a later paragraph and code spans cross paragraphs, and cost 6.6 s for the first parse and 5.8 s per typed char; per node 1.5–2.2 s and 22–35 ms. The maintainer asked for the best option after the measurements |
| Emphasis by color only; theme keys in "both bundled themes" | `markup.heading` and `markup.strong` bold, `markup.italic` and `markup.quote` italic, in `dark.toml`, the one bundled theme | Change 149 added `bold` and `italic` theme styles after this plan; the maintainer asked for the best option |
| Injections through change 121's layers as they were | `#set! injection.include-unnamed-children` (keeps a content node's anonymous children, cuts its named ones) | The block grammar's anonymous tokens are the paragraph's and fence's text: cut out, the inline and fence layers got fragments (`"fn f", " ", "\n"`) |
| — | `markdown_inline` layers reparse without their old tree (`Grammar::reparses_from_old`) | The proptest found a reparse from the old tree pairing `*b***b*` otherwise than a fresh parse; a layer is one paragraph |
| Inline HTML → `html` | A paragraph's HTML tags are one combined `html` layer | Each tag alone parsed `</kbd>` without its `<kbd>` |
| — | A content node's earlier match found by node id in a map instead of a scan | With 9 000 single injections the scan was quadratic: 0.4 s of the 1 MB first parse, now 0.15 s |
| Symbols: headings nested by section | ATX headings over their section; setext headings over themselves; the outline leaves out the symbols of injected layers | The grammar opens no section at a setext heading (the pattern took the enclosing section's range); code in fences is examples, not the document's outline |
| Text objects: `comment` an HTML comment | Also from the HTML layer of a block or tag (innermost layer first, as for every host); `markdown_inline` has none | How layered objects already work |
| Indentation not named | No indents query for `markdown`; the query tests accept a grammar without a kind when its parts are deliberately empty (`markdown` indents, `markdown_inline` all but highlights and injections) | A line break keeps the line's indentation, which is what Markdown needs |
| Capture names of lowercase letters | Parts after the first may hold digits | `markup.heading.1` to `.6`, the names Helix and nvim use |
| Fence language "the first word without punctuation" | The grammar's `language` node (stops at `,`, `{`, `}`), a leading `.` dropped by `LanguageNames::grammar` | `{.python}` gives `.python` |
| `glyph-config` test of `markdown_inline` refused | In `glyph`'s `config_files` test | `glyph-config` knows no grammar; the binary passes the names of the grammars not `injected_only` |
| Outline test on this plan file | On the fixture | A test reading a doc of the repo would break on doc edits |
| Bench: first parse and a typed char | Also `Syntax::edit` and 200 visible lines' highlights | The edit is on the UI thread; it is the cost that grew |

## Status

Done in 0.11.30 (untagged). `make ci` passes. Measurements on 1 MB
(`CHANGELOG.md` with fences and a table per copy): first parse 2.19 s,
reparse after a typed char 35 ms, `Syntax::edit` 20 ms (0.75 ms in the
82 KB `CHANGELOG.md`), 200 visible lines' highlights 1.8 ms
([syntax.md](../../architecture/syntax.md#measurements)). Core, as
the maintainer confirmed.

| Deferred | Why | Where it would go |
|---|---|---|
| Layers moved lazily by an edit | `Syntax::edit` moves every layer after the edit, about 2 µs each: 20 ms per key at 1 MB of Markdown | Change 121's deferral, now with a case that needs it |
| Strikethrough and underline styles | Change 149's deferral; strikethrough is grey | A theme-styles change |
| Soft wrap, preview, list continuation, table formatting, folding | Editor features | One change each when asked |
| YAML front matter | No YAML grammar | A YAML language change |
| MDX | Separate grammar | A change when asked |
