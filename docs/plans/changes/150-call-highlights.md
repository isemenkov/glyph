# Change 150 Implementation Plan — Calls apart from definitions

Highlight queries capture a function's name as `function` (or
`function.method`) both where it is defined and where it is called, so
a theme cannot color them apart. JetBrains schemes do: the `dark`
theme of change [148](148-dark-theme.md) colors declarations
`#56a8f5` and leaves calls at the text color
(`DEFAULT_FUNCTION_CALL` inherits `DEFAULT_IDENTIFIER`). This change
gives call sites their own capture names in every grammar. Roadmap
row: [docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md#highlighting) (queries,
precedence) and [config.md](../../architecture/config.md#themes)
(lookup by dotted prefix). Lands after change 148.

## Scope recap

In scope:

- **Capture names**, after nvim-treesitter's convention:
  `function.call` for a called function, `function.method.call` for a
  called method. Definitions and signatures keep `function` and
  `function.method`. A theme without the new keys falls back by prefix
  (`function.method.call` → `function.method` → `function`) and looks
  as today.
- **Queries per grammar** (Glyph's own query files; in a highlight
  query a later part and pattern wins, so a part appended after an
  upstream query takes the call nodes back):
  - Rust: new `queries/rust/highlights.scm` appended to
    `tree_sitter_rust::HIGHLIGHTS_QUERY`: `call_expression` with an
    identifier, a scoped identifier's name, a field expression's field
    (method) and the same under `generic_function`.
  - Go, Python, Lua (own queries): the call patterns that capture
    `@function` / `@function.method` today become `.call`.
    `function.builtin` (Go's `len`, Python's `print`) stays as is.
  - JavaScript, TypeScript, TSX: new shared `queries/ecma/highlights.scm`
    after the upstream queries: `call_expression` with an identifier or
    a member expression's property (method), `new_expression`'s
    constructor stays `constructor`.
  - PHP: `function_call_expression` name (`function.call`),
    `member_call_expression`, `nullsafe_member_call_expression` and
    `scoped_call_expression` names (`function.method.call`) in
    `queries/php/highlights.scm`.
  - CSS, SCSS: function values (`rgb(…)`, `@include` targets) become
    `function.call`; SCSS `@function` / `@mixin` names stay
    `function`.
- **Dark theme**: `"function.call"` and `"function.method.call"` set
  to `#bcbec4` (the text color), as the scheme.
- Picker previews, popup code and completion use the same names, so
  they follow without code.
- **Docs**: `syntax.md` (the call names and which grammars emit
  them), `config.md` theme example, `CHANGELOG.md`.

Out of scope:

- LSP semantic tokens (Glyph has none yet); they would also give
  static vs instance and mutable bindings.
- Macro definitions vs invocations (`function.macro` stays).
- Constructors called vs declared, and call sites of variables
  holding functions beyond what the node shapes show.

## Sources of truth

- `crates/glyph-syntax/src/grammar.rs` (`Queries`, part order),
  `crates/glyph-syntax/queries/*/highlights.scm`.
- Upstream highlight queries of the grammar crates at the versions in
  `[workspace.dependencies]` (`tree-sitter-rust` 0.24.2,
  `-javascript` 0.25.0, `-typescript` 0.23.2, `-php` 0.25.1,
  `-css` 0.25.0, `-scss` 1.0.0).
- Precedence: `highlights` (smaller node wins, then later pattern),
  change [099](099-highlight-precedence.md).
- `Dark.icls` attributes `DEFAULT_FUNCTION_DECLARATION`,
  `DEFAULT_FUNCTION_CALL` (as converted in change 148).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Source | Tree-sitter queries | Maintainer left it to the best option. Queries work in every grammar without a server, on the first frame and in previews; semantic tokens need a server per language, arrive after the parse and are a whole LSP feature. Semantic tokens can refine this later |
| Names | `function.call`, `function.method.call` | nvim-treesitter's names, which theme authors know; prefix fallback keeps every existing theme looking the same |
| Builtins | `function.builtin` unchanged | It already names a call; themes that color builtins keep doing so; Dark leaves it at `function` |
| Upstream queries | Override by a later part, not by copying them | Keeps upstream patterns current on bumps; the precedence rule makes the later part win for the same node |
| Version bump | Next patch, untagged | New capture names; themes without them look as before |

## Files created / modified

Created:

- `docs/plans/changes/150-call-highlights.md` (this file)
- `crates/glyph-syntax/queries/rust/highlights.scm`
- `crates/glyph-syntax/queries/ecma/highlights.scm`

Modified:

- `crates/glyph-syntax/src/grammar.rs` (Rust, JavaScript, TypeScript,
  TSX highlight parts)
- `crates/glyph-syntax/queries/{go,python,lua,php,css,scss}/highlights.scm`
- `crates/glyph-syntax/src/highlight.rs` tests
- `crates/glyph-config/themes/dark.toml`
- `crates/glyph-ui/tests/snapshots/` where calls are drawn
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/syntax.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Queries

1. Rust and ECMA parts, `grammar.rs` order; Go, Python, Lua, PHP,
   CSS, SCSS patterns.
2. Highlight tests per grammar.

## Phase B — Theme and finish

1. Dark's two keys; snapshots; docs, changelog, version; `make ci`.

## Tests

- `glyph-syntax`, per grammar, one sample with a definition, a call
  and a method call: the definition's name is `function` (or
  `function.method`), the call's `function.call`, the method call's
  `function.method.call`; a builtin call stays `function.builtin`
  (Go, Python); a JS `new Foo()` stays `constructor`.
- Every highlight query still compiles (existing all-grammars test).
- `glyph-ui`: `syntax_color("function.method.call")` falls back to
  `function` in a theme with only `function` (existing fallback test
  gets the case).

## Definition of done

- Calls carry `.call` names in all twelve highlighting grammars that
  have functions; Dark draws them in the text color; `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md` entry under
  Added; roadmap row `done`; `syntax.md`, `config.md` updated.

## Open risks to watch during implementation

- An upstream pattern on a larger node (a whole call) would not be
  overridden by our pattern on the name; the tests per grammar catch
  it.
- Lua's `function_call` covers both `f()` and `obj:m()`; the method
  form must keep `function.method.call`.
- PHP and JS upstream queries may capture call names as `function`
  through generic `(identifier)` patterns with predicates; our later
  pattern wins only for the same node, which these are.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Tests: definitions as `function` or `function.method` | Rust methods defined in an `impl` stay `function` | The Rust crate query captures every `function_item` as `function`; telling methods apart is out of scope |
| JavaScript calls `function.call` | `^[A-Z]` calls stay `constructor`, `require(…)` stays `function.builtin`, in `ecma/highlights.scm` after the call patterns | The crate query gave them these names through later generic patterns that the appended part would otherwise override |
| Tests: TypeScript `new Foo()` | Checked in JavaScript only | TypeScript's crate query makes `^[A-Z]` identifiers `type`, as before this change |
| Tests per grammar on samples | One inline sample per grammar in a new test; fixture expectations updated | Fixtures lack builtin and method calls in several grammars, and other tests share them |
| Twelve highlighting grammars with functions | Ten (HTML, JSON, TOML have none) | Count in the plan was wrong |
| `glyph-ui` snapshots where calls are drawn | None changed; `glyph-editor`'s highlight cache test expects `function.call` | No snapshot draws a call; the cache test's edit turns `fn a()` into the call `xfn a()` |

## Status

Done in 0.9.3 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Semantic tokens (declaration, static, mutable) | No LSP semantic tokens yet | A semantic tokens change |
