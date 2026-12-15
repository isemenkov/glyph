# Change 281 Implementation Plan — History of one file

`space g L` opens the git log limited to the focused file, following
renames; each commit's details show that file's diff in that commit.

Deferred in changes [058](058-commit-graph-layout.md) and
[059](059-git-log-view.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md) and the git log view of
[editing-model.md](../../architecture/editing-model.md#git-log).

## Scope recap

- `git_log_file` (`space g L`): the log view with `git log --follow
  -- <path>` commits, the graph drawn for them alone; the header names
  the path.
- In it, the details popup of a commit shows the file's diff in that
  commit (`git show <commit> -- <path at that commit>`), and `ret`
  opens the file as it was at that commit read-only, through the
  commit files mechanism of change 200.
- The log keys keep working (`p`, `P`, copy hash); `r` refreshes.

Out of scope: history of a line range, history of a folder.

## Sources of truth

- `git log --follow --name-status`, `git show`.
- `crates/glyph-git/src/log.rs`, `graph.rs`;
  `crates/glyph-editor/src/git/` log view.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `space g L` | Free; Shift is the narrower form of `space g l` |
| Renames | Followed | A file's history should not stop at a move |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-git/src/log.rs` (path filter, names per commit);
  `crates/glyph-editor/src/git/` log view (path mode), details;
  `src/commands.rs`; `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/git.md`, `editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Log of a path

Args and parsing of the path's name per commit.

## Phase B — View

Path mode of the log view, details with the file diff, `ret`.

## Tests

- Temp repository: a file edited in three commits and renamed once
  shows four commits; details show the diff of that file only; `ret`
  opens the old text read-only.
- A file outside the repository: status bar message.
- `cargo nextest run -p glyph-git -p glyph-editor -p glyph` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `space g L` works as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `--follow` with merges can list commits out of graph order; the graph
  is drawn from parent links git gives with `--parents`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
