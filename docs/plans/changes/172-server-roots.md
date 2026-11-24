# Change 172 Implementation Plan — Root markers per language server

A language's `roots` give one project root for all its servers: the
highest directory up to `.git` holding a marker (change
[034](034-lsp-foundation.md)). In a Laravel project with a Vue 2 app in
`resources/js/<app>/`, the top folder holds a `package.json`, so Vetur's
`vls` starts there. Vetur reads `jsconfig.json` / `tsconfig.json` only
at its root, so the app's `@/*` path alias is unknown: imports from
`@/…` do not resolve, names from them are `any`, go to definition
stays in the file. The maintainer asked for such nested front ends to
work, as core functionality.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [lsp.md](../../architecture/lsp.md) (roots, several servers
per document), [config.md](../../architecture/config.md#languagestoml),
changes [034](034-lsp-foundation.md), [122](122-vue.md).

## Scope recap

In scope:

- **Key**: `[[language.language-server]]` takes `roots`, a list of
  file names. Given, the server's root is found with those markers by
  the same rule (highest directory from the file's up to the nearest
  holding `.git` that holds one); not given, the language's root as
  today.
- **No marker found**: the server falls back to the language's root,
  not the file's directory, so a file outside any app keeps the
  project-wide root it has today.
- **Packages**: `when-package` / `unless-package` versions are still
  read from the file up to the language's root.
- **Built-in**: the `vls` entry gets `roots = ["vetur.config.js",
  "vue.config.js", "jsconfig.json", "tsconfig.json"]`. In the project
  above that is the app folder (the top holds none of them); a
  monorepo with a top `vetur.config.js` keeps the top, which is what
  that file is for.
- **Reload**: a document whose server list or any server's root changes
  is closed and reopened as today; markers not looked up yet for a
  document are found again on a worker, like unread packages.

Out of scope: Volar and `typescript-language-server` roots (tsserver
finds the nearest `jsconfig` / `tsconfig` per file itself); a
"nearest root" rule; per-server roots for other built-in languages;
Vetur's template settings (change [171](171-vetur-template-features.md)).

## Sources of truth

- `crates/glyph/src/lsp.rs`: `find_root`, `find_servers`,
  `LspDone::Root`, `attach`, `attached_servers`, `reconfigure`,
  `ServerKey` (root in the key, `current_dir`, `rootUri`).
- `crates/glyph-config/src/languages.rs`: `ServerEntry`,
  `checked_server`, `LanguageServer`.
- Probe of `vls` on the project above with the top folder and with the
  app folder as root: `@/features/…` imports resolve only with the app
  folder (`accountBalanceConfig` → `config/account-balance.js:1`,
  `checkoutInterval: number` instead of `any`).
- Vetur docs: `vetur.config.js` and root `jsconfig.json` /
  `tsconfig.json` lookup.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Where markers live | Optional `roots` on a server entry, replacing the language's for it | Servers of one language read projects differently (Vetur only its root config, tsserver per file); one key, same rule as today |
| Rule | Same "highest up to `.git`" rule | No second rule to learn; gives the app folder here and the top for a monorepo with `vetur.config.js` |
| No marker | Language's root | A file outside any app keeps the root it has; the file's directory would split servers per folder |
| Package versions | Read up to the language's root | Conditions pick the server before its root matters; unchanged behaviour |
| Built-in `vls` markers | `vetur.config.js`, `vue.config.js`, `jsconfig.json`, `tsconfig.json` | Files Vetur reads at its root, plus Vue CLI's config marking an app |
| Root lookups | One worker job finds the language root and each distinct marker list's root | Stats stay off the main thread; one job per document as today |
| Bad value | `roots` not a list of strings is a serde error with its line; an empty list means "no markers", so the language's root | Matches the language key |
| Version | Next patch, untagged | New optional key, backwards compatible, before 1.0 |

## Files created / modified

- `crates/glyph-config/src/languages.rs` (`ServerEntry.roots`,
  `LanguageServer.roots: Option<Vec<String>>`, tests).
- `crates/glyph-config/src/default_languages.toml` (`vls` `roots`).
- `crates/glyph/src/lsp.rs` (marker roots found on the worker, carried
  in `LspDone::Root` and kept on the document, used by
  `attached_servers`; `reconfigure` finds unknown marker lists again).
- `crates/glyph/src/lsp/tests.rs` (root tests).
- `docs/architecture/lsp.md` (roots), `docs/architecture/config.md`
  (server keys, `vue` row), `CHANGELOG.md`, root `Cargo.toml`
  version, `docs/roadmap.md` row.

## Phase A — Config key

`roots` on `ServerEntry` and `LanguageServer` (`None` when absent);
built-in `vls` markers; tests for parsing, absence, and the built-in
entry.

## Phase B — Roots per server

`find_marker_root(path, markers) -> Option<PathBuf>` beside
`find_root` (which keeps its file-directory fallback for languages).
The worker job of `find_servers` returns the language root and a map
from each server marker list to its root (language root when none).
The document keeps the map; `attached_servers` builds each key with its
server's root. `reconfigure` sends a document whose language now names
a marker list it has no root for back to `find_servers`. Docs,
changelog, version. `make ci`.

## Tests

- `glyph-config`: a server `roots` list is read; absent is `None`; a
  non-list is an error with its line; built-in `vls` has the four
  markers.
- `glyph` (temp dirs): nested app with `jsconfig.json` under a top
  `package.json` gives the app folder for a server with markers and
  the top for one without; no marker found gives the language root;
  `.git` still bounds the search; two documents of one app share one
  key; reload adding `roots` to a server moves its documents to the new
  key and keeps the other servers' keys.
- Manual: the Laravel project above, `vls` started in the app folder
  (log `starting vls for …/ukasko-cabinet`), `@/…` imports resolve.

## Definition of done

- A server entry's `roots` sets its root; built-in `vls` starts in the
  nested app; other servers unchanged.
- `make ci` green.
- Version next patch in root `Cargo.toml`; `CHANGELOG.md` entry under
  Added (key) and Fixed (Vetur root); roadmap row and status filled;
  `lsp.md` and `config.md` updated.

## Open risks to watch during implementation

- Vetur logs a `TypeError … getDependencyTagProvider` once when started
  in the app folder (probe); features worked after it. Check it stays
  harmless in Glyph.
- A document's servers now have different roots; the `tsserver/request`
  routing of Volar picks a server of the same document, so it is not
  affected, but check no code assumes one root per document (log
  lines, `:lsp-restart` message, file operations sent per root).

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.11.26 (untagged). Manual check in the Laravel project not
run here (no such project in the session); covered by the temp-dir
tests. A reload naming a marker list a document has no root for
drops and refinds the document like unread packages, so its other
servers restart too when no other document keeps them.

| Deferred | Why | Where it would go |
|---|---|---|
| Server `roots` for other built-in languages | No case found yet | A later change when one shows up |
