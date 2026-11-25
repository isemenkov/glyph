# Change 200 Implementation Plan — Read-only files of a commit from the git log

Look at the files of a commit from the git log: `git_log_files` opens a
picker of the files the commit changed; Enter opens the file as it was
in that commit in a read-only document, with the change signs against
the commit's first parent, so `git_diff_toggle` shows the old lines.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#calls) (Calls, Text
rules, Inline changes),
[editing-model.md](../../architecture/editing-model.md#git-log),
changes [059](059-git-log-view.md), [060](060-diff-hunks.md),
[065](065-inline-changes.md), [067](067-git-status-picker.md).

## Scope recap

In scope:

- **`git_log_files`** (`[git-log]` key `d`): the commit under the
  primary cursor of the focused log view; `not in the git log`
  outside it. `Request::GitCommitFiles { seq, root, id }` runs `git
  diff-tree -r -z -M --raw --numstat --root --no-commit-id
  --first-parent <id>` (a merge against its first parent, a root
  commit against the empty tree); only the newest answer is taken.
  None: `no changed files`.
- **Picker** `PickerKind::CommitFiles { root, id }`, title `<hash7>
  <subject>`: a row per file, `A` / `M` / `D` / `R` / `T` (status
  picker's colors), `+a −d` (`-` for binary), the path (`old -> new`
  for a rename), matched on the path; every file, no cap. Preview:
  the file at the commit (deleted: at the parent), from the same read
  as opening. `ret` opens, `space .` resumes.
- **Commit file document**: generated, `ReadOnly::Generated`, named
  `<path> @ <hash7>` (tab bar, status line); text from `git cat-file
  --filters --path=<path> <id>:<path>` with 056's text rules (BOM,
  binary, invalid UTF-8, `WHOLE_FILE_LIMIT`, LFS pointer): not text
  says `<path> is not text at <hash7>` and opens nothing. A deleted
  file opens the parent's version, named `@ <parent7>`. Language and
  syntax from the path, no language server, no sessions or recovery
  (as the log). Opening one already open focuses it.
