# Change 203 Implementation Plan — Laravel experiment

The maintainer works on Laravel projects and wants editor support close
to PhpStorm's Laravel Idea plugin: completion, hover, go to definition
and diagnostics for route names, views, config and env keys,
translations, Inertia pages, middleware, gates and container bindings,
plus a way to jump to a route's controller. It is not core: it lands as
the experiment `laravel` and is kept apart in code so that removing it
deletes one crate, one binary module and one `EXPERIMENTS` entry.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[lsp.md](../../architecture/lsp.md#several-servers-per-document),
[config.md](../../architecture/config.md#experimental-features) and
[workspace.md](../../architecture/workspace.md).

## Scope recap

In scope:

- Experiment `laravel`, off by default.
- Glyph starts Laravel's official language server, `laravel-lsp`
  ([laravel/lsp](https://github.com/laravel/lsp), MIT), as a second
  server of `php` documents, after Intelephense, only in a project
  whose root holds `artisan`. Its answers merge as for any second
  server (completion and code actions merged, hover and definition
  when Intelephense has none, diagnostics side by side).
- PHP inside Docker: the maintainer's projects have no PHP on the host
  and run it in a compose service with the project mounted (for
  example `/var/www/html`). Glyph finds that service and passes
  `laravel-lsp` the `phpCommand` that runs PHP in it.
- `exp_laravel_routes`: a picker of the project's routes (method, URI,
  name, action), opening the controller method of the chosen one.
- A generic language-entry key that makes a server's `roots` a
  requirement (no marker found: the server does not run), needed so
  `laravel-lsp` never starts in plain PHP projects. It is generic
  configuration, not Laravel code, and stays if the experiment goes.

Not planned: artisan commands and `make:*` generators; the maintainer
runs them in a terminal and Glyph gets no terminal.

Out of scope (deferral table in Status): a Blade language and grammar,
Eloquent model helper files
like Laravel Idea's `vendor/_laravel_idea`, document links, and
Livewire beyond what `laravel-lsp` gives by itself.

## Sources of truth

- `laravel/lsp` v0.0.32 (2026-09-15): README feature table and
  `initializationOptions` (`phpEnvironment`, `phpCommand`,
  `memoryLimit`, `definitionProvider`, `<feature>Completion` /
  `Hover` / `Diagnostics` / `Link` toggles). Release assets include
  self-contained `server-v0.0.32-x64-linux` (35 MB), so the host needs
  no PHP to run the server itself.
- `app/Lsp/ScriptRunner.php` of `laravel/lsp`: the server writes each
  project script into `<root>/storage/framework/lsp-<hex>.php` on the
  host, then runs `<phpCommand…> -d error_reporting=… storage/framework/lsp-<hex>.php`
  with the project root as working directory. With the project
  bind-mounted at the service's working directory, `docker compose exec
  -T <service> php` finds the same relative file.
- `app/Lsp/Data/Templates/*.php`: routes, models and Inertia pages are
  reported with paths relative to the project
  (`LspHelper::relativePath`), so container paths do not leak into
  links or definitions.
- `app/Lsp/Methods/LaravelData.php`: custom request `laravel/data`
  with `{ name }`, answering the server's index entry (`routes` and
  others) as JSON. The routes picker reads it.
- `docker compose config --format json`: the resolved compose model
  (services, `volumes` with `type`, `source`, `target`,
  `working_dir`), with overrides and `.env` applied by Docker itself.
- Laravel Idea (PhpStorm plugin, closed source, installed at
  `~/.local/share/JetBrains/PhpStorm2026.3/laravel-idea/`): used only as
  a list of features to compare against, never decompiled or copied.
- The maintainer's projects (`~/work/*`): five Laravel 12 and 13 apps,
  three on Inertia, 0 to 4 Blade files each, PHP 8.3 in a compose
  service `app`; two have `vendor/bin/sail`, three do not.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Experiment `laravel`: "Laravel projects: routes, views, config, env, translations and Inertia pages from Laravel's language server, a routes picker." Keeping it is decided by a month of daily use on the maintainer's Laravel projects: completion and go to definition of route names, config keys and Inertia pages work in the Docker projects, Intelephense's answers are not crowded out, and no stuck or crashing server. | The maintainer said it is not core and will be removed when they stop working with Laravel |
| Where the Laravel smarts come from | `laravel-lsp`, run as an extra server | First-party, MIT, covers more than Laravel Idea's string-key features, and is kept current with Laravel by the Laravel team. Writing Glyph's own indexer of routes, config and views would duplicate it and age with every Laravel release. `laravel-ls` (Go, GPL-3.0) covers less and calls itself early |
| Isolation | New pure crate `glyph-laravel` (server entry, compose detection, route rows) and one binary module `crates/glyph/src/laravel.rs` that wires it in when the experiment is on; core crates get only generic pieces (required roots, a raw LSP request) | Removal deletes the crate, the module, the `EXPERIMENTS` entry and a few `mod`/call lines; nothing Laravel-specific is left in `glyph-editor`, `glyph-lsp` or `glyph-config` |
| How the server entry gets in | When the experiment is on, `glyph-laravel` appends a `laravel-lsp` entry to the `php` language's servers after the user's, unless an entry with that command is already listed (a user's own entry wins with its own options). Not in `default_languages.toml` | A built-in entry would need an experiment condition in the generic config format; appending from the experiment keeps the config format free of Laravel and lets users with the experiment off see no change |
| Keeping it out of plain PHP projects | New generic entry key `roots-required = true`: with no marker found the entry does not run (today the language's root is used). The Laravel entry has `roots = ["artisan"]`, `roots-required = true` | Starting a PHP process per plain PHP project would cost memory and log errors. The key is useful to any tool server tied to a marker file |
| Server binary | Command `laravel-lsp` from `PATH`; Glyph downloads nothing. The changelog and config docs say: download `server-<version>-x64-linux` from the releases page, rename to `laravel-lsp`, put it on `PATH` (`composer global require laravel/lsp` works where host PHP exists) | Same rule as every other server: the user installs it, Glyph ships none |
| PHP in Docker | When the root has `docker-compose.yml`, `compose.yaml` or their `.yml`/`.yaml` variants, Glyph runs `docker compose config --format json` in the root on a worker, before the server starts, and picks the service with a bind mount whose `source` is the root and whose `target` equals its `working_dir` (or the image's when unset: then the mount target alone). Found: `phpCommand = ["docker", "compose", "exec", "-T", "<service>", "php"]`. Not found, no compose file, or the command fails: no `phpCommand`, so `laravel-lsp`'s own `phpEnvironment = "auto"` runs (Herd, Valet, Sail, Lando, DDEV, local). A user's `initialization-options.phpCommand` always wins | `auto` covers Sail but not a custom compose file such as three of the maintainer's projects. Asking Docker for the resolved model handles overrides, profiles and `.env` exactly, needs no YAML crate, and fails soft. Several matching services (rare): the first named `app`, `php` or `laravel`, else the first in name order, logged |
| Container not running | No start of the container by Glyph. `docker compose exec` fails, `laravel-lsp` logs it and has no project data; Glyph shows the server's own message as for any server. `:lsp-restart` after starting the container recovers | Starting containers is outward-facing and slow; the user decides |
| Routes picker data | `exp_laravel_routes` sends `laravel/data` `{ name: "routes" }` to the document's `laravel-lsp` and shows rows `METHOD  uri  name  Controller@method`; enter opens the action's file at its line (relative path from the answer, joined to the root), else the route file line | The server already has the index; asking it again costs nothing and keeps one source of truth. No second PHP run |
| Raw LSP request | `glyph-lsp` gets a generic `Lsp::request(server, method, params) -> Value` used by the binary module | Generic, small; the Laravel method name lives only in `glyph-laravel` |
| Feature toggles | Glyph sends no `<feature>…` toggles; all stay at the server's defaults (on). The user can set them in their own entry's `initialization-options` | Defaults are what the server's authors chose; overriding needs evidence from use |
| Blade | Not in this change | 0 to 4 Blade files per project, mostly Inertia + Vue; a Blade language needs a new grammar (`tree-sitter-blade`), `blade.php` matching and injections, worth its own change if the experiment stays |
| Version bump | Next patch, untagged | New feature behind an experiment, off by default |

## Files created / modified

Created:

- `crates/glyph-laravel/Cargo.toml`, `src/lib.rs`: `EXPERIMENT`
  name, `server_entry()`, `append_server(&mut Languages)`.
- `crates/glyph-laravel/src/compose.rs`: pick the PHP service from
  `docker compose config` JSON; `php_command(root) -> Option<Vec<String>>`
  split into a pure `pick(json, root)` and the command run.
- `crates/glyph-laravel/src/routes.rs`: decode the `laravel/data`
  routes answer into picker rows and targets.
- `crates/glyph-laravel/tests/fixtures/`: captured `docker compose
  config` JSON of a Sail-like and a custom project, a captured
  `laravel/data` routes answer.
- `crates/glyph/src/laravel.rs`: the binary's wiring (append on config
  load, `phpCommand` before start, the `exp_laravel_routes` command).

Modified:

- `Cargo.toml`: workspace member `glyph-laravel`, version.
- `crates/glyph-config/src/config.rs` (`EXPERIMENTS` entry `laravel`),
  `languages.rs` (`roots-required`).
- `crates/glyph-lsp`: `roots-required` in root finding; raw request.
- `crates/glyph/src/app.rs`, `main.rs`: calls into `laravel.rs`.
- `docs/architecture/config.md` (experiment row, `roots-required`),
  `lsp.md` (raw request, Laravel server note), `workspace.md`
  (`glyph-laravel` in the layering), `roadmap.md`, `CHANGELOG.md`.

## Phase A — Required roots

`roots-required` in `glyph-config` (parse, error on non-boolean with
its line), honoured where `glyph-lsp` finds an entry's root: no marker,
no server for that entry. Tests in both crates.

## Phase B — Experiment and server entry

`EXPERIMENTS` entry `laravel`; crate `glyph-laravel` with
`append_server`; the binary appends on every config load and reload
when `is_on("laravel")`, so turning it off and reloading drops the
server through `Lsp::reconfigure`. A user entry with command
`laravel-lsp` suppresses the append.

## Phase C — PHP in Docker

`compose::pick` (pure) and `php_command` (runs `docker compose config
--format json` with a 10 s limit on a worker). The binary merges
`phpCommand` into the entry's `initialization-options` for that root
before the server is started; the result is kept per root until
`:lsp-restart` or a config reload. Logged once per root: the service
picked, or why none was.

## Phase D — Routes picker

`Lsp::request` in `glyph-lsp`; `routes::rows` in `glyph-laravel`;
`exp_laravel_routes` in the binary, bound by no key. Without a
running `laravel-lsp` for the current document the status bar says
`no Laravel language server for this file`.

## Tests

- `glyph-config`: `roots-required` parsed, default `false`, wrong type
  an error with its line.
- `glyph-lsp`: an entry with `roots-required` and no marker gets no
  server; with a marker it gets that root.
- `glyph-laravel`: `pick` on the fixtures (mount at `working_dir`,
  mount without `working_dir`, two matching services, none, a volume
  of another source, named volumes ignored); `append_server` adds once,
  keeps a user entry; `rows` on the captured routes answer (closure
  route without action, route without name).
- Binary: the experiment off leaves the `php` servers as configured.
- Manual, on `~/work/tsf` (Sail) and `~/work/ukasko-new` (custom
  compose) with containers up: route name and config key completion in
  a controller, go to definition of `route('…')` and
  `Inertia::render('…')` into the `.vue` page, env hover, the routes
  picker opening a controller method; with the container down, the
  server's message and recovery by `:lsp-restart`.

## Definition of done

- Phases A–D in, `make ci` green.
- Experiment row in `config.md`, `roots-required` documented,
  `glyph-laravel` in `workspace.md`, raw request in `lsp.md`.
- Workspace version raised one patch step; `CHANGELOG.md` section
  `## [x.y.z] - YYYY-MM-DD (untagged)` with **Experimental:** entries
  for the Laravel server and the routes picker, and an Added entry for
  `roots-required`.
- Roadmap row filled with the version.

## Open risks to watch during implementation

- `laravel-lsp` is 0.0.x: options and the `laravel/data` answer shape
  may change. The routes decoder must fail soft (no rows, logged), and
  the fixtures record the version they come from.
- Intelephense and `laravel-lsp` both completing inside
  `route('…')`: merged order puts Intelephense's first; if its
  string completions crowd out route names, a `features` split may be
  needed (record as deviation).
- `docker compose exec` per script run costs about 100–300 ms; the
  server runs scripts at start and on file changes, not per keystroke.
  Watch startup time on the maintainer's projects.
- Scripts written into `storage/framework/` from the host may end up
  owned by the host user inside the container; check the PHP process
  in the container can read them.
- Definition through the server's link targets: relative paths were
  seen in the templates read; if one area answers container paths,
  record it and map `working_dir` prefix to the root in the binary
  module.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `roots-required` root finding and `Lsp::request` in `crates/glyph-lsp` | In the binary's `crates/glyph/src/lsp.rs` (`ServerRoots` values `Option<PathBuf>`, `entry_root`, `Lsp::request_raw`); `glyph-lsp` gets only `Client::request_raw` and `Event::Answered` | `Lsp`, root finding and server start live in the binary; `glyph-lsp` is the sans-io client |
| No `glyph-editor` change | Generic `Request::Run { command, document }` and `Editor::open_locations(title, rows)` | A command the binary registers has no other way to reach the binary, and the locations picker was internal |
| `append_server(&mut Languages)` | `glyph_laravel::with_server(&Languages) -> Languages`, plus generic `Languages::get_mut` and `LanguageServer::markers` in `glyph-config` | `Languages` could not be changed after parsing; the binary keeps the files' languages apart (`ConfigState::languages`) so a reload reads over them and its message names only files that changed |
| `roots-required` with the entry's `roots` | Also with the language's `roots` when the entry names none | Useful for any server tied to its language's marker; no reason to refuse it |
| Merge `phpCommand` before the server starts (mechanism unnamed) | Generic `RootOptions` hook on `Lsp` (`wants`, `options` on the roots worker, `forget`), its options kept per command and root in the `Doc` and merged under the entry's own keys | Needed a worker step before the `ServerKey` is made; generic, so `lsp.rs` has no Laravel code |
| `compose::php_command(root)` runs the command in `glyph-laravel` | The crate stays pure (`pick`, `CONFIG_COMMAND`, `has_compose_file`); the binary runs it through `format::output`, factored out of `format::external` | Pure crates run no processes; the formatter's runner already had the timeout, process group and stderr handling |
| `phpCommand = docker compose exec -T <service> php` | `docker compose exec -T -w <dir> <service> php` | One of the maintainer's projects has no `working_dir`; without `-w` PHP would run in the image's `WORKDIR`, where the script's relative path may not exist |
| Options kept per root until `:lsp-restart` or a config reload | Until `:lsp-restart` only; a restart of a document with `laravel-lsp` asks the root again and finds the servers of every document of that server again | A reload re-asking would stop and start `laravel-lsp` on every languages change; the restart is the explicit recovery after starting Docker or editing the compose file |
| Captured fixtures | Fixtures written from `laravel/lsp` v0.0.32's `routes.php` template and from the shape of `docker compose config` on a maintainer project, with made-up paths | No `laravel-lsp` or PHP on this machine to capture from |
| Rows for every route | Routes without a file are left out and counted in the log; a file under the container's project directory maps to the root | The picker needs a place to open |

## Status

Done in 0.11.51 (untagged). Phases A–D in, `make ci` green. The manual
checks on `~/work/tsf` and `~/work/ukasko-new` are not done: this
machine has no `laravel-lsp`; they decide keeping the experiment along
with its month of use.

| Deferred | Why | Where it would go |
|---|---|---|
| Blade language (grammar, `blade.php` matching, HTML/PHP injections, `blade` languageId for `laravel-lsp`) | Few Blade files in the maintainer's projects; a grammar crate is its own decision | Own change, if the experiment stays |
| Model helper code like Laravel Idea's `_ide_helper_*` (Eloquent builder types for Intelephense) | Generated PHP in the project; `barryvdh/laravel-ide-helper` already does it from the project side | Project tooling, not the editor |
| Document links (`textDocument/documentLink`) | Glyph has none yet; definitions already come through `laravel-lsp`'s definition provider | A general LSP change |
| Starting the compose service from Glyph | Outward-facing, slow | Not planned |
