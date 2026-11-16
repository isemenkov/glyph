# Change 121 Implementation Plan — Injections

A file can hold code of a second language: HTML around PHP, JavaScript
and CSS inside HTML, script and style blocks of a Vue component, code
fences in Markdown. Glyph parses each document with one grammar, so
that code is drawn plain. This change adds injection layers: a
grammar's `injections.scm` names ranges of its tree and the language
in them, Glyph parses those ranges with that language's grammar, and
highlights, text objects, indentation and comment joining take the
innermost layer at a place. It also adds the HTML, CSS and SCSS
grammars the first injections need. Core functionality, not an
experiment (as the languages of change 120). Second of three changes:
[120](120-go-python-lua-php-js-ts.md) before it, Vue (122) on top of
it; Markdown (123) uses it too.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md) (parsing,
highlighting, per-line cache, text objects, indentation, symbols),
[concurrency.md](../../architecture/concurrency.md) (parse requests on
workers) and [config.md](../../architecture/config.md#languagestoml).

## Scope recap

In scope:

- Grammars `html` (`tree-sitter-html`), `css` (`tree-sitter-css`),
  `scss` (`tree-sitter-scss`), with highlight, text object, indent and
  symbol queries as change 120 writes them.
- `injections.scm` per grammar with the Tree-sitter capture names:
  `@injection.content`, `@injection.language`, `#set!
  injection.language "<name>"`, `#set! injection.combined`,
  `#set! injection.include-children`.
- Injections in this change:
  - `php`: `text` nodes → `html` (combined: all HTML pieces of a file
    are one HTML document, as `tree-sitter-php`'s own query does).
  - `html`: `<script>` → `javascript` (or `typescript` for
    `lang="ts"`, a `type` naming a module or JSON as its language),
    `<style>` → `css` (`scss` for `lang="scss"`), `style="…"`
    attributes → `css` declarations.
- Layers: a tree per (grammar, set of ranges), parsed with
  `Parser::set_included_ranges`, nested to a fixed depth (4). Each
  layer is reparsed incrementally from its old tree after an edit,
  like the root.
- A language name in an injection resolves through the language table
  (`name` or file type, as popup fences do with
  `markup::grammar_for`), so a user language can be injected.
- Highlights: every layer's spans over a range, the deeper layer
  winning where they overlap; the per-line cache keeps them as one.
- Text objects, `expand` / `shrink`, indentation, comment joining:
  the innermost layer whose ranges hold the place; expanding past a
  layer's root goes on in its parent.
- Symbols: the root grammar's outline plus each layer's, nested by
  range (a PHP file's functions, an HTML file's script functions).
- Built-in languages `html` (`html`, `htm`; server
  `vscode-html-language-server --stdio`), `css` (`css`; server
  `vscode-css-language-server --stdio`), `scss` (`scss`; same server):
  see Decisions.
- Tests, docs, changelog, version.

Out of scope:

- Vue (change 122); Markdown (change 123).
- JSDoc, regex, SQL or GraphQL in strings, Rust doc comments: each
  needs a grammar of its own; one change each when asked.
- Blade (`.blade.php`), Twig and other template syntaxes: they parse
  as PHP or HTML with errors.
- Language servers for an injected language (a server sees the whole
  file with its root `languageId`): HTML inside PHP gets Intelephense
  only.
- Injected `@injection.language` from a file name (`injection.filename`).
- Locals across layers.

## Sources of truth

- Tree-sitter's injection docs ("Syntax Highlighting → Language
  Injection") and `tree-sitter-highlight` 0.27.1 `src/lib.rs`
  (`injection_for_match`, combined injections, `include-children`),
  as change 099 took precedence from it.
- `tree-sitter` 0.27.2 `Parser::set_included_ranges`, `Range`,
  `Tree::included_ranges`.
- `tree-sitter-php` 0.25.1 `queries/injections.scm`,
  `tree-sitter-html` 0.23.2 `queries/injections.scm` (MIT) as the base
  of Glyph's queries.
- Crates (MIT, crates.io, checked 2026-11-15): `tree-sitter-html`
  0.23.2, `tree-sitter-css` 0.25.0, `tree-sitter-scss` 1.0.0
  (tree-sitter-grammars; depends on `tree-sitter >=0.21` directly).
- `crates/glyph-syntax/src/parse.rs` (`Syntax`, `parse`,
  `parse_until`, `input_edits`, `changed_bytes`), `highlight.rs`,
  `object.rs`, `indent.rs`, `symbol.rs`; `crates/glyph-editor`
  `Request::Parse`, `parse_result`, `LineSpans`;
  `crates/glyph-editor/src/markup.rs` (`grammar_for`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Same call as change 120's languages; without it PHP, Vue and Markdown read badly |
| Where layers live | In `Syntax`: root tree plus `Vec<Layer { grammar, ranges, tree, depth, parent }>`, all on the parse worker | One request per document version as today; the UI thread keeps no parser |
| Parse order | Root, then its injections query over the changed ranges, then each layer, depth first | Only layers whose ranges changed reparse; others shift by the edits as the root tree does |
| Reusing layers | A layer is matched to its old one by grammar and the injection node it came from (after edits); a match is edited and reparsed, a new one parsed fresh | Keeps typing in a `<script>` incremental |
| Precedence | Deeper layer wins over its parent for one byte; inside a layer the 099 rule | What `tree-sitter-highlight` does |
| Depth limit | 4 | PHP → HTML → JS → CSS-in-template-string is three; a cycle (`html` injecting `html`) stops there |
| Cancel and preview | `parse_until`'s stop also stops layers; a stopped preview shows the root's highlights | Change 089's rule: the preview never waits |
| Injection language names | Through the language table, `name` then file type | Same as popup fences; one place to add a language |
| HTML, CSS, SCSS as file languages | Add them with `vscode-langservers-extracted` servers (Arch `extra`) | Maintainer asked for HTML and CSS; SCSS shares the CSS server and is the style language of the Vue 2 reference project |
| Version | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `crates/glyph-syntax/src/inject.rs` (injection query matches,
  layer tree, layer reuse).
- `crates/glyph-syntax/queries/{html,css,scss}/` highlight, text
  object, indent, symbol queries; `injections.scm` for `php` and
  `html`.
- Fixtures for PHP with HTML and script, HTML with script and style.

Modified:

- `Cargo.toml`, `Cargo.lock`, `crates/glyph-syntax/Cargo.toml`.
- `crates/glyph-syntax/src/grammar.rs`, `parse.rs`, `highlight.rs`,
  `object.rs`, `indent.rs`, `symbol.rs`, `lib.rs`.
- `crates/glyph-editor` parse request and result, line cache
  invalidation by changed ranges of every layer.
- `crates/glyph-config/src/default_languages.toml`.
- `crates/glyph-bench` syntax benches (a PHP file with HTML).
- `docs/architecture/syntax.md`, `config.md`, `workspace.md`,
  `docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — Grammars

`html`, `css`, `scss` crates and `Grammar` variants with their
queries, as change 120 Phases A–D. Check `tree-sitter-scss`'s direct
`tree-sitter` dependency resolves to the workspace's 0.27.2 (one copy
in `cargo tree -d`); if it cannot, stop and ask.

## Phase B — Layers

1. `injections.scm` loading as a fifth `QueryKind`; property
   predicates (`#set!`) read from the query.
2. `inject.rs`: matches over a root tree and range give `(grammar,
   ranges, combined)`; combined matches of one pattern join into one
   layer; `include-children` keeps child ranges, otherwise the
   children are cut out.
3. `Syntax` holds the layers; `parse` builds them after the root,
   reusing old layers as decided; `changed_bytes` covers every
   layer.
4. Unit tests: PHP with three HTML pieces gives one HTML layer, its
   `<script>` one JavaScript layer; an edit inside the script reparses
   that layer from its old tree; deleting `</script>` drops it;
   cycle stops at depth 4.

## Phase C — Highlights and the cache

1. `highlights` runs each layer's query over the range clipped to its
   ranges and paints deeper layers last.
2. The per-line cache drops lines in every layer's changed ranges.
3. Tests: colors of a PHP keyword, an HTML tag and a JS string in one
   file; an edit in the script re-colors its lines only; bench numbers
   for a 1 MB PHP-with-HTML file (first parse, typed char, 200-line
   query) against the plain root.

## Phase D — Text objects, indentation, symbols

1. A `layer_at(byte)` helper; text objects, `expand` / `shrink`,
   `indent_for_newline` and comment joining use it.
2. Symbols merge layers by range.
3. Tests: `mif` inside a `<script>` function of an HTML file,
   indentation inside `<style>`, the outline of a PHP file with an HTML
   script.

## Phase E — Languages, docs, check

1. `html`, `css`, `scss` entries; host check with
   `vscode-html-language-server` and `vscode-css-language-server`
   (diagnostics, completion, hover, format).
2. Docs: `syntax.md` (layers, injections, precedence, measurements),
   `config.md` (languages), `workspace.md` (crates).
3. `make ci`, roadmap row, changelog, version.

## Tests

- `glyph-syntax` unit tests of Phases B–D.
- `glyph-editor`: cache invalidation with layers; a preview stopped
  mid-layer shows the root's spans.
- Benches recorded in Status and `syntax.md`.
- Every existing test unchanged; `make ci` green.

## Definition of done

- PHP files color their HTML, its scripts and styles; HTML files
  color scripts and styles; text objects, indent and outline work in
  injected code.
- Typing inside an injected block stays incremental (bench).
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with Added entries for injections
  and the HTML, CSS and SCSS languages.
- Docs updated; roadmap row `done`; `make ci` passes; incremental
  cache cleared.

## Open risks to watch during implementation

- Parse cost: a PHP file with many HTML pieces parses the root plus
  one combined HTML layer plus its scripts; measured in Phase C. If a
  typed char's reparse exceeds a frame at 1 MB, stop and ask.
- Layer reuse after edits that move an injection's start (typing
  before a `<script>`): matching by edited node position must not
  reparse every layer from scratch.
- The per-line cache's exactness rests on colors not depending on the
  queried range (099); a layer whose ranges start mid-line must keep
  that.
- `tree-sitter-scss` 1.0.0 is from 2024 and pins no `tree-sitter`
  upper bound; ABI checked in Phase A.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Layers in `Syntax` | In `Tree` (which `Syntax` holds), with the grammar, the edits' bytes and the language names it was parsed with | Every caller of `parse`, `changed_bytes` and the queries keeps its signature; a tree and its layers move, copy and drop together |
| Language names from the parse request | `LanguageNames` from `Editor::language_names`, added by the app to parse and preview jobs; `parse_with` / `parse_until_with` take it, `parse` / `parse_until` use grammar names | `Request` stays unchanged for its many tests and benches |
| Reuse by "the injection node it came from" | By grammar, depth and overlapping ranges among the old layers near the changed bytes; layers away from them kept whole with their own layers | Positions after edits are what both share; keeping untouched layers without a reparse was needed for the typed-char cost (470 ms to 142 ms at 1 MB) |
| Parse order depth first | Breadth first, layers sorted by depth | Hosts before their layers either way; painting needs depth order |
| `style="…"` → CSS declarations | → `scss` | `tree-sitter-css` has no declarations outside a block (an `ERROR`); SCSS's grammar takes them |
| Indentation through `@indent` | New capture `@indent.tag`: delimiters are named first and last children | An HTML element's delimiters are its start and end tags, named nodes the token rule refused; turning that rule off for all grammars would change Go's and others' answers |
| Phase D: symbols, objects, indent | Also a markup element's detail (its start tag) and `keyframe_block_list` ending a detail | Without them script symbols showed `>` and keyframes `{` |
| — | An old tree's copy gets byte-neutral edits before a reparse whose ranges changed | Tree-sitter does not lex again the token before a new range nor drop one in an emptied range (shown with a bare parser); the proptest found it |
| Host check of the servers (Phase E.1) | Not run | Neither server is installed on the host; the Arch packages are `vscode-html-languageserver` and `vscode-css-languageserver` (no `vscode-langservers-extracted`), both installing the `vscode-*-language-server` commands the entries use |
| Risk: stop and ask if a typed char's reparse exceeds a frame | Asked; answer "make the best": the injection overhead was cut (query of changed bytes, kept layers, cached root ranges, `Arc` layers, range edits without allocation) and the rest recorded | The remaining 142 ms is tree-sitter-php's own reparse |

## Status

Done, 0.8.1 (untagged). `make ci` green.

Measurements (`--bench syntax -- php`, medians; details in
[syntax.md](../../architecture/syntax.md#measurements)): 1 MB of PHP
templates with HTML (one combined HTML layer, 2 965 script and style
layers): first parse 1.28 s, typed char in a script 142 ms (of which
tree-sitter-php's own root reparse about 150 ms; PHP code alone 22.5
ms), `Syntax::edit` 1.96 ms, 200-line highlight query 1.74 ms (0.98
ms for PHP alone). Rust re-parse after a typed char, same machine and day: master 1.95 ms (1 MB) and 92–96 ms (100 MB), this change 2.14 ms and 100 ms, within run-to-run spread; grammars without an injections query skip the layer pass and the root's changed ranges.

| Deferred | Why | Where it would go |
|---|---|---|
| Code blocks of injected layers | Not in this change's scope | A change when asked |
| Lazy layer edits (`Syntax::edit` about 1 µs per layer after the cursor) | Needs layer positions deferred through every reader | A change if files with thousands of injections matter |
| tree-sitter-php's 150 ms reparse of HTML-heavy 1 MB files | The grammar's cost, not Glyph's | Investigation change, upstream report |
| JSDoc, regex, SQL, GraphQL, doc comment injections | Each needs its own grammar | One change each when asked |
| Blade, Twig and other templates | Separate grammars | A change when asked |
| Language servers for injected code | One server per document's root language | Change 122 adds several servers per document; HTML-in-PHP servers after it |
| `injection.filename`, locals across layers | Not needed by the first injections | Change 032's deferral table |
