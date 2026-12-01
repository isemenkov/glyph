# Change 229 Implementation Plan — Missed mutants of the 2026-11-30 run: glyph-remote, glyph-db-protocol, glyph-lsp, glyph-config

The full mutation run of 2026-11-30 (run 46418282178, commit `9c41789`)
missed 309 mutants; this change handles the 49 in the four protocol and
config crates, the same way as [change 227](227-missed-mutants-2026-11-30-core.md):
kill each with a test (**T**), remove the redundant code (**R**), or
exclude an equivalent one with its reason (**E**).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#mutation-testing).

## Scope recap

| Crate | Missed | Files |
|---|---|---|
| `glyph-remote` | 25 | `framer.rs` 11, `sftp.rs` 8, `target.rs` 5, `ssh_config.rs` 1 |
| `glyph-db-protocol` | 17 | `framer.rs` 10, `message.rs` 5, `answer.rs` 2 |
| `glyph-lsp` | 4 | `client.rs` 3, `file_ops.rs` 1 |
| `glyph-config` | 3 | `theme.rs` 2, `languages.rs` 1 |

Out of scope: other crates (227, 228, 230, 231). Also out: the run's
memory-limit kills in `glyph-remote` `Framer::next_packet` and
`glyph-lsp` `Framer::next` (mutants returning `Some` forever, so the
reading loop never ends). Tests catch them; only the run's memory
suffers (deferral table).

## Sources of truth

- `mutants.out` of run 46418282178 (`missed.txt`, `diff/`).
- SFTP draft 13 (file type bits, `SSH_FXP_VERSION` extensions); OpenSSH
  `ssh_config(5)` comment and blank-line rules.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Default action | **T** | Change 085 rule. |
| Framer buffer compaction | **T** with a unit test inside `framer.rs` reading the private buffer: after many frames are read the buffer holds less than one frame's worth more than unread bytes | Compaction keeps memory bounded on long sessions; only an in-module test can see it. |
| The `start > 0 &&` check in remote `Framer::feed` and the whole clear in both `feed`s | **R**: remove the clear | `next_packet`/`next_frame` already compacts whenever `start` reaches the buffer's end (`start > len / 2`), so `feed` never finds `start == len > 0`; the branch is dead. |
| Wiping growth in db `Framer::feed`, `Drop` | **E** | They zero memory being freed; no API, test or safe read observes freed memory. |
| Limits (`MAX_PACKET`, `PAGE_WEIGHT`, `ROW_WEIGHT`, `ERROR_LIMIT`) | Tests at the boundary with literal values | Change 085 rule. |
| `\|` → `^` on disjoint bits (`high << 4 \| low`, `u32 << 32 \| u32`) | **E** | The operands share no bits. |
| Version | Next patch, untagged | Tests, exclusions, dead code removed. |

## Classification

### glyph-remote

| Mutant | Action | Test or reason |
|---|---|---|
| `framer.rs:6` `MAX_PACKET` `*` → `+` (2) | T | A length of 4194304 waits for its body; 4194305 is `TooLarge` |
| `framer.rs:18` `FrameError` `Display` | T | The texts of `TooLarge` and `Empty` |
| `framer.rs:43` `Framer::feed` `>` → `==` / `<` / `>=` (3) | R | The clear is dead (decision above) |
| `framer.rs:73` `next_packet` `>` → `==` / `<` / `>=`, `/` → `%` / `*` (5) | T | Compaction test; `>=` and `%` E if the buffer bound holds with them |
| `sftp.rs:63` `OpenFlags::with` `\|` → `^` | T | `READ.with(READ) == READ` |
| `sftp.rs:95`, `:100` `is_dir`, `is_symlink` → true (2) | T | A regular file's attributes are neither |
| `sftp.rs:319` `DecodeError` `Display` | T | Each variant's text |
| `sftp.rs:429` `Reader::u64` `\|` → `^` | E | Disjoint bits |
| `sftp.rs:528`, `:529` `decode_version` guards (3) | T | A version packet with only `fsync`, only `limits`, and with an unknown extension |
| `ssh_config.rs:40` `keyword` `\|\|` → `&&` | T | A blank line and a `#` comment line give no keyword |
| `target.rs:29` `TargetPath::resolve` guard → false | T, else E | `~` resolves to the home itself, its bytes without a trailing `/`; E if every caller only compares paths |
| `target.rs:60` `TargetError` `Display` | T | Each variant's text |
| `target.rs:124` `with_path` field `path` | T | The new path is kept |
| `target.rs:149` `Target` `Display` guard → false | T | A target at the home prints no `/~/` |
| `target.rs:255` `parse_port` `\|\|` → `&&` | T | `host:+1` is a bad port (`u16` parsing takes `+1`) |

### glyph-db-protocol

