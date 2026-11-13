# Change 056 Implementation Plan — Git backend and base text (S36)

First step of phase 5 ([055](055-phase-5-git.md)). For every opened
document with a path, find its git repository and read the file's
text at `HEAD` and in the index, on a worker, through the `git` CLI.
The texts are kept on the document as its diff bases for S37 (hunks)
and S38 (gutter signs). Everything here is the experiment `git_diff`
(change 055): off by default, on with `[experimental] git_diff =
true`, and with it off no `git` process runs. They are read on open, after a save and when
the window gains focus, one `git cat-file` process per repository for
all its documents. Nothing is shown yet except one message when `git`
is missing.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md),
[concurrency.md](../../architecture/concurrency.md),
[files.md](../../architecture/files.md#changes-on-disk),
[core.md](../../architecture/core.md#limits).

## Scope recap

In scope:

- **Experiment**: `"git_diff"` in `EXPERIMENTS`
  (`glyph-config/src/experimental.rs`). The binary starts discovery and
  refreshes only when `Experiments::is_on("git_diff")`; off, documents
  never get a repository or base and the missing-git message never
  shows. No command yet (S39 and S41 add `exp_git_diff_*`).
- **New pure crate `glyph-git`** (no dependencies, sans-io like
  `glyph-lsp`): builds the argument lists and stdin for each git call
  and parses their `-z` output into plain data (`Repo { root, git_dir
  }`, `Blob` results per requested name, missing / not a blob / too
  large). No processes, no file I/O.
- **Runner in the binary** (`crates/glyph/src/git.rs`): runs `git` as
  a blocking job with the environment below, in its own process group
  added to `Groups` (killed on quit and on timeout, as formatters are),
  a 5 s timeout, stderr's first line kept for the log.
- **Repository discovery** per document on open and on `:write
  <path>`: `git -C <file's dir> rev-parse --show-toplevel
  --absolute-git-dir`. Works for worktrees and submodules (the file's
  own repository). No repository, a path under `.git`, or "dubious
  ownership" (`safe.directory`) gives no repository; the last one is
  logged at `warn` once per directory.
- **Base text**: per repository one `git cat-file --batch --filters`
  with stdin `HEAD:<path>` and `:0:<path>` for each document (path
  relative to the root, `GIT_LITERAL_PATHSPECS=1`). `--filters` applies
  the same end-of-line and smudge conversion as a checkout, so a CRLF
  worktree file is not one big change. The result per document is
  `Base { head: Option<Rope>, index: Option<(Rope, ObjectId)> }`; the
  index side keeps the blob's object id from the batch header, so
  staging (change [066](066-stage-hunks.md)) can tell whether the
  index moved since.
- **Text checks**, the same rules as opening a file: a UTF-8 BOM is
  stripped, invalid UTF-8 or a NUL in the first 8 KiB gives no text for
  that side; a blob over `WHOLE_FILE_LIMIT`, or a document without
  whole-file features, gives no base and is not read; a Git LFS pointer
  (`version https://git-lfs` head, with `GIT_LFS_SKIP_SMUDGE=1` so
  nothing is fetched) gives none. A document whose path is itself a
  symlink gets no base (git tracks the link text, not the target).
- **Untracked, ignored, new files**: both sides missing, so no base and
  no error. Conflicted files (no stage 0) have a `HEAD` side only.
- **Editor state** (`glyph-editor`, pure): `Document::git_base()`
  returns `Option<&Base>`; `Editor::set_git_base(doc, version_seen,
  base)` stores it and bumps a base generation that S37 watches.
  `Document` also keeps its `Repo` (`Editor::set_git_repo`). Results
  for a closed document, or a refresh older than the last applied one
  (a generation per repository), are dropped. The base does not depend
  on the document's text, so an edit does not make it stale.
- **Refresh triggers**: open (after the read), a save result (index
  and `HEAD` can move with hooks, and a new file may now be tracked
  only after `git add`, so save just re-reads), focus gained (same
  moment as the disk check, after it), `:write <path>` (rediscover),
  and a change in the repository's git directory (watcher below).
- **Watcher** (`crates/glyph/src/watch.rs`): one inotify instance
  through `rustix::fs::inotify` (the `fs` feature of `rustix`, already
  in the tree), its fd read as `smol::Async` on the worker executor,
  so no own thread. Per repository with an open document it watches
  the git dir (`HEAD`, `index`, `MERGE_HEAD` and the other operation
  files) and the common dir (`packed-refs`, `refs/` with each
  subdirectory, a watch added on `IN_CREATE` of a directory), with
  `--git-common-dir` added to discovery for linked worktrees. Events
  on `*.lock`, `objects/` and `logs/` are ignored (git writes through
  `<name>.lock` and renames, so the rename's `IN_MOVED_TO` is the
  change). Events are debounced 200 ms per repository, then the
  refresh runs as on focus. `IN_Q_OVERFLOW` refreshes every watched
  repository. Watches are removed when the repository's last document
  closes. Failing to watch (`ENOSPC` past
  `fs.inotify.max_user_watches`, a filesystem without inotify) logs at
  `warn` once per repository; that repository falls back to the other
  triggers. The watcher is generic (paths in, debounced path sets out)
  so later changes reuse it (the explorer of 073).
  At most one refresh runs per repository; a newer request waits in
  place of an older one (`find::Latest`, as searches do).
- **Environment** for every call: `GIT_OPTIONAL_LOCKS=0` (a read never
  takes `index.lock`, so a refresh cannot make the user's own `git`
  fail), `GIT_TERMINAL_PROMPT=0`, `GIT_LFS_SKIP_SMUDGE=1`, `LC_ALL=C`
  (parsed messages stay English), `GIT_PAGER` unset; stdin null except
  for `cat-file`.
- **Missing git**: on the first `NotFound` spawn the message `git not
  found: no git changes are shown` once per run, logged at `warn`;
  later refreshes are skipped until restart. A non-zero exit other than
  "not a repository" logs at `warn` with stderr's first line and the
  document keeps its old base.
- **Docs**: `workspace.md` (new crate in the table and the dependency
  graph), `concurrency.md` (git jobs), `files.md` (refresh next to the
  disk check), new `docs/architecture/git.md` with the backend, the
  env vars and the rules above, linked from the architecture index.

Out of scope:

- Diffing, hunks, gutter signs, commands (S37–S39).
- Working-tree status of the whole repository, branches, log, writes
  (open items of phase 5).
- Watching worktree files for external edits of open documents: the
  disk check stays on focus gain (`files.md`).
- Other VCSs.

## Sources of truth

- `git-cat-file(1)` (`--batch`, `--filters`, missing-object output),
  `git-rev-parse(1)` (`--show-toplevel`, `--absolute-git-dir`),
  `git(1)` environment (`GIT_OPTIONAL_LOCKS`, `GIT_LITERAL_PATHSPECS`,
  `GIT_TERMINAL_PROMPT`), Git LFS pointer spec.
- VS Code's git extension and Zed: `GIT_OPTIONAL_LOCKS=0` on read
  calls, prior art for refresh on focus.
- `crates/glyph/src/format.rs` (process group, timeout, `Groups`),
  `crates/glyph/src/file.rs` (BOM, NUL head, lossy rules),
  `crates/glyph/src/disk.rs` (focus check), `crates/glyph/src/find.rs`
  (`Latest`), `crates/glyph/src/project.rs` (`.git` search).
- `inotify(7)` (events, `IN_Q_OVERFLOW`, `max_user_watches`), git's
  lockfile protocol (`Documentation/technical/api-lockfile`); VS Code
  and Zed watch the git dir for the same reason.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Git access | `git` CLI, decided in 055 | See 055 |
| Where parsing lives | New pure crate `glyph-git` | Status, log and graph parsing of the later steps go there too; pure code is property- and mutation-tested; the binary only runs processes, as with `glyph-lsp` |
| Which base | Read both `HEAD` and index now | Signs can then show unstaged and staged changes apart (decided in S38) without a second backend change; one extra blob per file in the same process |
| Blob reads | One `cat-file --batch --filters` per repository per refresh | One process for all open files of a repository instead of one per file; `--filters` gives worktree-form text so line endings and `ident`/`text` attributes match |
| Symlinked document | No base | Git stores the link text; diffing it against the target's text is nonsense |
| Untracked file | No base, no signs | Matches Helix, VS Code, Zed; an "all added" view comes with the changed files list |
| Refresh | Open, save, focus gained, and an inotify watcher on the git dir | Signs follow a commit, stage or checkout made in a terminal beside Glyph while it stays unfocused (tiling window managers, a second monitor), as in VS Code and Zed; focus alone leaves them stale until a click. Focus stays as the fallback when watching fails |
| Watcher implementation | `rustix` inotify on the existing `smol` reactor | Linux is the only target; no thread and no new crate. `notify` 8 is cross-platform (unused here), runs its own thread and adds `inotify`, `mio`, `notify-types`; its debouncer is a further crate, and the git-dir filtering is ours either way |
| Index lock | `GIT_OPTIONAL_LOCKS=0` | A background refresh must never make the user's `git commit` fail with `index.lock` |
| Missing `git` | One message per run, then no more calls | The user learns why nothing shows; no message on every focus |
| Experiment | `git_diff`, decided in 055; what decides keeping it is in 055 | Maintainer's choice; the backend is only worth its processes when the diff features are on |
| Version bump | Patch, `0.3.8`, untagged | Adding an experiment is a patch; off by default, so nothing changes for users who do not turn it on |

## Files created / modified

Created:

- `crates/glyph-git/Cargo.toml`, `src/lib.rs`, `src/repo.rs`
  (rev-parse args and parse), `src/blob.rs` (cat-file stdin and batch
  parse, text checks on bytes)
- `crates/glyph/src/git.rs` (runner, jobs, refresh wiring)
- `crates/glyph/src/watch.rs` (inotify watcher, debounce)
- `docs/architecture/git.md`
- `docs/plans/changes/056-git-backend.md` (this file)

Modified:

- `Cargo.toml` (workspace member, `rustix` `fs` feature, version
  `0.3.8`), `Cargo.lock`
- `crates/glyph-config/src/experimental.rs` (`git_diff`)
- `docs/architecture/config.md` (experiment table row)
- `crates/glyph/Cargo.toml`, `crates/glyph-editor/Cargo.toml` if it
  needs the `Repo` / `Base` types (else they are editor types and
  `glyph-git` stays a leaf used by the binary only; decided in phase A)
- `crates/glyph-editor/src/document.rs`, `editor.rs` (base, repo,
  generations)
- `crates/glyph/src/app.rs`, `disk.rs` (triggers), `workers.rs` if a
  result variant is needed
- `docs/architecture/workspace.md`, `concurrency.md`, `files.md`,
  `README.md` (architecture index), `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — `glyph-git`

1. `git_diff` in `EXPERIMENTS`; row in the `config.md` experiment
   table.
2. Crate, workspace member, edges in `workspace.md`.
3. `repo`: args for discovery; parse two NUL- or newline-separated
   absolute paths; classify errors (not a repository, dubious
   ownership, other) from exit code and stderr.
4. `blob`: stdin builder for a list of `(name, rev)`; streaming parser
   of `<oid> <type> <size>\n<bytes>\n` and `<name> missing\n`, split at
   any byte; type other than `blob` is "not a blob"; size cap checked
   from the header before the bytes are kept.
5. Text check on bytes: BOM strip, NUL head, UTF-8 validity, LFS
   pointer.

## Phase B — Editor state

1. `Base`, `Repo` on `Document`; `set_git_repo`, `set_git_base`, base
   generation, drops for closed documents and older refreshes.

## Phase C — Runner and triggers

1. `git.rs`: spawn with env and process group, timeout and kill,
   `NotFound` once, stderr's first line to the log.
2. Discovery job on open and `:write <path>`; refresh job per
   repository with `Latest`; triggers on open, save result, focus.
3. Results applied on the UI thread through the editor calls.
4. `watch.rs`: inotify on `smol::Async`, watch sets per repository,
   `refs/` subdirectories, lock and object filtering, debounce,
   overflow, fallback on watch errors; refresh on its output.

## Phase D — Docs

1. `git.md`, `workspace.md`, `concurrency.md`, `files.md`, index.
2. Changelog, version, roadmap row, plan status.

## Tests

- `glyph-git` unit tests: discovery output and errors; batch output
  with blobs, `missing`, a tree, an empty blob, a blob holding
  `\n` at its end; text checks (BOM, NUL, invalid UTF-8, LFS pointer).
- Property tests: batch parser fed the same output split at every
  byte gives the same results; any byte string round-trips as a blob.
- `glyph-editor` tests: base stored, generation bumped, result for a
  closed document and an older refresh dropped.
- Binary tests in a temporary repository made with `git init` in the
  dev container (`test_dir.rs`): committed file gives equal `HEAD` and
  index text; staged change gives different index; untracked and
  ignored give none; CRLF with `core.autocrlf=true` gives CRLF text; a
  file in a linked worktree and in a submodule find their own
  repository; a symlink gives none; outside a repository gives none;
  `git` replaced by a missing program gives the one message.
- Watcher, in a temporary repository: `git commit`, `git add`,
  `git checkout -b`, `git update-ref` on a new nested ref, and a
  `git gc` (refs packed) each give one refresh within the debounce;
  `git status` (no write with `GIT_OPTIONAL_LOCKS` unset either, only
  `index.lock` churn) gives none or one; a linked worktree's commit
  refreshes through the common dir; closing the last document removes
  the watches; an inotify instance with its limit forced to fail logs
  once and focus still refreshes.
- Experiment off (the default): opening, saving and refocusing in a
  repository start no `git` job, add no watch and set no repository or
  base; on, they do. `config.toml` with `[experimental] git_diff = true` parses
  without a warning.
- `make ci`.

## Definition of done

- Opening, saving, refocusing and git commands run outside Glyph keep
  every document's `HEAD` and index base current; the rules above hold
  in the tests.
- No `index.lock` taken by any call (env checked in a test).
- Version `0.3.8`, `CHANGELOG.md` `## [0.3.8] - <date> (untagged)`
  under **Added**: "**Experimental:** `[experimental] git_diff = true`
  reads the git repository of opened files in the background, also
  after git commands run outside Glyph, for upcoming diff signs; a
  message says when `git` is missing."
- Experiment row in `config.md`: `git_diff`, change 056 (and the later
  diff steps), git diff signs, hunks and inline changes.
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- `--filters` runs smudge filters of `.gitattributes`; a slow custom
  filter hits the 5 s timeout and that refresh is lost (logged). LFS
  is skipped by the env var.
- Many repositories open at once (submodules) start one process each
  per focus gain; measure with 20 and cap concurrent jobs if needed.
- Large repositories: `cat-file` is per object and does not scan the
  tree, so cost is per open file; measure on a big repository (the
  Linux kernel) and record.
- A repository with thousands of ref directories uses one watch each;
  measure on a big repository and record. Past the user's watch limit
  the fallback applies.
- A file renamed in the index: `HEAD:<path>` is missing for the new
  name, so it reads as added; acceptable until status lands.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.8` | `0.4.10` | Changes up to 0.4.9 landed after this plan was written; maintainer chose the next patch |
| `rustix` `fs` feature added in `Cargo.toml` | No manifest change; `fs::inotify` used | `fs` was already on since change 074 |
| One `git cat-file --batch --filters` per repository per refresh, streaming parser | One `git cat-file --batch-check` per repository per refresh (oid, type, size of every `HEAD` and `:0:` side), then one `git cat-file --filters --path=<path> <oid>` per side whose blob is new to the document, one read when both sides share it | With `--filters` in batch mode (git 2.47) the header gives the size before filtering while the bytes are filtered, and the object name ends at the first space: the stream cannot be split. Maintainer: investigate and take the best; this keeps checkout-exact text and a refresh without changes costs one process per repository |
| `Base { head: Option<Rope>, index: Option<(Rope, ObjectId)> }` | `Base { head: Option<Side>, index: Option<Side> }`, `Side { oid, text: Option<Rope> }`; `head_text()` and `index_text()` give the planned shapes | Reusing unchanged blobs needs the `HEAD` oid too, and a binary or too-large blob keeps its oid so it is not read again |
| `Editor::set_git_base(doc, version_seen, base)` | `set_git_base(doc, refresh, base)` | The base does not depend on the text version; the refresh number orders results, as the scope says |
| Rediscovery on `:write <path>` | On every path change (`Editor::set_path`), which also covers explorer moves and renames | File operations (change 074) landed after this plan and move documents through `set_path` |
| `GIT_PAGER` unset | Also `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_NAMESPACE` unset | A Glyph started from a git hook or a shell with them set would otherwise read another repository |
| Discovery in the file's directory | In the nearest existing directory above the file | A new file in a directory not made yet still finds its repository |
| `glyph-editor` depends on `glyph-git` "if it needs the types" | It does, for `Repo` and `ObjectId`; `Base` and `Side` are editor types (they hold ropes) | Decided in phase A: one definition of the types, `glyph-git` has no dependencies |
| Property test: batch output split at every byte; any byte string round-trips as a blob | Rendered batch-check answers parse back; UTF-8 without NUL is its own text; any bytes give text only when valid | No streaming parser any more (row above) |
| Watcher test with the inotify limit forced to fail | A watch on a missing directory fails, logs once and watches nothing for that key, other keys unaffected | `max_user_watches` cannot be lowered without root in the dev container |
| Dubious ownership tested in a repository | Classified from stderr in `glyph-git` tests only | A repository owned by another user cannot be made without root |
| Measure 20 repositories, the Linux kernel and many ref directories | Not measured | Moved to the deferral table |
| — | The five dashboard scene snapshots move the `Glyph <version>` line 4 px | `0.4.10` is one character longer and the line is centered; `versionless` replaces the text but not its x. Follow-up below |

## Status

Planned 2026-11-07. Implemented 2026-11-13: `glyph-git`, editor git
state, runner, refresh and git-dir watcher behind `git_diff`; `make ci`
passes (1926 tests). Version 0.4.10, untagged.

| Deferred | Why | Where it would go |
|---|---|---|
| Repository status, branches, log | Not part of base text | Phase 5 open items |
| Measuring 20 repositories per focus gain, a Linux kernel checkout and a repository with thousands of ref directories | Needs those checkouts; no number decides anything before S37 | Before S37's plan, recorded in `git.md` |
| Dashboard snapshots that ignore the version's length | Outside this change; every version of another length moves them again | A test change of its own |
