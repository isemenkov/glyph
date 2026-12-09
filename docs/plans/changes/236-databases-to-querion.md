# Change 236 Implementation Plan — Databases move to Querion

Every database feature leaves Glyph for a new graphical application,
Querion (`~/code/querion`, its own repository). Querion starts as a
copy of Glyph's crates with their history, trimmed to what a database
client needs, and goes on separately (its change 001). Glyph keeps
SQL as a language: the `sql` grammar, highlighting, indentation,
folding and `.sql` files. Everything else goes: the helper `glyph-db`,
its protocol, the SQL lexer `glyph-sql`, connections, credentials,
console, result grid, schema tree, completion from a schema, export,
tunnels and containers for databases, and the uncommitted cell editing
of change 190.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Undoes phase 6 ([078](078-phase-6-databases.md)); builds on
[scope.md](../../architecture/scope.md),
[workspace.md](../../architecture/workspace.md),
[database.md](../../architecture/database.md).

## Scope recap

In scope:

- Removing the crates `glyph-db`, `glyph-db-protocol`, `glyph-sql`.
- Removing the database code of `glyph-editor` (`database*.rs`,
  `database/`, `schema.rs`, `schema_complete.rs`, the database
  requests, commands, keymap tables `database-grid` and
  `database-tree`, the Database panel, pickers, prompts and popups),
  `glyph-config` (`databases.rs`, `databases/`, `docker.rs`, the
  `database` dock key), `glyph-ui` (`grid.rs`, the grid header, the
  schema tree icons, status bar marks), `glyph-render` (whatever
  `text.rs` keeps only for grids), `glyph` (`database.rs`,
  `database/`, the database arms of `app.rs`, `activity.rs`,
  `app/ssh.rs`, `config_files.rs`, `config_watch.rs`) and
  `glyph-bench` (`benches/database_grid.rs`, database popups).
- Their tests, fixtures and benches.
- Dependencies only they use: `mysql_async`, `rusqlite`,
  `tokio`, `tokio-postgres`, `tokio-postgres-rustls`, `rustls`,
  `rustls-native-certs`, `secret-service`, `tempfile`, `base64`,
  `csv`, `futures-util`, `sqlparser`; `zeroize` and `rustix` are
  checked for other users and kept only if they have one.
- Build and CI: `make test-mysql`, `make test-docker`
  (`docker/test-docker.sh`), the `mysql` compose service, MariaDB and
  PostgreSQL in the dev image if only these tests use them,
  `DB_BIN` and `glyph-db` in `make release` / `install` / `uninstall`
  / `run` / `bench-profile`, `packaging/arch/PKGBUILD`, the crate list
  of `docker/mutants.sh` and `ci/mutants-due.sh`, `.cargo/mutants.toml`
  exclusions of removed crates, `ci/test.sh`'s slow-test entry for
  `database_grid`, `deny.toml`'s RUSTSEC-2026-0620 ignore, the
  CDLA-Permissive-2.0 allowance if only `mysql_async` needed it, the
  `tokio` ban's wrappers.
- Docs: `database.md` becomes a stub (below), `scope.md`,
  `workspace.md`, `config.md`, `concurrency.md`, `remote.md`,
  `testing.md`, `process.md`, `ui.md`, `editing-model.md` and the
  roadmap's phase 6 say the features left; `README.md`'s feature list.
- Change 190's plan marked moved; its working tree code is not
  committed to Glyph.

Out of scope:

- Building Querion (its own change 001 in its repository: import,
  renames, CI). This change starts after Querion's import is done, so
  Querion's history includes everything removed here.
- SQL language support: kept as it is (change 185).
- Generic pieces the database code also used (`glyph-remote`'s
  `ask_through`, the minibuffer, pickers, panels, popups, the loader):
  kept; only their database callers go. A helper whose only caller was
  database code goes with it.
