# Change 228 Implementation Plan — Missed mutants of the 2026-11-30 run: glyph-sql

The full mutation run of 2026-11-30 (run 46418282178, commit `9c41789`)
missed 309 mutants; this change handles the 30 in `glyph-sql`, the
same way as [change 227](227-missed-mutants-2026-11-30-core.md): kill
each with a test (**T**), remove the redundant code (**R**), or exclude
an equivalent one with its reason (**E**).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| File | Missed | Functions |
|---|---|---|
| `lexer.rs` | 18 | `number` 5, `mysql` 4, `dollar` 3, `after_char` 2, `postgres_operator`, `sqlite_variable`, `delimiter_command`, `mysql_operator` 1 each |
| `danger.rs` | 6 | `danger` 2, `level` 4 |
| `split.rs` | 5 | `statement_at` 1, `statements_in` 2, `Postgres::word` 1, `Sqlite::ends` 1 |
| `postgres.rs` | 1 | `action` |

Out of scope: other crates (changes 227, 229–231) and unviable mutants.

## Sources of truth

- `mutants.out` of run 46418282178 (`missed.txt`, `diff/`).
- The dialect grammars the lexer follows: PostgreSQL dollar quoting and
  operators, MySQL executable comments (`/*! … */`) and `DELIMITER`,
  SQLite variables and triggers.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T** in the existing `tests/lexer.rs`, `danger.rs`, `split.rs`, `action.rs` | Topic files exist; the lexer tests compare token lists. |
| Unreachable guards | **R** when a branch only repeats what the code after it does | Change 085 rule: code no input can steer is noise. |
| Version | Next patch, untagged | Tests and behaviour-neutral simplifications. |

## Classification

| Mutant | Action | Test or reason |
|---|---|---|
| `lexer.rs:263` `after_char` `&` → `\|` / `^` (2) | T | A multi-byte char where the lexer steps over one char (an unknown char, `é` after a number): the token ends on a char boundary |
| `lexer.rs:291`–`293` `number` (5) | T | `0x1F`, `0b1`, `0e5`, `1e5`, `0_1`, `0` at the end of the text, `0Ex` |
| `lexer.rs:347` `dollar` `+` → `*` | T, else E | `$1` not at byte 0; E if the skip from `$` ends at the same place |
| `lexer.rs:348` `dollar` guard → true | R | With any byte the tag scan stops at once and returns the same `Other` token; the match becomes a digit check and the tag scan |
| `lexer.rs:356` `dollar` `+` → `*` | T | Empty dollar-quoted body `$$$$` followed by more text |
| `lexer.rs:372` `postgres_operator` `+` → `*` | E | An operator never starts with `--` or `/*` (those start comments), so including `start` finds nothing |
| `lexer.rs:424` `sqlite_variable` `+=` → `*=` | T | `$a::b::c` not at byte 0 |
| `lexer.rs:457` `mysql` guard `!self.executable` → true | T | `/*!` inside an executable comment is a comment, not a nested one |
| `lexer.rs:466` `mysql` guards → true / false, `+` → `*` (3) | T | `.5` is a number, `a.b` keeps `.` as other, ` .5` after other text |
| `lexer.rs:503` `delimiter_command` `\|\|` → `&&` | T | `DELIMITER` inside an executable comment, and not at a statement start |
| `lexer.rs:567` `mysql_operator` guard → false | T | A lone `:` is other, `:=` an operator |
| `danger.rs:47` `danger` `&&` → `\|\|` | T | `GRANT DROP ON t TO u` is not an `ALTER … DROP` |
| `danger.rs:67` `danger` `+` → `*` | E | `rest` then starts with the `UPDATE`/`DELETE` word itself, which is no `WHERE` at depth 0: the same answer |
| `danger.rs:89`–`91` `level` (4) | T | `ALTER TABLE t ADD c int DEFAULT (1), DROP d`: the drop after a closed paren is found; `DELETE FROM t WHERE (a) = 1` |
| `split.rs:56` `statement_at` `<` → `<=` | T, else E | Cursor exactly at a statement's end with the next one right after |
| `split.rs:87` `statements_in` `+` → `-` (2) | T | A selection starting in the space before a statement |
| `split.rs:158` `Postgres::word` guard → true | T, else E | `CREATE OR ALTER FUNCTION` (not PostgreSQL) is not a routine body; E if the splitter treats both alike |
| `split.rs:205` `Sqlite::ends` guard → true | T | Trigger body `BEGIN SELECT 1; SELECT 2; END;`: the trigger is one statement |
| `postgres.rs:53` `action` `&&` → `\|\|` | T | `SELECT ALL x` is no `DEALLOCATE` |

## Files created / modified

- Tests: `crates/glyph-sql/tests/lexer.rs`, `danger.rs`, `split.rs`,
  `action.rs`.
- **R**: `crates/glyph-sql/src/lexer.rs` (`dollar`).
- `.cargo/mutants.toml`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`,
  `docs/roadmap.md`.

## Phase A — lexer.rs

Tests and the `dollar` simplification; each **T** test checked with its
mutant's patch applied, then reverted.

## Phase B — danger.rs, split.rs, postgres.rs

Tests, checked the same way.

## Phase C — Exclusions, version

Exclusions checked against `cargo mutants --list -p glyph-sql`; version,
changelog.

## Tests

- Each **T** test fails with its mutant and passes without it.
- `docker compose run --rm dev cargo nextest run -p glyph-sql`, then
  `make lint`; the full check is left to `CI`.

## Definition of done

- All 30 mutants handled or in `Deviations`; next patch in `Cargo.toml`,
  `CHANGELOG.md` section (untagged); roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- The `dollar` simplification must keep `$` at the end of the text a
  lone `Other` token; the lexer's oracle tests cover it.
- Verdicts marked "T, else E" are settled per mutant; changes go in
  `Deviations`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| A rerun over the touched files to confirm the kills | Mutation runs start only when the maintainer asks | `Mutants` scope `diff`, on request |
