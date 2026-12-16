# Change 277 Implementation Plan — Git blame

`space g a` shows who last changed the cursor's line: a popup with the
commit's short hash, author, date and summary, and `ret` there opens
the commit in the git log. `space t a` turns on a dim note after the
cursor's line with the same author, date and summary, following the
cursor.

Deferred in changes [009](009-phase-5-vcs-basics.md) and
[055](055-phase-5-git.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[git.md](../../architecture/git.md), the inline text after lines of
change [136](136-inline-diagnostics.md) and the popups of
[editing-model.md](../../architecture/editing-model.md#popups).

## Scope recap

- `glyph-git` builds `git blame --porcelain --contents - -- <path>`
  args and parses the output into line ranges with commit data; the
  binary runs it on a worker with the document's current text on
  stdin, so unsaved edits show as "Not committed yet".
- `git_blame_line` (`space g a`): popup for the cursor's line; `ret`
  opens the git log on that commit; `y` copies the hash.
- `toggle_inline_blame` (`space t a`): the cursor line's note after its
  end, updated after the cursor rests (the hover delay); off by
  default, the toggle kept in the session like the other `space t`
  toggles. Blame is read once per document revision and kept.
- Files outside a repository or untracked: the status bar says so.

Out of scope: a blame gutter for every line, blame of older revisions
(blame of the parent), remote projects (git runs locally only).

## Sources of truth

- `git blame --porcelain` format.
- `crates/glyph-git/src/show.rs`, `log.rs` for the parsing style;
  `crates/glyph-editor/src/git/`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `space g a` (annotate), `space t a` | Free; `space g` is git, `space t` toggles what views show (design rule 1) |
| Form | Popup on demand plus an optional note on the cursor line | The daily question is "who changed this line"; a full gutter is noisy |
| Unsaved edits | `--contents -` | Lines match what is on screen |
| Default of the note | Off | Text after every cursor line is distracting until asked for |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-git/src/blame.rs` (new), `src/lib.rs`;
  `crates/glyph-editor/src/git/blame.rs` (new), `src/request/git.rs`,
  `src/commands.rs`; `crates/glyph/src/` git job; `crates/glyph-ui/src/`
  popup and line note; `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/git.md`, `editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Parse

Args and porcelain parser with fixed outputs as tests.

## Phase B — Popup

Job, cache per revision, `space g a`, `ret`, `y`.

## Phase C — Line note

`space t a`, drawing after the line end, session toggle.

## Tests

- Parser: several commits, boundary commits, "Not committed yet",
  file renames (`filename` lines).
- A temp repository: blame of a committed line, an edited unsaved line,
  an untracked file.
- Scene test of the note after the cursor line.
- `cargo nextest run -p glyph-git -p glyph-editor -p glyph-ui -p glyph`
  in the dev container, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- `space g a` and `space t a` work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Blame of large files takes seconds; the note waits, the popup shows
  the loader.
- The note and an inline diagnostic on the same line: the diagnostic
  wins, the note waits for another line.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Popup in `crates/glyph-ui/src/` | The hover popup (`HoverPopup::blame` holds the commit for `ret` and `y`); no `glyph-ui` change for it | The hover box already draws markup, scrolls and closes on other keys |
| Toggle "kept in the session" | Lasts for the run, as `space t d` and `space t c` do; not written to the session file | The other `space t` toggles last for the run; `keymap.md` says so |
| — | The note hides in insert mode; a new text is blamed after the cursor rests outside it | Text after the line being typed in jumps on every key |
| — | Blame calls get 60 s (`Runner::with_timeout`) instead of the 5 s of other calls | The open risk: a long file with a long history takes seconds |
| — | `Editor::open_git_log_at` split out of `git/log.rs` (load of a given repository, jump to a commit) | `ret` in the popup opens the log at a commit, also from outside it or from a log of one ref |
| — | Three command palette snapshots show the two new commands in their count | The count of commands changed |

## Status

Done in 0.13.34 (untagged). `cargo nextest run -p glyph-git -p
glyph-editor -p glyph-ui -p glyph` passes in the dev container;
`make lint` clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
