# Change 010 Implementation Plan — Config and keymap loading

Step S08 of the [implementation plan](../../implementation-plan.md#editor-state-and-commands):
`glyph-config` parses `config.toml` and `keymap.toml`, ships built-in
defaults (the default keymap binds the S07 command names), and lets
user files under `$XDG_CONFIG_HOME/glyph/` override them. Unknown keys
and unknown command names are reported with file and line; a bad file
keeps the last good config. `glyph-editor` checks the bound names
against its registry; the binary reads the files and logs problems.
Key events reach the keymap only in S11.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md),
[editing-model.md](../../architecture/editing-model.md),
[files.md](../../architecture/files.md),
[workspace.md](../../architecture/workspace.md), changes
[002](002-logging-and-paths.md), [007](007-editor-documents-views-modes.md)
and [008](008-phase-1-commands.md).

## Scope recap

In scope:

- `glyph-config`: key notation (`Key`, `KeyCode`, `Modifiers`,
  `KeySequence`) with parse and print; `keymap.toml` parsed into
  bindings `(mode name, key sequence) → command name` with file and
  line; `config.toml` parsed into `Config`; built-in defaults; user
  files merged over them; errors with file, line and key.
- `glyph-editor`: `Keymap` resolved from parsed bindings against
  `Mode` and the `Registry`, unknown mode and command names reported
  with file and line; `Keymap::lookup(mode, keys)` returning a
  command, a prefix or nothing.
- `glyph` binary: read both files from the config dir at start, keep
  defaults on any error, log each problem; apply `log-level`.
- Default keymap for the sixteen S07 commands.
- `serde` and `toml` added to `[workspace.dependencies]`.

Out of scope:

- `KeyEvent` → `Key` conversion, count prefix, pending-sequence
  timeout, typed text routing: S11.
- Showing errors in the status bar: S10 / S11 (S08 logs them).
- Reload while running and file watching: S34. The API takes the
  previous good config so S34 only adds the trigger.
- `languages.toml`, `themes/*.toml`: S20 / S22. Theme, font, tab width
  and other settings: the step that first reads each one adds its key.
- Per-language (major-mode) and minor-mode keymap layers: with the
  first feature that needs a layer; S08 has the global layer only.
- Super / Hyper / Meta modifiers: S11 decides them with the layout
  question.
- Insert-mode arrow bindings: S11 (as change 008 left them).

## Sources of truth

- [config.md](../../architecture/config.md): file set, location,
  `serde` + `toml`, unknown keys are errors with file, line, key; bad
  file keeps last good config; `glyph-config` does not know the
  registry.
- [workspace.md](../../architecture/workspace.md): pure crates do no
  I/O, so `glyph-config` parses `&str`, the binary reads files.
