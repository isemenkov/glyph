# Change 237 Implementation Plan — serde_json advisories

The dependency check of 2026-12-09 (`make deps-check`) and change 236's
`cargo deny check` fail on three advisories of `serde_json` 1.0.154:

```
error[vulnerability]: Deserializing RawValue from Map skips JSON validation
  ├ ID: RUSTSEC-2026-0649
  ├ Solution: Upgrade to >=1.0.157 (try `cargo update -p serde_json`)
error[vulnerability]: Parsing Value from untrusted input can overflow stack
  ├ ID: RUSTSEC-2026-0650
  ├ Solution: Upgrade to >=1.0.157 (try `cargo update -p serde_json`)
error[vulnerability]: Deserialization of `bool` in a map key can produce non-UTF-8 error message
  ├ ID: RUSTSEC-2026-0659
  ├ Solution: Upgrade to >=1.0.156 (try `cargo update -p serde_json`)
advisories FAILED, bans ok, licenses ok, sources ok
```

No Glyph code changed: every `CI` run of `master` fails `cargo deny`
until the bump lands.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md) and change
[236](236-databases-to-querion.md).

## Scope recap

In scope:

- `serde_json` 1.0.154 → 1.0.157: the declared version in
  `[workspace.dependencies]` and `Cargo.lock`.
- The `serde_json` row of `docs/architecture/workspace.md` (version).
- Version bump and changelog.

Out of scope:

- Other updates `make deps-check` reported (the `hcloud` pin
  v1.71.0 → v1.72.1): its own change.
- Duplicate versions: unchanged by this bump.
- Hardening code against deep JSON beyond what 1.0.157 does: the
  advisory is fixed in the library; nothing in Glyph turns the
  recursion limit off (`unbounded_depth` is not enabled).

## Sources of truth

- `make deps-check` output of 2026-12-09 and the advisories:
  RUSTSEC-2026-0649 (<https://github.com/serde-rs/json/issues/1382>),
  RUSTSEC-2026-0650 (<https://github.com/serde-rs/json/issues/1383>),
  RUSTSEC-2026-0659 (<https://github.com/serde-rs/json/issues/1364>).
- `cargo search serde_json` on 2026-12-09: 1.0.157 is the newest
  release; `cargo update -p serde_json --dry-run` moves only
  `serde_json` (1.0.154 → 1.0.157), compatible with Rust 1.100.
- `cargo tree -i serde_json`: used by `glyph`, `glyph-config`,
  `glyph-laravel`, `glyph-lsp` (and `glyph-editor` in tests), plus
  `tree-sitter`'s build.
- Where Glyph parses JSON it did not write: language server messages
  (`glyph-lsp`, `RawValue` bodies, `Value` for tsserver requests), the
  project's `tsconfig.json` / `jsconfig.json` (`glyph/src/module_path.rs`,
  `from_str::<Value>`), `docker compose config` output
  (`glyph-laravel`). No map with `bool` keys exists.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a dependency bump | No behaviour changes |
| Is Glyph affected | 0650 yes, 0649 low, 0659 no. 0650: a project's crafted `tsconfig.json`, or a language server, could crash Glyph through deep JSON parsed as `Value`. 0649: `RawValue` is read from text, not from a `Value` map, in `glyph-lsp`; the bump covers any later use. 0659: no `bool`-keyed maps | Opening an untrusted repository must not crash the editor |
| Fix | Bump to 1.0.157, the first release fixing all three; no ignore in `deny.toml` | A fixed release exists and moves nothing else |
| Declared version | `serde_json = { version = "1.0.157", features = ["raw_value"] }` | Every dependency is declared with an explicit version; the lock alone would let a downgrade back to an affected one pass `cargo update` |
| Version bump | Next **patch**, untagged | Dependency bump (`docs/process.md`) |
| Changelog | `### Security`: `serde_json` 1.0.157, naming the three advisories and the crash from deep JSON in a project's `tsconfig.json` or a language server's message | The user-visible effect is a crash fixed |

## Files created / modified

- `Cargo.toml`: `serde_json` version in `[workspace.dependencies]`;
  `[workspace.package] version` (next patch).
- `Cargo.lock`: `serde_json` 1.0.157 and the workspace version.
- `docs/architecture/workspace.md`: the `serde_json` row's version.
- `CHANGELOG.md`, `docs/roadmap.md`, this plan's status.

## Phase A — Bump

- `Cargo.toml`: `serde_json` 1.0.157; workspace version next patch.
- In the container: `cargo update -p serde_json --precise 1.0.157`,
  then `cargo update --workspace --offline`.
- `make deny`: advisories ok (and bans, licenses, sources).

## Phase B — Check and record

- Tests of the crates that use it: `glyph-lsp`, `glyph-config`,
  `glyph-laravel`, `glyph` (`cargo nextest run -p …` in the container);
  `make lint`. The full check is the `CI` workflow.
- `workspace.md` row, changelog, roadmap row, status.

## Tests

- No new test: the fix and its tests are in `serde_json`. Existing
  LSP framing / protocol, config, Laravel and module path tests pass.
- `make deny` passes; `CI` green on `master`.

## Definition of done

- `serde_json` 1.0.157 declared and locked; nothing else in the lock
  moves but the workspace version.
- `make deny` passes; `make lint` and the touched crates' tests pass in
  the container; full check left to `CI`.
- Version raised one patch, `CHANGELOG.md` `### Security` entry,
  `workspace.md` row, roadmap row done.

## Open risks to watch during implementation

- 1.0.157 could change an error message or number formatting a test
  compares against; such a test is adjusted to the new output and
  named in Deviations.
- A newer advisory may appear before landing; `make deny` shows it and
  it is planned separately unless the same bump fixes it.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Only `serde_json` moves in the lock | Also `serde` / `serde_core` / `serde_derive` 1.0.229 → 1.0.230 (declared `serde = { version = "1.0.230", features = ["derive"] }`, `workspace.md` row) and `pin-project-lite` 0.2.17 → 0.2.19 (lock only, through `smol`'s crates) | After the `serde_json` bump `make deny` failed on these releases being yanked; the maintainer chose to fix them in this change so `cargo deny` passes again. Nothing else moves |

## Status

Done in 0.13.1 (untagged). `make deny` passes; tests of `glyph`,
`glyph-config`, `glyph-editor`, `glyph-laravel`, `glyph-lsp` pass and
`make lint` is clean in the container; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| `hcloud` pin v1.71.0 → v1.72.1 | Reported by the same dependency check; not a vulnerability | Its own change |
