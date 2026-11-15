# Change 119 Implementation Plan — Install

Glyph has no way to install it: it runs only through `make run` in the
`gui` container. The maintainer wants it as their everyday editor in
place of PhpStorm, installed like Zuno (change 030 of that project)
and Locus: a user-local install, a system-wide install, an Arch
package, and desktop integration (launcher, icon, "Open with" for
source files). Packaging, not an experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md) (dev image,
make targets) and [testing.md](../../architecture/testing.md).

## Scope recap

In scope:

- `make release`, `make install` (user-local, `~/.local`),
  `sudo make install-system` (`/usr/local`, `PREFIX`, `DESTDIR`),
  `make uninstall`, `sudo make uninstall-system`.
- `dist/glyph.desktop`: launcher, `MimeType` list so file managers
  offer "Open with Glyph", activation (startup notification).
- An app icon: a scalable SVG of the "G|" mark and PNGs rendered from
  it, installed in the `hicolor` theme.
- The window's Wayland `app_id` set to `glyph`, so the compositor and
  task bars match windows to `glyph.desktop` (its icon, its name, one
  group). Today the window sets only a title.
- `packaging/arch/PKGBUILD` for `glyph-git`; `make pkg` builds it from
  `HEAD` in an Arch container, lints it, installs it there and checks
  that the installed binary starts (decided below).
- README Install section, including the one `xdg-mime` command that
  makes Glyph the default for text files (install never changes MIME
  defaults).

Out of scope (deferral table): publishing to the AUR; a tagged `glyph`
package; other distributions; making Glyph the default MIME handler
automatically; opening a directory as a project from the command line
or file manager (`glyph DIR`).

## Sources of truth

- Zuno change 030 (`../zuno/docs/plans/changes/030-install.md`) and its
  `Makefile`, `packaging/arch/PKGBUILD`, `docker/arch/`: the shape this
  change copies (build as user, copy as root, write-new-then-rename,
  `make pkg` from a clean `HEAD`).
- Locus `xtask/src/install.rs` and `dist/locus.desktop`: desktop file
  next to the binary, layout under one prefix.
