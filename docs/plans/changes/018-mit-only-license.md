# Change 018 Implementation Plan — MIT-only license

The maintainer asked for Glyph to use only the MIT license. Today the
workspace is dual-licensed `MIT OR Apache-2.0`, with `LICENSE-MIT`,
`LICENSE-APACHE` and a README section that offers both. This change
drops the Apache-2.0 option from the next version on.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md) (workspace
package metadata) and [process.md](../../process.md#versioning).

## Scope recap

In scope:

- Root `Cargo.toml`: `[workspace.package] license = "MIT"`. Every crate
  inherits it through `license.workspace = true`; no crate manifest
  changes.
- Delete `LICENSE-APACHE`.
- Rename `LICENSE-MIT` to `LICENSE`, content unchanged.
- README `## License`: MIT only, linking `LICENSE`; the JetBrains Mono
  OFL-1.1 paragraph stays.
- Version bump and changelog entry.

Out of scope:

- `deny.toml` license allowlist: it governs dependencies, many of which
  are Apache-2.0; `Apache-2.0` stays allowed. Own crates are skipped by
  `[licenses.private] ignore = true`.
- The bundled font and its `OFL.txt`.
- Released versions up to 0.1.15 stay under `MIT OR Apache-2.0`; a
  license change applies forward only.

## Sources of truth

- `LICENSE-MIT` as it stands (copyright line kept as is).
- SPDX identifier `MIT`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| License file name | `LICENSE` | Single license; the conventional name, detected by GitHub and tools without a suffix. |
| `deny.toml` | unchanged | Allowlist is for dependencies; own crates are private and ignored. |
| Version bump | patch, `0.1.16`, untagged | Package metadata and repository files, no behaviour, config key, command or keybinding change. Not config-only or docs-only (removes a license file, edits `Cargo.toml` metadata), so it bumps. |
| Changelog section | `Changed` | The license of the project changed. |

## Files created / modified

- Modified: `Cargo.toml` (license, version), `Cargo.lock` (workspace
  crate versions), `README.md`, `CHANGELOG.md`, `docs/roadmap.md`.
- Renamed: `LICENSE-MIT` → `LICENSE`.
- Deleted: `LICENSE-APACHE`.

## Phase A — License files and metadata

1. `git mv LICENSE-MIT LICENSE`; `git rm LICENSE-APACHE`.
2. `Cargo.toml`: `license = "MIT"`, `version = "0.1.16"`.
3. README `## License`: "Licensed under the [MIT license](LICENSE)."
4. `CHANGELOG.md`: `## [0.1.16] - 2026-11-03 (untagged)`, `### Changed`:
   "Glyph is licensed under MIT only; the Apache-2.0 option is dropped."
5. Roadmap row and this plan's status.

## Tests

- `make ci` passes (build refreshes `Cargo.lock`, `cargo deny` accepts
  the metadata).
- `grep -rn "LICENSE-MIT\|LICENSE-APACHE\|Apache-2.0" --exclude-dir=docs/research`
  finds only `deny.toml` and third-party mentions in plans.

## Definition of done

- Workspace license is `MIT`; only `LICENSE` and `OFL.txt` remain as
  license files.
- README links resolve.
- Version `0.1.16` in `Cargo.toml` and `Cargo.lock`; changelog heading
  `## [0.1.16] - 2026-11-03 (untagged)` with the `Changed` line.
- Roadmap row filled; `make ci` green; incremental cache cleared.

## Open risks to watch during implementation

- Contributions received under the dual license: checked, all 23
  commits are by the maintainer.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `make ci` | `cargo update --workspace --offline` and `cargo deny check licenses` | Package metadata alone; change [019](019-checks-by-change-kind.md) makes `make deny` the check for that. |

## Status

Landed 2026-11-03. Workspace license `MIT`,
`LICENSE` and `OFL.txt` are the only license files, version 0.1.16 in
`Cargo.toml` and `Cargo.lock`, `make deny` ok (advisories, bans,
licenses, sources).

| Deferred | Why | Where it would go |
|---|---|---|
