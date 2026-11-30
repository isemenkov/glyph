# Change 223 Implementation Plan — `move_text_down` keeps the normal-mode cursor off a line break

Change request: a local run of the pure crates' tests (2026-11-30,
while investigating [change 221](221-mutants-baseline-gate.md)) failed
`commands::commands_keep_the_cursor_model` with a case CI had not
drawn:

```
text = "é\n\né", steps = [Run("goto_file_start", 2),
  Find("find_prev_char", 1, '\n'), Run("move_text_down", 1)]
Test failed: "é\né#[|\n]#"
```

After `move_text_down` the normal-mode cursor is a block on the line
break of a line with content (`é#[|\n]#`), which the cursor model
forbids: on such a line the cursor sits on a grapheme of its content.
The user sees the cursor past the end of the line, where the next
command acts on the break. The shrunk case is saved in
`crates/glyph-editor/proptest-regressions/commands.txt`, so the test
fails on every run until fixed.

Listed in [roadmap.md](../../roadmap.md#change-requests). Builds on
[change 131](131-move-text.md).

## Scope recap

- Find why `vertical` / `kept` in `crates/glyph-editor/src/move_text.rs`
  place the block on the break when a selection that spans the last
  line and the break before it moves down at the end of the text, and
  fix it at the cause (likely `cursor::place` given a position mapped
  onto the break; the fix places it by the mode's cursor model).
- A `case(...)` line in `tests/move_text.rs` for the shrunk input; the
  saved regression stays.

Out of scope:

- Other `move_text_*` behaviour: `move_text.rs` proptests and cases
  stay as they are unless the fix changes one, which is then listed
  under Deviations.

## Sources of truth

- The failure above; `commands_keep_the_cursor_model`
  (`tests/commands.rs`) states the cursor model.
- [Change 131](131-move-text.md) for what moving text does at the text
  end.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where to fix | Where the moved selection is placed, by the cursor model | The model is the invariant every command keeps; a later snap elsewhere would hide the next such bug |
| Cause | `é#[|\n\n]#é` selects line 0's break and the empty line 1. Moving both below the breakless `é` gives `é\né\n`: the moved empty line is now the empty line after the final break, which has no grapheme, so `kept` grows the mapped range to one grapheme, line 0's break at its new place, and keeps it as a range although one grapheme in normal mode is a block cursor | Traced through `Moved::map` and `kept` |
| Expected result | A range `kept` leaves over one grapheme is a block cursor and is placed by `cursor::place`, like a moved block: `é#[|\n\n]#é` gives `é\n#[|é]#\n` (the block steps back from the break onto the line's content, direction kept). Ranges over two or more graphemes stay as they are | Change 131 keeps a range that loses graphemes at the text end as what remains (`#[a\n|]#b` gives `b\n#[a|]#`); what remains here is one grapheme, so the cursor model decides where it sits |
| Experiment | No: fix of core behaviour | — |
| Version bump | Next patch, untagged | Fix |

## Files created / modified

- `crates/glyph-editor/src/move_text.rs`,
  `crates/glyph-editor/tests/move_text.rs`,
  `crates/glyph-editor/proptest-regressions/commands.txt` (the saved
  case).
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml` (version),
  `Cargo.lock`.

## Phase A — Cause

Reproduce with the case line, trace the mapped range.

## Phase B — Fix

Fix and case line; the proptest passes with the saved regression.

## Tests

- `cargo nextest run -p glyph-editor` in the dev container, the
  `move_text` and `commands` proptests with more cases
  (`PROPTEST_CASES=20000`) once.
- Full check left to CI.

## Definition of done

- The saved case passes; no cursor-model failure in the long run.
- `Cargo.toml` at the next patch; `CHANGELOG.md` `(untagged)` heading
  with a Fixed entry; roadmap row updated.

## Open risks to watch during implementation

- The long proptest run may find more cases; each is fixed here if it
  has the same cause, else its own change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files: `move_text.rs`, `tests/move_text.rs`, the saved case, roadmap, changelog, version | Also `docs/architecture/editing-model.md` (moving text, selections) | The placing rule is part of how selections follow moved text |

## Status

Implemented in 0.12.12 (untagged). `glyph-editor` tests pass in the dev
container; `commands_keep_the_cursor_model` and the `move_text` tests
passed with `PROPTEST_CASES=20000` and found no new case. Full check
left to CI.

| Deferred | Why | Where it would go |
|---|---|---|