- [Desktop Entry Specification 1.5](https://specifications.freedesktop.org/desktop-entry-spec/latest/):
  `Exec` field codes (`%f` one file), `StartupWMClass`,
  `StartupNotify`, `MimeType`, `Categories` registry.
- [Icon Theme Specification](https://specifications.freedesktop.org/icon-theme-spec/latest/):
  `hicolor` fallback theme, `scalable/apps` and `<N>x<N>/apps`.
- Arch [Rust package guidelines](https://wiki.archlinux.org/title/Rust_package_guidelines)
  and [VCS package guidelines](https://wiki.archlinux.org/title/VCS_package_guidelines).
- winit 0.30.13 `platform::wayland::WindowAttributesExtWayland::with_name`
  (sets the `xdg_toplevel` `app_id`).
- `crates/glyph/src/main.rs` (`USAGE = "usage: glyph [--] [FILE]"`,
  one file; a second `glyph` joins the running one) and
  `crates/glyph/src/app.rs` (`Window::default_attributes().with_title`).
- `assets/glyph_logo_on_light.png`, `assets/glyph_logo_on_dark.png`:
  the full logo with the word mark; unreadable below about 64 px.
- Host: Arch, glibc 2.44; dev image `rust:1.100.0-trixie` (glibc 2.41),
  so a binary built there runs on the host.
- The maintainer's answers (2026-11-15): install routes "make the best"
  (Zuno's set taken: user-local, system-wide, Arch package); full
  desktop integration; MIME default documented, not set.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, not an experiment | Packaging; the one code change (`app_id`) has no setting to try |
| Install layout, defined once | `make install-files` (internal target) copies under `$(DESTDIR)$(PREFIX)`: `bin/glyph` 0755, `share/applications/glyph.desktop` 0644, `share/icons/hicolor/scalable/apps/glyph.svg` and `share/icons/hicolor/<N>x<N>/apps/glyph.png` for N in 16 24 32 48 64 128 256 512 (0644), `share/doc/glyph/README.md`, `share/licenses/glyph/{LICENSE,OFL.txt}` 0644 | One recipe for user, system and package installs; only `PREFIX`/`DESTDIR` differ. `OFL.txt` because the binary bundles JetBrains Mono |
| User-local install | `make install`: `release`, then `install-files PREFIX=$(HOME)/.local`, then `update-desktop-database ~/.local/share/applications` and `gtk-update-icon-cache` when present (skipped silently when missing) | No sudo; `~/.local/bin` is on PATH on Arch's default profile; `~/.local/share` is in `XDG_DATA_DIRS` lookup for desktop files and icons |
| Build vs copy | `make release`: `cargo build --release --locked -p glyph` in the dev container, copied to `target/install/glyph`. `sudo make install-system` copies only, fails naming `make release` when the binary is missing | Same reason as Zuno: docker under sudo builds as root and leaves root-owned files |
| Binary replacement | Write `bin/.glyph.new`, then `mv -f` over `bin/glyph` | Copying onto a running executable fails with `ETXTBSY`; rename lets open Glyph windows keep running the old inode until restarted |
| Uninstall | `make uninstall` / `sudo make uninstall-system` remove exactly the files of the layout and empty directories they created; config, state, sessions and logs stay | User data is the user's; README says where it lives |
| Desktop entry | `Type=Application`, `Name=Glyph`, `GenericName=Text Editor`, `Comment=Modal text editor`, `Exec=glyph -- %f`, `TryExec=glyph`, `Icon=glyph`, `Terminal=false`, `StartupNotify=true`, `StartupWMClass=glyph`, `Categories=Development;TextEditor;Utility;`, `Keywords=editor;code;text;`, `MimeType=` text/plain and source types (Rust, C/C++, PHP, JS/TS, JSON, TOML, YAML, Markdown, shell, Python, HTML, CSS, XML, SQL, Makefile, diff) | `%f` because Glyph takes one file; the launcher starts one process per file and each later one joins the running window. `--` keeps a file named `-x` from being read as an option. Glyph already takes the activation token, so `StartupNotify` is honest |
| Window `app_id` | `with_name("glyph", "glyph")` on the window attributes in `App::open` | Without it the compositor cannot match windows to `glyph.desktop`: no icon, no grouping. Same id as the desktop file's basename, per the spec |
| Icon | A hand-drawn SVG of the "G\|" mark (light G, blue bar, both from the logo) on a dark rounded square; PNGs rendered from it with `rsvg-convert` once and committed in `dist/icons/`; the command in `workspace.md`. Shown to the maintainer before it is committed | The full logo's word mark is unreadable at panel sizes; the mark alone reads at 16 px. A dark tile works on light and dark panels. Committed PNGs keep `rsvg-convert` out of the build |
| Arch package | `glyph-git`, `source=("glyph::git+https://github.com/isemenkov/glyph.git")`, `pkgver()` = workspace version + `.r<count>.g<hash>`, `provides/conflicts=(glyph)`, `arch=(x86_64)`, `license=(MIT OFL-1.1)`, `makedepends=(cargo git clang)`, `depends` from `namcap` and the libraries Glyph opens at run time (`wayland`, `libxkbcommon`, `vulkan-icd-loader`, plus what `ldd` shows), `optdepends=('git: git features' 'vulkan-driver: GPU rendering')`; `package()` runs `make install-files DESTDIR="$pkgdir" PREFIX=/usr BIN=target/release/glyph` | Same reasoning as Zuno's `zuno-git`: no tags yet. `wayland-dlopen` means namcap cannot see the Wayland libraries, so they are named by hand |
| `check()` | `cargo test --frozen` on the pure crates (`glyph-core`, `glyph-config`, `glyph-syntax`, `glyph-git`) | They run anywhere; the GPU and Wayland tests need the dev image's software adapter |
| `make pkg` | Compose service `arch` (profile `pkg`, image `glyph-arch` from `docker/arch/Dockerfile`, `archlinux:base-devel` by dated tag, `cargo git clang namcap desktop-file-utils`, a `builder` user with the host UID/GID). `docker/arch/pkg.sh`: refuse a dirty tree; copy the PKGBUILD with `source` pointing at `git+file:///workspace#commit=<HEAD>`; `makepkg --syncdeps --cleanbuild`; `namcap` on PKGBUILD and package; `desktop-file-validate` on the installed entry; `pacman -U`; run `glyph --bogus` and check exit 2 with the usage line (proves it links and starts without a display); package left in `target/pkg/` | Builds exactly the commit under test with Arch's toolchain, as Zuno does. No Wayland in the container, so the start check uses the argument error path |
| Rule text | `CLAUDE.md` and `process.md` "Build and test only in the dev container" gain: "`make pkg` builds in the project's Arch container" | Otherwise `make pkg` contradicts the written rule |
| Version bump | Patch, 0.7.3, untagged | New backwards-compatible feature before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/119-install.md` (this file)
- `dist/glyph.desktop`, `dist/icons/glyph.svg`,
  `dist/icons/<N>.png` (8 sizes)
- `packaging/arch/PKGBUILD`
- `docker/arch/Dockerfile`, `docker/arch/pkg.sh`

Modified:

- `crates/glyph/src/app.rs` (`with_name`)
- `Makefile` (variables, `release`, `install`, `install-files`,
  `install-system`, `uninstall`, `uninstall-system`, `pkg`,
  `docker-build` also builds `glyph-arch`, help lines)
- `docker-compose.yml` (`arch` service and its cargo volume)
- `.gitignore` (`/stage`-style leftovers if any; `target/` already
  covered)
- root `Cargo.toml` (version), `Cargo.lock`
- `README.md` (Install section)
- `docs/architecture/workspace.md` (Install and packaging, Arch image,
  icon command), `docs/architecture/testing.md` (`make pkg`)
- `docs/process.md`, `CLAUDE.md` (container rule wording)
- `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — `app_id` and icon

`with_name` in `App::open`. Draw the SVG, render the PNGs, show them
to the maintainer. Check with `make run` on Locus that the window's
app id is `glyph` (Locus window list / `locusctl`).

## Phase B — Make targets and desktop entry

`dist/glyph.desktop`, the install and uninstall targets. Check with
`DESTDIR=<scratch>` for both prefixes (no root needed): files, modes,
names; `desktop-file-validate` on the entry; `install-system` without
a build fails with its message; `uninstall-system` leaves nothing.
`make install` into a scratch `PREFIX` while a Glyph from that prefix
runs: it keeps running.

## Phase C — Arch package

Dockerfile, service, PKGBUILD, `pkg.sh`. `make pkg` passes on a clean
clone with the change committed there (the agent does not commit the
checkout), and refuses the dirty checkout.

## Phase D — Docs

README Install (package, user-local, system-wide, uninstall, default
editor command, where user data lives), `workspace.md`, `testing.md`,
`process.md`, `CLAUDE.md`, changelog, roadmap.

## Tests

- No new unit test for `with_name` (one attribute on the window, no
  logic); checked by hand in Phase A.
- Phase B `DESTDIR` runs and `desktop-file-validate`.
- `make pkg`: `namcap` clean or warnings judged in Status; start check.
- `make ci` (Rust code changed).

## Definition of done

- Phases A–D done; `make pkg` and `make ci` pass; `make install` run
  by the maintainer on the host when they want it (the agent runs it
  only into scratch prefixes; `sudo` and `pacman -U` are theirs).
- Version 0.7.3 in the root `Cargo.toml`, `Cargo.lock` updated.
- `CHANGELOG.md`: `## [0.7.3] - <date> (untagged)`, Added: "Install:
  `make install` puts Glyph in `~/.local`, `make release` and `sudo
  make install-system` in `/usr/local`, with a desktop entry and icon;
  `make uninstall` and `make uninstall-system` remove it." and "An Arch
  package, `glyph-git`, from `packaging/arch/PKGBUILD`." and "The
  window's Wayland app id is `glyph`, so task bars show its icon."
- Plan status, roadmap row, architecture files updated.

## Open risks to watch during implementation

- Arch's `rust` may be older than the workspace's `rust-version`
  1.100; then the package cannot build until Arch catches up. If so:
  stop and ask (options: wait, or `rustup` in `makedepends`).
- Launched from the menu or "Open with", the working directory is the
  launcher's (often `$HOME`), and Glyph takes the project root from
  the working directory, not from the opened file. The dashboard's
  recent projects cover the menu case; the "Open with" case may pick
  the wrong root. Reported, not fixed here (deferred).
- `archlinux:base-devel` dated tags get pruned; the pin may need a
  config-only bump.
- `gtk-update-icon-cache` on `~/.local/share/icons/hicolor` needs an
  `index.theme` there; without one it is skipped, and icon lookup
  still works without a cache.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Categories=Development;TextEditor;Utility;` | `Categories=Utility;TextEditor;` | `desktop-file-validate`: two main categories list the entry twice in menus; `Development;TextEditor;` draws a hint that `TextEditor` wants `Utility` |
| PKGBUILD without `options` | `options=(!lto)` | makepkg's `-flto=auto` made the Tree-sitter C parsers GCC LTO objects; the link with Rust's `ld.lld` failed on undefined `ts_*` symbols |
| Licenses in `share/licenses/glyph` for every install | `LICENSEDIR` variable, default `$(PREFIX)/share/licenses/glyph`; the package passes `/usr/share/licenses/glyph-git` | namcap error: license files must be under the package name for the `OFL-1.1` identifier |
| `depends` from namcap and `ldd` | `glibc hicolor-icon-theme libgcc libxkbcommon vulkan-icd-loader wayland` | namcap: `hicolor-icon-theme` needed for the icon directories; Arch moved `libgcc_s` from `gcc-libs` to `libgcc` |
| Uninstall removes empty directories it created | Removes Glyph's own `share/doc/glyph` and `LICENSEDIR`; shared directories (`bin`, `share/applications`, `hicolor/*/apps`) stay even if empty | An install cannot tell whether it created a shared directory; removing one another program expects is worse than leaving an empty one |
| `.gitignore` maybe changed | Unchanged | All outputs land in `target/`, already ignored |

## Status

Done (0.7.3, untagged).

- Phase A: `with_name("glyph", "glyph")`; `locusctl windows` on Locus
  shows `app_id=glyph title="Glyph"`. Icon in `dist/icons/`, reads at
  16 px; shown to the maintainer with the change, not yet committed.
- Phase B: `install-system` with `DESTDIR` for `/usr/local` and `/usr`:
  13 files, binary 0755, rest 0644; entry valid; `uninstall-system`
  leaves no files; without a build it fails with "target/install/glyph
  is missing: run make release first, without sudo". `make install
  LOCAL=<scratch>` over a running binary from that prefix: the process
  kept running on the old inode (`(deleted)`), the file was replaced.
  The maintainer's own `make install` on the host is theirs to run.
- Phase C: Arch `rust` is 1.100.0, the risk did not happen. `make pkg`
  refuses the dirty checkout; in a scratch clone with the change
  committed there it builds `glyph-git-0.7.3.r<n>.g<hash>`, `check()`
  passes, the installed entry validates and `glyph --bogus` exits 2
  with the usage line. namcap warnings left, judged harmless: missing
  `Maintainer` tag (not on the AUR), "unused" `ld-linux-x86-64.so.2`
  (false positive for the dynamic loader), `wayland`, `libxkbcommon`,
  `vulkan-icd-loader` "may not be needed" (opened with `dlopen`).
- `make ci` passed: 2473 tests.

| Deferred | Why | Where it would go |
|---|---|---|
| Publishing to the AUR | Outward-facing, the maintainer's account | A change when wanted |
| Tagged `glyph` package | No tags yet | A change after the first tag |
| Other distributions | The maintainer's Arch; `install-system` covers the rest | On request |
| Default MIME handler set by install | Changes user settings; maintainer chose documenting | README command |
| `glyph DIR` and project root from the opened file | Behaviour change, not packaging | Its own change |
