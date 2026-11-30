# Change 215 Implementation Plan — curve25519-dalek advisory under mysql_async

The `CI` run 46361999013 (commit 6a17a4d, change 214) passed every
test (3920 run, 3920 passed, 20 skipped) and failed at `cargo deny
check`:

```
error[vulnerability]: Scalar Multiplication Arithmetic Bug in AVX-512 Backend
  ├ ID: RUSTSEC-2026-0620
  ├ Solution: Upgrade to >=5.1.0 (try `cargo update -p curve25519-dalek`)
  ├ curve25519-dalek v4.1.3
    └── mysql_common v0.37.3
        └── mysql_async v0.37.1
            └── glyph-db v0.12.4
advisories FAILED, bans ok, licenses ok, sources ok
```

The advisory was published with `curve25519-dalek` 5.1.0 on
2026-11-29, after the dependency check of that day. No code changed:
every build of `master` fails the check from now on.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md) and change
[183](183-database-mysql.md).

## Scope recap

In scope:

- `deny.toml` ignores RUSTSEC-2026-0620 with its reason, as it does
  RUSTSEC-2026-0192.
- The `mysql_async` row of `docs/architecture/workspace.md` says why
  and what ends the ignore.

Out of scope:

- Bumping `mysql_async`: no release can drop the affected version yet
  (see Decisions). The bump is its own change once `mysql_async` 0.38
  is out.
- The `Hetzner reaper` failures (`hetzner: HCLOUD_TOKEN is not set`,
  run 46316751416): the repository secret is missing, a setting, not
  this change.
- Change 214's pending `CI` row: it is closed by the first green run
  after this change (its tests passed in run 46361999013).

## Sources of truth

- CI run 46361999013 log, `cargo deny check` step.
- RUSTSEC-2026-0620 and
  <https://github.com/dalek-cryptography/curve25519-dalek/issues/934>.
- crates.io on 2026-11-30: `mysql_async` 0.37.1 is the latest release
  and needs `mysql_common` ^0.37.1; `mysql_common` 0.37.3 needs
  `curve25519-dalek` ^4.1.3; `mysql_common` 0.38.2 needs ^5 (5.0.0 is
  affected too, 5.1.0 is fixed). `mysql_async` master already depends
  on `mysql_common` 0.38.2, unreleased.
- `rust-toolchain.toml`: stable 1.100.0.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a check configuration | No behaviour changes |
| Is Glyph affected | No | 4.0.0–4.1.3 select the AVX-512 backend at run time only when compiled with nightly; Glyph builds with stable 1.100.0 (`rust-toolchain.toml`, the dev and Arch images), so the `serial`/AVX2 backends run. The driver uses the crate for MariaDB's `ed25519` log in: the client signs with a key made from its own password, no attacker-chosen point |
| Fix | Ignore RUSTSEC-2026-0620 in `deny.toml` with the reason, removed by the `mysql_async` bump that brings `curve25519-dalek` ≥ 5.1 | The only way to a fixed version is a `mysql_async` release on `mysql_common` 0.38, which does not exist; the advisory does not apply to this build |
| Instead: drop `client_ed25519` | No | Users of MariaDB accounts with `ed25519` could no longer log in; a regression to silence a check for a bug that does not apply |
| Instead: `mysql_async` from git master | No | A git source fails `sources` in `cargo deny` (blocking) and is an unreleased driver |
| Instead: `[patch]` a fork of `mysql_common` 0.37 on dalek 5.1 | No | dalek 5 is a semver break (`ed25519-dalek` 3 with it); a fork to maintain for a bug that does not apply |
| Also force `curve25519_dalek_backend="serial"` via `RUSTFLAGS` | No | Redundant on stable; global rustflags rebuild the whole tree and every tool would need them |
| Version bump | None | Config-only (`deny.toml`) and docs: no bump, no changelog, per `docs/process.md` |

## Files created / modified

- `deny.toml`: one `ignore` entry with reason.
- `docs/architecture/workspace.md`: the `mysql_async` row names the
  ignore and its end.
- `docs/roadmap.md`: the row of this change.

## Phase A — Ignore with reason

Add to `[advisories] ignore`:

```toml
{ id = "RUSTSEC-2026-0620", reason = "curve25519-dalek 4.1.3 under mysql_common: AVX-512 backend needs nightly, Glyph builds on stable; mysql_async has no release on dalek 5.1" },
```

Run `make deny` in the container; push; the `CI` workflow is the
check.

## Tests

- `make deny`: advisories ok.
- `CI` green on `master`.

## Definition of done

- [x] `deny.toml` ignores RUSTSEC-2026-0620 with its reason.
- [x] `workspace.md` `mysql_async` row updated.
- [x] Roadmap row updated; no version bump, no changelog (config-only).
- [ ] `make deny` passes locally (done); `CI` green on `master` (pending).

## Open risks to watch during implementation

- The advisory may be amended to cover stable builds; then the ignore
  goes and dropping or forking is reconsidered.
- `mysql_async` 0.38 may land before this change; then the bump
  replaces this change (a dependency change with its own plan).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| One `ignore` entry with reason | Entry plus a one-line comment above it | `deny.toml` explains each ignore in a comment, as for RUSTSEC-2026-0192 |

## Status

Implemented; `CI` green on `master` (run 46374618296, with 216). `make deny`: advisories ok, bans ok,
licenses ok, sources ok.

| Deferred | Why | Where it would go |
|---|---|---|
| `mysql_async` bump to a release on `mysql_common` 0.38 / dalek ≥ 5.1, dropping the ignore | No release yet | Its own change after `mysql_async` 0.38 |
| `HCLOUD_TOKEN` secret for the Hetzner workflows | Repository setting | Maintainer, `gh secret set HCLOUD_TOKEN` |
