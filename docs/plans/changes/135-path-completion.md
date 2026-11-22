# Change 135 Implementation Plan — Path completion

In insert mode, after a path like `./`, `../`, `~/` or `/dir/`, the
completion menu lists that directory's entries. Picking a directory
inserts `name/` and lists the next level. Useful in imports, Markdown
links, shell scripts and config files. It is on by default and turned
off with `path-completion = false`. Paths in `:` command arguments are
a separate later change. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on the menu
sources of change [133](133-buffer-words.md),
[editing-model.md](../../architecture/editing-model.md#popups) and
[concurrency.md](../../architecture/concurrency.md) (worker jobs).

## Scope recap

In scope:

- **Path before the cursor** (`glyph-editor`, `path_complete.rs`): the
  token runs back from the cursor to whitespace or one of
  `` "'`()[]{}<>,;=| ``. It is a path when it starts with `/`, `./`,
  `../` or `~/` and contains no `//`.
  - Its directory part (up to the last `/`) is resolved: `~` is the
    home directory, an absolute path stays as it is, and a relative
    path is taken from the document's directory (the project root for
    a scratch).
  - The rest is the query.
  - A lone `/` after whitespace is not a path until a char follows it
    (`a / b` lists nothing).
- **Trigger**:
  - typing `/` with a path token before the cursor;
  - with `auto-completion`, typing a char into the query of a path
    token, at once (no delay or minimum length, since a directory is
    small);
  - `C-x` on a path token.
  The menu's start is the query's start, so `.`, `-` and other
  file-name chars filter as typed (the filter rule is not the word
  rule here).
- **Listing**: `Request::ListPathDir { seq, dir }` reads the directory
  on a worker and is answered at `Editor::path_dir_result`. A newer
  request or the cursor leaving the token drops the answer.
  - At most 10 000 entries, ranked on the UI thread as the query
    grows (10 000 names score well under 1 ms with `nucleo-matcher`).
  - Hidden entries only when the query starts with `.`.
  - Symlinks followed for the folder mark.
  - Read errors give an empty answer and no message (a mistyped path
    is not an error).
  - The last listing is kept while the menu stays in that directory,
    so a backspace inside the name refilters without reading again.
- **Items**: source `Path` (from change 133). The kind is folder (19)
  or file (17), with codicons when `icons` is on. A folder's label ends
  in `/`. Folders come first, then files, each in name order, then
  fuzzy score.
  - Accepting a folder inserts `name/` and lists it.
  - Accepting a file inserts its name.
  - A space or quote in a name is inserted as it is (no escaping): the
    text around decides what it needs.
- **With other sources**: path items are their own group ahead of
  server items and words when the token is a path, since the user is
  typing a path. Server items still come (for example rust-analyzer in
  a `mod` path), after the path group. Words are left out on a path
  token.
- **Config**: `path-completion` (bool, default `true`), applied on
  reload.
- **Docs**: `editing-model.md` (popups), `config.md`, `concurrency.md`,
  `docs/keymap.md` (`C-x` description), `CHANGELOG.md`.

Out of scope:

- File-name arguments on the `:` line (`:open`, `:write`): a separate
  later change, as the maintainer chose.
- Windows drive paths and `\` separators (Glyph targets Linux).
- Paths without a leading `./`, `../`, `~/` or `/` (`src/ma`): too
  close to ordinary text. A later rule could accept them when the
  first part names an existing directory.
- Environment variables (`$HOME/`) in paths.

## Sources of truth

- `crates/glyph-editor/src/popup.rs`, `completion.rs`, `request.rs`,
  `route.rs`. Change 133's `Source` and grouped ranking.
- `crates/glyph/src/list_dir.rs` (the explorer's directory read: entry
  kinds, symlinks), `app.rs`.
- Prior art: nvim-cmp `cmp-path` (trigger on `/`, folders with a
  trailing `/`, relative to the buffer's directory), VS Code path
  IntelliSense.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| `:` line paths | Not in this change | Maintainer's answer: a separate later plan |
| Default | On (`path-completion = true`) | The strict trigger (a leading `./`, `../`, `~/` or `/`) rarely fires by accident |
| Relative to | The document's directory, the project root for a scratch | How imports and links resolve; same as `cmp-path` |
| Lone `/` | Waits for the next char | `a / b` and `x /= y` must not list the root directory |
| `//` | Not a path | Comments in C-family languages, URLs after `:` |
| Hidden files | Only when the query starts with `.` | Keeps `.git` and the like out unless asked for |
| Group order | Path first on a path token | The token says what the user is typing |
| Listing on a worker | Yes | Network mounts and large directories can block |
| Escaping | None | Shell, Markdown and source code need different escapes; the user's surrounding quotes handle it |
| Depends on 133 | Yes, lands after it | Uses its menu sources and grouped ranking |
| Version bump | Next patch, untagged | New feature, backwards compatible |

