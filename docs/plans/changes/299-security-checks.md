# Change 299 Implementation Plan — Security checks in the pipeline

`cargo deny` blocks known-vulnerable, yanked and unlicensed crates and
unknown sources, and change [298](298-pipeline-tools.md) adds workflow
security (zizmor) and fuzzing. Several gaps remain:
- Nothing scans commits for leaked secrets, though the workflows hold
  the Hetzner and runner tokens. The repository is private, so GitHub's
  secret scanning would need paid Advanced Security.
- Nothing records whether anyone reviewed the code of the 386 locked
  crates. `cargo deny` only knows about versions already reported bad.
- A built `glyph` cannot be checked for vulnerable crates after
  install.
- Nothing makes a new place where Glyph starts a program (18 today:
  git, formatters, language servers, the link opener) stand out in
  review.
- There is no way to learn of an advisory between the weekly
  dependency checks, and no policy on how to report a vulnerability.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[workspace.md](../../architecture/workspace.md#dependencies),
[process.md](../../process.md#dependencies) and change 298.

## Scope recap

- **gitleaks**: one scan of the whole history now; then every `CI` run
  scans the whole history (329 commits, 39 MB, a few seconds). A
  `make hooks` target installs a pre-commit hook that scans the staged
  changes in the dev container.
- **cargo-vet**: `supply-chain/` with audits imported from
  organizations that publish them. Every locked crate must be covered
  by an imported audit, an audit of our own, or a listed exemption.
  `cargo vet --locked` runs in `CI`. New rules say how a dependency
  bump gets audited.
- **cargo-auditable**: `make release` and the Arch package build with
  `cargo auditable build`, so the binary carries its dependency list
  (`cargo audit bin`, Trivy and osv-scanner read it). `make pkg`
  checks that the section is there.
- **Clippy `disallowed_methods`** on `std::process::Command::new`:
  every place that starts a program carries
  `#[expect(clippy::disallowed_methods, reason = "...")]` naming what
  it starts and where its arguments come from. A new place fails
  clippy until it gets one.
- **Dependabot alerts** turned on (alerts only, no pull requests),
  with the maintainer's go-ahead at implementation.
- **`SECURITY.md`**: how to report a vulnerability and which versions
  are supported.

Out of scope:
- Fixing anything the checks find in Glyph's code (rotating a leaked
  token is done at once, outside any plan). Each code finding is its
  own change with a plan.
- Auditing the existing exemptions. They shrink as imports grow and as
  bumps get audited, and `make deps-check` reports how many are left.
- SBOM files and signed releases: releases are local and untagged.
  Once releases are published, the dependency data cargo-auditable
  embeds covers most of what an SBOM gives.

## Sources of truth

- gitleaks, cargo-vet, cargo-auditable: docs at the pinned versions;
  the cargo-vet book (criteria, imports, exemptions, `--locked`).
- Clippy `disallowed_methods` and `#[expect]` with `reason`.
- Arch Rust package guidelines (`cargo-auditable` in `makedepends`).
- `docker/ci.sh`, `docker/dev/Dockerfile`, `docker/arch/pkg.sh`,
  `packaging/arch/PKGBUILD`, `Makefile`, `ci/pins.sh`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling, not a feature or an experiment | Users see nothing, apart from the binary's dependency section |
| Secret scanner | gitleaks | Free (MIT) and works offline in the container. trufflehog's strength is checking found keys against live services, which needs network and sends the key away; we do not want either |
| gitleaks in `CI` | `gitleaks git` over the whole history, checkout with `fetch-depth: 0` | History is small. Scanning everything also catches a secret added and removed in one push, which a working-tree scan misses |
| gitleaks config | `.gitleaks.toml` extends the default rules; each allowlist entry has a description (the public `glyph-ci-no-private-key` SSH key, test fixtures with fake tokens) | Fewer false positives without hiding real ones |
| Pre-commit hook | `make hooks` sets `core.hooksPath` to `.githooks/`; `pre-commit` runs `gitleaks git --pre-commit --staged` in the dev container. Opt-in | Stops a leak before it exists, not after the push. Opt-in because hooks cannot be forced and need the image built |
| Install | gitleaks as a release binary with its checksum checked (`ARG GITLEAKS_VERSION`, read by `ci/pins.sh`). `cargo-vet` and `cargo-auditable` through `cargo binstall` at exact versions | Same way as 298's actionlint and hadolint |
| Supply-chain tool | cargo-vet, not cargo-crev | Imported audits from Mozilla, Google, Bytecode Alliance, ISRG, Zcash and Embark cover many common crates; crev's web of trust is thin |
| Audit imports | Those six organizations, pinned in `supply-chain/imports.lock` | Most audited crates come from them; `imports.lock` keeps `CI` reproducible and offline |
| Criteria | `safe-to-deploy` for what `glyph` links; `safe-to-run` for dev-dependencies, build tools and `glyph-bench` / `glyph-fuzz` | cargo-vet's standard split: shipped code needs the strict level |
| Start | `cargo vet init` lists every crate imports do not cover as an exemption, then `cargo vet prune` | The tree passes on day one. Exemptions are recorded debt, not silence |
| Who certifies an audit | The maintainer (`cargo vet certify` under their name). The agent prepares the review: `cargo vet diff` of the bump, read in full, with findings in the plan. When nobody reviews, a bump adds an exemption with the maintainer's OK, named in the plan | An audit is a statement by a person. The agent's reading is input to it, not the audit |
| `CI` | `cargo vet --locked` in `docker/ci.sh` after `cargo deny` | Fails when a new or bumped crate has no audit, import or exemption. `--locked` uses no network |
| `deps-check` | Adds `cargo vet` (refreshes imports, reports new imported audits and how many exemptions are left) and `cargo vet prune` suggestions | Imports grow, so the exemptions shrink when the weekly check sees new audits |
| Process rules | `docs/process.md` Dependencies and `CLAUDE.md`: a dependency plan names how each new or bumped crate passes `cargo vet` (import, audit by the maintainer, or exemption with a reason) | Required by the "dependencies are changes with plans" rule |
| Auditable binary | `make release`: `cargo auditable build --release --locked -p glyph`; PKGBUILD: `cargo auditable build` with `cargo-auditable` in `makedepends`; `docker/arch/pkg.sh` checks the binary has a `.dep-v0` section | Users and distros can check an installed Glyph against new advisories without the source. The section is a few kilobytes |
| Semgrep | Not taken; clippy `disallowed_methods` instead | Semgrep's Rust rules are few and overlap clippy and `cargo deny`; registry rules change under a pinned tool unless vendored, and its license limits vendoring. The risk worth flagging, places that start programs, clippy enforces exactly and deterministically in the existing step |
| Disallowed methods | `std::process::Command::new` (each site needs an `#[expect]` with a reason) | Starting programs is where text from documents, config or servers could become a command or an option. Each site states that its program and arguments are safe |
| CodeQL | Not taken | Its license needs GitHub Advanced Security on private repositories |
| Dependabot | Alerts on (`gh api -X PUT repos/<repo>/vulnerability-alerts`), security update PRs off; asked before turning on | Free on private repos. Mails RustSEC and GitHub Actions advisories as they appear, between weekly checks. No PRs: commits go straight to `master` |
| `SECURITY.md` | `.github/SECURITY.md`: supported versions (the newest), reporting through GitHub private vulnerability reporting once the repo is public, until then the contact the maintainer names, expected answer time | Reporters need one place; GitHub shows the file on the Security tab |
| Version | Next patch, untagged | Tooling |

## Files created / modified

Created:
- `.gitleaks.toml`, `.githooks/pre-commit`, `.github/SECURITY.md`.
- `supply-chain/config.toml`, `supply-chain/audits.toml`,
  `supply-chain/imports.lock`.

Modified:
- `docker/dev/Dockerfile` (gitleaks, cargo-vet, cargo-auditable),
  `docker/arch/Dockerfile` (`cargo-auditable`), `docker/arch/pkg.sh`
  (section check), `packaging/arch/PKGBUILD`.
- `docker/ci.sh` (gitleaks, `cargo vet --locked`),
  `.github/workflows/ci.yml` (`fetch-depth: 0`), `Makefile` (`release`,
  `deps-check`, `hooks`), `ci/pins.sh` and `ci/test.sh` (gitleaks pin;
  shared with 298, whichever lands first adds the `ARG` reader).
- `clippy.toml` (`disallowed-methods`) and the 18 `Command::new`
  sites in `crates/` (one `#[expect]` each).
- Docs: `docs/architecture/workspace.md` (CI tools; a "Supply chain"
  section: criteria, imports, how exemptions shrink;
  `Last checked` stays as is), `docs/architecture/testing.md` (Cloud
  runs `CI` row), `docs/process.md` and `CLAUDE.md` (Dependencies:
  `cargo vet`; Git: `make hooks`), `docs/architecture/code-map.md`
  only if `Command::new` sites move (they should not),
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Secrets

gitleaks in the image, `.gitleaks.toml`, the full-history scan (its
report goes under Status), `CI` step with full checkout, `make hooks`.
A real secret found in history is reported to the maintainer at once
for rotation, before anything else in this plan.

## Phase B — Supply chain

cargo-vet in the image, `cargo vet init`, imports, criteria per
dependency kind, `prune`, `CI` step, `deps-check`, process rules.
Record the start under Status: crates covered by imports, exemptions.

## Phase C — Auditable binary

`make release`, PKGBUILD, Arch image, `pkg.sh` check. Run `make pkg`
once.

## Phase D — Program starts

`disallowed-methods` and one `#[expect]` per site. If a site's reason
cannot be written honestly (say, an argument from a document that
might start with `-`), list it under Status as a follow-up change
rather than fixing it here.

## Phase E — Alerts and policy

`SECURITY.md`; Dependabot alerts on after the maintainer's yes.

## Tests

- `ci/test.sh`: the gitleaks pin is read; the hook script's exit codes
  (with a planted fake key, then without it).
- `gitleaks git` passes on the history with the allowlist, and fails
  on a planted fake AWS key in a scratch commit (not kept).
- `cargo vet --locked` passes; adding a scratch crate version not in
  any import fails it (not kept).
- `cargo clippy --workspace --all-targets` passes; a scratch
  `Command::new` without `#[expect]` fails it (not kept).
- `make pkg` passes its section check.
- `docker compose run --rm dev docker/ci.sh --check` steps that this
  change adds, then `make lint`. The full check is left to `CI`.

## Definition of done

- gitleaks and `cargo vet --locked` run in `make ci` and `CI`, and the
  tree passes them.
- Release and package binaries carry their dependency data.
- Every `Command::new` has an `#[expect]` with a reason.
- `SECURITY.md` exists; Dependabot alerts are on, or the maintainer
  declined (recorded under Deviations).
- `CHANGELOG.md` has a Changed entry; `Cargo.toml` at the next patch,
  untagged; docs, rules, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The history scan finds a real token: rotation comes first, and the
  commit stays in history (rewriting `master` needs the maintainer's
  explicit decision).
- Many exemptions at start (Wayland, wgpu and tree-sitter grammar
  crates are rarely audited by others). The number is recorded, not a
  failure; it shapes how heavy bumps feel.
- `cargo vet` imports need network once; if an import URL moves, it is
  dropped and noted under Deviations.
- `cargo auditable` must not change the binary's code; check `make
  bench-check` numbers stay the same.
- The Arch package's `cargo-auditable` must be in Arch's `extra`
  repository at build time; otherwise PKGBUILD falls back to plain
  `cargo build` and the deviation is recorded.
- `disallowed_methods` also fires in tests and benches; those sites get
  the same `#[expect]`, or the lint is allowed in `glyph-bench` with a
  reason.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The repository is private (secret scanning, CodeQL and vulnerability reporting judged by that) | It is public at implementation. `SECURITY.md` names GitHub's private vulnerability reporting right away; gitleaks stays, as it also runs before a commit. CodeQL and GitHub's own secret scanning are free now and left to the maintainer | The plan's premise was out of date |
| Allowlist for the public `glyph-ci-no-private-key` SSH key and fake tokens | One entry: the progress token of a recorded TypeScript server session, by path and value | The default rules report nothing else |
| `safe-to-run` for build tools | Build dependencies of `glyph` stay at `safe-to-deploy` | `cargo vet`'s default, and stricter: a build script runs on every builder's machine |
| Disallowed: `std::process::Command::new` | Also `async_process::Command::new`, which is `smol::process::Command::new` | It starts programs just the same; nothing uses it today |
| 18 sites | 20 | Sites in tests and a bench counted |
| The hook scans what is staged | It also hands the commit's own index to the container | `git commit -a` and `git commit <path>` stage into another index file, which the scan would miss |
| `pkg.sh` gets the section check | Its usage line check also takes today's text | It still expected the line from before `ssh://` targets, so `make pkg` failed before the new check |
| `make bench-check` numbers with `cargo auditable` | The code sections of a plain and an auditable release build compared | The benches are not built with `cargo auditable` |
| `make deps-check` runs `cargo vet`, suggests `prune` | Runs `cargo vet prune`, then `cargo vet --locked` | `prune` fetches the imports itself; its result shows in `git diff` |

## Status

In progress: implemented in 0.13.72 (untagged); the `CI` run and the
repository settings of Phase E are open.

- History scan: 363 commits in 6 to 20 s, three hits, all one random
  progress token in a recorded language server session. No real secret.
- `cargo vet` at the start: 381 crates, 84 fully covered by imports, 3
  partly, 294 exempt (279 `safe-to-deploy`, 15 `safe-to-run`).
- Planted problems fail: a key staged or taken by `git commit -a`
  (`ci/test.sh`), a crate without its exemption, a `Command::new` of
  `std` and of `smol` without an `#[expect]`.
- The release binary has a `.dep-v0` section of 3.8 kB. Its code is 64
  bytes smaller than a plain build's, of 20 MB: not byte for byte the
  same, and `make bench-check` was not run.
- `make pkg` on a scratch commit of this change built the package and
  then failed in `check()`: `glyph-core`'s property test
  `searches_find_what_whole_scans_find` panicked on a random case. The
  test's own reference search subtracts `bound - end` below zero when
  the bound ends inside a character at the text's start; the searches
  themselves saturate there. Not from this change. With `check()`
  skipped the package builds, installs, starts and has its dependency
  list; a full `make pkg` has not passed yet.
- Clippy on the workspace, the 698 tests of `glyph`, `ci/test.sh`,
  `cargo deny` and the static checks pass locally.

- Dependabot alerts are on, security update pull requests off.

Still to do: `CI` on `master`; private vulnerability reporting, which
`SECURITY.md` points to, is still off on GitHub.

| Deferred | Why | Where it would go |
|---|---|---|
| Auditing existing exemptions | Large; the bump rules shrink them over time | Follow-up changes, crates that `glyph` links first |
| SBOM and signed releases | Releases are local and untagged | A release change when releases are published |
| `git push` and `git switch` take branch and remote names without `--end-of-options` or a full ref (`glyph_git::push_args`, `fetch_args`, `switch_args`). A clone can create the local branch `-f` when the remote's `HEAD` names it; pushing from it with a remote given runs `git push --set-upstream origin -f`, a force push. `git switch -f` only fails | A fix, not tooling | A change of its own |
| `searches_find_what_whole_scans_find` fails on rare random cases (`pattern = "a.*?x"`, `from = 21`, `bound = 25`) | A test bug from the search changes; can also fail `CI` | A change of its own |
| CodeQL and GitHub secret scanning, free on a public repository | Judged as paid in this plan | The maintainer's decision |