- [files.md](../../architecture/files.md#paths): config dir from
  `Paths::resolve`; "log level in `config.toml`" planned for S08.
- Helix `keymap.toml` and key notation (`C-x`, `A-x`, `esc`, `ret`,
  `space`), MPL-2.0: read for shape only, nothing copied.
- `toml` crate docs for `Spanned<T>` and `de::Error::span()`.

## Decisions

### Files and format

| Decision | Proposal | Why |
|---|---|---|
| Keymap shape | One table per mode, each entry one binding, the key a space-separated sequence: `[normal]` / `"g h" = "goto_line_start"` | One binding per line gives file and line for free; no nested tables to merge; flat lookup by sequence. Helix nests tables per prefix, which spreads one binding over several lines |
| Key notation | Char keys by the character they produce (`a`, `A`, `$`, `é`); named keys lower-case (`esc`, `ret`, `tab`, `backspace`, `del`, `space`, `left` `right` `up` `down`, `home`, `end`, `pageup`, `pagedown`, `ins`, `f1`…`f24`); modifiers `C-`, `A-`, `S-` in any order before the key | Bindings name logical keys (S11). `space` is named because a bare space is the sequence separator |
| Shift with chars | `S-` only on named keys; `S-a` is an error saying to write `A` | One spelling per key, so two bindings can never mean the same key unseen |
| Printing | `KeySequence` prints in the canonical spelling (`C-A-x`, modifiers in fixed order); `parse(print(k)) == k` | Errors, status bar (S10) and the palette's binding list show one spelling |
| Prefix conflicts | Within one file, binding both `g` and `g h` in one mode is an error on the later line | A key cannot both run a command and wait for more |
| User keymap over defaults | Per mode, a user binding replaces the default with the same sequence and removes default bindings that are its prefix or extend it | User intent wins without having to unbind the defaults around it |
| Unbinding | Value `""` removes the default binding of that sequence | Needed to free a key; no reserved command name |
| `config.toml` keys | Kebab-case; S08 has one: `log-level` = `error` / `warn` / `info` / `debug` / `trace` / `off` | Helix and Cargo spell config keys kebab-case; only keys something reads exist, so unknown keys stay errors |
| Log level source | `GLYPH_LOG` wins over `log-level`, which wins over `info` | The env var is for one debugging run; logging starts before config is read and the level is lowered or raised after |
| Missing files | No file is not an error: the defaults are used | Fresh install has no config dir |
| Bad file | Any error rejects the whole file; the previous good value (at start: built-in defaults) stays; every problem is logged at `warn` | config.md rule; a half-applied keymap is worse than the old one |
| Collecting errors | Keymap: TOML syntax error alone, else every bad key, conflict, mode and command reported in one pass. `config.toml`: first error (serde stops there) | The keymap is the file users edit most; per-line errors are cheap there through `Spanned` |
| Error text | `<path>:<line>: <fact>`, e.g. `keymap.toml:12: no command named move_wrod` | App-message rule: the fact, no doc references; path as the user gave it (the config dir path) |

### Code

| Decision | Proposal | Why |
|---|---|---|
| Where keys live | `glyph-config::key`: `Key { code, mods }`, `KeyCode`, `Modifiers`, `KeySequence` | Pure data both the parser and S11 need; `glyph-config` has no dependency on the editor |
| Mode names | `glyph-config` keeps the mode table name as a string; `glyph-editor` maps `normal` / `insert` to `Mode` and reports others with file and line | The config crate does not know `Mode`, as it does not know the registry |
| Parse API | `keymap::parse(source: &str, file: &Path) -> Result<Vec<Binding>, Vec<ConfigError>>`; `Config::parse(source, file) -> Result<UserConfig, ConfigError>`; `Config::defaults()`, `UserConfig::apply(&Config) -> Config` | No I/O; `file` is only a label for messages; S34 calls the same with the last good config |
| Defaults | Default keymap as `default_keymap.toml` in `glyph-config/src/`, `include_str!`, parsed with the same code; default `Config` from Rust | Users read the same format as the default file; a test proves it parses |
| Resolved keymap | `glyph_editor::Keymap::resolve(defaults, user, &Registry) -> Result<Keymap, Vec<ConfigError>>`; `Keymap::lookup(Mode, &[Key]) -> Lookup { Command(&'static str), Prefix, None }`; inside: `BTreeMap<KeySequence, &'static str>` per mode, prefixes found by range | Pure, testable without a window; S11 only feeds keys; the static name comes from the registry entry |
| Registry check | A test resolves the built-in keymap against `Editor::with_builtin_commands()` with no errors, and checks every built-in command has at least one default binding | The S08 "checked against the registry" item; a renamed command fails the build's tests, not the user |
| Binary | `main` reads `<config dir>/config.toml` and `keymap.toml` (`fs::read_to_string`), applies them, resolves the keymap against the built-in registry, logs each problem; nothing else uses the keymap yet | Phase 1 has no event loop; this proves the wiring and gets the log level from config |

### Default keymap

| Mode | Bindings |
|---|---|
| normal | `h` `j` `k` `l` moves; `home` / `g h` `goto_line_start`; `end` / `g l` `goto_line_end`; `i` `a` `o`; `d` `delete_selection`; `u` `undo`; `U` `redo`; `esc` `normal_mode` |
| insert | `esc` `normal_mode`; `backspace` `delete_char_backward`; `del` `delete_char_forward`; `ret` `insert_newline` |

| Decision | Proposal | Why |
|---|---|---|
| Line start / end keys | `g h` / `g l` and `home` / `end` (Helix), not Vim `0` / `$` | `0` collides with the count prefix S11 adds (Vim special-cases it); Helix, whose model Glyph follows, binds these. Changes the "Vim `0` / `$`" wording of change 008 into the bindings only; the commands are unchanged |
| Redo key | `U` (Helix) | Vim `C-r` is free for registers later (S15) |

### Dependencies and version

| Decision | Proposal | Why |
|---|---|---|
| `serde` | 1.0.229, feature `derive` | Struct mapping for `config.toml`; std has no TOML or derive |
| `toml` | 1.1.8 (TOML spec 1.1), no default features, `parse` + `serde` + `std` | `Spanned<T>` and error spans give lines; leaving out `display` drops `toml_writer`, `preserve_order` is not needed (lines come from spans). MIT OR Apache-2.0, MSRV 1.85. Checked by `cargo deny` |
| `proptest` | Existing, dev-dependency of `glyph-config` | Key notation round-trip |
| Version bump | Patch, `0.1.8` → `0.1.9`, untagged | New backwards-compatible feature before 1.0; change 009 is docs-only and takes no version; no tag asked for |

## Files created / modified

Created:

- `crates/glyph-config/src/key.rs` (keys, sequences, parse / print)
- `crates/glyph-config/src/keymap.rs` (bindings, conflicts, merge)
- `crates/glyph-config/src/config.rs` (`Config`, `UserConfig`)
- `crates/glyph-config/src/error.rs` (`ConfigError` with file, line)
- `crates/glyph-config/src/default_keymap.toml`
- `crates/glyph-editor/src/keymap.rs` (`Keymap`, `Lookup`, resolve)
- `crates/glyph-editor/tests/keymap.rs`
- `crates/glyph/src/config_files.rs` (read, apply, log)
- `docs/plans/changes/010-config-and-keymap.md` (this file)

Modified:

- `Cargo.toml`: version `0.1.9`; `serde`, `toml` in
  `[workspace.dependencies]`; `Cargo.lock`.
- `crates/glyph-config/Cargo.toml`, `src/lib.rs`.
- `crates/glyph-editor/src/lib.rs`: module, re-exports.
- `crates/glyph/src/main.rs`, `src/log_file.rs` (level shared with
  `log-level`).
- `docs/architecture/config.md`: formats, notation, merge, errors.
- `docs/architecture/editing-model.md`: default bindings next to the
  built-in commands; `Keymap` lookup.
- `docs/architecture/files.md`: config files read at start; log level
  row moves out of "Planned".
- `docs/architecture/workspace.md`: `serde`, `toml` rows.
- `docs/architecture/testing.md`: `glyph-config` row.
- `docs/roadmap.md`: row for this change.
- `CHANGELOG.md`: `0.1.9` section.

## Phase A — Keys

1. Dependencies, version `0.1.9`; `key.rs` with parse / print.
2. Unit tests and round-trip property test. `make test`.

## Phase B — Keymap and config parsing

1. `error.rs`, `keymap.rs` (bindings with lines, conflicts, merge,
   unbinding), `config.rs`, `default_keymap.toml`.
2. Unit tests per error and merge rule. `make test`.

## Phase C — Resolve in the editor

1. `glyph-editor` `Keymap::resolve`, `lookup`.
2. `tests/keymap.rs`: built-in keymap against the built-in registry;
   unknown mode / command with file and line. `make test`.

## Phase D — Binary

1. `config_files.rs`: read both files, keep defaults on errors, log;
   `log-level` with `GLYPH_LOG` precedence.
2. Unit tests with files in a temp dir under the test's own path.

## Phase E — Docs and checks

1. Architecture files, `CHANGELOG.md`, plan status, roadmap row;
   relative links checked.
2. `df -h /`, `make ci` (includes `cargo deny`).
3. Diff mutation run (new modules in two pure crates) after approval.
4. Clear the incremental cache.

## Tests

Keys (`glyph-config`):

- Each named key, chars incl. `A`, `$`, `é`, `-`; `C-x`, `A-C-x`
  printed as `C-A-x`; `S-tab`; errors: `S-a`, `C-`, `X-a`, `foo`,
  empty, `C-C-a`.
- `proptest`: generated `KeySequence` → print → parse is identity.

Keymap (`glyph-config`):

- Line numbers right for bindings and errors, also after comments and
  blank lines; quoted keys (`"g h"`, `"$"`); a multi-line inline
  table (TOML 1.1).
- Errors: TOML syntax, non-string value, bad key, prefix conflict
  both orders, duplicate sequence spelled two ways (`"C-A-x"` and
  `"A-C-x"`); several errors in one file all reported.
- Merge: user replaces, removes conflicting default prefixes and
  extensions, `""` unbinds, unknown sequence `""` is harmless, other
  modes untouched.
- Default keymap parses with no errors.

Config (`glyph-config`): defaults; `log-level` each value; unknown
key, wrong type, bad level give file, line and key; empty file is
defaults.

Editor (`tests/keymap.rs`): built-in keymap resolves against
`with_builtin_commands()` with no errors; every built-in command has a
default binding; unknown command and unknown mode reported with file
and line and the keymap rejected; `lookup` gives command, prefix
(`g`), none, and none for a sequence longer than any binding.

Binary: missing files give defaults and no warning; bad keymap keeps
defaults and logs each problem; `GLYPH_LOG` beats `log-level`.

Checks: `make ci` (`df -h /` first); diff mutation run of
`glyph-config` and `glyph-editor` after approval.

## Definition of done

- Both files parse with defaults built in and user overrides as
  above; errors carry file and line; a bad file never replaces a good
  one; the built-in keymap resolves against the built-in registry.
- All listed tests pass; `cargo deny` passes with the new crates.
- `config.md`, `editing-model.md`, `files.md`, `workspace.md`,
  `testing.md` updated.
- Root `Cargo.toml` version `0.1.9`; `CHANGELOG.md` has
  `## [0.1.9] - <date> (untagged)` with an `Added` entry for
  `config.toml` (`log-level`), `keymap.toml` and the default bindings.
- `make ci` green; incremental cache cleared.
- Plan status filled, roadmap row `implemented, mutation run pending`
  (or `landed` once the diff run passes).

## Open risks to watch during implementation

- `toml` 1.x moved to `serde_core` and reworked spans; if `Spanned`
  keys in a map do not give lines, fall back to `toml::de::DeTable`
  (or the `toml_parser` layer) and record it as a deviation.
- TOML 1.1 allows newlines in inline tables; line numbers come from
  spans, so this needs no special case, but a test covers it.
- `toml` pulls `winnow`, `toml_parser`, `serde_spanned`,
  `toml_datetime`, `serde_core`; a duplicate
  version warning from `cargo deny` is a warning, a license failure
  stops the change.
- Logical char keys meet non-Latin layouts in S11; the notation may
  need a physical-key form then. Kept out of S08 on purpose.
- Change 009 (docs-only) is planned but not landed; if it lands first
  nothing here changes, it takes no version.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `keymap::parse` returns `Vec<Binding>` | Returns `KeymapFile { modes: Vec<ModeBindings> }`: mode tables with their own `Location` (file, line), each holding its bindings; `KeymapFile::merge` does the user-over-default merge | An unknown mode needs the line of its table, also when the table is empty; a binding keeps its file so merged errors still name the right file |
| `Config::parse(source, file) -> Result<UserConfig, _>` | `UserConfig::parse` | The parse yields a `UserConfig`; `Config` is only the applied result |
| Errors carry file and line | `ConfigError { file, line: Option<usize>, message }` | A TOML error may come without a span |
| `config.toml` error names the key via serde | `toml::de::Error` keeps its key path private; the key is found by locating the error span in a `DeTable` of the same source and put before the message unless it already names the key | Plan's open risk on `toml` 1.x spans |
| `LogLevel` derived as a lower-case enum | `#[serde(try_from = "String")]` with own message (`"loud" is not a log level, use off, …`) | `toml`'s enum error read "wanted string or table" |
| `GLYPH_LOG` precedence only | An invalid `GLYPH_LOG` is ignored with a warning and `log-level` applies (it used to mean `info`); the dirs line is logged at `debug` after the final level is set | Follows from `GLYPH_LOG` > `log-level` > `info`; otherwise `log-level = "debug"` would miss the start lines |
| Files created as listed | Also `crates/glyph/src/test_dir.rs` (test-only temp dir), now shared by the log and config tests | Same helper the log tests had inline |
| `Keymap::resolve` errors | Sorted by file and line | Merged modes put user-only tables last, out of line order |
| Duplicate warnings | `serde_derive` uses `syn` 3 next to `divan`'s `syn` 2; `toml_edit` and `toml_writer` are lockfile entries only, not built | Recorded in `workspace.md`; build-time only |

## Status

Planned 2026-11-02. Open decisions settled 2026-11-02 (maintainer:
"make the best"): flat one-line-per-binding keymap, logical char keys
with `S-` on named keys only, user bindings replace conflicting
default prefixes, `""` unbinds, whole-file rejection, `GLYPH_LOG`
over `log-level`, Helix `g h` / `g l` / `home` / `end` for line start
and end and `U` for redo, `toml` 1.1.8 and `serde` 1.0.229.

Implemented 2026-11-02: phases A to D, docs of phase E, `make ci` green
(260 tests, `cargo deny` ok). The diff mutation run of `glyph-config`
and `glyph-editor` (phase E.3) is pending: the maintainer asked to skip
mutation testing in this session.

| Deferred | Why | Where it would go |
|---|---|---|
| Errors shown in the status bar | No UI yet | S10 / S11 |
| Reload while running | Needs the event loop and a trigger | S34 |
| Language and minor-mode keymap layers | No layer user yet | First feature that needs one |
| Super / Meta modifiers | Tied to the layout question | S11 |
| Theme, font, tab width keys | Nothing reads them yet | S20, K3 / S09, S10 |
| Insert-mode arrows | Left to input handling by change 008 | S11 |
| Diff mutation run | Skipped this session at the maintainer's request | Next mutation run |

The mutation run came with the full run of 2026-11-30 (`9c41789`).
