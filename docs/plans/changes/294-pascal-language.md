# Change 294 Implementation Plan — Pascal language

Pascal files (Free Pascal, Lazarus and Delphi, as in `libpascurl`) get a
language: the Tree-sitter grammar, highlights, text objects, indentation,
symbols and code blocks, and the Pascal language server `pasls` as its
built-in server. `pasls` finds the Free Pascal and Lazarus sources through
its environment, which Glyph cannot set today, so language servers gain an
`env` table in `languages.toml`.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on changes [032](032-tree-sitter-highlighting.md),
[120](120-go-python-lua-php-js-ts.md) and
[185](185-sql-language.md) (adding languages),
[117](117-config-reload.md) (changed servers restart),
[syntax.md](../../architecture/syntax.md),
[config.md](../../architecture/config.md),
[lsp.md](../../architecture/lsp.md).

## Scope recap

In scope:

- **Grammar** `pascal` (`tree-sitter-pascal` 0.10.2, `LANGUAGE`): Pascal,
  Delphi and Free Pascal (classes, records, interfaces, helpers,
  generics of both flavours, anonymous routines, attributes, inline
  `asm` blocks unhighlighted). File types `pas`, `pp`, `p`, `lpr`, `dpr`,
  `dpk`, `inc`. Line comment `//`; block comments `{ }` and `(* *)`.
- **Queries**: highlights (the crate's, if they pass Glyph's precedence
  test, else Glyph's own), text objects (routine as `function`, class,
  record and interface as `class`, parameter, comment), indents
  (`begin … end`, `case … end`, `try … except/finally … end`, `record`,
  `class`, `repeat … until`, parens), symbols (units, programs, types,
  classes and their members, routines, constants), code blocks.
- **Built-in language** `pascal` in `default_languages.toml` with server
  `pasls`.
- **`env` per language server**: a table of strings set in the server's
  process environment, on top of Glyph's own; part of the server's key,
  so a changed `env` restarts it on config reload like a changed `args`.
  The built-in `pasls` sets `FPCDIR`, `LAZARUSDIR` and `PP` to Arch's
  `fpc`, `fpc-src` and `lazarus` paths.
- **File icon** for Pascal files.
- **Binary size and build time** measured before and after.

Out of scope: building or shipping `pasls` (the user builds it with
`lazbuild`, like every server Glyph names); reading `.lpi`/`.lpk`/
`.dproj` project files (XML, no grammar); a Pascal formatter; glob
patterns in `roots`; `env` for formatters and other commands; servers
over ssh (none run there yet).

## Sources of truth

- `tree-sitter-pascal` 0.10.2 (MIT, language version 14, 2 715 states,
  depends on `tree-sitter-language` 0.1): `grammar.js`,
  `src/node-types.json`, `queries/highlights.scm`, `queries/locals.scm`.
- `pasls` (`genericptr/pascal-language-server`, GPL-3.0, maintained):
  its README and `clients/pasls-sublime-text/PasLS.sublime-settings`
  for the environment variables (`FPCDIR`, `LAZARUSDIR`, `PP`,
  `FPCTARGET`, `FPCTARGETCPU`) and `initializationOptions`
  (`fpcOptions`, `symbolDatabase`, `maximumCompletions`,
  `overloadPolicy`, `insertCompletionsAsSnippets`, …).
- `crates/glyph-syntax/src/grammar.rs` and `queries/` of the other
  languages; change 185's phases, tests and measurements.
- `crates/glyph-config/src/languages.rs` (server entry),
  `crates/glyph/src/lsp/servers.rs` (`ServerKey`),
  `crates/glyph/src/lsp/task.rs` (the spawn).
