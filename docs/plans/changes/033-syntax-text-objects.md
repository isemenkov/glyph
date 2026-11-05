# Change 033 Implementation Plan — Syntax text objects

Step S21 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support).
Selections that follow the Tree-sitter tree: expand to the enclosing
node and shrink back, select the function, type, argument or comment
around the cursor (`m i <c>`, `m a <c>`), and indent a new line from
the tree on `ret` and `o`. Text objects and indentation come from
Glyph's own MIT query files; tests run on the compiled-in grammars.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [syntax.md](../../architecture/syntax.md) (pure crate,
`Syntax`, edited trees, own query files),
[editing-model.md](../../architecture/editing-model.md) (commands,
ranges and cursors, wait-for-char, keymap, select mode),
[core.md](../../architecture/core.md#limits) (byte / char conversion,
whole-file limit), [config.md](../../architecture/config.md) (tab width
is a constant) and changes [028](028-motions.md) (`m m`, `span_motion`)
and [032](032-tree-sitter-highlighting.md) (queries compiled once per
grammar, MPL-2.0 queries not allowed).

## Scope recap

In scope:

- **`glyph-syntax`** (pure, byte ranges in and out):
  - `expand(syntax, bytes) -> Option<Range<usize>>`: the smallest node
    whose range strictly contains `bytes` (equal ranges walk up to the
    parent), anonymous nodes skipped; `None` at the root or without a
    tree.
  - `shrink(syntax, bytes) -> Option<Range<usize>>`: the first named
    child inside `bytes` of the smallest node covering them, for use
    when there is no expansion to undo.
  - `TextObject { Function, Type, Argument, Comment }` and
    `text_object(syntax, text, object, around: bool, bytes) ->
    Option<Range<usize>>`: the smallest match of the grammar's
    `textobjects.scm` whose `@<object>.around` range contains `bytes`;
    `inside` gives that match's `@<object>.inside` range. Argument
    `around` adds the comma and the whitespace after it (or before it
    for the last argument), computed from the sibling nodes, not the
    query. Adjacent line comments join into one comment object.
  - `indent_for_newline(syntax, text, byte) -> Option<Indent>`:
    `Indent { base_line: usize, levels: u8, closing_on_next: bool }`
    from `indents.scm` (`@indent` nodes): the innermost indent node
    whose opening delimiter ends before `byte` and whose closing one
    starts at or after it; the new line takes the base line's
    indentation plus one level; `closing_on_next` when only whitespace
    lies between `byte` and that closing delimiter on the line, so
    `{|}` becomes three lines with the cursor indented in the middle.
  - Query files, written for Glyph (MIT), compiled once like the
    highlight query:
    `crates/glyph-syntax/queries/rust/{textobjects,indents}.scm`
    (functions and closures, `struct`/`enum`/`union`/`trait`/`impl`,
    parameters, arguments, type parameters and type arguments, line and
    block comments; blocks, declaration and field lists, argument and
    parameter lists, arrays, tuples, match blocks, `use` lists),
    `queries/json/{textobjects,indents}.scm` (array elements and
    object pairs as arguments; objects and arrays indent),
    `queries/toml/{textobjects,indents}.scm` (comments, array elements
    and inline-table pairs as arguments; arrays and inline tables
    indent).
