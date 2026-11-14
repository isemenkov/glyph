# Change 107 Implementation Plan — Semver-compatible dependency updates

The dependency check of 2026-11-14 (after change
[106](106-rust-1-100.md)) found no advisories and 25 packages with
newer semver-compatible releases. The maintainer asked for a plan to
take them. Five are declared directly (`wgpu`, `toml`, `toml_edit`,
`trash`, `tree-sitter`). `wgpu` 30.0.2 fixes two bugs on paths Glyph
uses. `similar` 3 is a major release and has its own plan,
[108](108-similar-3.md).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md) (dependency
policy, the dependency table) and
[testing.md](../../architecture/testing.md) (`make ci`).

## Scope recap

In scope:

- `cargo update` of the whole lockfile within the current requirements.
  The 25 packages as of 2026-11-14:
  - direct: `wgpu` 30.0.1 → 30.0.2, `toml` 1.1.8 → 1.2.1, `toml_edit`
    0.25.17 → 0.25.19, `trash` 5.2.9 → 5.3.0, `tree-sitter` 0.27.1 →
    0.27.2;
  - through them: `naga`, `naga-types`, `wgpu-core`,
    `wgpu-core-deps-windows-linux-android`, `wgpu-hal`,
    `wgpu-naga-bridge`, `wgpu-types` (30.0.2), `toml_datetime`,
    `toml_writer`, `serde_spanned`, `winnow`, `bit-vec`, `bumpalo`,
    `cc`, `crc32fast`, `errno`, `flate2`, `itoa`, `smallvec`, `syn`
    3.0.10.
- The five direct requirements in `[workspace.dependencies]` raised to
  the versions taken, so the declared floor is the version tested.
- `docs/architecture/workspace.md`: the version column of those five
  rows.

Out of scope: `similar` 3 (change 108). Any release that appears
between this plan and its landing is taken by the same `cargo update`
when it is semver-compatible, and listed in Status; a new major
release is not. The 13 duplicate versions `cargo deny` warns about:
none of these updates changes them.

## Sources of truth

- `cargo update --dry-run --verbose` in the dev container.
- `wgpu` CHANGELOG, v30.0.2: explicit `Send`/`Sync` in `wgpu-core`
  (#9953), a texture ID leak when surface acquire returns no texture
  (#10184), a use after free of a mapped buffer when its device is lost
  or destroyed (#10593); the other items are Metal, WebGPU and a naga
  `glsl-in` feature build fix.
- `toml` CHANGELOG 1.2.0 / 1.2.1: serialization speed and a
  deserialization `size_hint`; no fixes, no MSRV change. Glyph only
  parses (`parse` feature, no `display`).
- `trash` CHANGELOG 5.3.0: a Flatpak Portal backend; Windows error
  reporting; freedesktop `.trashinfo` parsing for `list` and
  `restore`. Glyph calls only `trash::delete`.
- `tree-sitter` v0.27.2 release: `ts_node_has_error` on terminal ERROR
  nodes (#6058), reverse cursor traversal with large child indices
  (#6075), exact `ERROR` symbol lookup (#6031), NULL-suffixed symbol
  names rejected (#6073).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What to take | Every semver-compatible update at once, by `cargo update` | Patch and minor releases within requirements; one `make ci` covers them; splitting them buys nothing when none needs code |
| Direct requirements | Raised to the versions taken (`wgpu = "30.0.2"`, `toml = "1.2.1"`, `toml_edit = "0.25.19"`, `trash = "5.3.0"`, `tree-sitter = "0.27.2"`), features unchanged | The declared floor is then the version `make ci` ran with; a lockfile regenerated from scratch could not pick the buggy `wgpu` 30.0.1 |
| Transitive packages | Lockfile only | Not declared by Glyph |
| A failing update | Held back with `cargo update --precise <old>` and named in Deviations with the failure; the rest land | One bad release should not block the `wgpu` fixes |
| Version | Patch, untagged, next free at landing | Dependency bump; no config, command or behaviour change |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml` | Five requirements, version |
| `Cargo.lock` | Updated packages, version |
| `docs/architecture/workspace.md` | Version column of `wgpu`, `toml`, `toml_edit`, `trash`, `tree-sitter` |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Entry, row, status |

## Phase A — Update

1. `docker compose run --rm dev cargo update --dry-run --verbose`:
   compare with the scope list, note additions.
2. `docker compose run --rm dev cargo update`.
3. Raise the five requirements in `[workspace.dependencies]`.
4. `make build`, `make lint`, `docker compose run --rm dev cargo
   nextest run --workspace`.

## Phase B — Record

workspace.md rows, version, changelog, roadmap row, plan status;
`make ci`; `make deps-check` to confirm no new advisory or duplicate.

## Tests

No new tests: the updates change no Glyph code, and the existing suite
covers the paths they touch (render tests on `wgpu`, config parsing
on `toml`, keymap edits on `toml_edit`, the trash tests, the syntax
and highlight tests on `tree-sitter`). `make ci` passes.

## Definition of done

- `cargo update --dry-run` reports nothing semver-compatible left
  except anything held back and named in Deviations.
- The five requirements equal the locked versions.
- `make ci` passes; `make deps-check` shows no advisory and no new
  duplicate.
- Version bumped one patch step, `CHANGELOG.md` entry, roadmap row
  landed, workspace.md rows updated.

## Open risks to watch during implementation

- `syn` 3.0.10 or `cc` changes a proc macro or build script output:
  shows as a build failure; hold back as in Decisions.
- `tree-sitter` 0.27.2 changes `has_error` on terminal ERROR nodes:
  a syntax test expecting the old answer fails. Check whether Glyph
  relies on it before changing the test; the new answer is upstream's
  fix.
- `wgpu` 30.0.2's explicit `Send`/`Sync` changes an auto-trait bound:
  shows as a compile error in `glyph-render`.
- Disk: about 12 GiB free at planning; check `df -h /` before
  `make ci`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `trash` features unchanged (`chrono`) | `chrono` + `freedesktop` | 5.3.0 moved the Linux backend behind a new `freedesktop` feature; without it the crate does not compile. Same dependencies as 5.2.9 (`libc`, `scopeguard`, `urlencoding`); `portal` (`zbus`) stays off. The delete path is unchanged from 5.2.9 (diff read), so the workspace.md safety note holds. Maintainer chose taking it over holding back |
| workspace.md rows only | Also the `wgpu` version in `render.md` (stack table) and `risks.md`, the `tree-sitter` version in `syntax.md` | They named the old versions as current; dated or historical mentions (`render.md` "no major after 30.0.1 on 2026-11-04", `tree-sitter-highlight` 0.27.1) stay |

## Status

Landed 2026-11-14 as 0.5.20 (untagged). `cargo update` took exactly
the 25 packages of the scope list; nothing appeared since planning.
Nothing held back.

| Deferred | Why | Where it would go |
|---|---|---|
| `similar` 3 | Major release with API and output changes | Change [108](108-similar-3.md) |
| The 13 duplicate versions | Pulled by upstream crates; no update here drops one | Upstream releases, seen by `make deps-check` |
