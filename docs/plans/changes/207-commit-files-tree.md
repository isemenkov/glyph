# Change 207 Implementation Plan — Commit files as a tree

The maintainer asked for the git log's commit files picker
(`git_log_files`, `d` in `[git-log]`) to show its files as a tree the
way the git status picker does, and for the other places where files
show as a flat list to be checked: each one becomes a tree only if a
tree is the best view for it.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [git.md](../../architecture/git.md#commit-files) (Commit
files, change [200](200-git-log-commit-files.md)),
[git.md](../../architecture/git.md#status-picker) (Status picker, its
tree since change [161](161-git-status-tree.md)) and the shared picker
tree ([editing-model.md](../../architecture/editing-model.md#pickers)).

## Which file lists become trees

| Place | Rows | Tree? | Why |
|---|---|---|---|
| Commit files picker | The files one commit changed, a bounded set read whole | **Yes** | The same job as the status picker (review a change set): folders show where a commit touched, folding hides parts already read, and a big commit becomes navigable |
| Git status picker | Changed files | Already one | Change 161 |
| Explorer | The work tree | Already one | |
| Files picker (`space f`) | Every file under the root, ranked by the query | No | A fuzzy finder: the best match first is its point, and a tree would scatter the ranking across folders; the explorer is the tree of the same files |
| Buffers picker | Open documents, most recent first | No | Few rows, and recency is the order that matters |
| Grep picker | Matching lines, streamed live | No | Rows are lines, not files; a folder level would push every line deeper while results stream in and reorder |
| Locations picker (references, definitions, …) | Places, often one file | No | Rows are places with their line text; usually few files, and a transient pick |
| Problems and Locations panels | Already grouped by file (two levels: file, then items) | No | The file grouping gives what a tree would; folder levels would cost width in a dock for few files |
| Jumps, marks, projects, workspace symbols | Places or folders in their own order (time, letter, rank) | No | Not file sets; their order is the point |

## Scope recap

In scope:

- **Tree rows**: the commit files picker shows the commit's files under
  their folders, folders before files, each by name; a folder whose only
  child is one folder is one row (`crates/glyph-editor/src`), as the
  status tree. No header row: the picker's title already names the
  commit. A row is guides, fold marker, icon (`cod-folder`, the file's
  type icon) and name, then a rename's or copy's old path dim, then
  `+a −d` dim, then the letter right-aligned in the status picker's
  colors. A renamed or copied file sits under its new path; a deleted
  one under its old path.
- **Folder counts**: a folder row shows `+a −d` summed over the files
  under it, binary files (`-`) left out; a folder of binary files only
  shows `-`. A folded folder keeps showing its sums.
- **Keys**: `ret` on a folder toggles its fold, on a file opens it (as
  today); `A-h` / `A-l` / `A-H` / `A-L` fold as in the status picker
  and outline. No marks, as today.
- **Query**: empty, the tree with folds. Otherwise every file matched
  (as today: its path, `old -> new` for a rename or copy, `nucleo`,
  smart case, `%path:` words), with its folders as dim context rows, in
  tree order, folds ignored; the selection goes to the best match and
  moving skips context rows; matched chars inside the name in
  `picker-match`. The count is matched files / files.
- **Folds kept**: per repository root by folder path while Glyph runs
  (kept through a project switch, not in the session), written when
  the picker closes, so folding a large folder stays folded for the
  next commit of that repository; everything starts unfolded.
- **Opening and resume**: opens on the first file row. `space .`
  resumes over the same rows with query, folds and selection by target.
- **Preview**: a file row as today (`Preview::Commit`); a folder row
  has none.
- **Docs**: `git.md` (Commit files: rows, counts, keys, query, folds),
  `CHANGELOG.md`.

Out of scope:

- Every other list in the table above.
- Marks and opening several files at once in the commit files picker
  (a folder standing for its files): not asked; a change of its own if
  wanted.
- Hints on folder rows: the status picker's folder rows show the
  kind's hints, and these do the same.

## Sources of truth

- `crates/glyph-editor/src/git_tree.rs` (`ChangeTree`, `Folder`,
  `flatten`, `refresh`, `items`, `Folds`).
- `crates/glyph-editor/src/git_commit_files.rs` (`commit_file_items`,
  `CommitFile`, `CommitFilesState`, `commit_files_here`).
- `crates/glyph-editor/src/picker/mod.rs` (`PickerKind::CommitFiles`,
  columns, `Target`, `with_changes`), `picker/tree.rs` (`TreeView`),
  `picker/action.rs`, `pickers.rs` (close and resume),
  `git_status.rs` (how the status picker keeps folds and opens).
- `crates/glyph-git/src/commit_files.rs` (`ChangedFile`: counts,
  `old`, `before_path`).
- `crates/glyph-ui/src/picker.rs` (drawing tree rows by columns).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer) | Replaces the flat list for everyone |
| Which lists | Only the commit files picker | See the table: the others are ranked, ordered or already grouped, where a tree is worse |
| Header row | None (maintainer) | One set of files; the title names the commit |
| Tree code | `ChangeTree` gains header-less rows: a node's group becomes optional (`None` for a commit's files), file nodes of a commit keep their `CommitFile`; one tree type for both pickers | Building, folding, query and drawing stay one implementation, so the two pickers cannot drift apart; a second tree type would copy `flatten`, `refresh` and `items` |
| Targets | File rows keep `Target::CommitFile`; folder rows `Target::CommitDir { path }` (absolute) | Opening, preview and resume of files stay unchanged; a folder needs a target of its own to keep the selection and folds across a resume |
| Counts | `+a −d` dim between the old path and the letter, on files and summed on folders | The letters stay aligned with the status picker's; sums show where a commit's weight is, also folded |
| Binary files in sums | Left out; only binary files gives `-` | A binary file has no line counts to add |
| Order | Tree order replaces `diff-tree` order | The tree is the point; `diff-tree` order is by path already, so files of one folder were together before too |
| Query haystack | The path, `old -> new` for a rename or copy, as today | Typing an old name still finds the rename; the name is the end of the haystack, so highlights inside the name work as in the status tree |
| Folds kept | Per repository root by folder path while Glyph runs (maintainer: best option) | Same rule as the status picker; one large folder folded once stays folded for the next commit reviewed |
| Columns | `COMMIT_FILES` becomes the status columns plus a counts column (`up_to(16)`, right-aligned) before the letter | Same layout, one cell more; status rows unchanged |
| Version bump | Next patch, untagged | New behaviour of an existing picker, nothing users rely on removed (no key or config changes) |