- `~/code/libpascurl` as the real-world check (FPC and Delphi sources,
  133 `.pas`, `.lpr`, `.dpr`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer's answer) | Languages have been core (120–123, 185) |
| Grammar | `tree-sitter-pascal` | The only Pascal grammar on crates.io; covers FPC and Delphi dialects; MIT; small parser (2 715 states, 3.5 MB of C against SQL's 47 MB), so no size gate beyond recording the numbers |
| Server | `pasls` from `genericptr/pascal-language-server` | The maintained one (Isopod's fork last pushed 2024-01); built on Lazarus CodeTools, which Arch's `lazarus` package ships |
| Server environment | New `env` table on `[language.language-server]` (maintainer: "make the best") | `pasls` reads the FPC and Lazarus paths from its environment or a global `/etc/pasls.cfg`; without `env` the built-in entry could not work out of the box, and a user would edit a system file or their login shell. Other servers need it too (e.g. `GOFLAGS`, `PYTHONPATH`, `RUST_LOG`) |
| `env` semantics | Values are strings, set on top of the inherited environment; no `${VAR}` expansion; an empty string sets the variable empty | Plain and predictable; expansion is a feature of its own (deferred) |
| `env` in the server key | Sorted pairs join `ServerKey`; reload restarts a server whose `env` changed | Same rule as `args` and `initialization-options` (change 117) |
| Built-in `env` | `FPCDIR = "/usr/lib/fpc/src"`, `LAZARUSDIR = "/usr/lib/lazarus"`, `PP = "/usr/bin/fpc"`; no `FPCTARGET`/`FPCTARGETCPU` | Arch's package paths, as the Vue plugin location is npm's Arch prefix; CodeTools defaults the target to the host, so hard-coding `x86_64` would break other CPUs |
| Built-in options | No `initialization-options`; `symbolDatabase` left unset | The Sublime client's `symbols.db` is a relative path, a stray file in the user's tree; `pasls` defaults work without a database |
| Roots | None | `roots` are file names; Pascal projects are marked by `*.lpi`/`*.lpk`/`*.dproj`, which needs globs (deferred); the project root is the right root for `libpascurl` |
| `inc` file type | Claimed by `pascal` | FPC and Lazarus sources use `{$I file.inc}` widely; no built-in language claims `inc`; a user with PHP or C `.inc` files overrides it per language |
| Parse errors | Highlight what parses, no error marks | Conditional compilation (`{$IFDEF}`) and dialect gaps give error nodes in correct code |
| Version bump | Next patch, untagged | New feature, backwards compatible (`env` is a new optional key) |

## Files created / modified

Created: `crates/glyph-syntax/queries/pascal/` (`highlights.scm` if
needed, `textobjects.scm`, `indents.scm`, `symbols.scm`, `blocks.scm`),
`crates/glyph-syntax/tests/fixtures/pascal/`.

Modified: `Cargo.toml`, `Cargo.lock`, `crates/glyph-syntax/Cargo.toml`,
`crates/glyph-syntax/src/grammar.rs` (variant, `GRAMMARS`, name,
language, `line_comments`, queries) and the matches on `Grammar`
elsewhere, `crates/glyph-syntax/src/symbol.rs` if details need
stopping nodes, `crates/glyph-config/src/languages.rs` (`env`),
`crates/glyph-config/src/default_languages.toml`,
`crates/glyph/src/lsp/servers.rs` (`ServerKey`),
`crates/glyph/src/lsp/task.rs` (spawn with `envs`),
`crates/glyph-editor/src/file_icon.rs`, `crates/glyph-ui/src/icons.rs`
if the glyph is new, `crates/glyph-bench` (Pascal input),
`docs/architecture/` (`syntax.md`, `config.md`, `lsp.md`,
`workspace.md`, `ui.md` if the icon is new, `code-map.md`),
`docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — Grammar

1. Add `tree-sitter-pascal` to `[workspace.dependencies]`, the `Grammar`
   variant and loading, `//` as its line comment; record release binary
   size and clean `glyph-syntax` build time before and after; `cargo
   deny` passes (MIT).

## Phase B — Queries

1. Highlights with the precedence test (keywords case-insensitive as the
   grammar gives them, directives `{$…}` as preprocessor, `asm` bodies
   plain), text objects, indents, symbols, blocks; each on fixtures.

## Phase C — Server `env`

1. `env` in the server entry of `languages.rs`: a table of strings,
   errors for other value types with file and line like the other keys.
2. `ServerKey` carries the sorted pairs; `task.rs` passes them with
   `Command::envs`.

## Phase D — Language, icon and docs

1. Built-in `pascal` language with `pasls` and its `env`; file icon.
2. Check on `libpascurl`: open `source/libpascurl.pas`, a unit under
   `source/curl/`, an example `.lpr` and a Delphi `.dpr`; highlights,
   indent on `Enter` after `begin`, symbol picker, and with `pasls` built
   hover, go to definition and completion. Record what `pasls` needs in
   `fpcOptions` for its unit paths, in `config.md` as a user example.
3. Docs, changelog, version, roadmap, status.

## Tests

- The test loading every grammar and compiling its queries covers it.
- Fixtures parse without errors (the every-sample test): units with
  interface/implementation, classes with visibility sections and
  properties, records, generics (`specialize`, Delphi `<T>`), anonymous
  routines, `try … except … finally`, `case` with ranges, `with`,
  nested routines, all three comment forms, `{$IFDEF}` directives;
  dialect gaps the grammar does not parse go to `gaps.pas`, tested for
  highlights only.
- Highlights: keywords, types, routines, strings with `''` and `#13#10`,
  numbers (`$FF`, `%101`, `&17`), comments, directives.
- Objects inside and around; indentation after `begin`, `record`,
  `class`, `try`, `repeat`, and dedent on `end`/`until`/`except`;
  symbols with details.
- `env`: parsed and rejected cases in `languages.rs`; `ServerKey`
  differs by `env`; a server process started with `env` sees the values
  (a test command printing its environment).
- A 1 MiB Pascal input in `glyph-bench`: first parse and reparse after
  one char recorded.
- Locally: `cargo nextest run -p glyph-syntax -p glyph-config -p glyph`
  and `make lint` in the container; the full check is the `CI` workflow.

## Definition of done

- `.pas`, `.pp`, `.lpr`, `.dpr`, `.inc` files highlight, indent and
  outline; with `pasls` on `PATH` and Arch's `fpc`, `fpc-src` and
  `lazarus`, `libpascurl` gets hover, definitions and completion with no
  user config beyond the unit paths recorded in Phase D.
- `env` documented in `config.md` and `lsp.md`; measured costs in
  `syntax.md` and `workspace.md`; `code-map.md` lists the new queries.
- Version raised one patch in `Cargo.toml`, `CHANGELOG.md` **Added**
  entries (Pascal language; `env` for language servers), roadmap row and
  status filled, `CI` passes.

## Open risks to watch during implementation

- `tree-sitter-pascal` declares `tree-sitter` 0.24 as a dev-dependency
  only and language version 14; Glyph's `tree-sitter` 0.27 loads 14,
  checked by Phase A's test.
- The crate's highlight query may use captures or predicates Glyph's
  precedence test rejects; then Glyph writes its own.
- Pascal keywords are case-insensitive; queries matching text with
  `#eq?` would miss `BEGIN`/`Begin` — match node types, not text.
- `{$IFDEF}` branches with unbalanced `begin`/`end` give error nodes and
  may break indentation in those regions.
- `pasls` may need `fpcOptions` (`-Fu`, `-Fi`) for `libpascurl`'s unit
  paths, or read them from the `.lpi` itself; Phase D finds out before
  the docs are written.
- `pasls` defaults to `insertCompletionsAsSnippets`; Glyph's snippet
  support is experiment `snippets`, and `ServerKey.snippets` already
  tells the server, so check plain completions when it is off.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Highlights: the crate's if they pass the precedence test | Glyph's own `highlights.scm` | The crate does not export its query (`HIGHLIGHTS_QUERY` is commented out in its `lib.rs`), and the query ends with `(identifier) @identifier`, a name no theme knows, and colors identifiers by their spelling |
| `indent.rs` unchanged | `@indent.close` on children of an `@indent.tag` node: the first starting at or after the cursor closes it; the capture test allows it | Pascal keywords are named nodes, a statement `begin … end` ends with its `;`, `try` and `case` close on `except`, `finally` and `else` too, `repeat` on `until`: first and last child could not dedent any of them |
| `object.rs` unchanged | Several inside nodes of one match (a quantified capture) give the text from the first to the last | `begin … end` has no node around its statements, so a routine's inside could only be the whole block |
| `grammar.rs` test unchanged | The `blocks.scm` test takes node kinds in camel case | The grammar names its nodes `declClass`, `exprArgs`, … |
| `env` errors for other value types | Also an empty name, a name holding `=` or NUL, and a value holding NUL, each at its line | Such an entry would fail only when the server starts, with no line to fix |
| Built-in `pascal` language | Also `auto-pairs` without `""` and the backticks | Pascal strings are `'…'`; `"` and backticks are no pairs in Pascal |
| File icon; `icons.rs` if the glyph is new | `dev-delphi` U+E904 (in the bundled face; Seti has no Pascal icon), the `file-icon-c` color group, no new theme key | As SQL took an existing group (change 185) |
| A 1 MiB Pascal input in `glyph-bench` | Two: a unit of routines, and one of subrange types and `%` literals the grammar does not parse; first parse, re-parse after one char, and the char with the highlights of 200 lines | A `{$IFDEF FPC}generic{$ENDIF}` sample parsed without errors; the gaps input shows the cost of text full of `ERROR` nodes |
| Phase D: `libpascurl` checked in the editor with `pasls`, `fpcOptions` recorded in `config.md` | All 141 `.pas`, `.lpr`, `.dpr` and `.inc` sources parsed (61 without errors; the others hold subranges or code split by `{$IFDEF}`); the fixtures cover highlights, indents, objects and the outline. `pasls` (`genericptr/pascal-language-server` at 2329045, built with `lazbuild` against Arch's Lazarus 4.8 and FPC 3.2.2) driven by a script sending Glyph's `initialize` on `examples/RemoteConnect/RemoteConnect.lpr`: hover on `TComponent` (FPC's `classesh.inc`), definition of `THTTP` (`source/http/session/curl.http.session.pas`) and of `CheckOptions` (`custapp.pp`), completion of `Che` to `CheckOptions`. Without the three variables all four answer nothing. `pasls` read the unit paths from the project's `.lpi`, so no `fpcOptions` example is needed; `config.md` says so. Not run inside the GUI | Glyph's GUI does not run in this session; the script sends the same `initialize` fields (`pasls` fails `initialize` with an access violation without `clientInfo`, which Glyph sends) |

## Status

Planned 2026-12-12. Done 2026-12-12, 0.13.22 (untagged).

Measured (release build, `--bench syntax -- pascal`, 1 MiB inputs,
medians on a loaded host): a unit of routines parses in 302 ms and
re-parses after one char in 12.1 ms, the char and 200 lines of
highlights 5.4 ms; text the grammar does not parse 2.2 s, 1.1 s and
4.7 ms. Release binary 50 785 328 to 51 570 176 bytes (+0.75 MiB);
clean `glyph-syntax` build 31.8 s to 26.8 s (noise). `pasls` checked
on `libpascurl` with the built-in `env` (Deviations). Details in
[syntax.md](../../architecture/syntax.md#measurements) and
[workspace.md](../../architecture/workspace.md#dependencies).

| Deferred | Why | Where it would go |
|---|---|---|
| Glob patterns in `roots` (`*.lpi`, `*.dproj`) | Roots are file names; the project root serves `libpascurl` | A `roots` change for every language |
| `${VAR}` expansion in `env` and other config strings | Plain strings first | A config change if users need it |
| `env` for formatters | No Pascal formatter in scope | The change adding one |
| XML grammar for `.lpi`/`.lpk`/`.dproj` | Not Pascal | An XML language change |
| A `pasls` package | Glyph ships no servers | The user's system |
