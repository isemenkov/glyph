# Change 091 Implementation Plan — Clippy clean again

`make ci` stops at `cargo clippy --workspace --all-targets -- -D
warnings`. Change [074](074-file-operations.md) landed without
`make ci` (its status says so), and change [080](080-panels.md) added
three more warnings in its bench and a hit test. This change fixes
every warning so `make ci` passes, with no change in behaviour. Then
074 and 080 can be marked landed.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope: every warning of `cargo clippy --workspace --all-targets` on
rustc 1.99.1 (the dev container's toolchain), 17 sites:

| Site | Lint | Fix |
|---|---|---|
| `glyph-editor/src/file_ops.rs:211` `free_name` | `maybe_infinite_iter` on `(1..)` | Search `1..=usize::MAX`: a finite range that stops at the same first free name |
| `glyph-editor/src/file_ops.rs:676` `move_focused_file` | `unnecessary_wraps` | Returns `()`; its `:` callers in `typed.rs` return `Ok(())` after it |
| `glyph-editor/src/file_ops.rs:713` `delete_focused_file` | `unnecessary_wraps` | As above |
| `glyph-editor/src/file_ops.rs:824`, `:836` | `format_push_string` | `write!` into the message (`std::fmt::Write`) |
| `glyph-editor/tests/file_ops.rs:283` | `redundant_closure_for_method_calls` | `Document::is_modified` |
| `glyph-lsp/src/client/tests.rs:1536` | `manual_assert_eq` | `assert_eq!` |
| `glyph/src/lsp/tests.rs:1432` | `needless_raw_string_hashes` | `r"…"` |
| `glyph/src/lsp/tests.rs:1462` | `unchecked_duration_subtraction` | `WILL_RENAME_WAIT.saturating_sub(…)` |
| `glyph/src/trash.rs:1` | `doc_markdown` (`FreeDesktop`) | Spell it as the spec does: `freedesktop.org Trash specification` |
| `glyph-ui/src/picker.rs:473` `Picker::lines` | `too_many_lines` (102/100) | Move the explorer's line building into its own function, as the picker's own rows already are |
| `glyph-ui/tests/hit.rs:361` (080) | `cast_precision_loss` | Step with `u16` and `f32::from` |
| `glyph-bench/benches/panels.rs:21` (080) | `format_collect` | Build the text with `write!` in a fold |
| `glyph-bench/benches/panels.rs:39`, `:75`, `:126` (080) | `expect_used` | `#![allow(clippy::expect_used)]` at the top, as every other bench target has |

Out of scope: any change in behaviour, new lints, lint configuration
in `Cargo.toml`, the other `--D warnings` steps (they pass).

## Sources of truth

- The clippy output of rustc 1.99.1 in the dev container
  (`docker compose run --rm dev cargo clippy --workspace
  --all-targets`), 2026-11-13.
- `[workspace.lints]` in the root `Cargo.toml` (`pedantic`,
  `expect_used = "warn"`), and the existing benches'
  `#![allow(clippy::expect_used)]`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix, not allow | Change the code at every site but the bench's `expect_used` | Each lint points at a real simplification; an `allow` would hide the next one in that function |
| Bench `expect_used` | Allow it for the file, as the other nine bench targets do | Benches panic on setup failure by design; the house rule already allows it there |
| `free_name` range | `1..=usize::MAX` | Same names in the same order; the iterator is finite in type, so the lint's concern (a hang) is answered without a cap that could change results |
| `Picker::lines` | Split out the explorer part | Keeps the function under the limit without an `allow`; the picker part already has helpers |
| Version | Patch, 0.4.9, untagged | Tooling fix, no behaviour change |
| 074 and 080 status | Marked landed once `make ci` passes (status and roadmap rows only) | Their code was done; only CI was missing |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.4.9 |
| `crates/glyph-editor/src/file_ops.rs`, `src/typed.rs`, `tests/file_ops.rs` | As in scope |
| `crates/glyph-lsp/src/client/tests.rs` | `assert_eq!` |
| `crates/glyph/src/lsp/tests.rs`, `src/trash.rs` | As in scope |
| `crates/glyph-ui/src/picker.rs`, `tests/hit.rs` | As in scope |
| `crates/glyph-bench/benches/panels.rs` | As in scope |
| `docs/plans/changes/074-file-operations.md`, `080-panels.md` | Status: landed |
| `docs/roadmap.md`, `CHANGELOG.md` | Rows (091 added, 074 and 080 landed), 0.4.9 section |

## Phases

One phase: fix the sites file by file, `cargo clippy --workspace
--all-targets` after each crate, then `make ci`.

## Tests

No new tests; behaviour does not change. The existing suites cover
every touched function: `free_name` (file_ops unit tests), the
`:exp-explorer-move` / `-copy` / `-delete` commands
(`tests/file_ops.rs`), the file operation messages, the explorer
snapshots (`Picker::lines`), the dock hit test, and the panels bench
(built by `make ci`).

## Definition of done

- `make ci` green.
- Root `Cargo.toml` version 0.4.9; `CHANGELOG.md` section
  `## [0.4.9] - YYYY-MM-DD (untagged)` under Fixed: `make ci` passes
  again.
- Roadmap: row 091; 074 and 080 marked landed; their plan statuses
  say landed.

## Open risks to watch during implementation

- A newer clippy in the container finds more sites; they go in this
  change and in Deviations.
- Splitting `Picker::lines` changes the order lines are pushed in; the
  explorer snapshots must stay byte for byte.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Picker::lines`: the explorer's line building in its own function | The list part (notes, or else the rows) moved to a free `list_lines`, shared by picker and explorer | Picker and explorer code interleave in every part of `lines`; the list block is the one self-contained part, and pushing it from the same place keeps the line order |
| `move_focused_file`, `delete_focused_file` callers return `Ok(())` | They do, and carry `#[allow(clippy::unnecessary_wraps)]` | The `:` command table needs `Result`; `explorer_new` next to them already has the same allow |

## Status

Planned 2026-11-13. Landed 2026-11-13 as 0.4.9 (untagged): clippy
clean, `make ci` passes (1871 tests).

| Deferred | Why | Where it would go |
|---|---|---|
