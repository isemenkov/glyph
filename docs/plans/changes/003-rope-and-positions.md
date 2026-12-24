# Change 003 Implementation Plan — Rope and positions

Step S03 of the [implementation plan](../../implementation-plan.md#text-core):
put the document text into a rope in `glyph-core`, add one module that
converts between char indices, line/column, bytes and LSP code units,
and add grapheme boundary helpers over `RopeSlice` so later motions and
deletes never split a visible character. Decides `ropey` 1.x vs 2.x.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md),
[workspace.md](../../architecture/workspace.md),
[testing.md](../../architecture/testing.md).

## Scope recap

In scope:

- `ropey`, `unicode-segmentation` as dependencies of `glyph-core`;
  `proptest` as its dev-dependency.
- `glyph-core::text`: re-export of `Rope` and `RopeSlice`, so other
  crates name the rope through `glyph-core` and do not depend on
  `ropey` directly.
- `glyph-core::position`: char ↔ line/column, char ↔ byte,
  line/column ↔ line/code-unit column in UTF-8, UTF-16 or UTF-32.
  Checked: out-of-range input is an error, never a panic.
- `glyph-core::grapheme`: boundary test, next/previous boundary
  (with a count), snapping a char index to a boundary, all over
  `RopeSlice` chunks with boundaries across chunk edges handled.
- Property tests against a `String` reference model; unit tests for
  the named edge cases.
- `core.md`, `workspace.md`, `testing.md` updated.

Out of scope:

- Selections and change sets: S04.
- Undo tree: S05.
- Large-file numbers and the size limit: K1.
- Display width, tabs, cursor ↔ x mapping: K3 / S09 (rendering).
- Line-ending detection and keeping CRLF on save: S13.
- LSP clamping rules (column past line end, offset inside a surrogate
  pair): S22 decides them on top of the strict conversions here.
- Tree-sitter `Point` (rows count `\n` only): S20.
- `glyph-editor` → `glyph-core` edge: S06, the first code that uses it.

## Sources of truth

- `ropey` 1.6.1 docs: `Rope`, `RopeSlice`, `try_char_to_line`,
  `try_line_to_char`, `try_char_to_byte`, `try_byte_to_char`,
  `try_char_to_utf16_cu`, `try_utf16_cu_to_char`, `chunk_at_char`,
  crate features `simd`, `unicode_lines`, `cr_lines`.
- `unicode-segmentation` 1.13.3 docs: `GraphemeCursor`
  (`is_boundary`, `next_boundary`, `prev_boundary`,
  `provide_context`, `GraphemeIncomplete`).
