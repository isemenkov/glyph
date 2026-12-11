# Change 257 Implementation Plan — Layers an edit emptied

Deleting all the text of an injected layer (the code of a Markdown
fence, a script in a PHP page) leaves a layer without ranges until the
next parse. `Tree::inside` then treats that layer as lying at byte 0,
wherever it was. Shrinking a selection that starts at the top of the
file (`object::shrink`) can get it. Import lookups also use `inside`, but
only for script blocks, which never start at byte 0.

Found by the property test
`lazily_moved_layers_equal_eagerly_moved_ones`, deferred in change
[230](230-missed-mutants-2026-11-30-syntax.md) and never planned. Its
rare failures also spoiled up to 147 `glyph-syntax` verdicts of the
2026-11-30 mutation run (change
[253](253-mutation-runs-without-replayed-seeds.md)).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[syntax.md](../../architecture/syntax.md) and change
[175](175-lazy-layer-moves.md).

## Scope recap

Reproduced on `d674d48`: 10 of 2 000 seeds fail. The shrunk case, traced
in a throwaway test on the Markdown text `*`:

| Step | Layer moved at once | `inside(0..0)`, at once | `inside(0..0)`, lazily |
|---|---|---|---|
| Delete the `*` | no ranges, tree end 0 | found | found |
| Insert `# A *b*⏎` at 0 | no ranges, tree end 8 | found | **not found** |

`Layer::extent` gives `0..0` for a layer without ranges. `inside` takes
that for a position. The lazy index keeps bounds for the same layer and
moves them with the text, so the two disagree. Neither is right: a layer
without ranges is nowhere.

In scope: `inside` and the test. Out of scope: keeping emptied layers
until the next parse, which the parse needs (`emptied`), and the 15
missed mutants of change 230.

## Sources of truth

- `crates/glyph-syntax/src/inject.rs` (`Layer::extent`, `Layer::edit`),
  `layers.rs` (`bounds`, `Inner::over`), `parse.rs` (`Tree::inside`);
  its callers in `object.rs` and `imports.rs`.
- The three seeds recorded in change 230's `Deviations`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | A fix, not an experiment | A lookup gives a layer that is not there |
| Fix | `Tree::inside` skips layers without ranges | `at` and `over` already do, through `holds` and `clips` |
| Alternative: pin an emptied layer's bounds to 0 in the lazy index | Not taken | Makes both sides agree on the wrong answer |
| The test | Its model of `inside` skips them too, with a unit test of the traced case that states the result literally | Changing only the model would hide the bug |
| The wider generator of change 230 | Taken in, with its three seeds | It finds the bug more often. If it shows a second cause, that is fixed here only when it lies in the same lookups |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-syntax/src/parse.rs`, `inject.rs` (tests),
  `proptest-regressions/inject.txt`.
- `docs/architecture/syntax.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Failing tests

The traced case as a unit test: `inside(0..0)` gives nothing after either
step. The wider generator and its seeds.

## Phase B — Fix

## Tests

- Phase A fails before and passes after.
- The property test by hand over 20 000 values of `PROPTEST_RNG_SEED`
  (its case count is fixed at 256); today about 1 in 200 fails.
- `cargo nextest run -p glyph-syntax -p glyph-editor` in the dev
  container, then `make lint`. The full check is left to `CI`.

## Definition of done

- No seed of the 20 000 fails.
- `CHANGELOG.md` has a Fixed entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Only the shrunk case was traced. Change 230 describes its seeds as
  failures of `Tree::at`, which this fix does not touch, so a second
  cause is possible.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The three seeds of change 230 | Those and a fourth, `49b62bf2` | The three fail only with the old model of `inside`: there the lazy side already found nothing. The fourth, found in phase A, fails with the corrected model and without the fix |
| The 20 000 values of `PROPTEST_RNG_SEED` | Run on a test build with `opt-level` 2 | About an hour instead of several |

## Status

Done 2026-12-11 in 0.13.15 (untagged); `CI` comes after the push.

- The unit test and the property test failed before the fix and pass
  after. `cargo nextest run -p glyph-syntax -p glyph-editor`: 1977
  passed; `make lint` is clean.
- None of the 20 000 seeds fails. With the fix taken out, 132 of the
  first 200 do.
- No second cause: the three seeds of change 230 fail in `inside`, not
  in `at` as its `Deviations` say.

| Deferred | Why | Where it would go |
|---|---|---|
| The 15 missed mutants of change 230 | Each needs a hand-made old tree | A test change after the next full run |