- **Changes against the parent**: the document's `Base` gets the
  parent's blob as `head` (none for an added file, so every line is
  added); 060's diff runs on it, so the gutter signs, the scrollbar,
  hunk motions and `git_diff_toggle` (065's old rows) work; staging and
  reverting refuse with 066's read-only message. A watcher refresh
  never replaces this base.
- **Docs**: `git.md` (new `### Commit files`), `editing-model.md`
  (git log keys, the document), `keymap.md`, `CHANGELOG.md`.

Out of scope:

- The whole tree of a commit (`ls-tree`), files of a commit outside the
  log (a revision prompt), diff of two arbitrary commits, a side by
  side diff view, blame.

## Sources of truth

- `git-diff-tree(1)` (`--raw --numstat -z`, `--root`,
  `--first-parent`), `git-cat-file(1)` (`--filters --path`).
- 056's text rules and blob read; 060's `Changes`; 065's old rows;
  067's status picker rows and colors; 059's generated document.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer; the log is core |
| What opens | Picker of changed files | Maintainer's answer; the files a commit touched are what one reads it for |
| Document kind | Generated, read-only, per path and commit | No file exists to write; one per pair, so two commits of a file sit side by side in splits |
| Signs against the first parent | Yes, through `Base.head` | The diff code, gutter and inline changes work unchanged; the change of the commit is what the reader wants to see |
| Merges | Against the first parent | What 059's details and `git show --first-parent` show |
| Deleted file | Opens the parent's version | Something to read instead of an empty document |
| Key | `d` in `[git-log]` | Free there (it edits text elsewhere); "diff" |
| Version bump | Next patch, untagged | New backwards compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/200-git-log-commit-files.md` (this file)
- `crates/glyph-git/src/commit_files.rs` (args, `--raw --numstat -z`
  reader)
- `crates/glyph-editor/src/git_commit_files.rs` (command, picker
  rows, the document)
- `crates/glyph/src/git_commit_files.rs` (jobs)

Modified:

- `crates/glyph-git/src/lib.rs`, `blob.rs` (blob read by revision)
- `crates/glyph-editor/src/lib.rs`, `request.rs`, `document.rs`
  (commit file origin, base kept), `picker/` and `pickers.rs` (kind,
  preview), `git_diff.rs` (refusals, no refresh), `keymap.rs`
- `crates/glyph/src/app.rs`, `git.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/git.md`, `editing-model.md`, `docs/keymap.md`,
  `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Pure parts

1. `diff-tree` args and reader (renames, type changes, binary
   numstat, paths split anywhere), blob by revision args.

## Phase B — Picker and document

1. Command, request, picker kind and rows, preview, the document with
   its parent base.

## Phase C — Docs

1. Docs, keymap, changelog, version, roadmap, plan status.

## Tests

- `glyph-git`: reader with added, deleted, renamed, type-changed and
  binary files, a root commit, chunks cut anywhere.
- Editor tests: rows and cells, opening, focusing an open one, the
  read-only refusals, staging refused, base not replaced by a refresh.
- Job tests in a temporary repository: files of a normal, a root and a
  merge commit; a deleted file opens the parent's text; a binary file
  says not text; CRLF filters applied.
- Scene snapshot: a commit file document with signs.
- `make ci`.

## Definition of done

- The picker and documents work as above.
- Version one patch above `Cargo.toml` at landing, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` under **Added**: "`git_log_files`
  (`d` in the git log) lists the files a commit changed and opens each
  read-only as it was in that commit, its changes marked against the
  parent."
- Docs updated, roadmap row and plan status filled, `make ci` passes.

## Open risks to watch during implementation

- 060's diff and the refresh assume a document with a path in a
  repository; the commit file document needs its own base origin so
  the refresh skips it.
- Very large commits (thousands of files): the picker reads them all;
  measure the `diff-tree` read.
- Syntax by path for a generated document: check the language lookup
  takes a path without a file.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `diff-tree … --root --first-parent <id>` | `diff-tree … --end-of-options <parent> <id>`, `--root … <id>` for a root commit; `Request::GitCommitFiles` carries `parent` | `--first-parent` without `-m` lists nothing for a merge (git 2.56); naming the first parent is the same diff on every git version |
| `cat-file --filters --path=<path> <id>:<path>` | One batch-check of the blob ids `--raw` gave, then `cat-file --filters --path=<path> <blob>` each | The batch-check gives the size for `WHOLE_FILE_LIMIT` before reading, as the refresh does; a read past the limit would fail instead of saying not text, and a submodule is told by its mode |
| `PickerKind::CommitFiles { root, id }` | `{ root, id, title }` | The title `<hash7> <subject>` comes from the log row; kept in the kind so `space .` shows it again |
| Jobs in their own job set | `crates/glyph/src/git_commit_files.rs` holds the reads; `GitLogJobs` runs them as git log jobs (`LogDone::CommitFiles`, `LogDone::CommitFile`) | They belong to the log; no new outcome, profile row or routing |
| `glyph-git` `blob.rs`: blob read by revision | `oid_line` (a batch-check line for an object id) | The blobs come from `--raw`, so no revision lookup is needed |
| — | A base with neither side diffs as all added (`diffable` in `git_diff.rs`) | An added file's base has no parent side; the refresh never makes such a base |
| — | `git_stage_hunk` / `git_unstage_hunk` check writability first | The plan's read-only refusal; they said `not a git file` for a document without a path |
| — | Preview cache keyed by `Kept` (file, staged or work tree diff, commit) instead of `Option<bool>` | The commit preview of a path is kept apart from its file and diffs, and gets colors |
| — | `glyph_editor` re-exports `ChangedFile`, `FileChange`, `FileSide` | The UI scene test builds rows without a `glyph-git` dependency |
| Docs: `docs/keymap.md` table | Also the `[git-log]` example in "Changing keys" moved from `d` to `i` | `d` is bound by default now |

## Status

Planned 2026-11-25. Done 2026-11-25, 0.11.46 (untagged). Large
commits: 20 000 added files take about 335 ms and 2.5 MB of
`diff-tree` output (git 2.56), so every file is read
([git.md](../../architecture/git.md#commit-files)).

| Deferred | Why | Where it would go |
|---|---|---|
| Whole tree of a commit | Maintainer picked changed files | Later change if asked |
| Files at a typed revision | Not asked for | Later change if asked |
| Side by side diff view | Not asked for | Later change if asked |
