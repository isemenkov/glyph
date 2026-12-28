# Change 359 Implementation Plan — Install only as the Arch package

Change request: remove `make install` and keep only the Arch package;
Glyph is installed by installing that package.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[workspace.md](../../architecture/workspace.md#install-and-packaging) and
replaces the other install routes of change [119](119-install.md).

## What happens now

The Makefile has three install routes: `make install` (`~/.local`),
`make release` with `sudo make install-system` (`/usr/local`), and
`make pkg`. The package depends on the first two: `package()` in the
PKGBUILD calls the internal target `make install-files`, which holds the
list of installed files.

## Scope recap

- The targets `install`, `install-system`, `install-files`,
  `desktop-caches`, `uninstall`, `uninstall-system`, `uninstall-files`
  and `release` go, with the variables only they use.
- The PKGBUILD lists the installed files itself.
- README: one install route, and how to remove an older install.

Out of scope: publishing to the AUR or a package repository, packages
for other distributions, building the package in `CI`.

## Sources of truth

- `Makefile`, `packaging/arch/PKGBUILD`, `docker/arch/pkg.sh`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Target name | `make pkg` stays | Documented in the process, README and architecture; it already builds and checks the package |
| List of installed files | Moves into `package()` of the PKGBUILD, same paths and modes | The package is its only user left; a Makefile target would be an install route by another name |
| `make release` | Removed | It only builds the binary for `install` and `install-system`. `make run` and `make profile` build their own |
| Rename into place, icon and desktop caches | Removed | pacman replaces files safely while Glyph runs, and its hooks update the caches |
| Installing the package | Stays a separate `sudo pacman -U`; `make pkg` ends by printing the command | The build needs no root; the install does |
| Older installs | README and changelog give the `rm` commands for `~/.local` and `/usr/local` | `make uninstall` is gone, and an old `~/.local/bin/glyph` hides `/usr/bin/glyph` when it comes first in `PATH` |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling: the editor itself does not change |

## Files created / modified

- `Makefile`, `packaging/arch/PKGBUILD`, `docker/arch/pkg.sh`.
- `README.md`, `docs/architecture/workspace.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — PKGBUILD installs the files

`package()` installs the binary, desktop entry, icons (SVG and 16 to
512), README and both licenses with `install -Dm`. `pkg.sh` prints the
`pacman -U` command.

## Phase B — Makefile and docs

Remove the targets, their variables and `.PHONY` names. Rewrite the
README's Install section and the architecture section.

## Tests

- The file list and modes of the package equal what `make install-files`
  writes today for `/usr`, compared before the target is removed.
- `make pkg` passes on a scratch commit in a clone outside the
  repository, as it builds only committed work.
- `make help` lists no removed target; no reference to one is left
  outside plans, research, fixtures and older changelog entries.
- `shellcheck docker/arch/pkg.sh`, `ci/test.sh`, `make deny` in the dev
  container. The full check is left to `CI`.

## Definition of done

- Tests above pass; `CHANGELOG.md` entry under Removed; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled.

## Open risks to watch during implementation

- Change [299](299-security-checks.md) recorded that a full `make pkg`
  had not passed yet. If it fails for a reason outside this change, that
  is reported first: without it there would be no way to install.
- `make pkg` refuses uncommitted changes, so installing work in progress
  needs a commit first. `make run` still runs it without installing.
- The package builds with Arch's Rust in its own container, without the
  dev container's cache, and runs tests: slower than `make install`.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| README and changelog give the `rm` commands | The README gives them in full; the changelog names the binary and the desktop entry and points to the README | The full list is long for a changelog entry |
| - | The architecture's supply chain section no longer names release builds | `make release` was the only one besides the package |

## Status

Implemented 2026-12-28, 0.13.108 (untagged).

- The package holds the same 14 files with the same modes as
  `make install-files` wrote for `/usr` before its removal.
- `make pkg` passes on a scratch commit in a clone, `check()` and the
  start of the installed binary included; this also settles the open
  point of change [299](299-security-checks.md).
- `shellcheck`, `ci/test.sh` (339 checks), `make deny`'s check, `typos`
  and the doc links pass. The full check is left to `CI`, not run yet:
  nothing is pushed.

| Deferred | Why |
|---|---|
| Removing `cargo-auditable` from the dev image (`docker/dev/Dockerfile`) | Only `make release` used it there. Not in this plan's scope, and it needs an image rebuild |
