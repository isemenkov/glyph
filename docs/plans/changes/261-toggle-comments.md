# Change 261 Implementation Plan — Toggle comments

`space c` comments out the lines of each selection, or uncomments them
when they are all comments already, with the comment marker of the
language at the selection, injected languages included. Languages
without a line comment (CSS, HTML, Markdown) get a block comment
around the lines instead.

Was under "Not yet a command" in [keymap.md](../../keymap.md); its keys
are reserved under "Planned keys" there.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands),
[syntax.md](../../architecture/syntax.md) and the line comment markers
of `Grammar::line_comments` that the comment text object uses.

## Scope recap

- A new command `toggle_comments`, bound to `space c` in normal mode
  (select mode takes the normal keys it does not bind).
- Line comments: every line a selection touches counts, blank lines
  aside. If every counted line of all selections starts, after its
  indentation, with a marker of its language, the marker and one space
  after it go. Otherwise every counted line gets the language's first
  marker and a space, at the smallest indentation of its selection's
  counted lines, so a block stays aligned.
- Block comments, for a language with no line marker: the counted
  lines of a selection get the open marker and a space before the
  first one's text and a space and the close marker after the last
  one's text; lines whose text starts with the open marker and ends
  with the close marker lose both, with one space next to each.
- The language of a selection is the innermost syntax layer at the
  first non-blank character of its first counted line (JavaScript in a
  `<script>`, Rust in a Markdown code block). Before the first parse,
  the document's own language.
- A line two selections touch changes once. Selections keep covering
  the same text. One undo step. Refused in a read-only document. No
  count.
- No marker (plain text, a language without either marker): the
  status bar says the language has no comment marker; nothing changes.

Out of scope: a separate block-comment command for part of a line,
comment markers set in `languages.toml`, and continuing a comment on
`ret`.

## Sources of truth

- Helix `toggle_comments` (`helix-core/src/comment.rs`): the
  all-commented test, smallest indentation, marker plus one space.
- `crates/glyph-syntax/src/grammar.rs`: `line_comments`.
- `crates/glyph-syntax/src/object.rs`: `text_object`, `tree.at` for
  the innermost layer.
- `crates/glyph-editor/src/edit/object.rs`: `tree_syntax`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality, not an experiment | Maintainer's answer; standard in every editor |
| Key | `space c` | Helix's key; free; `space` runs actions (design rule 1) |
| Name | `toggle_comments` | Helix's name, so its users find it |
| All or each | One decision for all selections | As Helix and VS Code: a mixed set is commented, so one press never uncomments half |
| Where the marker goes | Smallest indentation of the selection's counted lines | Keeps a commented block aligned and uncommenting exact |
| Blank lines | Left alone | No trailing `//` lines; they do not break the all-commented test |
| Block fallback | Included, markers in a new `Grammar::block_comment` | Without it `space c` does nothing in CSS, HTML and Markdown |
| Block markers | CSS, SCSS `/* */`; HTML, Markdown, Vue `<!-- -->`; others `/* */` where the language has it, Python and TOML none | Only used when there is no line marker; defined for all so the data is complete |
| JSON | Uses `//`, as `line_comments` already says | `tsconfig.json` and similar take comments; strict JSON users simply do not press it |
| Before the first parse | The document's language, not `SyntaxNotReady` | Commenting must not fail on a large file still parsing; only injected layers are missed |
| Version | Next patch, untagged | A new feature, backwards compatible |

## Files created / modified

- `crates/glyph-syntax/src/grammar.rs`: `block_comment`.
- `crates/glyph-editor/src/edit/comment.rs` (new): the pure line and
  block toggles over a text and the command.
- `crates/glyph-editor/src/edit.rs`, `src/commands.rs` (registry
  entry), `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md` (row under `space`, off "Planned keys"),
  `docs/architecture/editing-model.md` (built-in commands table),
  `syntax.md` (block markers), `code-map.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Markers

`block_comment` with a test that every grammar has a line or a block
marker except those listed as having none.

## Phase B — The toggle

Pure functions in `comment.rs` from text, line spans and markers to
edits, with unit tests; then the command, its registry entry, key and
docs.

## Tests

- Add and remove in Rust, Python, Lua; indentation kept and aligned to
  the smallest; blank lines untouched; a mixed set is commented; PHP's
  `#` lines uncommented.
- Two cursors on one line change it once; several selections in one
  undo step; selections cover the same text after.
- CSS and HTML wrapped in one block comment and unwrapped again.
- JavaScript inside `<script>` and Rust in a Markdown code block use
  their own markers.
- Plain text leaves the text and shows the message; read-only refused.
- The keymap test that `keymap.md` lists exactly the default bindings.
- `cargo nextest run -p glyph-syntax -p glyph-editor -p glyph-config`
  in the dev container, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- `space c` toggles comments as above in every bundled language.
- `CHANGELOG.md` has an Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- A selection starting in one layer and ending in another uses the
  first one's marker for all its lines.
- Uncommenting a line whose marker is not followed by a space removes
  the marker alone; a line that starts with `//` as text (a URL in a
  string continuation) counts as a comment.
- The toggle must map the selections through its own transaction, not
  rebuild them, or a selection ending at a line end drifts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Block markers `/* */` only where the language has them | Lua `--[[ ]]` and Pascal `(* *)` too; the inline Markdown grammar `<!-- -->` | The data complete for every grammar but Python and TOML; a Markdown paragraph is in the inline layer, so it needs the HTML markers |
| Files: `grammar.rs` only in `glyph-syntax` | Also `parse.rs`: `Syntax::grammar_at`, the innermost layer's grammar at a byte range | `Tree::at` is crate-private; the lookup belongs beside it |
| Files: no change to `move_text.rs` | Its line helpers, `kept` and `changed` made `pub(crate)` | Shared, not copied |
| "A line two selections touch changes once" | Ranges sharing a line form one group: one language, one smallest indentation, one block comment | A block comment cannot be added twice to one line |
| Commenting a mixed set comments every group | A block group already wrapped is left alone | Nested block comments break CSS and HTML |
| Selections keep covering the same text | A range holding whole lines from a line start takes in the marker added there | Same as `indent`: a whole-line selection stays whole lines |
| Message: the language has no comment marker | `EditorError::NoCommentMarker`: `this file's language has no comment marker`; tolerated by the command property test | Only a document without a grammar reaches it |

## Status

Done in 0.13.28 (untagged). `cargo nextest run -p glyph-syntax -p
glyph-editor -p glyph-config` and `make lint` pass in the dev
container; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
