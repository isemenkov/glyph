# Change 174 Implementation Plan — Go to a Vue component's file

In a Vue 2.6 `.vue` file served by Vetur's `vls` (change
[122](122-vue.md)), go to definition on a component tag such as
`<UserAccountBalance` does nothing: Vetur answers with a place in its
virtual file `/vue-temp/vue-editor-bridge.ts`, which does not exist on
disk, and Glyph tries to open it without a word. The same name in the
`components:` option goes only to its own import line, and go to
definition on the import path `'../user-account-balance'` fails inside
Vetur (`Cannot read properties of undefined (reading 'getFullText')`,
deferred by change [171](171-vetur-template-features.md)). The
maintainer asked for go to definition on a component to reach the
component's file, as core functionality, and for places in files that
do not exist to be dropped for every server.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (several servers per
document, features), [syntax.md](../../architecture/syntax.md)
(grammars, queries), [config.md](../../architecture/config.md#languagestoml)
(the `vue` row), changes [122](122-vue.md),
[171](171-vetur-template-features.md), [172](172-server-roots.md).

## Scope recap

In scope:

- **Missing files dropped.** A go-to or references place in a file
  that is neither open in Glyph nor on disk (read fails with not found)
  is dropped, for every server and every go-to kind. A file that
  exists but cannot be read keeps its place by line, as today. When
  nothing is left, the editor says `no definition found` (or the
  kind's message), as it does for an empty answer.
- **Glyph's own resolution in `.vue` documents**, for go to definition
  only. After the server's answer (missing files dropped), if it is
  empty, an error, or only places on import bindings of the same
  document, Glyph looks at the cursor itself:
  - on a component tag name in `<template>` (start or end tag): the
    name, compared in PascalCase / camelCase / kebab-case alike, is
    found among the `components: { … }` keys of the script (shorthand
    or `Key: Ident`) or, failing that, among the imports; its import
    is followed;
  - on an import binding (`import X from`, `import { X } from`,
    `import { Y as X } from`) or on a use of it whose answer is that
    binding: its import is followed;
  - on an import's path string: that path is followed as a default
    import.

  A found file replaces the answer; nothing found leaves the server's
  answer (or its message) as it was.
- **Following an import** (paths only, no packages):
  - Relative (`./`, `../`) from the document's folder; otherwise the
    `compilerOptions.paths` of the nearest `jsconfig.json` or
    `tsconfig.json` from the document up to the project root
    (patterns with one `*`, targets tried in order, against
    `baseUrl`, or the config's folder without one). Comments and
    trailing commas in the config are accepted.
  - Candidates in order: the path as written, then with `.vue`,
    `.js`, `.ts`, `.jsx`, `.tsx`, `.mjs`, then `<path>/index` with the
    same extensions; the first existing file wins.
  - In a JS/TS file the imported name is followed through re-exports
    (`export { default as N } from`, `export { N } from`,
    `export { M as N } from`, `export * from`), at most 8 files, each
    once. The landing place is the name's local declaration
    (`export default`, `export const N`, `export function N`, …) if
    found, else the top of the last file. A `.vue` file is landed on
    at its top.

Out of scope: bare package specifiers (`'some-ui-kit'`, `node_modules`
and `package.json` `exports`); `tsconfig` `extends`; components
registered globally (`Vue.component(…)`, `app.component(…)`);
resolution in `.js` / `.ts` documents; other go-to kinds and
references; Vetur's settings; Volar and the TypeScript server's
settings (see the Vue 3 probe below).

## Sources of truth

- Probe of `vls` 0.8.5 with Glyph's built-in options, root
  `ukasko-cabinet` (Vue 2.6.12, `jsconfig.json` `@/*` → `src/*`),
  file `src/features/account-balance/ui/account-balance/index.vue`:
  - tags `<UserAccountBalance`, `<AccountBalanceSkeleton`, `<Divider`:
    `file:///vue-temp/vue-editor-bridge.ts` line 10;
  - the same names in `components:` and in the import: the import
    binding on lines 27, 26, 31;
  - path `'../user-account-balance'` (folder with `index.vue`): error
    `getFullText`; path `'@/shared/ui/divider'` (folder with
    `index.js`): that `index.js`, top;
  - `toggleBalanceVisibility`, `externalLinks`, `balanceFormatter`,
    `mapGetters`: correct places;
  - first request about 11–12 s (project load), later 1–40 ms.
- The same project's barrel: `src/shared/ui/divider/index.js` is
  `export { default as Divider } from './divider';`, a folder holding
  `index.vue`: the case the re-export rule is for.
- Glyph: `read_places` in `crates/glyph/src/lsp.rs` turns a closed
  file that cannot be read into a line-only place; `go_to_spot` then
  opens the path, which for `/vue-temp/…` shows nothing.
- Vue 3 probe (maintainer's request), `ukasko-new` (Vue 3.5.43,
  `<script setup>`, `jsconfig.json` `@/*` → `resources/js/*`), file
  `resources/js/projects/main/features/article-share/ui/article-share/index.vue`,
  Glyph's built-in `vue-language-server` + `typescript-language-server`
  6.0.0 with `@vue/typescript-plugin`:
  - `vue-language-server` answers `[]` for every definition; the
    TypeScript server answers;
  - for the first ~21 s after opening (project load, 7 s of it
    TypeScript's graph) the TypeScript server's syntax server answers:
    `<UkaskoFramedIconLink` and script names go to their import line,
    `@/…` paths answer `[]`. This is `typescript-language-server`'s
    `useSyntaxServer = "auto"` routing, which holds until the semantic
    server's first diagnostics or `projectLoadingFinish` event
    (`lib/cli.mjs`, `SyntaxRoutingTsServer`);
  - after that: `<UkaskoFramedIconLink` →
    `shared/ui/display/framed-icon-link/index.vue` through its
    `index.js` barrel, names → their declarations, `@/…` paths → the
    file. Vue 3 works; only its load window lands on imports, which
    the in-scope resolution also covers for `.vue` documents.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Missing-file places | Dropped for every server and go-to kind | A place Glyph cannot open is never useful; silence was the bug. Open unsaved documents are kept since they are checked first |
| When Glyph resolves | Only when the answer is empty, an error, or only same-document import bindings | Keeps every good server answer (Volar after load, Vetur for data and methods); no request is held back or doubled |
| Server-neutral trigger | Any server of a `.vue` document, not only `vls` | Same rule covers Vetur always and the TypeScript server's load window in Vue 3, with no server name in code |
| Where resolution runs | Workers, with the closed-file reads already done there | It reads config and source files |
| Parsing | Tree-sitter (`vue`, `javascript`, `typescript` grammars already in `glyph-syntax`), new `imports.scm` / `exports.scm` queries | Grammars are there; regex would break on comments, strings and multi-line imports |
| `jsconfig.json` reading | Strip comments and trailing commas, then `serde_json` | Configs commonly have comments; no new dependency |
| Landing on a `.vue` file | Its top | What Vetur and the TypeScript server do for a module, and the template is first |
| Re-export depth | 8 files, each once | Barrels are one or two deep; the cap and the visited set stop cycles |
| Version | Next patch, untagged | Fix; no key, command or binding changes |

## Files created / modified

- `crates/glyph-syntax/src/imports.rs` (new): component tag at a byte,
  imports, `components:` keys, re-exports and local exports of a
  script.
- `crates/glyph-syntax/queries/ecma/imports.scm`,
  `crates/glyph-syntax/queries/ecma/exports.scm` (new; shared by
  JavaScript and TypeScript like the other `ecma` queries — checked
  at implementation), `crates/glyph-syntax/src/lib.rs`.
- `crates/glyph/src/module_path.rs` (new): specifier → file
  (relative, `paths`, candidates), re-export following.
- `crates/glyph/src/lsp.rs`: missing-file drop in `read_places`; the
  goto request's document and position kept to the answer; the
  fallback run on workers.
- `crates/glyph-syntax/tests/fixtures/vue/` and a temp-dir project in
  tests; `crates/glyph/src/lsp/tests.rs`.
- `docs/architecture/lsp.md` (Features), `docs/architecture/syntax.md`
  (queries), `docs/architecture/config.md` (`vue` paragraph),
  `CHANGELOG.md`, root `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Missing files dropped

`read_places` drops a place whose file read fails with not found;
others keep the line-only place. Test with a fake server answering a
definition in `/nonexistent/x.ts`: the editor says `no definition
found`; a reference list with one real and one missing file shows one.

## Phase B — Syntax: tags, imports, exports

`glyph-syntax` functions over a parsed `.vue` / JS / TS text:
component tag name at a byte (template only, start and end tags, not
plain HTML elements such as `div`); the script's imports (binding,
imported name or `default`, path, binding and path byte ranges); the
`components:` keys and the identifiers they name; a JS/TS file's
re-exports and local exported declarations. Unit tests on fixtures:
Options API with `components:`, `<script setup>`, kebab-case tags,
aliased imports, a barrel with each re-export form.

## Phase C — Following an import

`module_path`: config lookup and `paths` matching, candidate order,
re-export following with the cap and visited set, landing place.
Tests in a temp dir laid out like the probed projects: folder with
`index.vue`, `@/` through `jsconfig.json` with comments, barrel to a
folder, `export *`, a cycle, a missing target.

## Phase D — Wiring, manual probe, docs, `make ci`

The go-to answer path keeps the request's document and position; for
a `.vue` document and go to definition, the rule of the scope runs on
the workers after the closed-file reads. Fake-server test: a `vls`
stand-in answering `/vue-temp/vue-editor-bridge.ts` for a tag lands
on the component's `index.vue`; one answering the import binding
lands there too; one erroring on the path string lands there too; a
good answer elsewhere is kept unchanged. Manual: both probed projects
in Glyph. Docs, changelog, version. `make ci`.

## Tests

- `glyph-syntax`: tag at byte (inside / outside template, end tag,
  HTML element), imports and `components:` keys, re-export forms.
- `glyph` `module_path`: relative, alias, candidates, barrel, cycle,
  cap, missing.
- `glyph` LSP fake server: missing file dropped with the message;
  tag, binding and path cases resolved; a real answer untouched.
- Manual: `ukasko-cabinet` `account-balance/index.vue`: tags
  `UserAccountBalance`, `AccountBalanceSkeleton`, `Divider` reach
  their `index.vue`; `ukasko-new` `article-share/index.vue` right after
  opening: `UkaskoFramedIconLink` reaches its `index.vue`.

## Definition of done

- Go to definition on a component tag, its `components:` name, its
  import binding or its path reaches the component's file in Vue 2.6
  with Vetur, and in Vue 3 during the TypeScript server's load.
- No silent jump to a missing file for any server.
- `make ci` green.
- Version next patch in root `Cargo.toml`; `CHANGELOG.md` entry under
  Fixed; roadmap row and status filled; `lsp.md`, `syntax.md`,
  `config.md` updated.

## Open risks to watch during implementation

- The tree-sitter Vue grammar's script injection: the script text and
  its byte offset inside the `.vue` file must be taken from the
  injection already used for highlighting, not re-parsed by hand.
- A component name matching both a `components:` key and a different
  import: the key wins, as Vue does.
- Holding the request position through gather and workers must not
  change the order of answers for the other go-to kinds.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| New `ecma/imports.scm` and `ecma/exports.scm` queries | `imports.rs` walks the program's top-level statements; no query files | Imports and exports are only top-level children of `program`; JavaScript's grammar gives `export { default as N }` no `name` field where TypeScript's does, which a query would have to work around; two new query kinds for every grammar for one caller |
| The fallback in `lsp.rs` | In a new `crates/glyph/src/lsp/component.rs`; `lsp.rs` keeps the request (`goto_ask`) and runs it on the workers | Keeps the Vue rule out of the 4.5k-line `lsp.rs` |
| `.vue` fixtures under `tests/fixtures/vue/` | Also `tests/fixtures/javascript/barrel.js` | The re-export forms are a JavaScript file |
| Missing files dropped for go-to and references | Also for workspace symbols | They share `read_places`; a symbol in a missing file opens nothing either |
| Manual probe in Glyph | Glyph's lookup run against both probed projects (`ukasko-connect/resources/js/ukasko-cabinet`, `ukasko-new`) through a temporary test, project mounted read-only: every tag, binding and path in scope reached the right file; not driven through the UI | The UI cannot be driven from the agent session |

## Status

Done in 0.11.29 (untagged). `make ci` green. Probe against the real
projects: `UserAccountBalance`, `AccountBalanceSkeleton` →
their `index.vue`, `Divider` → `shared/ui/divider/divider/index.vue`
through its barrel, `'../user-account-balance'` → its `index.vue`;
Vue 3 `<UkaskoFramedIconLink` (start and end tag, binding) →
`framed-icon-link/index.vue`, `SocialIcon` →
`icons/social/index.vue`. Import paths to a barrel land on the barrel
(`index.js`), as Vetur and the TypeScript server do.

| Deferred | Why | Where it would go |
|---|---|---|
| Package specifiers (`node_modules`, `exports`) | Needs Node resolution rules; component libraries are rarer in-project targets | A later change, if asked |
| `tsconfig` `extends` | Probed projects have none | A later change, if asked |
| Global components | Need a project-wide scan | A later change, if asked |
| `.js` / `.ts` documents | The TypeScript server answers there after load | A later change, if asked |
| Vue 3 load window for other names than imports | `typescript-language-server`'s syntax routing; `useSyntaxServer = "never"` would make every answer wait ~21 s instead | A later change, if asked |
