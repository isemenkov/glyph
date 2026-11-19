# Change 151 Implementation Plan — `trash` 5.4.0 with `jiff` instead of `chrono`

`make ci` fails at `cargo deny check` on advisory
[RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543):
`chrono` is unmaintained, all versions, no safe upgrade. Glyph pulls
`chrono` only through `trash` 5.3.0's `chrono` feature, which writes the
`DeletionDate` line of each `.trashinfo`. `trash` 5.4.0 (released
2026-11-17, upstream PR "replace chrono with jiff") moves that code to
`jiff`. This change takes 5.4.0 with its `jiff` feature, which drops
`chrono` and `iana-time-zone` from the tree. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on
[workspace.md](../../architecture/workspace.md) (dependency policy, the
`trash` row) and [files.md](../../architecture/files.md#trash). Change
[148](148-dark-theme.md) waits on this one for a passing `make ci`.

## Scope recap

In scope:

- `[workspace.dependencies]`: `trash = { version = "5.4.0",
  default-features = false, features = ["jiff", "freedesktop"] }`.
- `Cargo.lock`: `trash` 5.3.0 → 5.4.0, `jiff` 1.x added, `chrono` and
  `iana-time-zone` (and whatever only they pulled) gone.
- Read the 5.3.0 → 5.4.0 source diff before use, as at changes
  [074](074-file-operations.md) and [107](107-minor-dependency-updates.md).
- `docs/architecture/workspace.md`: the `trash` row (version,
  features, what it pulls, why `jiff`), and `jiff` named as the date
  library it brings.
- `CHANGELOG.md`, version.

Out of scope:

- `trash::list`, restoring from the trash: Glyph only calls
  `trash::delete`.
- The `portal` backend (`zbus`): stays off.
- Other dependencies or other advisories found on the way: reported,
  not taken.
- Glyph's own use of `jiff`: none; it stays `trash`'s dependency only.

## Sources of truth

- `trash` 5.4.0 on crates.io: features `jiff = ["dep:jiff"]`, `chrono
  = ["jiff"]` (a compatibility alias), `jiff` 1.0 with `std`,
  `tz-system`, `tzdb-zoneinfo`, no default features; MIT; MSRV 1.87.
- Upstream diff `v5.3.0...v5.4.0` (read while writing this plan):
  `src/freedesktop.rs` swaps `chrono::Local::now()` for
  `jiff::Timestamp::now()` in the system time zone, the same
  `%Y-%m-%dT%H:%M:%S` format; time zone from `TZ` / `/etc/localtime`,
  then `/etc/timezone` (as `chrono` did), else UTC with a warning;
  `list` parses dates with `jiff` and skips local times in a DST gap.
  The delete path (trash choice, `$topdir` rules, info file, move,
  copy fallback) is otherwise unchanged.
- `crates/glyph/src/trash.rs` and its tests: `trash::delete` only; the
  home-trash test checks the info file has `Path=` and a
  `DeletionDate=` of the `YYYY-MM-DDTHH:MM:SS` shape.
- `deny.toml`: no ban on `jiff`; its license (`Unlicense OR MIT`) is
  allowed already (`grep-matcher` uses it).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No: a dependency bump, no behaviour to try | |
| Fix | `trash` 5.4.0 with `jiff` | Removes the unmaintained crate, keeps the trash spec's `DeletionDate`, upstream maintains it; same output |
| Rejected: 5.3.0 without `chrono` | No | `trash` then writes no `DeletionDate`, a key of the trash spec's info file; file managers would show no deletion date |
| Rejected: `ignore` in `deny.toml` | No | Keeps an unmaintained crate when a maintained path exists |
| Rejected: own FreeDesktop trash with `jiff` | No | Change 074's reasons stand (`$topdir` and mount rules); upstream already did the swap |
| Rejected: `[patch]` or a fork | No | Not needed now that 5.4.0 is published |
| Feature name | `jiff`, not the `chrono` alias | Says what is used; the alias may go in a later major |
| Version bump | Next patch, untagged | Dependency bump, no user-visible change |

## Files created / modified

Created:

- `docs/plans/changes/151-trash-jiff.md` (this file)

Modified:

- `Cargo.toml` (`trash` requirement and features, version),
  `Cargo.lock`
- `docs/architecture/workspace.md` (`trash` row)
- `docs/roadmap.md`, `CHANGELOG.md`

No Rust source changes expected: the `trash::delete` and
`trash::Error` API is unchanged in 5.4.0.

## Phase A — Bump

1. Raise the requirement and switch the feature; `cargo update -p
   trash` in the dev container (the index may need a refresh: the
   container's `cargo info` still showed 5.3.0 on 2026-11-19).
2. Check `cargo tree -i chrono` and `cargo tree -i iana-time-zone`
   are empty, `cargo tree -i jiff` shows only `trash`, and `cargo deny
   check` passes with no new duplicate versions.
3. Read the downloaded 5.4.0 `src/freedesktop.rs` and `Cargo.toml`
   against the diff above; record any difference in Deviations.

## Phase B — Finish

1. `workspace.md` row, changelog, version; `make ci`.

## Tests

- Existing `trash.rs` tests, unchanged: entries go to the home trash
  with a `DeletionDate=` of the right shape (fails if the feature were
  dropped), the trash itself is refused, error classification.
- `cargo deny check` passes (the advisory is gone, not ignored).

## Definition of done

- `chrono` and `iana-time-zone` not in `Cargo.lock`; `cargo deny
  check` and `make ci` pass.
- `Cargo.toml` version one patch up; `CHANGELOG.md` Security or
  Changed line: `trash` 5.4.0 drops the unmaintained `chrono`. Roadmap
  row `done`; `workspace.md` updated.

## Open risks to watch during implementation

- 5.4.0 is two days old: a yank or a quick 5.4.1 may follow. Take the
  newest semver-compatible 5.4.x at landing and list it in Status.
- `jiff`'s `tz-system` reads the zone at run time; with no readable
  zone it writes UTC with a warning in Glyph's log, where `chrono`
  also fell back to UTC. Same outcome.
- Binary size: `jiff` is larger than `chrono` with `clock`; measure the
  release binary and record it in the `workspace.md` row.
- Landing order with change 148: whichever lands second takes the
  next version from `Cargo.toml` at that time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Measure the release binary against `chrono` | Measured with `jiff` only: 30.4 MiB | A second release build for the comparison was stopped to keep disk free (under 10 GiB at the time) |
| `Cargo.lock` gains `jiff` and `jiff-core` | Also `jiff-static` | `jiff` pins it under a never-true `cfg(any())` target; listed in the lock, never built |

## Status

Done in 0.9.1 (untagged), landed after change 148 (0.9.0). `trash`
5.4.0, `jiff` 1.0.1; `chrono`, `iana-time-zone` and
`iana-time-zone-haiku` gone from `Cargo.lock`. The downloaded 5.4.0
`freedesktop.rs` matches the diff read for this plan. `cargo deny
check` passes with no new duplicates; `make ci` passes (2687 tests).

| Deferred | Why | Where it would go |
|---|---|---|
