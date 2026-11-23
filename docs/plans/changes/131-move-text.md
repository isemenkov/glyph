# Change 131 Implementation Plan — Move text

Move what is selected up, down, left and right, as the Neovim plugins
mini.move and nvim-gomove do (`A-h` `A-j` `A-k` `A-l`). Up and down move
every line a selection touches past the line above or below, and
reindent the moved lines from the syntax tree. Left and right move a
selection of two or more graphemes inside one line past the grapheme
next to it, and indent or dedent the lines of block cursors and of
selections that span lines. Selections keep moving with the
text, take a count, work on every range, and a run of moves undoes in
one step. Core functionality, not an experiment: commands
`move_text_up`, `_down`, `_left`, `_right` on `A-k`, `A-j`, `A-h`,
`A-l` in normal and select mode.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(cursor model, sticky column, seal rules, keymap),
[syntax.md](../../architecture/syntax.md)
(`indents.scm`, `indent_for_newline`) and `glyph_core::History`.

## Scope recap

In scope:

- `move_text_down` / `_up`: the lines each range touches swap
  with the `count` lines below / above them (one by default). Ranges
  sharing or touching lines move as one block; blocks keep their
  distances, so every block moves by the same number of lines, the
  count clamped to the room the block nearest the edge has. At the
  edge nothing changes and no message shows.
- Reindent after a vertical move, from the grammar's `indents.scm`:
  the block's first non-blank line takes the indentation a line
  opened at its new place would get, and the block's other lines
  shift by the same amount, so the block keeps its own structure.
  Without a tree or `indents.scm`, inside a string or comment, the
  block keeps its indentation.
- `move_text_left` / `_right`: a range of two or more graphemes
  inside one line swaps with the `count` graphemes before / after it,
  stopping at the line start / content end. When any range is a block
  cursor (one grapheme) or holds a line break, every range acts on its
  lines instead: right indents by `count` indent units (blank lines
  skipped), left removes up to `count` units of leading whitespace.
- Selections after a move cover the same text in its new place, with
  their columns shifted by the reindent; the mode (normal or select)
  stays.
- One undo step for a run of moves: consecutive move commands on the
  same view and document, with nothing changing selection or text
  between them, join into one revision, in any direction and with
  any pause between them; a mode change ends the run, as it seals the
  history.
- The view scrolls to the primary cursor after a move, as after any
  edit.
- Normal and select mode; insert mode is not a target (no keys there;
  from the palette in insert mode the command runs as in normal
  mode on the current ranges).