- **`glyph-editor`**:
  - Commands `expand_selection`, `shrink_selection`: every range of the
    selection; the view keeps the selections an expand replaced, and
    shrink pops them while the current selection is the one the last
    expand made, else it uses `shrink`. Count repeats. In normal mode
    the result is the range with its head at the end, as other
    selections; in select mode the same.
  - Commands `select_textobject_inner`, `select_textobject_around`:
    wait for a character (as `f`), then select the object around each
    range; ranges without one stay, and when no range has one: `no
    <object> here`. Another character: `unknown text object: <c>`.
    - Syntax objects: `f` function, `t` type, `a` argument, `c`
      comment. Without syntax: `no syntax tree for this file`; before
      the first parse arrives: `the syntax tree is not ready yet`. An
      edited tree waiting for its re-parse is used as it is (its byte
      ranges already follow the edits).
    - Plain objects, no tree needed (Helix keys): `w` word and `W`
      WORD (classes of change 028; around adds the whitespace after,
      or before at a line end), `p` paragraph (change 028's paragraph;
      around adds the blank lines after), `(` `)` `[` `]` `{` `}` `<`
      `>` the pair around the range (nested pairs of the same kind
      counted, as `match_brackets`; inside without the delimiters,
      around with them), `"` `'` `` ` `` the quote pair around the
      range on its line (the nearest quote before the range start and
      after its end; no escape handling), `m` the nearest enclosing
      bracket pair of any kind. Plain text, so they work in every file
      and inside strings and comments.
  - `insert_newline` and `open_below` indent the new line: with syntax
    from `indent_for_newline`, else (or with no indent node) the
    indentation of the cursor's line is copied. `Document::indent_unit`
    is detected when the document opens or reloads from its first
    1000 lines (tabs if most indented lines start with one, else the
    most common step of leading spaces among 2, 4 and 8; default four
    spaces) and is used for the added level. Whitespace-only lines left
    behind by `ret` are not trimmed.
- **Keymap**: normal and select mode `A-o` / `A-up` `expand_selection`,
  `A-i` / `A-down` `shrink_selection`, `m i` `select_textobject_inner`,
  `m a` `select_textobject_around` (Helix keys; `m m` keeps its
  binding, none is a prefix of another).
- Tests (below) and docs.

Out of scope:

- Sibling and goto motions (`A-n` / `A-p`, `] f` / `[ f`, `] t`):
  deferral table.
- `match_brackets` through the tree (quotes, strings): deferral table.
- Counts for text objects (nth enclosing object), dedent on typing a
  closing delimiter, trimming whitespace-only lines, an `indent` key in
  `languages.toml`: deferral table.
- Grammars beyond the three compiled in (change 032).

## Sources of truth

- `tree-sitter` 0.27.1: `Node::descendant_for_byte_range`,
  `Node::parent`, `Node::named_child`, `TreeCursor`, `QueryCursor`
  with `set_byte_range`, query captures with dotted names.
- Grammar node names from each crate's `src/node-types.json`
  (`tree-sitter-rust` 0.24.2, `tree-sitter-json` 0.24.8,
  `tree-sitter-toml-ng` 0.7.0), checked against parses in tests.
- Helix documentation (keys and command names only: `A-o`, `A-i`,
  `m i`, `m a`, `f t a c`), not its MPL-2.0 query files.
- `crates/glyph-syntax/src/{grammar,highlight}.rs` (compiled-once
  queries, `TextProvider` over rope chunks), `glyph-editor`
  `motion.rs` (`match_brackets`, wait-for-char), `commands.rs`
  (`insert_newline`, `open_below`, `edit_cursors`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Query files | Glyph's own `textobjects.scm` and `indents.scm` per grammar, MIT; no Helix or nvim-treesitter files | The grammar crates ship no text object or indent queries; Helix's are MPL-2.0 and nvim-treesitter's Apache-2.0 queries differ in capture conventions; change 032 keeps the repo MIT-only |
| Capture names | `@function.inside` / `@function.around` (and `type`, `parameter`, `comment`); `@indent` | Same dotted-name style as highlights; one query per purpose keeps each small |
| Which object | The smallest `around` range containing the whole range, not only the cursor byte | Repeating `m a f` inside a closure inside a function then stays; expand reaches the outer one |
| Argument around | Comma and following whitespace from the siblings, in code | A query cannot say "trailing comma unless last"; the rule is the same for every list |
| Expand / shrink history | Per view, cleared when the selection changes any other way (compared like the sticky column) | Shrink returns exactly to where expand came from (Helix); a different selection has no history |
| Anonymous nodes | Skipped by `expand` / `shrink` | Expanding onto `(` or `,` alone is noise |
| Indentation source | `indents.scm` nodes plus the base line's indentation, one level per newline | Covers blocks, lists and arguments with a few node names; Helix-style `@outdent`, `@align` and scope rules are larger than S21 needs |
| Indent unit | Detected per document, default four spaces; no config key | Tab width is a constant (config.md); a key belongs with editor settings later |
| Stale tree | Use the edited tree; refuse only before the first tree | Edits already move byte ranges; waiting a frame would drop the key |
| Plain text objects | In this change (`w` `W` `p`, brackets, quotes, `m`) | `m i` / `m a` without `w` or `(` would be half a feature; they reuse change 028's word classes, paragraphs and bracket matching, so they cost little. Maintainer: "make the best", 2026-11-05 |
| Quotes | Plain scan on the range's line, no escapes | Strings span lines rarely; escape rules differ per language and belong to a tree-based version (deferral table) |
| Version | Patch, next free at landing (0.1.28 if this lands before 029 and 030), untagged | New commands and bindings, backwards compatible. `ret` and `o` now indent: no user relied on the unindented line, every key keeps its meaning, and Helix (the keymap's model) indents, so it is a feature, not a breaking change |

## Files created / modified

Created:

- `crates/glyph-syntax/src/{object.rs,indent.rs}`
- `crates/glyph-syntax/queries/{rust,json,toml}/{textobjects,indents}.scm`
- `crates/glyph-editor/src/object.rs` (commands, history, plain
  objects), `crates/glyph-editor/src/indent.rs` (indent-unit detection,
  newline indentation)
- `docs/plans/changes/033-syntax-text-objects.md` (this file)

Modified:

- `Cargo.toml` (version), `Cargo.lock`.
- `glyph-syntax` `lib.rs`, `grammar.rs` (query sources, compiled-once
  queries for the new files); `glyph-editor` `lib.rs`, `commands.rs`
  (registry, `insert_newline`, `open_below`), `document.rs`
  (`indent_unit`), `view.rs` (expansion history), `error.rs`,
  `editor.rs` (history cleared on other selection changes),
  `motion.rs` (word, paragraph and bracket helpers shared with the
  plain objects);
  `glyph-config` `default_keymap.toml`.
- `CHANGELOG.md`, `docs/architecture/{syntax,editing-model}.md`,
  `docs/roadmap.md`.

## Phase A — Tree queries in `glyph-syntax`

- `expand`, `shrink`; the three `textobjects.scm`; `text_object` with
  the argument and comment rules; queries compiled once, a test per
  grammar that they compile.

## Phase B — Indentation in `glyph-syntax`

- The three `indents.scm`; `indent_for_newline`.

## Phase C — Editor commands

- `expand_selection`, `shrink_selection` with the view history;
  `select_textobject_inner` / `_around` with wait-for-char and the
  syntax objects; errors; keymap and the binding test.

## Phase D — Plain text objects

- `w` `W` `p`, bracket pairs, quotes and `m` from change 028's
  helpers, inside and around.

## Phase E — Indent on newline

- `Document::indent_unit` detection; `insert_newline` and `open_below`
  through `indent_for_newline` or the copied indentation, one
  transaction, cursors after the indentation; `closing_on_next` puts
  the closing delimiter on its own line at the base indentation.

## Phase F — Docs

- syntax.md (text objects, indentation, query files, decisions,
  "Later" updated), editing-model.md (command table, keymap table,
  select mode list); changelog, plan status, roadmap row.

## Tests

- `glyph-syntax`:
  - Every grammar's `textobjects.scm` and `indents.scm` compile and use
    only the documented capture names.
  - `expand` on Rust: identifier → call → statement → block → function
    → source file, `None` at the root; equal ranges go to the parent;
    anonymous nodes never returned. `shrink` gives the first named
    child.
  - `text_object` per object and grammar on small samples: inside and
    around for a function, a closure in a function (smallest wins,
    repeated stays), `impl` and `struct`, first / middle / last
    argument with commas and spacing, a single argument, adjacent line
    comments; JSON pairs and elements; TOML array elements and
    comments; a range spanning two arguments selects the list's
    enclosing object only when one contains it.
  - `indent_for_newline`: after `{`, inside `(` of a call, between
    `{` and `}` (`closing_on_next`), at top level (`None`), inside a
    string or comment (`None`), JSON and TOML arrays; byte positions
    at rope chunk edges (`small_chunks`).
  - Property test: for generated Rust samples and positions, every
    `expand` result strictly contains its input and lies on char
    boundaries; `text_object` around contains inside.
- `glyph-editor`:
  - `A-o` twice then `A-i` twice returns the original selection;
    another motion in between clears the history; count repeats;
    multiple ranges; select mode.
  - `m i f`, `m a a`, `m a c` select as expected; ranges without an
    object stay; `no function here`, `unknown text object: x`, `no
    syntax tree for this file`, `the syntax tree is not ready yet`.
  - Plain objects in a file without syntax: `m i w` / `m a w` at word
    start, middle, end, at a line end, on punctuation; `W` across
    punctuation; `m a p` with trailing blank lines and at the text
    end; `m i (` / `m a (` nested and from a closing bracket, `m i m`
    choosing the nearest kind, unbalanced brackets (`no ( pair here`);
    `m i "` with the cursor on a quote, between two strings, no
    closing quote on the line; non-ASCII and CRLF text; select mode.
  - `ret` and `o` indent: Rust block, nested blocks, `{|}` split,
    plain text copies the line's indentation, tab-indented files, a
    two-space JSON file; undo removes newline and indentation in one
    step; multiple cursors; CRLF documents.
  - Indent-unit detection: tabs, 2, 4, mixed, none (default).
- Keymap test: new bindings resolve; every built-in command bound.
- `make ci`.

## Definition of done

- On Locus, in a Rust file: `A-o` / `A-i` grow and shrink, `m a f`,
  `m i a`, `m a c` select, `ret` after `{` indents and `{|}` splits;
  in any file `m i w`, `m a (`, `m i "` select and new lines copy
  indentation.
- Version bumped one patch, `## [0.1.x] - YYYY-MM-DD (untagged)` with
  Added entries for expand / shrink, syntax and plain text objects and
  indentation.
- `make ci` passes; syntax.md, editing-model.md, plan status and
  roadmap row updated.

## Open risks to watch during implementation

- Own queries may miss node kinds (macros, `where` clauses, attribute
  arguments); tests on Glyph's own sources catch common ones.
- Inside `macro_rules!` and macro calls the Rust grammar gives token
  trees, not expressions: objects there will be coarse.
- `ERROR` nodes after an unfinished edit (an unclosed `{`) can put the
  cursor in no indent node; the copied indentation is the fallback.
- An edited, not yet re-parsed tree can be off for text typed since
  the last parse (new nodes are missing); indentation right after
  typing `{` and `ret` quickly may then fall back to copying. Measure
  on Locus; a synchronous re-parse for small files would be a
  deviation.
- Version: changes 029 and 030 are still planned (029's work is in the
  tree uncommitted); whichever lands first takes the next patch.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `indents.scm` with `@indent` only; `None` inside strings and comments | Also `@indent.ignore` on strings and comments, strictly inside which no indent is computed | Strings and comments sit inside blocks; without a capture the code would need per-grammar node names |
| `levels` in `Indent` (always one level) | `levels` is 0 when only spaces and tabs lie between the cursor and the closing delimiter and nothing but them comes before the cursor on its line | `ret` before a lone `}` would otherwise indent the `}` one level too deep or split off an empty line |
| `inside` is the match's `@<object>.inside` range | A bracketed inside node (block, field list) gives the text between its brackets without the surrounding whitespace; a match without an inside capture gives none | Helix-style inside with braces deletes them on `m i f d`; `struct S;` has no body |
| Argument around: comma and whitespace after, or before for the last | As planned; the last element also takes a trailing comma, and a cursor on whitespace or a comma takes the smaller of the two candidate ranges | `(a, b,)` and ties on separators need a rule |
| Errors for missing trees listed for text objects | `expand_selection` and `shrink_selection` give the same `no syntax tree for this file` / `the syntax tree is not ready yet` | The plan named no behaviour for them without a tree; silence would look like a dead key |
| Quote pair: nearest quote before and after | As planned, and a cursor on a quote pairs it by the parity of the quotes before it on the line | Without it a cursor on a quote has no defined pair |
| `w` around adds the whitespace after, or before at a line end; `p` around adds the blank lines after | Both fall back to the whitespace / blank lines before whenever none follow (also before punctuation, at the text end) | Same rule for both, matches the line-end case |
| New line's indentation | The spaces and tabs right after the cursor are dropped | Otherwise `ret` in `a|  b` or `{|  }` starts the new line with extra spaces |
| Proptest | The cursor-model proptest of `tests/commands.rs` also runs `m i` / `m a` with plain and unknown characters | Checks plain objects keep the cursor model on odd graphemes |

## Status

Planned 2026-11-05; open questions settled by the maintainer's "make
the best" (plain objects in, patch bump). Approved 2026-11-05
("implement"). Implemented 2026-11-05 as 0.1.28 (untagged): `make ci`
passes. Locus check passed 2026-11-05 (maintainer: "all works
perfect"). Landed.

| Deferred | Why | Where it would go |
|---|---|---|
| Quote objects from the tree (strings across lines, escapes) | Plain line scan covers the common case | With tree-based `match_brackets` |
| Sibling and goto motions (`A-n` / `A-p`, `] f`, `[ f`) | Same queries, separate commands and keys | A follow-up change after S21 |
| `match_brackets` through the tree | Plain-text version works; brackets in strings and comments need the tree | A follow-up change after S21 |
| Counts for text objects | Nth enclosing object; expand already takes a count | When asked for |
| Dedent on typing a closing delimiter, trimming blank-line whitespace, `indent` key | Need typing hooks and editor settings | S26 (auto-pairs) and editor settings |
