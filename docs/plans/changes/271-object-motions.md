# Change 271 Implementation Plan — Go to the next function, type, argument or comment

`] f` / `[ f` select the next / previous function, `] t` / `[ t` type,
`] a` / `[ a` argument, `] c` / `[ c` comment, from the Tree-sitter
text objects; upper case goes to the last / first one. `[ i` / `] i`
go to the first / last line of the cursor's code block.

Deferred in changes [033](033-syntax-text-objects.md),
[128](128-more-text-objects.md), [132](132-code-blocks.md) and
[143](143-keymap-after-119.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#text-objects),
`glyph_syntax::text_object` and the code blocks of change 132.

## Scope recap

- `goto_next_function`, `goto_prev_function`, `goto_last_function`,
  `goto_first_function`, and the same for `type`, `argument`
  (`parameter` captures) and `comment`: each range jumps to the around
  range of the next object starting after it (previous: ending before
  it), in the innermost layer at the cursor, and selects it, as Helix
  does. A count skips that many. A jump is pushed for first / last.
- `goto_block_start` / `goto_block_end` (`[ i` / `] i`): the cursor
  moves to the first non-blank of the first / last line of the code
  block around it (the blocks `toggle_code_blocks` draws).
- No tree yet: the status bar says the syntax is not ready, as text
  objects do. No object: the range stays.

Out of scope: key and value motions, sibling motions (`A-n` / `A-p`).

## Sources of truth

- Helix `goto_next_function` and its `] f` family.
- `crates/glyph-syntax/src/object.rs`, `textobjects.scm` per language.
- `crates/glyph-editor/src/code_block.rs` (`CodeBlock`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `] f` `[ f` `] t` `[ t` `] a` `[ a` `] c` `[ c`, upper case for last / first, `[ i` `] i` | Helix's letters; design rule 2 (a bracket letter names a kind, upper case first / last) |
| Selects the object | Yes | Selection-first: the next key acts on it, as Helix |
| `] i` meaning | First / last line of the cursor's block, not the next block | Change 132's deferral asked for exactly this |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-syntax/src/object.rs` (next / previous object start),
  `crates/glyph-editor/src/edit/object.rs` (commands),
  `src/commands.rs` (registry), `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`, `syntax.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Object search

`glyph-syntax` finds the next / previous match of a capture from a
byte position, per layer, with tests per language.

## Phase B — Commands and keys

The commands, counts, jumps, keys and docs; then the block motions.

## Tests

- `] f` in Rust, Python, TypeScript selects the next function; `3] f`;
  `[ f` from inside a function goes to the previous one, not its own
  start; `] F` last function.
- `] a` over a parameter list; `] c` over a comment run.
- JavaScript inside `<script>` uses its own layer.
- `[ i` / `] i` inside nested blocks; outside any block nothing moves.
- `cargo nextest run -p glyph-syntax -p glyph-editor -p glyph-config`
  in the dev container, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- The motions work in every bundled language with text objects.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `] c` and `] C` clash with nothing today; `] x` conflicts and `] g`
  changes keep their meaning.
- A function nested in another: "next" is by start position, so `] f`
  enters nested functions; recorded if it reads wrong.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Next starts after the range | After the range's start (the cursor in select mode) | A selected outer function would otherwise hide the ones nested in it, such as every test inside a `describe` callback |
| Ordered by around range | By the object's own node; an object that leaves the range as it is is skipped | A last argument's around range starts at the comma before it: `[ a` would skip an argument and `] a` stay on the last |
| Innermost layer at the cursor | The innermost layer that has such an object, as text objects | A cursor in a layer without functions would otherwise find none |
| Not named | Select mode extends, the cursor is on the side the motion goes to, `A-.` repeats next and previous | Helix; `] p` repeats too |
| Not named | Of objects with one start only the longest counts; a function or type match without an around node does not | A Pascal header or an SQL column list is a part of its definition, not a step |
| Status bar text for "no object" not named | `no next function`, `no previous function`, `no functions`, `no code block here` | A key that does nothing should say why |
| `[ i` / `] i` on the drawn blocks | Also with code blocks off | Moving does not depend on the tint |
| Commands in `edit/object.rs` | In a new `edit/object_motion.rs`; also `code_block.rs` (`blocks_at`), `code-map.md`, tests in `tests/object_motions.rs`, counts in `tests/keymap.rs`, `tests/commands.rs`, `tests/prompt.rs` and `glyph-ui` palette snapshots | `object.rs` is long already; every command and binding is counted there |

## Status

Done 2026-12-22, 0.13.44 (untagged). `cargo nextest run -p glyph-syntax
-p glyph-editor -p glyph-config -p glyph-ui` in the dev container: 2749
of 2750 pass and `make lint` is clean. The failing one,
`commands_keep_the_cursor_model`, is a `join_selections` case on
`\r\r\n` that fails the same without this change; without that recorded
case it passes with the new commands in it. Not tried in the GUI. The
full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| From markup into a script's functions, or from one `<script>` to the next | The plan looks in the layer at the cursor | A follow-up change |
