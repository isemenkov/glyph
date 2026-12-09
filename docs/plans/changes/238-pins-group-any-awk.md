# Change 238 Implementation Plan — pins grouped under any awk

The `CI` run of `master` at de15a57 (run 48331802451) fails in
`ci/test.sh`, before `cargo deny`:

```
FAIL pins grouped by file
--- want
a v1 u f1,f2
b v2 w f1
--- got
a v1 u ,f1,f2
b v2 w ,f1
ci/test.sh: 78 passed, 1 failed
```

`group()` in `ci/pins.sh` builds each pin's file list with

```awk
files[key] = (key in files) ? files[key] "," $4 : $4
```

Which side of an assignment awk evaluates first is not fixed. `gawk`
tests `key in files` first; `mawk` creates `files[key]` for the left
side first, so the test is always true and every list starts with a
comma. Change 236 removed PostgreSQL and MariaDB from
`docker/dev/Dockerfile`, which had pulled in `gawk`; the image `CI`
rebuilt has Debian's default `mawk` as `awk`. The local image (built
2026-12-04) still has `gawk`, so `ci/test.sh` passes locally.
`make deps-check` prints the same wrong file lists.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md) and change
[236](236-databases-to-querion.md).

## Scope recap

In scope:

- `group()` in `ci/pins.sh`: build the file list without depending on
  evaluation order, same output under `gawk` and `mawk`.
- Rebuild the local dev image so local runs use the same `awk` as `CI`.
- One line in `docs/architecture/testing.md` that the scripts run under
  any POSIX awk (the image's is `mawk`).
- Version bump and changelog.

Out of scope:

- Other awk in `ci/` and `docker/`: no `gawk`-only functions or
  variables found (`asort`, `gensub`, `strftime`, `PROCINFO`, `FPAT`,
  `IGNORECASE`, `BEGINFILE`, `RT`), and their `ci/test.sh` cases pass
  under `mawk` in the same `CI` run (78 passed). An evaluation-order
  slip elsewhere would show as a failing case once the image is
  rebuilt.
- Running `ci/test.sh` under several awks: the image has one, and
  `CI` uses it.

## Sources of truth

- `gh run view 48331802451 --log-failed` (above).
- In the local image: `mawk` on the same assignment prints `,f1,f2`;
  `/etc/alternatives/awk` → `/usr/bin/gawk`.
- `git show de15a57 -- docker/dev/Dockerfile`: `postgresql`,
  `mariadb-server`, `mariadb-client`, `postgresql-common` removed.
- POSIX awk leaves the order of evaluating an assignment's operands
  unspecified.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a tooling fix | No editor behaviour changes |
| Fix | Portable awk in `group()`: `if (key in files) files[key] = files[key] "," $4; else { keys[++n] = key; files[key] = $4 }` | The script then means the same under any awk; the bug is in the script, not the image |
| Install `gawk` in the image instead | No | It would hide a script relying on unspecified behaviour and add a package only to keep that; Debian's default awk is what users and `CI` get |
| Test | Keep the existing "pins grouped by file" case; no new case | It already fails under `mawk` and passes under `gawk`; with the rebuilt image it runs under the same awk as `CI` |
| Local image | `make docker-build`, then remove the old containers and replaced images (`docker compose rm -f`, `docker image prune -f --filter label=com.docker.compose.project=glyph`) | The stale image hid the failure; local checks must match `CI` |
| Version bump | Next **patch**, untagged | Tooling fix (`docs/process.md`) |
| Changelog | `### Fixed`: `make deps-check` lists each pin's workflow files without a leading comma | The visible effect of the fix |

## Files created / modified

- `ci/pins.sh`: `group()`.
- `docs/architecture/testing.md`: POSIX awk line next to `ci/test.sh`.
- `Cargo.toml`, `Cargo.lock`: workspace version (next patch).
- `CHANGELOG.md`, `docs/roadmap.md`, this plan's status.

## Phase A — Reproduce

- `make docker-build`; prune old containers and images.
- `docker compose run --rm dev ci/test.sh`: "pins grouped by file"
  fails as in `CI` (`readlink -f "$(command -v awk)"` is `mawk`).

## Phase B — Fix

- Rewrite `group()` as decided.
- `ci/test.sh` in the container: all pass under `mawk`. The same
  `group` input through the host's `gawk` (a shell function, no build)
  gives the same output.
- shellcheck over `ci/pins.sh`.

## Phase C — Record

- Version, `cargo update --workspace --offline`, changelog,
  `testing.md`, roadmap row, status.
- `make lint` (the version moved); full check left to `CI`.

## Tests

- Existing `ci/test.sh` case "pins grouped by file" passes under the
  image's `mawk`.
- `CI` on `master` green after landing, including `cargo deny` with
  change 237's bumps.

## Definition of done

- `ci/test.sh` passes in the rebuilt local image; shellcheck clean;
  `make lint` clean; full check left to `CI`.
- Version raised one patch, `CHANGELOG.md` `### Fixed` entry,
  `testing.md` line, roadmap row done.

## Open risks to watch during implementation

- The rebuilt image may fail other `ci/test.sh` cases or scripts that
  `CI` has not reached yet (`CI` stopped at `ci/test.sh`, before clippy,
  nextest and `cargo deny`). Failures caused by the awk switch are fixed
  here; anything else is reported and planned separately.
- The rebuild pulls a newer `rust:1.100.0-trixie` base and Debian
  packages; a tool version change showing up in tests is reported.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.13.2 (untagged). `ci/test.sh` passes in the rebuilt image
(`awk` is `mawk`, 79 passed); the host's `gawk` gives the same `group`
output; shellcheck and `make lint` clean. Full check left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| — | — | — |
