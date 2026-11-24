# Change 173 Implementation Plan — `make ci` green after 170

Change [170](170-dashed-diagnostic-underline.md) landed with `make ci`
red: clippy rejects four casts in `crates/glyph-ui/src/pane.rs`, and
two test asserts are not formatted. Found while verifying change
[172](172-server-roots.md); the maintainer asked for a separate fix.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [ui.md](../../architecture/ui.md) (the dashed underline of
170).

## Scope recap

In scope:

- `strokes` (`pane.rs:739`, `742`): `(lo / cell).floor() as i64`,
  `(hi / cell).ceil() as i64` (`cast_possible_truncation`) and
  `k as f32` (`cast_precision_loss`).
- Its test (`pane.rs:1665`): `k as f32` over a `usize`
  (`cast_precision_loss`).
- `rustfmt` of `crates/glyph-ui/tests/popups.rs:131` and
  `crates/glyph-ui/tests/scene.rs:753` (already applied by
  `cargo fmt --all` during 172).

Out of scope: any change to how underlines are drawn; other casts.

## Sources of truth

- `make ci` output on master `d62c59c` plus 172.
- House style for pixel casts: scoped `#[allow(clippy::cast_…)]` on the
  function (`dock_pane.rs:150`, `292`, `339`, `466`;
  `dashboard.rs:157`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Cast fix | `#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]` on `strokes`, `#[allow(clippy::cast_precision_loss)]` on its test | Column indices of pixel spans stay far below 2^23, so neither cast loses anything; same scoped allow as the other pixel math in `glyph-ui`. Float accumulation instead of an index would drift over long lines |
| Format | Keep `rustfmt`'s output | `make ci` checks it |
| Version | Next patch, untagged | Tooling fix, no behaviour change |

## Files created / modified

- `crates/glyph-ui/src/pane.rs`, `crates/glyph-ui/tests/popups.rs`,
  `crates/glyph-ui/tests/scene.rs`.
- `CHANGELOG.md`, root `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Allows, format, `make ci`

Add the two allows, keep the formatting, bump, changelog. `make ci`
(covers 172 too).

## Tests

- Existing `strokes` unit test and the scene / popup tests unchanged
  and passing.

## Definition of done

- `make ci` green.
- Version next patch in root `Cargo.toml`; `CHANGELOG.md` entry under
  Fixed (`make ci` passes again, no change in behaviour); roadmap row
  and status filled.

## Open risks to watch during implementation

- Other lints behind the first failing crate may show once
  `glyph-ui` compiles; each goes in Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Allows on `strokes` and its unit test only | Also `#[allow(clippy::cast_precision_loss)]` on `diagnostic_underlines_are_dashed_per_cell` in `crates/glyph-ui/tests/scene.rs` | Same `usize` → `f32` column cast in 170's scene test, shown once `glyph-ui` compiled |
| `glyph-ui` files only | `Roots::server_roots` in `crates/glyph/src/lsp.rs` renamed `servers` | 172's field tripped `clippy::struct_field_names` (field ends with the struct's name); a rename reads as well as `roots.servers` and needs no allow |

## Status

Done, 0.11.27 (untagged). `make ci` green.

| Deferred | Why | Where it would go |
|---|---|---|