| Mutant | Action | Test or reason |
|---|---|---|
| `framer.rs:25` `FrameError` `Display` | T | Texts |
| `framer.rs:132` `Framer::wiping` → default | T | In-module: after a frame is cut its bytes in the buffer are zero |
| `framer.rs:145`, `:146` `feed` growth (5) | E | Wiping of freed memory (decision above); the `feed` clear goes as in remote (**R**) |
| `framer.rs:178` `next_frame` `>` → `>=`, `/` → `%` (2) | T, else E | Compaction test |
| `framer.rs:193` `Drop` → `()` | E | Freed memory |
| `message.rs:13`, `:15`, `:25` limits `*` → `/` / `+` (5) | T | Pages at 1048576 bytes, rows at 4194304, error texts at 65536, with literals |
| `answer.rs:55` `Hex::expecting` | T | Decoding a number as an answer names "an answer" |
| `answer.rs:63` `visit_str` `\|` → `^` | E | Disjoint bits |

### glyph-lsp

| Mutant | Action | Test or reason |
|---|---|---|
| `client.rs:1299` `tsserver_request_of` `&&` → `\|\|` | T, else E | A bare `[id, command, args]` whose `id` is an array is not unwrapped |
| `client.rs:1789` `tie_ranks` `-` → `+` / `/` (2) | T | A top-level symbol ranks 0, its child 1 |
| `file_ops.rs:32` `FileFilter::of` arm `"file"` | T | A filter matching `file` keeps only files |

### glyph-config

| Mutant | Action | Test or reason |
|---|---|---|
| `languages.rs:488` `expecting` | T | A server entry given as a number: the error names the expected table |
| `theme.rs:46`, `:47` `From<Color> for SyntaxStyle` (2) | T | A style from a color has that color |

## Files created / modified

- Tests: `glyph-remote` `src/framer.rs` (compaction) and
  `tests/framer.rs`, `sftp.rs`, `ssh_config.rs`, `target.rs`;
  `glyph-db-protocol` `src/framer.rs` and `tests/framer.rs`,
  `message.rs`; `glyph-lsp` `client.rs`, `file_ops.rs` test modules;
  `glyph-config` `theme.rs`, `languages.rs` test modules.
- **R**: both `framer.rs` `feed`s.
- `.cargo/mutants.toml`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`,
  `docs/roadmap.md`.

## Phase A — glyph-remote

## Phase B — glyph-db-protocol

## Phase C — glyph-lsp, glyph-config

Each phase: tests checked with their mutant's patch applied, then
reverted; `cargo nextest run -p <crate>`.

## Phase D — Exclusions, version

Exclusions checked against `cargo mutants --list`; version, changelog.

## Tests

- Each **T** test fails with its mutant and passes without it.
- The framer property and integration tests stay green after the **R**
  edits.
- Narrow crate runs, then `make lint`; the full check is left to `CI`.

## Definition of done

- All 49 mutants handled or in `Deviations`; next patch, `CHANGELOG.md`
  section (untagged); roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The 64 MiB `MAX_FRAME` and 4 MiB limits must be tested from headers
  alone, never with buffers of that size.
- The compaction bound must be exact enough to kill `>=` but not depend
  on `Vec` capacity growth.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `framer.rs:73` (remote) `>=` and `%`: T, else E | E | Compacting more often keeps the buffer as small and reads the same packets; the compaction test kills the other three. |
| db `framer.rs:178` T, else E, with a compaction test | `%` T by the new wiping test, `>=` E; no separate compaction test | The wiping test reads one frame of three and checks it is zeroed in place, which `%` (always compacting) breaks; `>=` compacts only when exactly half is read, as there. The existing wiping test already kills the other compaction mutants. |
| `ssh_config.rs:40` test in `tests/ssh_config.rs` | In-module test of `keyword` | A comment or blank line read as a keyword names no `Host` or `Include`, so `parse` gives the same config; only the private `keyword` shows it. |

## Status

Implemented in 0.12.19 (untagged). All 49 mutants are handled: 35 T,
3 R (the `feed` clear in `glyph-remote`; the one in `glyph-db-protocol`
went too, it had no missed mutant), 11 E. Each T and E mutant was
applied to the code by text, the crate's tests run, then reverted: the
35 T mutants fail, the 11 E mutants pass. `cargo mutants --list` over
the four crates no longer lists the 11 excluded ones and still lists
their neighbours (the `MAX_FRAME` and `MAX_PACKET` checks, the
compaction's other operators). The four crates' tests pass (299), the
`glyph-db` tests and the binary's remote tests too, and `make lint` is
clean; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Mutants that loop forever fill the run's memory before the test timeout ends them | Detected anyway; costs run memory only | A follow-up bounding the framer test loops |
| A rerun over the touched files | Runs start only on request | `Mutants` scope `diff`, on request |
