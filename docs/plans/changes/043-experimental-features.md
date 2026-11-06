# Change 043 Implementation Plan — Experimental features

The maintainer wants to try features in daily use before deciding to
keep or drop them, without a dropped feature costing a breaking
version. An experimental feature lands on `master` off by default,
behind `[experimental] <name> = true` in `config.toml`; changing or
removing it is a patch, never breaking. This change adds the
`[experimental]` table, the way commands and the editor ask for an
experiment, and the process rules for adding, changing, promoting and
removing one. It ships no experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#configtoml) (config
parsing, rejected files, keymap resolution) and
[process.md](../../process.md#versioning).

## Scope recap

In scope:

- **`[experimental]` table** in `config.toml`: experiment name to
  `true` / `false`. Unlike every other table, an unknown name is no
  error: it is logged at `warn` (`config.toml:7: no experimental
  feature named foo, ignored`) and the rest of the file applies, so a
  removed or renamed experiment never rejects a user's config. A
  non-boolean value is an error as usual.
- **Known experiments** are a list in `glyph-config`
  (`EXPERIMENTS: &[&str]`, empty after this change). `Config` holds
  `experimental: Experiments`, the set of enabled known names.
  `Experiments::is_on(name)` answers; asking for a name not in the list
  is a `debug_assert` failure, so a typo in code fails tests.
- **Editor access**: `Editor::set_experiments(Experiments)` from the
  binary (as `set_auto_pairs`), `Editor::experiment(name) -> bool` for
  commands.
- **Experimental commands** are named `exp_<name>` or
  `exp_<name>_<action>`. While their experiment is off they are hidden
  from the command palette and running one shows `<name> is an
  experimental feature that is off`. The default keymap binds none.
  In `keymap.toml` a binding to an unknown `exp_` command is a `warn`
  and that binding is dropped, not a rejected keymap, for the same
  reason as unknown experiment names.
- **Process rules** in `docs/process.md` (section "Experimental
  features") and their short copy in `CLAUDE.md`:
  - A plan may mark its feature experimental in `Decisions`, naming the
    experiment and what decides keeping it.
  - Adding one: patch (new feature, off by default). Changing or
    removing one: patch at any version, never **Breaking:**, because
    experiments are outside the compatibility promise. Promoting one
    (dropping the gate, a real config key if it stays switchable,
    `exp_` commands renamed): patch before 1.0, minor from 1.0.
  - Changelog entries of experiments start with **Experimental:**.
  - Removal deletes the code and the `EXPERIMENTS` entry; the plan that
    added it gets roadmap status `removed in NNN`.
  - `config.md` keeps a table of current experiments (name, change,
    what it does); promotion or removal deletes the row.
- **Docs**: `config.md` (`[experimental]`, experiment table, keymap
  rule), `editing-model.md` (hidden `exp_` commands), `process.md`,
  `CLAUDE.md`, `CHANGELOG.md`.

Out of scope:

- Cargo features per experiment: one binary, switched at start without
  a rebuild; `make ci` would otherwise need a build per feature set.
- Switching experiments while running: config reload is S34 and will
  cover `[experimental]` with the rest.
- Per-language experiments (`languages.toml`): add when an experiment
  needs one.
- Any actual experiment.

## Sources of truth

- `crates/glyph-config/src/config.rs` (`UserConfig`, `apply`,
  `parse_toml` and its span lookup for line numbers).
- `crates/glyph-editor/src/keymap.rs` (`Keymap::resolve`, unknown
  command errors), the command registry and palette
  (`crates/glyph-editor/src/command.rs`, palette in `picker.rs`).
- `crates/glyph/src/app.rs` (settings passed to the editor),
  where `config.toml` problems are logged.
- [process.md](../../process.md#versioning) (version table).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Gate | Runtime config key, not a Cargo feature | One binary, try and drop without rebuilding, `make ci` builds one set |
| Unknown experiment name | `warn`, ignored, rest of file applies | Removal must not break a user's config; the only exception to `deny_unknown_fields` |
| Unknown `exp_` command in `keymap.toml` | `warn`, binding dropped | Same: removal must not reject the keymap; other unknown commands stay errors |
| Names in code | String list `EXPERIMENTS` with `debug_assert` in `is_on`, not an enum | An enum would start with no variants; the assert catches typos in tests |
| Default | Every experiment off | Trying one is a choice; defaults stay stable |
| Changing or removing an experiment | Patch, never breaking | The point of the change: experiments carry no compatibility promise |
| Promoting | Patch before 1.0, minor from 1.0 | It is a new feature for users who never enabled it |
| Version | 0.2.3, patch, untagged (0.2.2 is change 042's; the next free patch if order changes) | New backwards compatible config table |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.2.3 |
| `crates/glyph-config/src/experimental.rs` | `EXPERIMENTS`, `Experiments`, resolving the user table against the known list |
| `crates/glyph-config/src/config.rs`, `lib.rs` | `experimental` in `UserConfig` and `Config`; unknown names returned with their lines for the caller to log |
| `crates/glyph-editor/src/editor.rs` | `set_experiments`, `experiment` |
| `crates/glyph-editor/src/keymap.rs` | Unknown `exp_` commands as warnings |
| `crates/glyph-editor/src/command.rs`, `picker.rs` | Hide `exp_` commands whose experiment is off; the "is off" message |
| `crates/glyph/src/app.rs`, config loading | Pass experiments, log warnings |
| Tests in `glyph-config` and `glyph-editor` | Below |
| `docs/process.md`, `CLAUDE.md` | Experimental features rules |
| `docs/architecture/config.md`, `editing-model.md`, `testing.md` | Table, rules, tests |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Config

`[experimental]` parsing, `Experiments`, warnings with lines, tests
with a test-only known list (the real one is empty).

## Phase B — Editor and keymap

`set_experiments`, `experiment`, `exp_` command hiding and message,
keymap warnings; tests with a test-only `exp_` command.

## Phase C — Docs and release

Process rules, architecture files, changelog, version, roadmap row,
plan status.

## Tests

- `glyph-config`: `[experimental] a = true` with known `a` enables it;
  `false` and absence leave it off; unknown `z = true` gives one
  warning with its line and the other keys of the file still apply;
  `a = 1` is an error with its line and rejects the file; an empty
  table is fine.
- `Experiments::is_on` of an unknown name panics in debug (should_panic
  test).
- `glyph-editor`: with a test `exp_demo` command, it is missing from
  the palette list while `demo` is off and present when on; running it
  off shows the message and changes nothing; `keymap.toml` binding
  `exp_gone` warns and keeps every other binding; binding `no_such`
  is still an error.
- Existing config and keymap tests pass unchanged.

## Definition of done

- `[experimental]` works as above; tests pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `process.md`, `CLAUDE.md`, `config.md`, `editing-model.md`,
  `testing.md` describe it.
- Version `0.2.3` in `Cargo.toml`; `## [0.2.3] - <date> (untagged)` on
  top of `CHANGELOG.md` with an **Added** entry.
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- `deny_unknown_fields` on `UserConfig` must stay for every other key;
  `experimental` is read as a map of name to bool, checked after
  serde.
- Line numbers for unknown names need the same span lookup as errors;
  if the `DeTable` walk does not fit, warn without the line and record
  it as a deviation.
- Where the palette gets its command list: hiding must use the
  editor's experiments, not a global.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version 0.2.3 | 0.2.2 | 042 has not landed, so 0.2.2 is the next free patch, as the plan's version row allows |
| Unknown `exp_` binding dropped | Dropped from the user file before the merge | The default binding of its keys stays instead of the key going unbound |
| `Keymap::resolve` returns warnings | `Keymap::resolve_with_warnings`; `resolve` keeps its signature and drops them | 18 callers, tests and benches, need no change |
| Warnings logged | Logged with the other config problems, so the first is also the startup message | One path for config problems |
| Hidden from the palette | Also from `:` Tab completion | Completing to a command that only says it is off is noise |
| Experiment names unspecified | Lower-case letters, digits, `_`; `Experiments::of_command` takes the longest matching name | Command names are snake case; a test checks the list |

## Status

Planned 2026-11-05, implemented 2026-11-06 as 0.2.2 (untagged).
`EXPERIMENTS` is empty; the mechanism is covered by tests with
test-only lists and a test `exp_demo` command.

| Deferred | Why | Where it would go |
|---|---|---|
| Experiments in `languages.toml` | No experiment needs one | The first experiment that does |
| Switching while running | Reload is S34 | S34 |
