# Change 282 Implementation Plan — Replace across files

In the project grep picker (`space /`), `A-r` asks for a replacement
and shows the changes per file for review; accepting applies them to
the documents (opening files as needed) in one step per document,
unsaved, so `:write-all` or `u` decides.

Deferred in change [082](082-picker-grep-and-prefixes.md). Roadmap
row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#pickers) (grep,
marks) and the workspace edits of change [051](051-lsp-navigation.md).

## Scope recap

- `A-r` in the grep picker: a prompt for the replacement (`$1`, `${name}`
  groups when the query is a regex, as `:replace`); applies to the
  marked rows, else to all matches.
- A review list (the Locations panel kind, title `Replace`) shows each
  changed line before / after; `A-d` drops a row; `ret` applies all
  kept rows, `esc` cancels.
- Applying goes through the workspace edit path: open documents change
  in place, others are opened in background tabs; each document gets
  one undo step; nothing is saved. The status bar names files and
  changes.
- Matches whose text changed since the search are skipped and counted.

Out of scope: replace across files from `:` without the picker, saving
automatically.

## Sources of truth

- `crates/glyph-editor/src/lsp/workspace_edit.rs`.
- The grep picker (`picker/` grep source), `:replace` in `typed.rs`.
- VS Code and Zed project replace for review flow.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Key | `A-r` in the grep picker | Picker actions use `A-` letters |
| Review | Always, before applying | A project-wide change must be seen first |
| Saving | Not automatic | Undo stays possible; `:write-all` is one command |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/picker/` (grep action), `src/replace_files.rs`
  (new: build edits, review list, apply), `src/panels/locations.rs`
  (review kind), `src/lsp/workspace_edit.rs` (shared apply).
- `docs/keymap.md` (picker table), `docs/architecture/editing-model.md`,
  `code-map.md`; `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Edits from matches

Build per-file edits with group expansion; skip stale matches.

## Phase B — Review and apply

Review list, drop rows, apply through the workspace edit path.

## Tests

- Literal and regex replacement with groups across three files, one
  open with edits; marked rows only.
- A stale match is skipped and counted.
- Each document undoes in one step; nothing written to disk.
- `cargo nextest run -p glyph-editor` in the dev container, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- Replace across files works as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Thousands of matches open many documents; the review warns past 100
  files.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `A-r` in the grep picker | `A-R` | `A-r` already toggles grep's regex option; `A-R` is free and keeps every existing key (maintainer left the choice open) |
| Review as a Locations panel kind | Its own picker kind, `PickerKind::Replace` | The panel's `ret` goes to a place and has no apply or cancel; a picker already has `ret`, `A-d` actions, marks, `esc`, preview, `A-J` / `A-K` and `space .` resume (maintainer left the choice open) |
| `src/panels/locations.rs` (review kind) | Not touched; `picker/mod.rs`, `picker/action.rs`, `pickers.rs`, `prompt.rs` and `crates/glyph/src/app.rs` (new prompt kind) instead | Follows from the review being a picker |
| Stale check at apply | Also at review: a match the search text compiled as grep did does not find again where grep found it is skipped and counted in the review's note | Grep's matcher and the editor's regex engine can differ at edges |

## Status

Done in 0.13.36 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