- Default keys `A-h` `A-j` `A-k` `A-l` in `[normal]` (select mode
  takes normal's bindings); docs, changelog, version.

Out of scope:

- Duplicating text (nvim-gomove's `A-S-hjkl`): `x y p` and `C` cover
  it; deferred.
- Block-visual moves: Glyph has no block mode; multiple ranges cover
  the use.
- Moving across folds: the editor has no folds (only the outline
  picker folds rows).
- Indent and dedent as core commands (`>` / `<`): the horizontal line
  moves cover indenting from a cursor or selection; a `>` / `<` pair
  with Helix's keys is its own change (see Deferrals).
- Moving horizontally across a line break (a charwise selection
  wrapping to the previous / next line).
- Reindent of indentation-based languages without delimiters (Python,
  YAML): their blocks are no `@indent` nodes, so the block keeps its
  indentation.

## Sources of truth

- mini.move README and `doc/mini-move.txt` (behaviour: keeps the
  selection, count, multicursor, one undo for consecutive moves,
  vertical reindent, horizontal indent / dedent of lines, preferred
  column).
- nvim-gomove README (same-direction undo join, reindent option,
  `move_past_end_col`, duplicate, folds).
- `crates/glyph-core/src/history.rs` (`History::apply`, `merges`,
  `seal`, nodes, `last_child`).
- `crates/glyph-editor/src/editor.rs` (`Editor::apply`, `run`, seal
  after commands, `saved`, `doc.edited`, `set_sticky`).
- `crates/glyph-editor/src/command.rs` (`Context::apply`,
  `set_sticky`), `view.rs` (`View::sticky`, `expansions`).
- `crates/glyph-editor/src/select.rs` (`copy_selection_on_next_line`:
  line spans of a range), `cursor.rs` (`line_of`, grapheme helpers,
  content end), `commands.rs` (`fit_selection`).
- `crates/glyph-editor/src/indent.rs` (`IndentUnit`,
  `leading_whitespace`, `line_break`) and
  `crates/glyph-syntax/src/indent.rs` (`indent_for_newline`).
- `crates/glyph-config/src/default_keymap.toml` and
  `crates/glyph-editor/tests/keymap.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Asked by the maintainer. |
| Command names | `move_text_up`, `move_text_down`, `move_text_left`, `move_text_right` | Helix has no such command to copy a name from; `move_line_*` are already motions, and `text` says the text moves, not the cursor. |
| Keys | `A-k` up, `A-j` down, `A-h` left, `A-l` right in `[normal]`, so select mode has them too | The keys of mini.move, nvim-gomove and the Alt-arrow habit of VS Code and Zed on the home row. Free today in both modes; `A-up` / `A-down` stay expand / shrink, `A-K` stays `remove_selections`. |
| Vertical moves lines, never a charwise chunk | Up / down always move the whole lines a range touches | What `A-j`/`A-k` means in VS Code, Zed and both plugins' line mode; moving a part of a line down splits two lines in a way nobody asks for. |
| Horizontal by range shape | A range of two or more graphemes inside one line moves its text; when any range is a block cursor or holds a line break (an `x` line), all ranges shift their lines' indentation | Moving one character sideways is rarely wanted, indenting the cursor's line often (mini.move's normal mode; gomove moves the character). Vertical moves already treat a cursor as its line, so a bare cursor means "this line" both ways; a selected word or argument moves as text (`w` then `A-l`). One rule for all ranges avoids a line both shifted and edited inside. A single grapheme still moves by `d` and `p`. |
| Multiple ranges, vertical | Ranges on shared or adjacent lines form one block; all blocks move by one clamped count | Keeps relative layout; blocks never pass through each other. Clamping (5 down with 2 lines left moves 2) beats refusing the whole move. |
| Multiple ranges, horizontal | Ranges touching on a line move as one run; each run clamps on its own | Runs on different lines do not interact, so no shared clamp is needed. |
| Edge | No edit, no message, selection unchanged | Helix and both plugins stay silent; a message on every repeated key at the edge is noise. |
| Reindent | On, from `indents.scm`; delta from the block's first non-blank line applied to every line of the block, never below column 0 (the delta is clamped by the least-indented line) | Both plugins reindent by default. A shared delta keeps the block's inner indentation (a moved `if` keeps its body one deeper), unlike Vim's `=` per line. No config key yet: both plugins offer one, but nothing shows a need, and adding a key later with default on breaks nobody (deferred, see Open risks). |
| Where the new indentation comes from | New `glyph_syntax::indent_for_line(syntax, text, byte) -> Option<LineIndent>`, `LineIndent::{Top, In { base_line, levels, closer }}` with `closer` the text of the enclosing `@indent` node's closing delimiter, asked at the end of the line the block lands after, in the text before the move; one level less when the block's first non-blank line starts with that `closer` | `indent_for_newline` returns `None` both outside every indent node (column 0 is right) and inside strings or comments (keep is right); the new function tells them apart and shares its walk. The node's own closer is exact per grammar, where a `pairs` list would guess (a `)` line landing inside `{}` keeps its level). |
| Edit shape | Each block is one deletion at its old place and one insertion at its new one; the lines it passes are never rewritten | The tree is re-parsed on a worker, and between parses only edited text loses its nodes. The landing line is always a passed line, so its nodes stay valid (only shifted) through any number of quick moves, and reindent reads a correct tree without waiting for a parse. The diff gutter and LSP see the smallest change. |
| Undo of a run | New `History::apply_joined`: compose into the current revision regardless of pause and seal, when that revision is not the root, has no children and is not the saved revision; else a new revision. The view remembers `move_run: Option<(DocumentId, Revision, Selection, Mode)>` like `sticky`; a move joins when the view's document, its current revision, selection and the mode are still those | mini.move undoes all consecutive moves with one `u`, in any direction. The comparison fails after any other edit, selection change, undo, save or mode change, so nothing needs to clear it. Not joining into the saved revision keeps `is_modified` right. |
| Selection after the move | Built explicitly: each range shifted by its block's line offset, columns shifted by the reindent delta; horizontal moves by the grapheme count | Mapping through a delete-and-insert would collapse ranges onto the insert point. |
| Last line without a line break | Swapping with or moving the last line adds the document's line ending between the swapped lines and drops it at the end, so the file's final-newline state stays | Otherwise moving the last line up joins two lines. |
| Other views on the document | Their selections map through the change as for any edit; a range inside a moved block lands at the block's old place | Same as a cut and paste from another view; following moved text in other views would need a move-aware mapping of selections in every view, a separate change to the edit model. |
| Read-only documents | Refused as every edit is (`Editor::apply`'s error) | Same as other edits. |
| Version bump | Next patch, untagged; changelog under Added | A backwards-compatible feature before 1.0. The new keys were unbound, so no user binding changes. |

## Files created / modified

Created:

- `crates/glyph-editor/src/move_text.rs`: the four commands, block and
  run grouping, edits, reindent, selection building.
- `crates/glyph-editor/tests/move_text.rs`, registered in
  `tests/main.rs`.

Modified:

- `crates/glyph-core/src/history.rs`: `History::apply_joined` and unit
  tests.
- `crates/glyph-syntax/src/indent.rs`, `lib.rs`: `LineIndent`,
  `indent_for_line`, the walk shared with `indent_for_newline`; unit
  tests.
- `crates/glyph-config/src/default_keymap.toml`: the four keys.
- `crates/glyph-editor/src/lib.rs`, `commands.rs` (registry),
  `command.rs` (`Context::apply_joined`), `editor.rs`
  (`Editor::apply_joined`), `view.rs` (`move_run`).
- `docs/architecture/editing-model.md` (the four commands in the
  command table, a "Moving text" section, keys), `syntax.md` (`indent_for_line`), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml` (version), `Cargo.lock`.

## Phase A — History join and line indent

- `History::apply_joined(tx, selection_before, rope, now)` as in
  Decisions; returns whether it joined. A joined edit whose composed
  change set is the identity still stays a revision (undo then
  restores the selection before the run).
- `indent_for_line` and `LineIndent`; `indent_for_newline` unchanged
  in behaviour, both on one private walk.

## Phase B — Vertical moves

- Commands registered with `Scope::Text`; `A-j` / `A-k` bound.
- Line blocks from ranges (a range ending right after a line break
  does not touch the next line, as `x` ranges), merge, clamp, one
  transaction of a deletion and an insertion per block.
- Reindent per block, at its final place, once per command.
- `move_run` memory and `Context::apply_joined`.

## Phase C — Horizontal moves

- Runs of ranges of two or more graphemes inside one line: swap with
  `count` graphemes, clamped at line start / content end.
- Line mode when any range is a block cursor or holds a break:
  indent by `count` units (blank lines skipped), dedent up to `count` units (a tab or up to
  a unit's width of spaces per unit), selections shifted with their
  lines.
- Horizontal moves join the same undo run; `A-h` / `A-l` bound.

## Phase D — Docs and release

- editing-model.md, syntax.md, changelog, version, roadmap
  row; `make ci`.

## Tests

- History: joining composes into one revision, one undo restores the
  text and selection before the first move; no join into the root, a
  revision with children or the saved revision; pause ignored.
- `indent_for_line`: `Top` at Rust top level, `In` inside a block,
  `None` in a string, a comment, without a tree.
- Vertical: one line down / up; count; clamp at the last / first
  line; no edit at the edge; `x`-selected multi-line block; two
  ranges on one line; two blocks moving together and clamped by the
  one nearest the edge; adjacent blocks merging; last line without a
  line break both ways; CRLF lines; selection and mode kept; select
  mode ranges kept as ranges.
- Reindent (Rust grammar): a line moved into a `{}` block goes one
  unit deeper, out of it one less; a moved `if` block keeps its body
  one deeper than its head; a block starting with `}` takes one level
  less, a `)` line landing inside `{}` keeps its level; plain text
  keeps indentation; tab-indented file uses tabs; ten quick moves down
  through nested blocks without a parse in between reindent as with a
  parse after each (tree edited, not re-parsed, in the test).
- Horizontal: block cursor indents / dedents its line; a word
  selection moves right by `count` graphemes; stop at line
  start / content end; combining marks and wide graphemes move whole;
  touching ranges move as one run; an `x` line and a multi-line range
  indent and dedent their lines, blank lines skipped, dedent of less
  than a unit removes what is there; a word selection beside a block
  cursor acts on lines.
- Undo: a run of down, down, right, up undoes with one `undo`; a
  selection change or another edit between moves starts a new step;
  a save or a mode change between moves starts a new step; two views
  on one document do not join each other's moves.
- Keymap: the default keymap binds the four keys in normal mode and
  select mode resolves them; a user binding of one of them wins.
- Read-only document refuses the move.
- A proptest: random ranges and moves keep the text a permutation of
  its lines (vertical without reindent) and undo restores it.

## Definition of done

- The four commands behave as in Scope and Decisions; all tests above
  pass; `make ci` green.
- Version raised one patch in `Cargo.toml`; `CHANGELOG.md` has
  `## [x.y.z] - YYYY-MM-DD (untagged)` with an Added entry naming the
  commands and their keys.
- editing-model.md and syntax.md updated; roadmap row
  `implemented` with the version.
- Incremental cache cleared after the build.

## Open risks to watch during implementation

- Text typed just before a move and not yet parsed has no nodes; a
  landing line inside it may read `Top` wrongly. If the test with an
  edited, unparsed tree shows it, treat a landing point inside text
  edited since the parse as "keep indentation".
- `apply_joined` must go through the same `doc.edited`, version bump
  and LSP change path as `Editor::apply`; a missed path desyncs the
  language server.
- A closer that is not the first child-less token of its line (a
  `});`) is matched by prefix: check JS callbacks once change 120's
  grammars land.
- Reindent joins the move's undo run, so a wrong reindent cannot be
  undone alone. If the Rust, JSON and TOML tests or daily use show
  wrong reindents, add a `move-reindent` key (default on) in a
  follow-up rather than splitting the undo step.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `History::apply_joined(tx, selection_before, rope, now)` | Takes `saved: Option<Revision>` as well | The history does not know the saved revision; the document does. |
| `LineIndent::In { closer }` the closer's text | `closer: Option<String>`, `None` after an `@indent.after` header | A header has no closing delimiter. |
| `Top` outside every indent node | `None` (keep indentation) outside every indent node of a grammar with `@indent.after` captures (Python, Lua) | There a block ends by indentation alone, so `Top` would move any line of a Python body to column 0; keeping it matches Scope's "indentation-based languages keep their indentation". |
| `move_run` needs no clearing | `Editor::set_mode` clears the focused view's `move_run` on a mode change | `v v` or `i esc` can leave document, revision, selection and mode all the same, and the run must still end there (Scope). |
| Selections built from the line offset and reindent | Also kept on grapheme boundaries: a block cursor whose whitespace a dedent removed stays a block, and ranges snap to whole graphemes | The cursor-model proptest found both: indenting a line starting with a ZWJ joins it with the inserted space. |
| Files list | Also `docs/keymap.md` (the four keys), the command list of `tests/commands.rs`, the binding counts of `tests/keymap.rs`, the command count in three `glyph-ui` palette snapshots, `Context::tab_width` | The keymap doc test requires every default binding listed; reindent counts tabs to the editor's tab width. |

## Status

Implemented in 0.11.22 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Moving a single grapheme sideways | A block cursor acts on its line | A two-grapheme selection or cut and paste; revisit if missed |
| Duplicate text up / down / left / right | `x y p` and `C` cover it; little value | A later change if asked |
| Core indent / dedent commands (`>` / `<`) | Core functionality, own decision about keys | Its own change |
| Horizontal moves across line breaks | Unclear benefit, conflicts with line mode | A later change if asked |
| A config key to turn reindent off | Both plugins have one; no need shown yet | A follow-up if reindent proves wrong somewhere (Open risks) |
| Reindent for indentation-based languages | Needs `@indent` without delimiters in `indents.scm` | With the Python / YAML indent queries |