## Files created / modified

- `crates/glyph-editor/src/git_tree.rs`: optional group per node,
  commit files built header-less with their `CommitFile`, counts and
  folder sums, the counts cell, `Target::CommitDir` in `node_of` /
  `node_near` / `target`; unit tests.
- `crates/glyph-editor/src/git_commit_files.rs`: the picker opens with
  a tree (`Picker::with_changes`) instead of items; `CommitFilesState`
  keeps folds by root (through `leave`); `commit_file_items` removed.
- `crates/glyph-editor/src/picker/mod.rs`: `Target::CommitDir`,
  `COMMIT_FILES` columns; `picker/tree.rs`, `picker/action.rs`,
  `pickers.rs`: close writes the commit picker's folds, resume and
  `ret` on folders as for the status picker.
- `crates/glyph-editor/src/git_status.rs`: follows the optional group
  where it reads the tree.
- `crates/glyph-editor/tests/git_commit_files.rs`,
  `crates/glyph-ui/src/picker.rs` tests.
- `docs/architecture/git.md`, `docs/roadmap.md` row 207,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Header-less tree

Optional group in `ChangeTree`, commit files built into it with counts
and sums, `Target::CommitDir`, unit tests; the status tree's output
unchanged (its tests pass as they are).

## Phase B — Picker

`git_log_files` opens a tree picker; columns; `ret` on folders, fold
keys, query and count; folds kept by root; resume; preview on file rows
only.

## Phase C — Docs and version

`git.md`, changelog, version, roadmap row.

## Tests

- Tree (unit): folders before files by name; a single-folder chain is
  one row; a rename under its new path with the old path dim; a
  deleted file under its old path; folder sums with a binary file left
  out and a folder of binary files only giving `-`; no header row; the
  status tree's existing tests unchanged.
- Query: a path matches with its folders as context rows; a rename
  matches by its old path; highlights inside the name only.
- Editor (`crates/glyph-editor/tests/git_commit_files.rs`):
  - the picker opens on the first file row with the tree rows;
  - `ret` on a folder folds it and opens nothing; on a file asks
    `GitCommitFile` as before;
  - folds kept for the next commit of the same root, not for another
    root; through a project switch;
  - `space .` keeps query, folds and selection;
  - a folder row has no preview, a file row `Preview::Commit`;
  - the count is matched files / files.
- UI: a commit files row draws counts dim before the right-aligned
  letter; a folder row shows its sums.

## Definition of done

- Phases A–C landed; `make ci` passes.
- Version raised one patch in `Cargo.toml` (and `Cargo.lock`), a
  `## [x.y.z] - YYYY-MM-DD (untagged)` entry under Changed.
- `git.md` describes the tree, counts, keys, query and folds.
- Roadmap row 207 filled with status and version.

## Open risks to watch during implementation

- A commit of 20 000 files (the case change 200 measured): building and
  drawing the tree must stay quick; measure the build with that commit
  and note it in `git.md`.
- `Option<ChangeGroup>` touching the status picker's group code
  (headers, `A-j` / `A-k`, pinned header, hints): a header-less tree has
  none of those, and they must stay as they are for status.
- Width: the counts column takes room the path had; check narrow
  pickers cut the old path first.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Opens on the first file row | On the first file row no fold hides, else the first file row (`ChangeTree::first_unfolded_file`) | With folds kept from the last commit the first file can sit in a folded folder; selecting a hidden row would show nothing selected |
| Commit file nodes keep their `CommitFile` | `Kind::Commit(Box<CommitFile>)`; the build is generic over a `Leaf` trait (`ChangeFile`, `CommitFile`), `Folder<T>` | One `flatten` for both trees, as the decision wanted, without a second file type in `Kind::File` |
| `git_status.rs` follows the optional group | Also `ChangeTree::files_of` returns paths only, and `close_status` checks the kind | No caller read the group; the commit picker now has a tree too, so closing it must not write status folds |
| Resume as for the status picker | `Resume` keeps the commit picker's `ChangeTree` and opens it again (`open_commit_tree`) | The commit's files are not read again on resume, as before; the kept tree carries the folds and rows |
| Keys | The hint row shows `A-h/A-l fold  A-H/A-L all` for the commit files picker | As the status picker and outline show their fold keys |
| Measure the 20 000-file build | Measured with a temporary release test (20 000 files over 2 000 folders): build about 50 ms, rows and items about 35 ms more, a query about 17 ms; noted in `git.md`, the test not kept | A timing test in the suite would be flaky; `git.md` keeps the numbers |
| Width: narrow pickers cut the old path first | The old path is the fill column (cut left), the name `shrink`, the counts `up_to(16)`, the status picker's layout; the UI test covers a 30-column row, no narrower one | The fill column gives up room first by the shared layout; a narrower test was not added |

## Status

Done in 0.11.56 (untagged); `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
