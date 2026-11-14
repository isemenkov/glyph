# Change 096 Implementation Plan — IME in the rename prompt

The window allows the input method (`set_ime_allowed`) in insert mode,
in a picker, the explorer's filter, a panel's filter and in some
prompts: `Command`, `Search`, `SurroundTag`, `Answer` and, since change
[070](070-git-branches.md), `Branch` (`prompting` in
`crates/glyph/src/app.rs`). `PromptKind::Rename` (change 035's
`rename_symbol`) is missing, so `rename to: ` takes no input-method
text: a CJK identifier or a composed character cannot be typed there,
while the same text works in `:` and `/`. The list is a `matches!`, so
a new prompt kind is left out silently, as `Rename` was.

Roadmap row: [change requests](../../roadmap.md#change-requests).

## Scope recap

In scope:

- `Rename` allows the input method.
- The rule moves to one function over `PromptKind` with an exhaustive
  `match` and no `_` arm, so a new kind must be decided on when it is
  added; a unit test pins each kind.
- `render.md`'s IME row says where the input method is allowed (it
  still says insert mode only, since change 016).

Out of scope:

- Preedit drawing (render.md: ignored until a later step).
- The non-prompt cases (insert mode, picker, filters): unchanged.

## Sources of truth

- `crates/glyph/src/app.rs`, the `prompting` check after a key.
- `docs/architecture/render.md`, IME row.
- `PromptKind` in `crates/glyph-editor/src/prompt.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| `Rename` | Allowed | Its input is a free text name, like `:` and `/` |
| `Secret` | Not allowed, reason written in `render.md` | An input method sees and may store what is typed (prediction, history); a password must not reach it, as terminals and GTK password fields turn it off |
| `Quit`, `Recover`, `FileQuestion` | Not allowed | One-key answers (`y`, `n`, `esc`); an input method would hold the key in preedit |
| `Answer` | Allowed (unchanged) | A username or `yes` typed as text |
| Form | `fn ime_prompt(kind: &PromptKind) -> bool` in the binary, exhaustive `match` | The compiler then asks for every new kind; no `_` arm |
| Version | Patch, `0.5.12`, untagged | Fix; one step after 070's `0.5.11` |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph/src/app.rs` | `ime_prompt`, used by the check; its test |
| `docs/architecture/render.md` | IME row: where it is allowed, why not in a secret prompt |
| `Cargo.toml`, `Cargo.lock` | `0.5.12` |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, `0.5.12` section, status |

## Phase A — Fix

1. `ime_prompt` with every kind decided; the check calls it.
2. Unit test: `Command`, `Search`, `SurroundTag`, `Rename`, `Branch`,
   `Answer` true; `Quit`, `Recover`, `FileQuestion`, `Secret` false.

## Phase B — Docs

1. `render.md`, changelog, version, roadmap, status; `make ci`.

## Tests

- The unit test above; `make ci`. The window itself with fcitx5 on
  Locus is checked by hand (`render.md`), not in CI.

## Definition of done

- `rename to: ` takes input-method text; the test passes.
- Version `0.5.12`, `CHANGELOG.md` `## [0.5.12] - <date> (untagged)`
  under **Fixed**: "The rename prompt takes text from an input method."
- `render.md` updated, roadmap row and plan status filled, `make ci`
  passes.

## Open risks to watch during implementation

- Change 070 is not committed yet; this change builds on its
  `PromptKind::Branch` and `0.5.11`. If 070 changes before it lands,
  the version and the kind list follow.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-14. Landed 2026-11-14 as `0.5.12` (untagged), no
deviations; `make ci` passes (2222 tests). Change 070 landed unchanged
before it, so the open risk did not apply. The window with fcitx5 is
not checked by hand yet.

| Deferred | Why | Where it would go |
|---|---|---|
| Preedit drawing | Not asked for | A later render step |