## Files created / modified

Created:

- `crates/glyph-editor/src/path_complete.rs` (token rule, resolution,
  items)
- `docs/plans/changes/135-path-completion.md` (this file)

Modified:

- `crates/glyph-editor/src/popup.rs`, `completion.rs`, `request.rs`,
  `route.rs`, `lib.rs`
- `crates/glyph-config` (key, reload)
- `crates/glyph/src/app.rs`, `list_dir.rs` (shared entry read, if
  reusable without the explorer's chunking)
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `config.md`,
  `concurrency.md`, `docs/keymap.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Token and resolution

1. `path_complete::token(text, pos) -> Option<PathToken { dir, query,
   start }>`. Unit and property tests: the delimiters, a lone `/`,
   `//`, `~`, `..`, a scratch document, and a query with `.` and `-`.

## Phase B — Listing and menu

1. `Request::ListPathDir`, the worker job, and `path_dir_result` with
   stale drops.
2. Path items, the group order, a folder accept that lists again, the
   kept listing, hidden entries, the trigger rules, and the key.

## Phase C — Docs

1. The docs and the changelog.

## Tests

- `glyph-editor`:
  - the token rules above;
  - items ranked with folders first;
  - a folder accept lists the next level;
  - hidden entries only on a `.` query;
  - a stale listing dropped;
  - leaving the token closes the menu;
  - with a server, path items come before its items;
  - `path-completion = false` lists nothing.
- `glyph` (integration): a temporary directory tree, typing `./`
  lists it, then a folder is accepted and its entries listed; an
  unreadable directory gives no menu and no message.
- `glyph-config`: the key parses and reload applies it.

## Definition of done

- In a Markdown file, typing `](./` lists the document's directory, and
  picking folders walks down to a file.
- `make ci` passes.
- `Cargo.toml` version one patch up, a `CHANGELOG.md` entry under
  Added, roadmap row `done`, and the editing-model, config, concurrency
  and keymap docs updated.

## Open risks to watch during implementation

- Languages where `/` starts something common, such as regex literals
  in JavaScript (`/^a/`): the leading-`/` rule fires there. If it is
  noisy, require a directory part that exists before showing the menu.
- Directories over 10 000 entries (`node_modules/.pnpm`, mail dirs):
  the cap cuts entries in name order, so read again with the query as
  a prefix filter on the worker when the cap was hit.
- The document's directory for an unsaved buffer opened from a remote
  (change 076, if it lands): the path must be skipped there.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `glyph-editor` default on | `CompletionSettings::default()` has `paths: false`; the binary sets it from `path-completion`, whose default is `true` | As change 133's words: an editor without a config (tests, embedding) reads no directory, and every test checking exact request lists passes unchanged |
| `list_dir.rs` shared entry read, if reusable | Own `list_dir::path_entries` with a plain `read_dir` | The explorer's read applies ignore files and hides dot files; a path names `target/` or `.config/` as readily as any other entry, and dot entries are filtered on the UI thread by the query |
| Folders first, then files, each in name order, then fuzzy score | Folders before files, then fuzzy score, then name order | Name order before score would leave the score no effect, since names are unique; with an empty query the result is the planned one |
| The listing kept while the menu stays in that directory | Kept while the cursor stays on a path in that directory, menu open or not | A query the filter emptied gets its menu back on `backspace` without reading again; `esc`, leaving insert mode or leaving the path still drop it |
| `glyph` integration test | Unit tests in `crates/glyph/src/list_dir.rs` drive the editor and `path_entries` together over a temporary tree (Markdown link, folders walked down, an unreadable and a missing directory), and `app.rs` tests `path-completion` reaching the editor | As change 133: the binary has no harness running the app without a display |
| Own profile row | The job is timed under the existing `directory list` row | It is the same kind of work as the explorer's listing |

## Status

Done in 0.11.12 (untagged). The first open risk (regex literals in
JavaScript) and the second (a directory over 10 000 entries read again
with the query as a prefix) are not acted on: no listing past the cap
or noisy trigger has been seen yet. The third waits for change 076.

| Deferred | Why | Where it would go |
|---|---|---|
| `:` line path arguments | Maintainer chose a separate change | Its own plan |
| Bare relative paths (`src/ma`) | Too close to ordinary text | A later rule checking the first part exists |
| `$VAR/` paths | Not asked | A change when asked |
