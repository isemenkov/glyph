# Change 300 Implementation Plan — Joining lines and `] i` keep the cursor model; the code map check passes

Three test failures on `master` at 2aa8193:

1. `CI` run 51085633016 stops in `ci/test.sh`, `this repo's code map
   holds`: line 82 of `docs/architecture/code-map.md` names
   `snippets.rs` in the `glyph-editor` row, but the file is in
   `glyph-config`. It came with change [283](283-user-snippets.md)
   (606df59). `CI` ran no Rust test after it.
2. `commands::commands_keep_the_cursor_model` fails locally on a saved
   case: in select mode `goto_block_end` ends the selection between a
   space and the zero-width joiner after it, inside one grapheme:

   ```
   text = "\r\r\r🇺🇦\naa\r \u{200d}a👩\u{200d}💻\r"
   Test failed: "\r\r\r🇺🇦\naa\r #[|\u{200d}(a👩\u{200d}💻)\r]#"
   ```

3. The same test saved a second case, `text = "aaa\r\r\n"`, two
   cursors, `join_selections`. It is not the case the test stops on
   today; its cause is read from the code (Decisions).

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
changes [268](268-join-lines.md) and [271](271-object-motions.md).

## Scope recap

- `goto_block_start` / `goto_block_end` in select mode end on a
  grapheme boundary.
- `join_selections` leaves no block cursor on the break of a line with
  content.
- The code map names the snippet reader by a path that exists.

Out of scope: what joining and the block motions do otherwise; the
rules of `ci/code-map-paths.sh`.

## Sources of truth

- [Cursor model](../../architecture/editing-model.md#cursor-model) and
  `commands_keep_the_cursor_model` (`tests/commands.rs`), which states it.
- `ci/code-map-paths.sh`: a path is looked up in the row's crate, then
  from the repository root.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Cause of 2 | `first_nonwhitespace` counts chars, so it can return a joiner or combining mark after a space. `commands::motion` clamps such a position before `cursor::extend`; `goto_block_edge` does not | Read in `edit/object_motion.rs` and `commands.rs` |
| Fix of 2 | `goto_block_edge` clamps in select mode, as `motion` and `landed` do | One rule for every motion; normal and insert mode already clamp in `cursor::place` |
| Cause of 3 | A cursor on an empty line is the block on its break. When the line above joins it, that break ends a line with content, where no block may sit; `join` only snaps ranges to graphemes | Read in `edit/join.rs`; confirmed by the new case failing before the fix |
| Fix of 3 | `join` also passes ranges through `fit`, as surround does: the block steps back onto the line's last grapheme | The existing helper for this rule; longer ranges stay as they are |
| Code map | Write `crates/glyph-config/src/snippets.rs` in line 82 | Correct for readers and accepted by the check; loosening the check would hide real mistakes |
| Saved cases | Both lines stay in `proptest-regressions/commands.txt`, and each gets a fixed test | A seed stands for another case once the command list changes |
| Experiment | No: fix of core behaviour | — |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-editor/src/edit/object_motion.rs`,
  `crates/glyph-editor/src/edit/join.rs`.
- `crates/glyph-editor/tests/object_motions.rs`,
  `crates/glyph-editor/tests/join.rs`,
  `crates/glyph-editor/proptest-regressions/commands.txt`.
- `docs/architecture/code-map.md`, `docs/architecture/editing-model.md`
  (joining), `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Code map

Correct line 82; `ci/code-map-paths.sh` and `ci/test.sh` pass.

## Phase B — Cursor model

Add both fixed tests, see them fail, then fix.

## Tests

- `tests/join.rs`: cursors on `aaa` and on the empty line below it, `J`.
- `tests/object_motions.rs`: `goto_block_end` in select mode onto a
  line starting with a space and a joiner.
- `cargo nextest run -p glyph-editor` in the dev container, the
  cursor-model test once with `PROPTEST_CASES=20000`, `ci/test.sh`,
  then `make lint`. The full check is left to `CI`.

## Definition of done

- The three failures pass, and the long run finds no new case.
- `Cargo.toml` at the next patch; `CHANGELOG.md` Fixed entries under an
  `(untagged)` heading; roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `CI` stopped before the Rust tests, so it may show more failures from
  the commits since its last green run.
- The long run may find more cases: fixed here if the cause is the
  same, else their own change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `join` passes ranges through `fit` | It calls `commands::fit_selection` after snapping | The same rule, but it keeps a backward block's direction and leaves select mode, which may hold a break, alone |
| Test `goto_block_end` onto the space and joiner | Tests `goto_block_start` (`[ i`) | Going forward `extend` rounds the end up, which hides the bug; only a head before the anchor shows it |
| `PROPTEST_CASES=20000` once | The test run 42 times, 21504 random cases | The test sets its own count of 512 cases, which may override the variable |

## Status

Implemented in 0.13.56 (untagged). Both fixed tests failed before the
fix. All 2187 `glyph-editor` tests pass in the dev container, the long
cursor-model run found no new case, `ci/test.sh` passes (157) and
`make lint` is clean. The full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