- [UAX #29](https://www.unicode.org/reports/tr29/) extended grapheme
  clusters (CRLF is one cluster).
- [LSP 3.17 `Position`](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#position):
  line breaks are `\n`, `\r\n`, `\r`; column in the negotiated
  `PositionEncodingKind` (`utf-8`, `utf-16`, `utf-32`).
- Helix `helix-core/src/graphemes.rs` (MPL-2.0): read for the
  chunk-edge algorithm only, nothing copied.
- [Text positions, layout and fonts](../../research/Text%20positions,%20layout%20and%20fonts%20for%20a%20code%20editor.md),
  [Search, picker, grammars and LSP crates](../../research/Search,%20picker,%20grammars%20and%20LSP%20crates.md)
  (unverified input).
- Versions checked on crates.io 2026-11-02: `ropey` 1.6.1 latest stable
  (2.0.0-beta.1 latest pre-release, 2025-08-02); `unicode-segmentation`
  1.13.3 (2026-06-01); `proptest` 1.12.0 (2026-10-10); all
  MIT OR Apache-2.0.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| `ropey` major | 1.6.1 | Stable; 2.x is still beta after a year; char indexing matches `core.md`; `regex-cursor` (S19) needs `^1.6.1`. A move to 2.x later is one change behind the `glyph-core` re-export |
| `ropey` features | `default-features = false`, `features = ["simd", "cr_lines"]` | Default `unicode_lines` also breaks lines at VT, FF, NEL, U+2028, U+2029; LSP counts only `\n`, `\r\n`, `\r`. Same line numbers as the server avoids a translation layer in S22 |
| How others reach the rope | `pub use ropey::{Rope, RopeSlice}` in `glyph-core::text` | One place pins the rope crate; no `ropey` in other manifests |
| Storage unit | Char index (`usize`), as in `core.md` | ropey's native index |
| Line/column type | `LineCol { line: usize, col: usize }`, both 0-based, `col` in chars | Encoding-free; display columns belong to rendering |
| Column range | `char_to_line_col` is total for `0..=len_chars`; `line_col_to_char` accepts `col < line.len_chars()` (line break chars included), and `col == len_chars` on the last line only | A bijection: every char index has exactly one `LineCol` and back, which the round-trip test checks. `line_content_len(line)` (without the break) is there for callers that clamp |
| Encoded columns | `Encoding { Utf8, Utf16, Utf32 }`; `line_col_to_encoded` / `encoded_to_line_col`, column counted in code units of that encoding from line start | Covers LSP's three kinds in one function pair; S22 picks the negotiated one |
| Code unit inside a char | `encoded_to_line_col` errors when the column falls inside a multi-byte or surrogate-pair char | Strict here; clamping is an LSP rule and goes to S22 |
| Byte offsets | `char_to_byte` / `byte_to_char`; a byte inside a char is an error | Tree-sitter edits always land on char starts; an inner byte means a bug upstream |
| Errors | `PositionError` enum (`CharOutOfBounds`, `LineOutOfBounds`, `ColOutOfBounds`, `NotCharBoundary`) with `Display` and `std::error::Error`; ropey `try_*` errors mapped into it | `glyph-core` must not panic on bad input from LSP or Tree-sitter; no `thiserror` (std is enough) |
| API shape | Free functions taking `RopeSlice` (`&Rope` derefs via `.slice(..)`), no wrapper type | Works for whole documents and sub-slices; a `Document` type comes in S06 |
| Grapheme helpers | `is_grapheme_boundary`, `next_grapheme_boundary`, `prev_grapheme_boundary`, `nth_next_grapheme_boundary(n)`, `nth_prev_grapheme_boundary(n)`, `snap_to_grapheme_next` / `snap_to_grapheme_prev`; char indices in and out; clamp at `0` and `len_chars` | Exactly what S07 motions and deletes need; clamping at the ends is the motion behaviour, not an error |
| Chunk edges | `GraphemeCursor` over byte offsets, fed one ropey chunk at a time; `PrevChunk` / `NextChunk` / `PreContext` answered from neighbouring chunks | Avoids copying the line into a `String`; works on single-line huge files |
| Property test model | `String` plus `unicode-segmentation` over the whole string as the reference; ropes built by many small inserts so chunk edges fall inside clusters | Inserting builds small, uneven chunks; a rope from one `&str` may never split a cluster |
| Generated text | Weighted alphabet: ASCII letters, `\n`, `\r\n`, lone `\r`, combining marks (U+0301), ZWJ emoji (👩‍💻), regional indicator pairs, CJK, astral chars (𝄞), NEL / U+2028 (must not break lines) | Every class that differs between char, byte, UTF-16 and grapheme counts |
| Proptest regressions | `proptest-regressions/` files committed | Failures found once are replayed by every `make test` |
| Version bump | Patch, `0.1.2` → `0.1.3`, untagged | New backwards-compatible code before 1.0; maintainer has not asked for a tag |

## Files created / modified

Created:

- `crates/glyph-core/src/text.rs`
- `crates/glyph-core/src/position.rs`
- `crates/glyph-core/src/grapheme.rs`
- `crates/glyph-core/tests/` property tests (`position.rs`,
  `grapheme.rs`, shared `common/mod.rs` with the text strategy)
- `docs/plans/changes/003-rope-and-positions.md` (this file)

Modified:

- `Cargo.toml`: `ropey`, `unicode-segmentation`, `proptest` in
  `[workspace.dependencies]`; version `0.1.3`.
- `crates/glyph-core/Cargo.toml`: dependencies and dev-dependency.
- `crates/glyph-core/src/lib.rs`: modules and re-exports.
- `Cargo.lock`
- `docs/architecture/core.md`: ropey 1.x decided and why, line break
  set, positions and grapheme modules, open question closed.
- `docs/architecture/workspace.md`: three dependency rows with why;
  removed from the candidates list.
- `docs/architecture/testing.md`: generated-text classes and the
  chunk-edge rope construction under `glyph-core`.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.3` section.

## Phase A — Dependencies and rope

1. Workspace dependencies with explicit versions; `glyph-core`
   manifest; version `0.1.3`.
2. `text.rs` with the re-export; `lib.rs` modules.
3. `make build`, `make lint`, `docker compose run --rm dev cargo deny
   check`.

## Phase B — Positions

1. `PositionError`, `LineCol`, `Encoding`.
2. `char_to_line_col`, `line_col_to_char`, `line_content_len`,
   `char_to_byte`, `byte_to_char`, `line_col_to_encoded`,
   `encoded_to_line_col`.
3. Unit and property tests (see Tests). `make test`.

## Phase C — Graphemes

1. Chunk-fed `GraphemeCursor` driver (private), then the public
   helpers.
2. Unit and property tests. `make test`.

## Phase D — Docs and checks

1. `core.md`, `workspace.md`, `testing.md`; `CHANGELOG.md`, plan
   status, roadmap row; relative links checked.
2. `df -h /`, `make ci`.
3. Diff mutation run (after approval), missed mutants get tests here.
4. Clear the incremental cache.

## Tests

Unit tests in `glyph-core` (`#[cfg(test)]`):

- Empty rope: `0` ↔ `(0, 0)`; every other input an error.
- Line breaks: `a\nb`, `a\r\nb`, `a\rb` give two lines; NEL, U+2028,
  VT, FF give one; trailing `\n` gives an empty last line.
- Column rules: col at a line break char is valid; col past it errors;
  `col == len` valid only on the last line.
- Encoded: `𝄞` is 4 / 2 / 1 units in UTF-8 / 16 / 32; `é` 2 / 1 / 1;
  column inside `𝄞` errors in UTF-8 and UTF-16.
- Bytes: byte inside `é` errors; `len_bytes` maps to `len_chars`.
- Graphemes: `e` + U+0301, 👩‍💻, 🇺🇦, `\r\n` are each one step;
  `nth_*` clamps at both ends; snap keeps a boundary unchanged.
- Chunk edge: a rope where a ZWJ sequence and a CRLF straddle chunks
  (built by inserts, chunk layout checked in the test).

Property tests (`proptest`, `crates/glyph-core/tests/`):

- `char → line/col → char` and `char → byte → char` identity for every
  index, and against the `String` model's own counts.
- `line/col → encoded → line/col` identity for all three encodings;
  encoded column equals the model's code-unit count.
- Line count and line starts equal the model's split on `\n`, `\r\n`,
  `\r`.
- `is_grapheme_boundary` agrees with `grapheme_indices` on the model
  at every char index; `next` / `prev` walk the same boundary list in
  both directions; snapped indices are boundaries.
- `rope.clone()` then edits on one leave the other equal to the model.

Checks:

- `make ci` passes (`df -h /` first).
- Diff mutation run: this change adds modules to a pure crate
  (`git diff master > mutants.diff`,
  `make mutants ARGS="--in-diff mutants.diff"`), after approval.

## Definition of done

- `glyph-core` exposes `Rope`, `RopeSlice`, the position conversions
  and the grapheme helpers; no panics on out-of-range input.
- All listed unit and property tests pass; diff mutation run has no
  missed mutants (or each is excluded with a reason).
- `core.md`, `workspace.md`, `testing.md` updated.
- Root `Cargo.toml` version `0.1.3`; `CHANGELOG.md` has
  `## [0.1.3] - <date> (untagged)` with an `Added` entry for the text
  core.
- `make ci` green; `cargo deny` passes; incremental cache cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- `proptest` pulls `rand`, `rusty-fork`, `tempfile`, `regex-syntax`;
  `cargo deny` may warn on duplicate versions or need a license added.
  Check before writing tests; a new license in `deny.toml` is noted
  under Deviations.
- `cr_lines` without `unicode_lines`: confirm in ropey 1.6.1 that this
  combination counts lone `\r` and not NEL; the unit tests above fail
  otherwise.
- `GraphemeCursor` needs pre-context for some rules (regional
  indicators, emoji ZWJ); the driver must loop on
  `GraphemeIncomplete::PreContext`, not assume one chunk back is
  enough.
- Property tests on long ropes can be slow under `make mutants`; keep
  case counts modest (`PROPTEST_CASES` default 256) and string lengths
  bounded, and check the mutants nextest profile timeout.
- Tree-sitter rows count only `\n`, so a lone `\r` gives different line
  numbers there. Not this change; noted in `core.md` for S20.
- Full mutation run: `Last run:` in `testing.md` says never because no
  pure crate had code. After this change one has; the diff run here is
  not a full run, so the next session start will report a full run as
  due.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Ropes "built by many small inserts" give small, uneven chunks | Still built by inserts, plus `ropey` feature `small_chunks` (9-byte chunks) on the `glyph-core` dev-dependency | `ropey` leaves hold ~1 KB and split only on overflow, so short generated texts were one chunk and chunk-edge code never ran. Release builds keep default chunks. Approved by the maintainer |
| Unit test with a CRLF straddling a chunk edge | Dropped; `crlf_stays_one_step_in_small_chunks` checks `\r\n` is one line break and one grapheme step in small-chunk ropes | `ropey` never splits `\r\n` across chunks (`crlf::find_good_split`); a split one is an invalid rope. Approved by the maintainer |
| `PositionError` with four variants | Fifth variant `ByteOutOfBounds` | A byte offset past the end is not a char index error; `byte_to_char` reports it with the byte length |
| `ropey` `try_*` errors mapped into `PositionError` | Bounds checked in `position` before calling the plain `ropey` methods | Errors carry the line and column, which `ropey` errors do not; no unreachable mapping arms |
| One `GraphemeCursor` fed chunk after chunk | No cursor crosses a chunk edge or outlives one step; at an edge the edge is tested with a fresh cursor and stepping restarts there | `unicode-segmentation` 1.13.3 counts regional indicators (and InCB linkers) twice when a carried cursor asks for pre-context at a chunk start, splitting flags (found by the chunk-edge unit test) |
| Alphabet as listed | Also lone ZWJ, lone regional indicator, VT / FF, a Devanagari conjunct (InCB) | Exercise the cursor states the upstream bug lives in |
| Property tests as listed | Also boundaries and walking on sub-slices starting inside a cluster | Sub-slice starts are treated as boundaries; checks chunk offsets relative to the slice |
| `proptest-regressions/` committed | None exist yet | No property test has failed |

## Status

Implemented 2026-11-02, version 0.1.3 (untagged). `make ci` green
(56 tests), `cargo deny` clean. Not landed: the diff mutation run was
postponed by the maintainer.

| Deferred | Why | Where it would go |
|---|---|---|
| Diff mutation run over this change | Postponed by the maintainer | This change, before the row is marked `landed` |
| Report the `unicode-segmentation` cursor bug upstream | Outside the repository | unicode-rs/unicode-segmentation issue; drop the workaround once fixed |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
