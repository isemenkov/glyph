# Change 040 Implementation Plan — Auto-pairs

Step S26 of the [implementation plan](../../implementation-plan.md#phase-3--polish):
typing an opening bracket or quote in insert mode also inserts its
closing partner with the cursor between them; typing a closing
character in front of the same character steps over it; backspace
between an empty pair deletes both; `ret` between a pair opens an
indented line between them also in files without a syntax tree. Typing
a closing bracket as the first thing on a line moves it to the
indentation of the line holding its opening bracket, the part change
[033](033-syntax-text-objects.md#status) deferred here. On by default,
`auto-pairs = false` in `config.toml` turns pairing off, and
`[[language]]` can turn it off or give its own pairs.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md)
(typing through `insert_text`, insert-mode gaps, undo merging,
indentation), change [033](033-syntax-text-objects.md) (`line_break`,
`indent_for_newline`, `closing_on_next`), change
[028](028-motions.md) (`matching_bracket`) and
[config.md](../../architecture/config.md) (`config.toml`,
`languages.toml`).

## Scope recap

In scope:

- **`glyph-config`**:
  - `config.toml` key `auto-pairs`: `true` / `false`, default `true`.
    `Config::auto_pairs: bool`.
  - `[[language]]` key `auto-pairs`: `false`, or a table of opening to
    closing character (`auto-pairs = { "(" = ")", "<" = ">" }`), each
    key and value exactly one character. Absent: the global setting
    with the default pairs. Errors with file and line for a key or
    value that is not one character, an empty table, `true` (only
    `false` or a table), or one character opening two pairs.
    `Language::auto_pairs: Option<Pairs>` where `Pairs` is a
    `Vec<(char, char)>` in file order (`None` = default pairs,
    `Some(empty)` = off).
  - Default pairs: `(` `)`, `[` `]`, `{` `}`, `"` `"`, `'` `'`,
    `` ` `` `` ` ``. Built-in `rust` overrides with the same set
    without `'` (lifetimes `&'a`, `<'a>`, `'static` are typed far more
    often than char literals, and rule 3 cannot tell them apart);
    `json` and `toml` keep the defaults.
- **`glyph-editor`, new `pairs` module** (pure, no I/O):
  - `pairs_for(editor settings, document language) -> &[(char, char)]`.
  - Decision per cursor for one typed character `c` at gap `pos`, with
    `prev` the grapheme before and `next` the grapheme after:
    1. `c` closes a pair and `next == c`: move over `next`, insert
       nothing.
    2. `c` opens a pair with a different closer: insert `c` and its
       closer, cursor between, when `next` is end of text, whitespace,
       a line break or any closer of the pair set; else plain `c`.
    3. `c` opens and closes (a quote): insert the pair when `prev` is
       not alphanumeric, not `_`, not the same quote, and `next` is as
       in rule 2; else plain `c` (so `don't`, `a'`, `''|` stay plain).
    4. Else plain `c`.
    Only typed text that is exactly one `char` is checked; longer text
    (input method commits, `insert_register`, pastes) goes in as is.
  - Backspace rule: `delete_char_backward` at a gap whose `prev` opens
    a pair and whose `next` is that pair's closer deletes both.
  - Newline rule: `insert_newline` at a gap between an opener and its
    closer (directly, spaces and tabs between allowed) with no syntax
    indent found: the closer goes on its own line at the cursor line's
    indentation and the cursor on a new line between, one indent unit
    deeper. With syntax, `indent_for_newline` keeps deciding as now.
  - Dedent on a closing bracket: typing `)` `]` `}` (of the pair set)
    when only spaces and tabs precede the cursor on its line, and rule
    1 does not apply: the line's leading whitespace becomes that of
    the line holding the matching opener (`matching_bracket` from the
    inserted closer, limited as `match_brackets`). No opener found:
    plain insert. Only while pairs are on, so `auto-pairs = false`
    turns every typing hook off.
- **`Editor::type_text`**: builds one transaction from the per-cursor
  decisions (edit plus the cursor's place after it), applied unsealed
  so it merges with the typing around it as now; multiple cursors each
  decide on their own. `delete_char_backward` and `insert_newline` use
  the same decisions. `Editor::set_auto_pairs(bool)`, set by the binary
  from `Config` like `set_primary_selection`.
- **Docs**: `editing-model.md` (typing, backspace, newline rules),
  `config.md` (both keys), `CHANGELOG.md`.

Out of scope:

- Syntax-aware pairing (no pair inside strings or comments): needs a
  highlight lookup at the cursor; plain rules first, like Helix.
- Surrounding a selection by typing an opener: insert-mode ranges are
  gaps in Glyph, so there is no selection to wrap; S27 (surround)
  covers it.
- Multi-character pairs (`/*` `*/`, HTML tags).
- Trimming whitespace left on a blank line when leaving it, and an
  `indent` key (both deferred by 033): need editor settings and a hook
  on cursor moves, not typing.
- Config reload: `auto-pairs` is read at start like every key until
  S34.

## Sources of truth

- Helix's auto-pairs behaviour (`helix-core/src/auto_pairs.rs`, MPL-2.0)
  as the reference for rules 1–4 and the backspace rule: behaviour
  only, no code copied, so the repository stays MIT.
- Helix `languages.toml` `auto-pairs` key shape (`false` or a table)
  for the per-language override.
- [editing-model.md](../../architecture/editing-model.md): insert-mode
  gaps, `insert_text`, undo merging, indentation.
- `crates/glyph-editor/src/indent.rs` (`line_break`),
  `crates/glyph-editor/src/motion.rs` (`matching_bracket`),
  `crates/glyph-editor/src/commands.rs` (`cursor_transaction`,
  `line_breaks`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the rules live | New `glyph-editor::pairs` module returning per-cursor `(Edit, cursor offset)`; `type_text`, `delete_char_backward`, `insert_newline` call it | Pure and testable without a window; one place for the rules |
| Default | On, with `( [ { " ' \`` | Scope lists auto-pairs as a Should; Helix default; off is one line |
| Opening condition | Next grapheme is end, whitespace, line break or a closer | Avoids `(|foo` becoming `()foo` when wrapping existing text by hand |
| Quote condition | Previous not alphanumeric, `_` or the same quote | Keeps `don't`, `x'`, and typing the second quote of `''` by hand |
| Step over | Any closer equal to the next grapheme, inserted by auto-pairs or not | No bookkeeping of which closers were auto-inserted; same as Helix. Typing `)` before an existing `)` you meant to add needs `C-r` or a second `)` in front |
| Multi-character text | Not paired | Input method commits and register inserts must arrive unchanged |
| Per-language override | `[[language]] auto-pairs = false \| { … }` replacing the set | Rust lifetimes, Lisp `'`, HTML `<`: the user picks; table of single chars keeps the rules simple |
| Dedent on closer | In this change, only with pairs on | 033 deferred it to S26; shares the typing hook and the pair set, so the closers it knows are the ones the language pairs; `matching_bracket` works without a tree, so plain files get it too |
| `'` in Rust | Built-in `rust` entry drops `'` from its pairs | A quote rule on the previous character cannot tell `&'a` from `'x'`; a stray `'` closer after every lifetime is worse than typing the closing `'` of a char literal. A user `[[language]]` entry restores it |
| Newline between pair without syntax | Split like `closing_on_next` | Plain-text files get the `{|}` → block shape syntax files already have |
| Undo | One step with the surrounding typing (unsealed) | Same as typing a character now; `u` after `(abc` removes `(abc)` together |
| Version | 0.2.0, minor, untagged | Typing `(` `[` `{` and quotes in insert mode now inserts two characters by default: a changed default behaviour users rely on, breaking by process.md before 1.0. Stays 0.2.0 if 029 or 030 land first with their patches |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.0 |
| `crates/glyph-config/src/config.rs` | `auto-pairs` key, `Config::auto_pairs`, tests |
| `crates/glyph-config/src/languages.rs` | `auto-pairs` in `[[language]]`, `Pairs`, errors, tests |
| `crates/glyph-config/src/lib.rs` | Export `Pairs`, `DEFAULT_PAIRS` |
| `crates/glyph-config/src/default_languages.toml` | `rust` gets `auto-pairs` without `'` |
| `crates/glyph-editor/src/pairs.rs` | New: rules for typing, backspace, newline, dedent; unit tests |
| `crates/glyph-editor/src/lib.rs` | `mod pairs` |
| `crates/glyph-editor/src/editor.rs` | `auto_pairs` field, `set_auto_pairs`, `type_text` through `pairs`, pairs of the focused document's language |
| `crates/glyph-editor/src/commands.rs` | `delete_char_backward`, `insert_newline` through `pairs` |
| `crates/glyph-editor/src/indent.rs` | `line_break` takes the plain-text pair split |
| `crates/glyph-editor/tests/pairs.rs` | New: text + selections + keys → text + selections |
| `crates/glyph/src/app.rs` | `editor.set_auto_pairs(config.auto_pairs)` |
| `docs/architecture/editing-model.md`, `docs/architecture/config.md` | Rules and keys |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Config keys

`auto-pairs` in `config.toml` and `[[language]]`, `Pairs`, defaults,
errors with spans; tests.

## Phase B — Pair rules

`pairs` module: typing rules 1–4, backspace, newline split, dedent on
closer, as pure functions over `RopeSlice` and a gap; unit tests.

## Phase C — Editor wiring

`type_text`, `delete_char_backward`, `insert_newline` use the rules;
`set_auto_pairs`; pairs looked up from the document's language;
binary sets the flag. Integration tests in `tests/pairs.rs`.

## Phase D — Docs and release

Architecture files, changelog, version, roadmap row, plan status.

## Tests

- `glyph-config`: `auto-pairs = false` / `true` / wrong type in
  `config.toml`; `[[language]]` with `false`, a table, `true`
  (error), a two-character key or value (error, file and line), an
  empty table (error), a duplicate opener (error); built-in `json` and
  `toml` get `None`, `rust` the set without `'`; a user `rust` entry
  replaces the built-in one's pairs.
- `pairs` unit tests: each rule with next = end, space, line break,
  closer, letter; quotes after a letter, `_`, the same quote, a space,
  line start; step over `)` `]` `}` and quotes; non-ASCII graphemes
  around the cursor (`é`, ZWJ emoji) and CRLF; backspace in `(|)`,
  `"|"`, `(|x)` (one char), `|()` (nothing special); newline in
  `{|}`, `{  |  }`, `(|)` without syntax; dedent `}` on a blank
  indented line under a deeper block, on a line with text before the
  cursor (no dedent), with no matching opener, tab indentation.
- `tests/pairs.rs` through `Editor`: multiple cursors each deciding on
  their own (one pairs, one steps over) in one transaction; one undo
  removes the typed run with its closers; `auto-pairs = false` and a
  language with `false` type plain characters; a language table with
  `<` `>` pairs `<` and not `'`; a two-character `insert_text` goes in
  unchanged; `insert_register` unchanged; read-only document refuses
  as before; syntax file `{|}` + `ret` unchanged from 033.
- Proptest in `tests/commands.rs`: typing random characters from the
  pair set and backspace in insert mode keeps every cursor a gap on a
  grapheme boundary and the text equal to a reference model of the
  rules.

## Definition of done

- Rules, config keys and wiring as in the scope; tests above pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `editing-model.md` and `config.md` describe the rules and keys.
- Version `0.2.0` in `Cargo.toml`; `## [0.2.0] - <date> (untagged)` on
  top of `CHANGELOG.md` with an **Added** entry for auto-pairs and the
  config keys and a **Changed** entry starting with **Breaking:** for
  the new default typing behaviour.
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- Per-cursor edits that touch neighbours: two cursors in `(|)(|)`
  stepping over and deleting must not produce overlapping edits;
  `ChangeSet::from_edits` rejects overlaps, so sort and merge by
  position as `line_breaks` does.
- Dedent edits replace text before the cursor while another cursor may
  sit on the same line: dedup cursors per line for the dedent part.
- Other languages with `'` that is not a quote (Lisp, OCaml type
  variables) are not built in yet; when one is added, its entry decides
  its pairs.
- The proptest reference model must not just restate the
  implementation; keep it to the four rules written plainly.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| An error for one character opening two pairs | No own check; TOML rejects the repeated key (`"(" = ")"` twice) before Glyph sees it, and a test pins that it is an error | Keys of one table are unique in TOML, so the check could never fire |
| `Pairs` in file order | The toml crate hands tables over sorted by key; the entries are put back in file order by their key spans | No `preserve_order` feature (and its `indexmap` dependency) needed |
| A value of the wrong type in the table reported under `language.auto-pairs` | Reported under the key, e.g. `language.auto-pairs.(: invalid type: integer `1`, expected a string` | The key path lookup finds the inner key; more precise |
| `line_break(doc, pos)` | `line_break(doc, pos, pairs)`; the cursor offset it returns counts from the edit's start, which is before `pos` when the spaces before the cursor of a split pair are dropped | The plain-text split replaces the blanks on both sides of the cursor |
| One proptest comparing every cursor with a model | Two: one cursor over ASCII text against the written-out rules, and several cursors over random text (clusters, CRLF) checking the gap and boundary invariants and undo | A model for several cursors would restate the overlap fallback of the implementation |
| Docs: `editing-model.md`, `config.md` | Also `testing.md` (the new tests) | The test table lists every test file |

## Status

Planned 2026-11-05, open questions settled 2026-11-05, approved and
implemented 2026-11-05 as 0.2.0 (untagged); `make ci` passes. Check on
Locus pending.

| Deferred | Why | Where it would go |
|---|---|---|
| Syntax-aware pairing (strings, comments; `'` for Rust char literals) | Needs a highlight lookup at the cursor | Follow-up change when the plain rules annoy |
| Wrapping a selection by typing an opener | Insert mode has gaps only | Done: `m s` wraps each range (change [041](041-surround.md)) |
| Multi-character pairs, tags | Rules above are per character | Follow-up change when asked |
| Trimming blank-line whitespace, `indent` key | Need a cursor-move hook and editor settings | Editor settings change |
| Reload of `auto-pairs` | Config read at start | S34 |
