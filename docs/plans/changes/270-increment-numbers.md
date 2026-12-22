# Change 270 Implementation Plan — Increment and decrement numbers

`C-a` adds the count (1 by default) to the number at each range and
`C-x` subtracts it, keeping the number's form: hex, octal and binary
prefixes, letter case, leading zeros and `_` separators.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[editing-model.md](../../architecture/editing-model.md#built-in-commands).

## Scope recap

- `increment` (`C-a`), `decrement` (`C-x`): for each range, the integer
  it touches, else the first one after it on the same line. Decimal
  with an optional `-`; `0x`, `0o`, `0b` with their digits.
- The form stays: `0x0f` + 1 is `0x10`, `0xFF` stays upper case,
  `007` + 1 is `008`, `1_000` − 1 is `999` with separators placed again
  every three digits as before.
- Overflow saturates at `i128` limits. The range selects the new
  number. One undo step. Read-only refused.

Out of scope: floats, dates, booleans and per-selection sequences
(`1 2 3` across cursors).

## Sources of truth

- Vim `CTRL-A` / `CTRL-X` (`nrformats`), Helix `increment`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `C-a`, `C-x` in `[normal]` | Free in normal mode; Vim's and Helix's keys |
| Finding the number | Touched, else the next on the line | Vim's rule, works from a cursor anywhere before it |
| Hex with a leading `-` | The `-` is not part of it | Hex literals are unsigned in most languages |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/edit/number.rs` (new, pure scan and format),
  `src/edit.rs`, `src/commands.rs` (registry),
  `crates/glyph-config/src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`, `code-map.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Scan and format

Pure functions with unit and property tests (format(parse(n)) keeps
the text for every form).

## Phase B — Commands and keys

The commands, registry, keys and docs.

## Tests

- `9` → `10`, `-1` → `0`, `0x0f` → `0x10`, `0b11` → `0b100`, `007` →
  `008`, `1_000` − 1 → `999`, `10` with count 5 → `15`.
- Cursor before a number on the line finds it; no number leaves the
  text and says so in the status bar.
- Several cursors; `i128` limit saturates.
- `cargo nextest run -p glyph-editor -p glyph-config` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- `C-a` / `C-x` change numbers as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `C-x` may be caught by a clipboard binding in some setups; check the
  window gets it.
- Words like `v2` or `x86`: the digits count as a number, as in Vim.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Decimal with an optional `-` | A `-` after a word, `)` or `]` is not a sign | `2026-12` and `a-1` would otherwise count the wrong way |
| Overflow saturates at the `i128` limits | Hex, octal and binary also stop at 0, and a number too large for `i128` stays | Prefixed numbers have no sign; a larger value cannot be read |
| Separators every three digits | They go on at the number's own group size; a decimal's `_` counts only between groups of three and outside a word | `0xffff_ffff` groups by four; the `_` in `test_1_200` belongs to the name |
| Not named | Ranges sharing a number change it once; the mode stays; insert mode does nothing; at a limit the status bar says so | One edit per number; insert mode as `replace_char`; a key that does nothing should say why |
| Tests in `glyph-editor` and `glyph-config` | A new `crates/glyph-editor/tests/numbers.rs`; also the binding counts in `tests/keymap.rs`, the list in `tests/commands.rs` and the count in three `glyph-ui` palette snapshots (256 to 258) | The behaviour goes through keys and undo; every command and binding is counted there |

## Status

Done 2026-12-22, 0.13.41 (untagged). `cargo nextest run -p glyph-editor
-p glyph-config -p glyph-ui` passes in the dev container and `make lint`
is clean. By the code, the window hands `C-x` to the keymap like any
other key; not tried in the GUI. The full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| None | | |