- Users' `databases.toml` files and keyring entries: Glyph stops
  reading them, never deletes them.

## Sources of truth

- `git grep -n -i -E 'database|glyph_db|glyph_sql|schema'` over
  `crates/`; the list in the Scope recap comes from it.
- `cargo tree -i <dep>` per dependency, before and after.
- Plans 078, 180–191, 195, 196, 235: what was added where.
- [scope.md](../../architecture/scope.md): its **Not** list names
  "a separate database client application"; this change reverses that:
  the separate application is Querion, and Glyph's scope loses phase 6.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What stays as "SQL syntax" | The `sql` language of change 185 only: `tree-sitter-sequel`, its queries, `.sql` files, indentation, folding, textobjects. `glyph-sql` (lexer, statement split, danger checks, transactions) moves to Querion | Only the console and helper use `glyph-sql`; Glyph's SQL editing runs on Tree-sitter. Keeping a crate no feature calls is dead code (maintainer: "make the best") |
| Change 190 | Its working tree code goes to Querion with the import and is finished there; in Glyph the plan's status is `moved to Querion (236)`, roadmap row the same, no code committed here | Maintainer: database work leaves Glyph |
| `database.md` | Replaced by a short stub: database features moved to Querion in change 236, with the Querion repository link and the last Glyph version that had them | Landed plans are records and link to `database.md` and its anchors; the stub keeps those links resolving to a file that says where the content went |
| Other landed DB plans | Unchanged (records); roadmap rows keep `done` and gain nothing. Phase 6's paragraph says the phase moved to Querion in 236 | A landed plan changes only in status/deviations; these did land in Glyph |
| Config left behind | `databases.toml` no longer read or watched; `database = ...` dock key and `[keys.database-grid]` / `[keys.database-tree]` tables become unknown keys, reported as unknown keys are today | Same handling as any unknown key; no special message naming Querion (app messages state facts, not other products' docs) |
| Commands | `database_*` commands removed; a keymap binding one fails as any unknown command does | As above |
| Generic helpers | Kept when a non-database caller remains, removed otherwise; each removal named in Deviations if not foreseen here | No dead code, no widened scope |
| Dev image | Drop the MariaDB / PostgreSQL server packages from `docker/dev` only if no other test uses them | Smaller image; checked, not assumed |
| Version | Next **minor**, untagged | Breaking: commands, keys, a config file and a panel users rely on are removed |
| Changelog | One `### Removed` entry starting **Breaking:**, naming what went and that Querion carries it | One change, one version |

## Files created / modified

- Deleted: `crates/glyph-db/`, `crates/glyph-db-protocol/`,
  `crates/glyph-sql/`; the database files listed in Scope recap and
  their tests (`crates/glyph-editor/tests/database*.rs`,
  `schema_completion.rs`, `crates/glyph/src/database/*`,
  `crates/glyph-config/src/databases*`, `docker*.rs`,
  `crates/glyph-bench/benches/database_grid.rs`, insta snapshots of
  grids).
- Modified: `Cargo.toml` (members are `crates/*`, so only
  `[workspace.dependencies]`), `Cargo.lock`, the crates' `Cargo.toml`,
  `lib.rs` / `main.rs` module lists, `editor.rs`, `request.rs`,
  `route.rs`, `commands.rs`, `keymap.rs`, `panels.rs`, `popup.rs`,
  `completion.rs`, `document.rs`, `pickers.rs`, `window.rs`,
  `remote.rs`, `app.rs`, `app/ssh.rs`, `activity.rs`,
  `config_files.rs`, `config_watch.rs`, `status_bar.rs`, `icons.rs`,
  `pane.rs`, `panes.rs`, `text.rs`, `config.rs`; keymap tests.
- Build: `Makefile`, `docker-compose.yml`, `docker/dev` (if unused),
  `docker/test-docker.sh` (deleted), `docker/mutants.sh`,
  `ci/mutants-due.sh`, `ci/test.sh`, `.cargo/mutants.toml`,
  `deny.toml`, `packaging/arch/PKGBUILD`.
- Docs: `docs/architecture/database.md` (stub), `README.md` (the
  architecture index), `scope.md`, `workspace.md`, `config.md`,
  `concurrency.md`, `remote.md`, `testing.md`, `ui.md`,
  `editing-model.md` where they describe database features;
  `docs/process.md` (`make test-mysql`, `make test-docker`, crate
  lists), `docs/roadmap.md` (phase 6, rows 190 and 236), `README.md`,
  `CHANGELOG.md`, `CLAUDE.md` (crate list of mutation runs, if named).
- `docs/plans/changes/190-grid-editing.md`: status only.

## Phase A — Precondition

- Querion's import (its change 001, Phase A) is done from Glyph's
  `master` and change 190's working tree is copied there; checked by
  `git -C ~/code/querion log` reaching `b12fac9` and the 190 files
  present in Querion.
- Then the 190 working tree in Glyph is discarded (`git restore`,
  untracked `apply*` files removed) — only after the maintainer's yes,
  since it is uncommitted work.

## Phase B — Crates and app code

- Delete the three crates; remove the database modules from
  `glyph-editor`, `glyph-config`, `glyph-ui`, `glyph-render`, `glyph`,
  `glyph-bench`, following the compiler (`cargo check --workspace
  --all-targets`) until it builds with no `database` or `schema`
  remainder in `git grep`.
- `cargo clippy --workspace --all-targets`, the tests of each touched
  crate.

## Phase C — Dependencies, build, CI

- Drop unused `[workspace.dependencies]`; `cargo deny check`,
  `cargo tree --duplicates` before / after recorded in Status.
- Makefile targets, compose service, scripts, PKGBUILD, mutants lists,
  `deny.toml`, `ci/test.sh`.
- `make lint`.

## Phase D — Docs and record

- Docs listed above, the stub, roadmap, changelog, version, every
  relative link checked (`database.md` anchors from old plans resolve
  to the stub file).

## Tests

- No new tests: removal. Every remaining test passes; keymap and
  command tests lose their database rows.
- `git grep -n -i -E 'glyph.db|glyph.sql|database_|databases\.toml'`
  finds only the stub, landed plans, the changelog's history and
  `CHANGELOG`/roadmap rows.
- `.sql` files still open as `sql` with highlighting (syntax tests of
  change 185 unchanged).

## Definition of done

- The three crates and all database code, tests, benches, build
  targets and dependencies are gone; SQL language support unchanged.
- `make lint` and the touched crates' tests pass in the container;
  full check left to `CI`.
- Version raised one minor, `CHANGELOG.md` entry with a **Breaking:**
  `### Removed` line, roadmap row 236 done, row 190 `moved to Querion
  (236)`, phase 6 paragraph updated, docs updated, links resolve.

## Open risks to watch during implementation

- Generic code grown around database needs (panels with a dock key,
  popup kinds, the loader's activities, `ssh.rs` routes) may have
  database-shaped pieces with no other caller; each is removed and
  listed, or kept with a reason in Deviations.
- `glyph-ui` snapshots and benches that render grids: deleted with the
  grid, baselines of `make bench-check` updated if a bench goes.
- The profile workflow may run a database bench; checked in Phase C.
- Mutation `Last run:` stays; the removed crates simply leave the
  pure-crate list.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Phase A: `git -C ~/code/querion log` reaches `b12fac9` | Checked by its equivalent: Querion's `3095386` "Export database rows to files", and change 190 landed there as Querion change 003 (`765487f`). The 190 working tree was saved as a patch before it was discarded | Querion's import rewrote the commit hashes, so `b12fac9` itself is not in its history |
| Generic helpers kept when another caller remains (`ask_through` named) | Shared code went back to its pre-phase-6 form where only database code used the change: `ask_through`, `read_stderr` private again and `ssh_failure` folded back into `connect_error`; `KeyLayer`, `lookup_panel_in` and the layer argument of `Pending::feed` / `feed_panel` gone (the git log's keys by a flag again); the panel list without tree nodes (`Node`, `TreeIcon`, `is_tree`); `complete_after` one function again; `paths::export_target`, `Document::replace_generated`, `Answer::into_bytes` / `as_str`, `CompletionItem::tier`, `NOT_A_SYMBOL`, the gutter's grid numbers, the close question of a console gone | After the removal each had no caller but the one it was made for |
| — | Kept from phase-6 commits: `Document::append_generated` (the git log uses it), `Answer` on `Zeroizing` and `line::wipe` with `zeroize` (a wipe the compiler cannot drop), the question queue keyed by `Asker`, and the status line on the pane's bottom row under breadcrumbs (the fix of change 184) | Generic code or fixes with callers outside databases |
| `glyph-config` and `glyph` dependencies: those named | `glyph-config` also loses `glyph-remote` and `zeroize`, `glyph` loses `zeroize` | Only database code used them there |
| Dev image: drop the MariaDB / PostgreSQL packages if unused | Also `docker-cli`, `netcat-openbsd`, `openssh-server` and `openssl`, with the sshd setup | Only the tunnel, Docker and TLS tests of the database code used them |
| `make uninstall` loses `glyph-db` | `uninstall-files` still removes a `glyph-db` left by an older install | So an upgrade then an uninstall leaves no stale binary |
| `ci/test.sh`'s `database_grid` slow-test entry removed | The fixture's test name is now `grep::the_cap_shows_in_the_count` | The entry tests the slow-test parser on fixture data; it needs a name, not that test |
| Docs listed | Also `docs/keymap.md` (the `space q`, `[database-tree]`, `[database-grid]` and picker rows; its test checks every default binding), `docs/implementation-plan.md` (phase 6 marked moved), `files.md`; `git.md` unchanged | They described the removed features |

## Status

Implemented 2026-12-09, version 0.13.0 (untagged).

- Removed: `glyph-db`, `glyph-db-protocol`, `glyph-sql` and the database
  code, tests, bench and snapshot of `glyph-config`, `glyph-editor`,
  `glyph-ui`, `glyph`, `glyph-bench`; `glyph-render` had none.
- Dependencies: `mysql_async`, `rusqlite`, `tokio`, `tokio-postgres`,
  `tokio-postgres-rustls`, `rustls`, `rustls-native-certs`,
  `secret-service`, `tempfile`, `base64`, `csv`, `futures-util`,
  `sqlparser` dropped; `zeroize` (`glyph-editor`) and `rustix` (`glyph`)
  kept. `Cargo.lock`: 541 → 385 packages; crates in two or more
  versions 37 → 26 (`block-buffer`, `const-oid`, `core-foundation`,
  `cpufeatures`, `crypto-common`, `digest`, `fallible-iterator`, `phf`,
  `phf_shared`, `sha2`, `wasi` no longer doubled).
- `cargo deny check`: bans, licenses, sources ok; advisories fail on
  `serde_json` 1.0.154 (RUSTSEC-2026-0649, -0650, -0659), which predates
  this change and gets its own plan. `deny.toml` is back to its
  pre-phase-6 form (no RUSTSEC-2026-0620 ignore, no CDLA exception, a
  plain `tokio` ban).
- Checked locally: `make lint`, `ci/test.sh`, `shellcheck -x`, the tests
  of `glyph-config`, `glyph-editor`, `glyph-ui`, `glyph-render`,
  `glyph-remote`, `glyph`, `glyph-bench`; the full check is left to
  `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Building Querion | Separate repository and process | Querion change 001 onward |
| `serde_json` advisories | Found by the dependency check of this session; older than this change | Its own change plan, next |
