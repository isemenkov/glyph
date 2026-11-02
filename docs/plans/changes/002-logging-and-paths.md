# Change 002 Implementation Plan — Logging and XDG paths

Step S02 of the [implementation plan](../../implementation-plan.md#phase-0--decisions-before-code):
pick the logging facade, add a file logger to the binary that writes
under `$XDG_STATE_HOME/glyph/` and rotates by size, and resolve the
XDG base directories with std alone. After this change `glyph` starts,
writes one log line and exits (there is no window until K2/S09).

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [workspace.md](../../architecture/workspace.md),
[concurrency.md](../../architecture/concurrency.md),
[config.md](../../architecture/config.md).

## Scope recap

In scope:

- `log` facade as a workspace dependency, used by `glyph` only for now.
- XDG path resolution in the binary: config, state and cache dirs for
  Glyph, per the XDG Base Directory spec, from std.
- File logger in the binary: `$XDG_STATE_HOME/glyph/glyph.log`, one line
  per record, rotated by size to `glyph.log.1`.
- Level from the `GLYPH_LOG` environment variable, default `info`.
- Fallback to stderr when the log file cannot be opened.
- `main` sets up the logger and logs a start line with the version.
- New architecture topic `files.md` (paths and logging now; file safety
  and recovery sections come with S13 and S16).

Out of scope:

- `log` in other crates: each crate adds the edge when it first logs.
- `:log` command that opens the log in a buffer: S14 (needs buffers and
  `:` commands).
- Panic hook (logging panics, writing recovery files): S16.
- Per-target filters (quieting `wgpu` / `winit`): first change that adds
  a chatty dependency (K2).
- Log level as a config key: S08 may add it.
- `tracing`: revisited with profiling in S35.

## Sources of truth

- [Files, crash safety and logging](../../research/Files,%20crash%20safety%20and%20logging.md),
  sections "Logging" and "XDG paths" (unverified input).
- [XDG Base Directory Specification 0.8](https://specifications.freedesktop.org/basedir-spec/latest/):
  defaults, "relative paths are invalid and should be ignored", state
  directory created with mode `0700`.
- `log` 0.4.35 docs: `Log` trait, `set_boxed_logger`, `set_max_level`.
- Howard Hinnant, `civil_from_days` (public domain), for UTC dates
  without a time crate.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Facade | `log` 0.4.35 | Smallest; pure crates can log without doing I/O; `tracing` spans only pay off with profiling (S35), its tree is larger |
| Logger implementation | Own `FileLogger` in `crates/glyph/src/log_file.rs`, no `simplelog` / `fern` / `flexi_logger` | One file, one format, size rotation: about 100 lines with std; process rule "std first" |
| Which crates depend on `log` now | Only `glyph` | Same rule as change 001: edges come with the code that uses them |
| Paths module | `crates/glyph/src/paths.rs`, `Paths::resolve(env)` where `env: impl Fn(&str) -> Option<OsString>` | Pure function over an env lookup, so tests need no process env; lives in the binary because it reads the environment and pure crates do no I/O; S08 passes the config dir to `glyph-config` |
| XDG rules | `$XDG_X_HOME` used only if set, non-empty and absolute; else `$HOME/.config`, `$HOME/.local/state`, `$HOME/.cache`; `glyph` appended | Spec; relative values ignored as the spec says |
| No `HOME` and no valid XDG var | `Paths::resolve` returns an error; logger falls back to stderr | No sane place to write; editor still runs |
| No `dirs` / `directories` crate | Std | Three paths, one platform (research agrees) |
| State dir creation | `DirBuilder` with `recursive(true)` and `mode(0o700)` (`DirBuilderExt`, safe code) | Spec asks `0700` for created dirs; existing dirs left as they are |
| Log file | `glyph.log` in the state dir, opened append | Research path |
| Rotation | At open and after each write: size ≥ 1 MiB → rename to `glyph.log.1` (replacing it), reopen | One previous file is enough to read the last session; bounded at about 2 MiB |
| Line format | `2026-11-02T10:15:03.123Z INFO 12345 glyph: message` (UTC, level, pid, target, message) | Sortable; pid tells two running instances apart in one file |
| Timestamps | Own UTC formatting from `SystemTime` with `civil_from_days` | Std has no calendar; a time crate for one format is not worth it |
| Writes | `Mutex<State>` with the open `File` and its size; one `write_all` per formatted line, no `BufWriter` | Lines reach the file before a crash; log volume is small; poisoned lock recovered with `PoisonError::into_inner` (`unwrap_used` is denied) |
| Level | `GLYPH_LOG` one of `error`, `warn`, `info`, `debug`, `trace`, `off`; default `info`; bad value → `info` plus a warning line naming the value | No config file yet; env is the usual knob |
| Open failure | Log to stderr in the same format, one warning line saying why the file could not be used | Logging must never stop the editor starting |
| Architecture doc | New topic `docs/architecture/files.md` "Files, paths and logging", row in the architecture index | No topic covers it; S13 and S16 extend the same file |
| Version bump | Patch, `0.1.1` → `0.1.2`, untagged | New backwards-compatible feature before 1.0; maintainer has not asked for a tag |

## Files created / modified

Created:

- `crates/glyph/src/paths.rs`
- `crates/glyph/src/log_file.rs`
- `docs/architecture/files.md`
- `docs/plans/changes/002-logging-and-paths.md` (this file)

Modified:

- `Cargo.toml`: `log = "0.4.35"` in `[workspace.dependencies]`; version
  `0.1.2`.
- `crates/glyph/Cargo.toml`: `log.workspace = true`.
- `crates/glyph/src/main.rs`: resolve paths, init logger, start line.
- `Cargo.lock`
- `docs/architecture/README.md`: row for `files.md`.
- `docs/architecture/workspace.md`: `log` under Dependencies with why.
- `docs/architecture/config.md`: link the config dir to `files.md`.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.2` section.

## Phase A — Paths

1. `log` in `[workspace.dependencies]` and the `glyph` manifest; version
   `0.1.2`.
2. `paths.rs`: `Paths { config, state, cache }`, `Paths::resolve(env)`,
   `PathsError` for the no-home case; `ensure_state_dir()` creating it
   with `0700`.
3. Unit tests (see Tests). `make build`, `make test`.

## Phase B — File logger

1. `log_file.rs`: `FileLogger::open(path, max_bytes)`, `Log` impl,
   rotation, line formatting, UTC timestamp helper, stderr sink.
2. `GLYPH_LOG` parsing (pure function over the string).
3. `main.rs`: resolve paths → ensure state dir → open logger (or stderr)
   → `log::set_boxed_logger` and `set_max_level` → `info!` start line
   with `CARGO_PKG_VERSION` and the log path.
4. Unit tests; manual run.

## Phase C — Docs

1. `files.md`, architecture index row, `workspace.md`, `config.md`.
2. `CHANGELOG.md`, plan status, roadmap row; check relative links.

## Tests

Unit tests in `glyph` (`#[cfg(test)]`):

- Paths: all XDG vars set and absolute; each unset → `HOME` default;
  empty value → default; relative value → default; no `HOME` with valid
  XDG vars → those used; no `HOME` and no vars → error; trailing slash
  in a var does not double the separator.
- Timestamp: epoch, a leap day (2024-02-29), 2000-03-01, end of year,
  millisecond rounding (truncates).
- Line format: level, pid, target, message, newline exactly once.
- `GLYPH_LOG` parsing: every level, `off`, upper case, empty, garbage.
- Logger with a temp dir under `std::env::temp_dir()` (unique per test,
  removed after): line appended; append keeps old content; rotation
  when the size limit is crossed moves the file to `.1` and keeps
  writing; second rotation replaces `.1`; state dir created with mode
  `0700`.

Checks:

- `make ci` passes (`df -h /` first).
- Manual: `docker compose run --rm dev cargo run -p glyph` writes a line
  to `~/.local/state/glyph/glyph.log` in the container; with
  `XDG_STATE_HOME=/nonexistent-ro` unwritable it logs to stderr.
- No mutation run: `glyph` is not a pure crate.

## Definition of done

- `glyph` starts, writes the start line to the log, rotates past 1 MiB.
- Paths follow the XDG spec cases above, all tested.
- `files.md`, architecture index, `workspace.md`, `config.md` updated.
- Root `Cargo.toml` version `0.1.2`; `CHANGELOG.md` has
  `## [0.1.2] - <date> (untagged)` with an `Added` entry for the log
  file and `GLYPH_LOG`.
- `make ci` green; `cargo deny` passes with `log`; incremental cache
  cleared.
- Plan status filled, roadmap row `landed`.

## Open risks to watch during implementation

- Writes take the lock and hit the file on the UI thread. Fine at
  current volume; if a later change logs per keystroke or per frame,
  move writes to a logger thread with a channel.
- Two instances rotating at once may drop a few lines (rename races).
  Accepted; pid in the line shows interleaving.
- Clippy pedantic on the date arithmetic (`cast_possible_truncation`,
  `cast_sign_loss`): use `try_from` or a scoped `allow` with a reason.
- Tests touching the file system must not write outside the temp dir;
  `Paths::resolve` never reads the real process env in tests.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `log = "0.4.35"` | `log = { version = "0.4.35", features = ["std"] }` | `set_boxed_logger` exists only with the `std` feature |
| `HOME` used as given | `HOME` counts only if non-empty and absolute, like the XDG vars | A relative `HOME` would put the log under the working directory |
| Paths joined as given | Separators normalised through `Path::components` | `PathBuf::join` keeps `/s//`; the trailing-slash test needs `/s/glyph` |
| Config and cache dirs resolved only | Also logged at `debug` on start | They have no other reader yet, and the line helps when checking paths |
| Logger tests list | Extra: rotation at open of a full file, open failure in a missing dir, pre-epoch time clamps to epoch | Cover the remaining branches of `FileLogger::open` and `timestamp` |

## Status

Landed 2026-11-02 in 0.1.2 (untagged). `glyph` resolves XDG paths,
creates the state dir with `0700`, logs to
`$XDG_STATE_HOME/glyph/glyph.log` with size rotation, and falls back to
stderr; `files.md` added.

| Deferred | Why | Where it would go |
|---|---|---|
| `:log` command | Needs buffers and `:` commands | S14 |
| Panic hook logging the panic | Belongs with recovery files | S16 |
| Per-target log filters | No chatty dependency yet | K2 (first `wgpu` / `winit` use) |
| Log level in `config.toml` | No config loading yet | S08 |
| `tracing` | Only useful with profiling | S35 |
