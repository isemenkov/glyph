# Change 128 Implementation Plan — More text objects

`m i` / `m a` already select functions, types, arguments, comments,
words, paragraphs, bracket pairs and quotes. This change adds the
objects from nvim-various-textobjs and Helix that fit code editing
best: indentation block, any quote, subword, number, URL, HTML/XML tag,
and the key and value of a pair or assignment. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#text-objects)
and [syntax.md](../../architecture/syntax.md#text-objects-and-indentation).

## Scope recap

In scope. Each new `<c>` works after `m i` and `m a`, in normal and
select mode, with the result rules of the existing objects (forward
range, grapheme bounds, one-grapheme results become the cursor of the
mode). Repeating an object on its own result selects the enclosing one
where nesting exists.

| `<c>` | Object | Inside / around |
|---|---|---|
| `i` | Indentation block: the cursor line's run of lines indented at least as deep as it, blank lines inside included | The run without blank lines at its ends / plus the less-indented line before it (the header) and the line after it when that line starts with a closing bracket or the word `end` |
| `q` | Nearest quote pair of any kind (`"` `'` `` ` ``) around the range on its line, using the rules of the existing quote objects | Between the quotes / with them |
| `s` | Subword: one part of a `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_CASE` or `kebab-case` word. Digits form their own part, and a run of capitals before a capital-plus-lowercase splits before the last one (`HTTPServer` → `HTTP`, `Server`) | The part / with one `_` or `-` after it, else before it, so the word stays valid after a delete |
| `n` | Number literal: decimal, `0x` / `0o` / `0b`, `_` separators, fraction, exponent | The literal without sign and type suffix / with a leading `-` or `+` and a type suffix (`u32`, `f64`, `n`) |
| `u` | URL: `scheme://` followed by non-blank characters up to whitespace, a quote, `<`/`>` or an unbalanced closing bracket. Trailing `.` `,` `;` `:` `!` `?` are left out | The URL / the same |
| `x` | HTML/XML element around the range: the tag scan of surround (`glyph-editor::tag`), nested elements counted | Between the open tag's `>` and the close tag's `<` / the whole element |
| `k` | Key of a key-value pair or the left side of an assignment, binding or field (syntax) | The key / the key with the separator and spaces up to the value (`x = `) |
| `v` | Value of the same pair or assignment (syntax) | The value / with the `,` or `;` after it |

- `i`, `q`, `s`, `n`, `u` and `x` are plain objects. They need no tree
  and work in every file and inside strings and comments.
- `k` and `v` are syntax objects from `textobjects.scm`, using the new
  captures `@key.inside`, `@key.around`, `@value.inside` and
  `@value.around`. Queries cover:
  - Rust: `let` patterns and values, assignments and compound
    assignments, `const` / `static`, struct field initializers and
    field declarations (name / type).
  - JSON and TOML pairs.
  - Every grammar that changes 120–123 have landed when this change
    lands: Go, Python, Lua, PHP, JS/TS, CSS declarations, Vue (through
    injections).

  Without the capture in a language the message is the existing one for
  a missing syntax object.
- **Docs**: `editing-model.md` (text objects table), `syntax.md`
  (captures), `CHANGELOG.md`.

Out of scope:

- The other nvim-various-textobjs objects: column, rest of
  indentation, rest of paragraph, near end of line, visible window,
  last change, notebook cell, emoji, closed fold, diagnostic (`] d`
  selects it), whole buffer (`%`), file path, color code, `[[ ]]`, chain
  member.
- Helix `T` (test) and `e` (entry) objects.
- Jumping to the next or previous object of a kind (Helix `] f`,
  `] t`).

## Sources of truth

- nvim-various-textobjs (github.com/chrisgrieser/nvim-various-textobjs):
  `indentation`, `anyQuote`, `subword`, `number`, `url`, `key`, `value`
  definitions and edge cases.
- Helix text objects (`x` for HTML/XML tags, `m` for any pair) and the
  `textobjects.scm` capture convention.
- Glyph code: `crates/glyph-editor/src/object.rs` (`Object::from_char`,
  `plain`, `quoted`), `tag.rs` (`enclosing`), `motion.rs` (word
  classes), `crates/glyph-syntax/src/object.rs` (`TextObject`,
  `candidate`), `crates/glyph-syntax/queries/*/textobjects.scm`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Which objects | The eight above | The most used and most code-relevant ones. The rest are rare, already covered (`%`, `] d`) or need state Glyph lacks (folds, notebooks) |
| Keys | `i q s n u x k v` | Free in the object table. `q`, `n`, `k` and `v` follow nvim-various-textobjs, `x` follows Helix. `s` (subword) is free, and `S` is avoided because Shift is the stronger form (design rule 3) |
| Indentation around | Header line before, plus the next line only when it is a closer | Includes `}` / `end` in brace and Lua/Ruby-style code, and leaves out Python's next statement, which has the header's indent |
| Key / value | Syntax queries, not regex | Regex guesses at `=` and `:` fail on types, defaults and maps. Queries know the language |
| Tag | Reuse the surround tag scan | Same rules as `m d x`-style tag surround; works without a grammar |
| Version bump | Next patch, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/128-more-text-objects.md` (this file)

Modified:

- `crates/glyph-editor/src/object.rs`, `tag.rs` (if `enclosing` needs
  the inner bounds), `lib.rs`
- `crates/glyph-syntax/src/object.rs` (`TextObject::Key`, `Value`),
  `crates/glyph-syntax/queries/*/textobjects.scm`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `syntax.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Plain objects

1. Indentation, any quote, subword, number and URL scans with unit
   tests per edge case (tabs and spaces, blank lines, acronyms, hex and
   exponent, trailing punctuation and brackets in URLs).
2. Tag object on `tag::enclosing`; nesting with repeat.

## Phase B — Key and value

1. `TextObject::Key` / `Value`, captures, `candidate` rules for around.
2. Queries for Rust, JSON, TOML and every landed grammar, each with
   tests.

## Phase C — Docs

1. Text objects table, captures in `syntax.md`.

## Tests

- `glyph-editor` unit, one per object, for both inside and around:
  - Indentation: Python block, brace block with `}`, Lua block with
    `end`, blank lines inside and at the ends, cursor on a blank line.
  - Quote: nearest of mixed quotes.
  - Subword: `fooBar`, `HTTPServer`, `foo_bar_baz`, `kebab-case`, digits;
    around keeps one separator.
  - Number: `-1.5e3`, `0xFF_u8`, `1_000`, a number ending a word
    (`x1` is not one).
  - URL: in parentheses, with a trailing `.`, in quotes.
  - Tag: nested `div`, self-closing tags skipped, repeat grows.
- `glyph-syntax`: `k` / `v` for each covered language, inside and
  around, smallest-match rule on nested assignments.
- Property test: every result is a forward range on grapheme bounds
  inside the text.

## Definition of done

- The eight objects work after `m i` / `m a`, and the syntax ones in
  every grammar present.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` with an Added entry. Roadmap row
  `done`. `editing-model.md` and `syntax.md` updated.

## Open risks to watch during implementation

- Which grammars exist when this lands depends on 120–123. The plan
  covers the landed ones, and each later grammar change adds `k` / `v`
  captures.
- Indentation with mixed tabs and spaces: compare visual width with the
  tab width, not character counts.
- URL scanning on very long lines: cap the scan as grapheme steps do
  (change 104).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| All scans in `object.rs`; `tag.rs` possibly changed | Indentation, subword, number and URL scans in a new `crates/glyph-editor/src/object_scan.rs`; `code_block.rs` `closes` made crate-visible for the closer line; `tag.rs` unchanged (`Element` already has both tag spans) | Keeps `object.rs` readable; reuses the existing closer rule of indentation blocks |
| `k` / `v` queries for Go, Python, Lua, PHP, JS/TS, CSS, Vue | Rust, JSON and TOML only | Changes 120–123 have not landed; each adds its own `k` / `v` captures (open risk 1) |
| Around `n` adds a leading `-` or `+` | Only when the sign is not a binary operator (`a-1` keeps `-`) | Deleting `a-1`'s number around must not eat the operator |
| Repeat selects the enclosing object | For `q`, `x` and inside `i` when the range is not a cursor; around `i` and around `x` grow by their own rules | A one-grapheme result is a cursor, so it cannot be told from the start position |

## Status

Done in 0.7.10 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Other various-textobjs objects | Rare or covered | A change when asked |
| Next / previous object motions (`] f`) | Not asked | A change when asked |
| Helix `T` and `e` objects | Need queries per language | A change when asked |
