# Change 298 Implementation Plan — More checks in the pipeline

The pipeline checks Rust formatting, clippy, shell scripts, tests, doc
tests, licenses and advisories. Nothing checks the workflows, the
Dockerfiles, the TOML files, spelling, Markdown links or unused crate
dependencies. Nothing measures coverage or fuzzes the parsers that read
input from outside (language servers, SFTP servers, `git` output,
config files). The typing-latency budgets of `make bench-check` run
only by hand. This change adds all of it.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[workspace.md](../../architecture/workspace.md#ci-tools),
[testing.md](../../architecture/testing.md#cloud-runs) and change
[213](213-cloud-ci.md).

## Scope recap

- **Static checks in `docker/ci.sh`**, so in `make ci` and the `CI`
  workflow:
  - `actionlint`: workflow syntax, expressions, and shellcheck on the
    `run:` blocks.
  - `zizmor --offline`: workflow security (template injection,
    credential persistence, permissions, cache poisoning, unpinned
    actions).
  - `hadolint`: `docker/dev/Dockerfile` and `docker/arch/Dockerfile`.
  - `taplo fmt` (it applies the formatting in `make ci` and only checks
    it with `--check`, as `cargo fmt` does) and `taplo lint` on the
    repository's TOML.
  - `typos`: code, comments, docs and the text Glyph shows.
  - `lychee --offline`: relative links and anchors in the Markdown.
  - `cargo machete`: crate dependencies no source uses.
- **Coverage**: `make coverage` (`cargo llvm-cov nextest`), plus a
  `Coverage` workflow that runs weekly and by hand. It reports and
  never fails.
- **Fuzzing**: a `glyph-fuzz` workspace crate with `cargo-fuzz`
  targets, `make fuzz`, a `fuzz` dev-image stage on a pinned nightly,
  and a manual `Fuzz` workflow on a Hetzner server that keeps its
  corpus between runs.
- **Latency budgets**: the `Profile` workflow runs `make bench-check`
  on head and adds the result to its summary.
- Fixing what the new checks find in the current tree.

Out of scope:
- Fixing crashes that fuzzing finds. Each one becomes its own change
  with a plan and a unit test in the crate that crashed.
- Raising coverage. Gaps go to follow-up changes, like missed mutants.
- `miri` (`unsafe_code` is denied), `cargo-semver-checks` (no library
  is published), `cargo-hack` (no crate has features).

## Sources of truth

- actionlint, zizmor, hadolint, taplo, typos, lychee, cargo-machete,
  cargo-llvm-cov and cargo-fuzz: their docs and default configs at the
  pinned versions.
- `docker/ci.sh`, `docker/dev/Dockerfile`, `.github/workflows/*.yml`,
  `ci/hetzner.sh`, `ci/pins.sh`.
- `.github/workflows/mutants.yml`: the Hetzner gate, the server's
  lifetime and the artifact handling that `Fuzz` copies.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling, not a feature or an experiment | Users see nothing |
| Where the static checks run | `docker/ci.sh` after `shellcheck`, before clippy | Each takes seconds, and every commit gets them, as with shellcheck |
| Tool installs | Rust tools (`cargo-llvm-cov`, `cargo-machete`, `typos-cli`, `lychee`, `taplo-cli`, `zizmor`, `cargo-fuzz`) through `cargo binstall` with exact versions, like `cargo-nextest`. `actionlint` and `hadolint` as release binaries with checksums checked, versions in `ARG <NAME>_VERSION` lines | The image already does both. Checksums match how `ci/hetzner.sh` downloads `hcloud` |
| Pins in `make deps-check` | `ci/pins.sh` also reads `ARG ACTIONLINT_VERSION` and `ARG HADOLINT_VERSION` from the Dockerfile | Every downloaded tool shows up in the weekly report |
| Action pins under zizmor | zizmor's default policy: `actions/*` stays on major tags; third-party actions (`docker/*`) are pinned by commit SHA with a `# vX.Y.Z` comment, which `ci/pins.sh` learns to read | Workflows hold Hetzner and runner tokens; a moved tag on a third-party action could run anything with them |
| zizmor findings | Fixed, or suppressed inline with a reason when they do not apply | Same rule as clippy allows |
| `cargo machete` over `cargo udeps` | `cargo machete` | Runs on stable in seconds without a build. `udeps` needs nightly and a full build. False positives go in `[package.metadata.cargo-machete] ignored` with a reason |
| taplo scope | Every tracked `*.toml` except frozen inputs (`crates/glyph-bench/fixtures/`, `ci/testdata/`); `reorder_keys` off; `.taplo.toml` | Frozen bench inputs must stay byte for byte. Key order carries meaning in `Cargo.toml` and the keymaps |
| typos scope | `_typos.toml` excludes `docs/research/` (frozen), bench fixtures, test data, insta snapshots, PNG references and `Cargo.lock`; project words listed in it | Frozen files cannot be fixed |
| lychee mode | `--offline`: relative links and `#anchors` only, over `docs/` (not `docs/research/`), `README.md`, `CHANGELOG.md`, `CLAUDE.md` | No network in `CI`, no flakes from outside sites. Checks the "every relative link resolves" rule by machine |
| Coverage workflow | `Coverage` (`coverage.yml`), Mondays and by hand, `ubicloud-standard-2`, dev image. The HTML report is an artifact and the per-crate line coverage goes in the job summary; no threshold | Running tests with instrumentation roughly doubles their time, too slow for every push. A threshold rewards tests that only touch lines; mutants already judge test quality |
| Coverage toolchain | `llvm-tools-preview` added to `rust-toolchain.toml` components | `cargo-llvm-cov` needs it at the pinned toolchain |
| Fuzz engine | `cargo-fuzz` (libFuzzer) with AddressSanitizer | The standard tool in Rust. AddressSanitizer is almost free here (`unsafe` is denied) and still catches problems in the C of tree-sitter grammars |
| Fuzz toolchain | A pinned nightly (`ARG FUZZ_TOOLCHAIN=nightly-YYYY-MM-DD`) in a new `fuzz` stage of the dev image, compose service `fuzz`; `dev` and `CI` stay on stable | `-Zsanitizer` needs nightly; keeping it out of the `dev` stage keeps `CI` and mutants untouched |
| Fuzz crate | `crates/glyph-fuzz`, a workspace member with `publish = false`, one `[[bin]]` per target (`test = false`, `doc = false`). Its dependencies go in `[workspace.dependencies]`. It is not a pure crate and mutants skip it | As a member it builds and gets linted by clippy in `CI` on stable, so the targets cannot rot. It follows the one-declaration rule |
| Fuzz targets | `lsp_framer` (bytes fed in random chunks to `Framer::feed`), `lsp_message` (a body decoded as a server message), `sftp_packet` and `ssh_config` (`glyph-remote`), `git_output` (bytes to each `glyph-git` `parse_*`, picked by the first byte), `config` (`Config::parse`, `keymap::parse`, `Theme::parse`, `Languages::parse`, `Key::parse`), `syntax_edits` (each bundled language: parse, random edits, highlights, injections), `core_edits` (random change sets on a rope, checked against a `String`) | Every place where text from outside or a user's file reaches a parser |
| Fuzz runs | `Fuzz` workflow (`fuzz.yml`), manual: targets (empty: all), minutes per target (default 20), server type, `max-price`; `ci/hetzner.sh ci-passed` gate as in `Mutants`. It starts from the newest `fuzz-corpus` artifact, uploads the minimized corpus (`cargo fuzz cmin`) and any crashes, and the summary lists crashes per target | One idea throughout: long runs on Hetzner, never on every push. Keeping the corpus makes each run start where the last stopped |
| Fuzz licenses | `libfuzzer-sys` carries `NCSA` (LLVM's libFuzzer): an `exceptions` entry for it in `deny.toml` with a reason, not a global allow | A fuzz-only crate never ships in `glyph`; the exception keeps the license list for the product unchanged |
| Latency budgets in `Profile` | After the timings, `make bench-check` on head's tree; a pass/miss table per case in the summary; a miss does not fail the job | The budgets are set for the maintainer's machine and lavapipe, so on a Hetzner CPU they inform and do not gate. `Profile`'s base/head comparison stays the regression check |
| Make targets | `coverage`, `fuzz` (`ARGS="<target> [-- libFuzzer flags]"`), `fuzz-list` | Like `bench` and `mutants` |
| Version | Next patch, untagged | Tooling |

## Files created / modified

Created:
- `crates/glyph-fuzz/Cargo.toml`, `crates/glyph-fuzz/fuzz_targets/*.rs`
  (one per target above).
- `.github/workflows/coverage.yml`, `.github/workflows/fuzz.yml`.
- `.taplo.toml`, `_typos.toml`, `lychee.toml`.
- `docker/fuzz.sh` (runs the chosen targets for the minutes given,
  then `cmin`; reports crashes), `docker/coverage.sh` (llvm-cov run
  and per-crate summary table).

Modified:
- `docker/dev/Dockerfile` (tools, `fuzz` stage),
  `docker-compose.yml` (`fuzz` service), `rust-toolchain.toml`
  (`llvm-tools-preview`), `docker/ci.sh`, `Makefile`, `deny.toml`,
  `Cargo.toml` (member, workspace dependencies, version), `Cargo.lock`,
  `.cargo/mutants.toml` (skip `glyph-fuzz`),
  `ci/pins.sh` and `ci/test.sh` (SHA pins with tag comments, Dockerfile
  `ARG` pins, tests for both), `ci/hetzner.sh` if `Fuzz` needs a server
  kind of its own.
- `.github/workflows/*.yml`: zizmor fixes, SHA pins for `docker/*`;
  `profile.yml` (budget step and summary).
- Every file where the new checks find something: TOML reformatted,
  typos fixed, broken links fixed, unused dependencies removed.
  Frozen files stay as they are.
- Docs: `docs/architecture/workspace.md` (CI tools, `glyph-fuzz` in
  Crates, why each tool), `docs/architecture/testing.md` (Cloud runs
  rows for `Coverage` and `Fuzz`, new sections Coverage and Fuzzing,
  `Profile` row), `docs/architecture/code-map.md` (`glyph-fuzz`),
  `docs/process.md` (check table: `.taplo.toml`, `_typos.toml`,
  `lychee.toml` are config), `docs/roadmap.md`, `CHANGELOG.md`.

## Phase A — Static checks

Install actionlint, zizmor, hadolint, taplo, typos, lychee and
cargo-machete in the image; their configs; their steps in
`docker/ci.sh`. Fix what they report, one commit-sized pass per tool.
Pin `docker/*` actions by SHA. Update `ci/pins.sh` and `ci/test.sh`.

## Phase B — Coverage

`llvm-tools-preview`, `cargo-llvm-cov`, `docker/coverage.sh`,
`make coverage`, `coverage.yml`. Record the first per-crate numbers in
`testing.md`.

## Phase C — Fuzz crate and targets

`glyph-fuzz` with the eight targets, the `deny.toml` exception, the
`fuzz` image stage and service, `make fuzz` / `fuzz-list`. Run each
target locally for five minutes in the container; crashes found then
are listed under Status and become follow-up changes.

## Phase D — Fuzz workflow

`docker/fuzz.sh`, `fuzz.yml` with the CI gate, corpus artifact in and
out, crash summary.

## Phase E — Budgets in `Profile`

The `bench-check` step on head and its summary table.

## Tests

- `ci/test.sh`: `ci/pins.sh` reads a SHA pin with a tag comment and an
  `ARG <NAME>_VERSION` line; `docker/fuzz.sh` and
  `docker/coverage.sh` argument handling.
- `docker compose run --rm dev docker/ci.sh --check` passes the new
  steps on the fixed tree; each tool fails on a planted problem (a
  typo, a broken link, an unformatted TOML, an unused dependency, a
  workflow `${{ github.event... }}` in `run:`, a Dockerfile `apt-get`
  without `--no-install-recommends`), checked once by hand and not kept.
- `make coverage` produces the report; `make fuzz ARGS=lsp_framer`
  runs; `make fuzz-list` lists eight targets.
- `cargo clippy -p glyph-fuzz` on stable, then `make lint`.
- `Coverage`, `Fuzz` and `Profile` started once by hand on `master`
  after the push (Fuzz and Profile cost money: asked first).
- The full check is left to `CI`.

## Definition of done

- The seven static checks run in `make ci` and `CI`, and the tree
  passes them.
- `Coverage` and `Fuzz` workflows exist and have each run once
  successfully; `Profile` shows the budget table.
- `CHANGELOG.md` has a Changed entry; `Cargo.toml` at the next patch,
  untagged; docs, code map, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `CI` time: the static checks should add under a minute. Measure the
  `Check` step before and after; the `fuzz` stage must not slow the
  `CI` image build (it is a separate target).
- `libfuzzer-sys` compiles libFuzzer's C++: on stable it must build
  for clippy without the fuzz flags. If not, the crate leaves the
  workspace (own `Cargo.lock`, built only in the `fuzz` stage), and
  that is recorded as a deviation.
- zizmor may flag `actions/cache` restore in `CI` as cache poisoning;
  the cache is saved only on `master` pushes, which may justify an
  inline suppression.
- Coverage under instrumentation with the lavapipe render tests may
  exceed the nextest slow-timeout; a `coverage` nextest profile with a
  longer timeout if so.
- typos and lychee may report many items at first; fixing them may
  touch many docs. Landed plans may only change their status,
  deviations and roadmap row, so typos and broken links inside landed
  plans' bodies are excluded in the configs (named per file), not
  edited.
- The nightly pin will go stale; `make deps-check` cannot see it.
  Bumping it is a config-only change.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| zizmor's default policy for action pins | The same policy written out in `.github/zizmor.yml` | At 1.33.1 the default asks for a commit SHA from `actions/*` too |
| Configs `.taplo.toml`, `_typos.toml`, `lychee.toml` | Also `.github/actionlint.yaml` (Ubicloud's runner label) and `.hadolint.yaml` (two rules left out, with reasons) | Both tools report them otherwise |
| `taplo-cli` through `cargo binstall` | Release binary, its checksums written into the Dockerfile, version read by `ci/pins.sh` | `binstall` finds no binary and compiles it for minutes at every image build; taplo publishes no checksums |
| `cargo-fuzz` in the dev image | In the `fuzz` stage alone | Nothing else uses it |
| `.cargo/mutants.toml` skips `glyph-fuzz` | Unchanged | `docker/mutants.sh` names the crates it mutates |
| Typos and broken links of landed plans left out per file | Left out per word and per link target | The rest of those files stays checked |
| Budget table from `make bench-check`'s output | The bench prints a line per case, met or missed; `docker/bench-profile.sh budgets` makes the table | It printed the misses alone |
| `config` target: five parsers | Also `snippets::parse` | A user's file as well |
| Fuzz flags not named | `-timeout=30 -rss_limit_mb=4096 -len_control=0` | With libFuzzer's default the slow targets stayed at inputs of 4 to 11 bytes |

## Status

Done: implemented in 0.13.71 (untagged).

- The seven static checks pass on the tree, together in 3.5 s on 4 CPUs.
  Each failed on a planted problem; `cargo machete` found one in
  `glyph-core` but missed one in `glyph-bench`.
- The checks found no real typo and no unused dependency; one broken
  anchor in `concurrency.md`, an unquoted variable in the reaper
  workflow and Dockerfile findings were fixed.
- The eight fuzz targets ran five minutes each, all at once on 4 CPUs:
  no crash.

- `make coverage`: 4281 tests pass, 91.2 % of the lines; the numbers per
  crate are in [testing.md](../../architecture/testing.md#coverage).
- On the final images, `make fuzz-list` lists eight targets, `make fuzz`
  ran `lsp_framer` for a minute, and `docker/fuzz.sh batch 1` ran and
  minimized all eight: no crash.
- `make bench-check` prints a line per case and the table is made from
  them. All six lavapipe cases miss their budgets: 29 ms of 13 ms at 4K
  and 8 to 10 ms of 6 ms at 1080p, nearly all of it `draw`, with other
  programs running. Change 167 measured 12.2 ms for the 4K `type_char`
  draw. This change touches no drawing code; the cause is not known.

- `Profile` ran on `87bad1f` on 2026-12-24 (run 51587877268) and printed
  the budgets: on the Hetzner server the three 1080p cases meet theirs
  (4.4 to 5.7 ms of 6 ms), the three 4K cases miss (17.2 to 18.0 ms of
  13 ms).

- `Coverage` ran on `92d57da` on 2026-12-27 (run 52098342270) in 9 min
  and passed: 91.8 % of the lines, the least in `glyph` with 75.2 %.

- `Fuzz` ran on `92d57da` on 2026-12-27 (run 52098578282) in 2 h 57 min
  for 0.08 EUR net and passed: the eight targets, 20 minutes each on 8
  CPUs from an empty corpus, found no crash, hang or memory overrun.
  `syntax_edits` was still finding new coverage at the end (about 65
  runs a second); `ssh_config`, `sftp_packet` and `core_edits` had
  nearly stopped. The corpus is kept for the next run.

`CI` is green on `d475e00`.

| Deferred | Why | Where it would go |
|---|---|---|
| Fixes for fuzz crashes | Each is its own bug | One change per crash |
| Coverage gaps | Mutants and coverage judge them together | Follow-up changes, like missed mutants |
| Fuzzing on a schedule | Costs money each run; see what manual runs find first | A schedule trigger on `fuzz.yml` |
