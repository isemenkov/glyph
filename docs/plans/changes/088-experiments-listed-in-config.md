# Change 088 Implementation Plan — Experiments listed in config.toml

The maintainer wants one file where every experimental feature can be
seen and switched, without looking up names in the code. Switching
exists since change [043](043-experimental-features.md)
(`[experimental] <name> = true` in `config.toml`), but nothing lists
the experiments and `~/.config/glyph/config.toml` does not exist until
the user writes it. With this change Glyph keeps the list itself: at
start it creates `config.toml` when there is none and adds every known
experiment that is missing from its `[experimental]` table as
`<name> = false`, with a one-line description above it. Each new
experiment then shows up in the file on the first start of a binary
that has it.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#experimental-features)
and [files.md](../../architecture/files.md#config-files).

## Scope recap

In scope:

- **Descriptions**: `EXPERIMENTS` entries carry a name and a one-line
  description (`Experiment { name, about }`), so the file says what a
  line turns on. Still empty after this change.
- **Sync function** in `glyph-config`: given the current `config.toml`
  text (or none) and the known experiments, returns the new text when
  something changes, else nothing:
  - no file: `[experimental]` followed by one `<name> = false` per
    experiment, each under a `# <about>` line;
  - a file without the table: the table is appended at the end, the
    rest of the file byte for byte unchanged;
  - a table missing some names: those are added at its end, existing
    lines, values, comments and order kept; the dotted form
    (`experimental.a = true`) and an inline table
    (`experimental = { a = true }`) get the names in the same form;
  - an unknown name set to `false` (an experiment that was removed or
    renamed) is dropped with its description comment; one set to
    `true` stays and keeps warning as today, since the user chose it.
- **Start**: after `config.toml` parsed without errors, the binary
  runs the sync and writes the result with the existing save path
  (temp file and rename, `file::save_over`), creating the config dir
  when needed. Logged at `info`: `config.toml: added experimental
  features a, b` / `removed experimental features c` /
  `created with the experimental features list`. A bad file is never
  touched (it is rejected as today); a write failure is a `warn` and
  start goes on.
- **Docs**: `config.md` (sync rules, the experiments table gets its
  descriptions from `EXPERIMENTS`), `files.md` (Glyph writes
  `config.toml`), `process.md` + `CLAUDE.md` (an experiment's plan
  gives its one-line description), `workspace.md` (`toml_edit`),
  `CHANGELOG.md`.

Out of scope:

- Listing the other `config.toml` keys in the file (a full commented
  default config): asked for experiments only.
- Switching experiments while running (config reload, S34).
- A picker or command to toggle experiments.
- `keymap.toml` and `languages.toml`.

## Sources of truth

- `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS`,
  `Experiments`, `UserExperiments`).
- `crates/glyph-config/src/config.rs` (`UserConfig::parse_known`,
  warnings).
- `crates/glyph/src/config_files.rs` (`load_config`),
  `crates/glyph/src/main.rs` (start order),
  `crates/glyph/src/file.rs` (`save_over`, temp file and rename).
- `toml_edit` 0.25 docs (`DocumentMut`, `Table`, `InlineTable`,
  dotted keys, decor for comments).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Who writes the lines | Glyph at start, not a hand-kept example file | The user's file does not exist and would go stale; nothing to remember when adding an experiment |
| Editing the user's file | `toml_edit` 0.25.17 (already in `Cargo.lock` as a transitive dependency), features `parse` + `display` | Keeps comments, order and formatting of the rest of the file, handles dotted and inline forms; editing text by hand around spans would have to re-implement that. Cost: `toml_writer` joins the tree; no second parser stack (`toml_parser`, `winnow` shared with `toml`) |
| Where the sync lives | Pure function in `glyph-config`, writing in `glyph` | `glyph-config` parses `&str` only ([config.md](../../architecture/config.md)); disk stays in the binary |
| When it runs | Only after the file parsed without errors | Never rewrite a file the user is in the middle of fixing |
| Removed experiments | Drop `name = false`, keep `name = true` with its warning | A `false` line is noise Glyph put there; a `true` one is the user's choice and the warning tells them it is gone |
| Description | `# <about>` comment line above each added name | The file alone says what to switch; not rewritten later, so user edits to it stay |
| Order | Added names in `EXPERIMENTS` order at the table's end | Existing lines never move |
| Write | `file::save_over` (temp file, rename, mode kept) | Same crash safety as saving a document |
| Version | 0.4.1, patch, untagged (0.4.2 if 087 lands first) | New backwards compatible behaviour; only adds `false` lines, so effective settings never change |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | `toml_edit` in `[workspace.dependencies]`, version bump |
| `crates/glyph-config/Cargo.toml` | `toml_edit` |
| `crates/glyph-config/src/experimental.rs` | `Experiment { name, about }`, `EXPERIMENTS` of them, `sync` |
| `crates/glyph-config/src/lib.rs` | Export `sync` |
| `crates/glyph-editor` (callers of `EXPERIMENTS` / `Experiments::none`) | Follow the new entry type |
| `crates/glyph/src/config_files.rs`, `main.rs` | Run the sync after a good parse, write, log |
| Tests in `glyph-config` and `glyph` | Below |
| `docs/architecture/config.md`, `files.md`, `workspace.md`, `testing.md` | Rules, dependency, tests |
| `docs/process.md`, `CLAUDE.md` | Experiment plans give a one-line description |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release, row, status |

## Phase A — Entries with descriptions

`Experiment { name, about }`, `EXPERIMENTS: &[Experiment]`, callers and
test lists updated; behaviour unchanged.

## Phase B — Sync

`toml_edit` dependency, `sync(source: Option<&str>, known) ->
Option<Synced>` (new text plus added and removed names), unit tests.

## Phase C — Start

Call after `load_config` succeeds, create dir, `save_over`, log lines;
tests in a temp config dir.

## Phase D — Docs and release

Architecture files, process rule, changelog, version, roadmap row,
plan status.

## Tests

- `sync`, with a test-only known list `a`, `b`:
  - no file: `[experimental]` with `# about a` / `a = false` /
    `# about b` / `b = false`;
  - empty known list and no file: `[experimental]` alone;
  - file with other keys and comments, no table: same text plus the
    table at the end;
  - table with `a = true`: `b` added after it, `a` untouched;
  - dotted `experimental.a = true` and inline `experimental = { a =
    true }`: `b` added in the same form, result parses to `a` on,
    `b` off;
  - everything present: `None`;
  - unknown `z = false` dropped with its comment, unknown `z = true`
    kept;
  - every result parses with `UserConfig::parse_known` to the same
    settings as the input plus the added names off.
- `glyph`: start with an empty config dir creates `config.toml`; a
  second start leaves it byte for byte unchanged; a bad `config.toml`
  is not rewritten; a read-only dir logs a warning and start goes on.
- Existing config and experiment tests pass.

## Definition of done

- Sync works as above; tests pass.
- `make ci` passes in the dev container (`df -h /` checked first).
- `config.md`, `files.md`, `workspace.md`, `testing.md`, `process.md`,
  `CLAUDE.md` describe it.
- Version `0.4.1` (or the next free patch) in `Cargo.toml`;
  `## [0.4.1] - <date> (untagged)` on top of `CHANGELOG.md` with an
  **Added** entry.
- Roadmap row and plan status filled; incremental cache cleared.

## Open risks to watch during implementation

- `toml_edit` may reformat the inline table or the whitespace around
  an edited table; the byte-for-byte tests catch it.
- Comment placement in `toml_edit` is decor on the key; a comment above
  a dropped name may belong to the previous key's suffix instead.
- Glyph writing a file the user also has open in Glyph: the start
  write happens before any document opens, so no conflict there; an
  outside editor holding it open sees a changed file.
- Two Glyph processes starting at once both write the same text; the
  rename keeps the file whole.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Log lines start with `config.toml:` | Start with the file's full path, as the other config lines do | Same form as every config warning; says which file |
| Sync runs "after `config.toml` parsed" | `load_config` returns the text it parsed (`ConfigText`), `main` passes it to `sync_experiments` | No second read, so the sync works on exactly the text that was checked |
| — | A file without the table gets an empty `[experimental]` even while `EXPERIMENTS` is empty, logged as `added the [experimental] table` | Same as the no-file case, which the plan tests as `[experimental]` alone |
| `glyph-editor` callers follow the new type | Only its `tests/experimental.rs` list; no library code used the list | Nothing else to change |
| Dotted keys get their comment | Comment goes in the leaf key's decor, which `toml_edit` writes before the whole dotted path | The dotted decor prints after `experimental.` (open risk on decor) |
| Inline table | The previous last value's trailing space moves to the new one, so `{ a = true, b = false }` | Otherwise `toml_edit` writes `a = true , b = false` |

## Status

Landed in 0.4.1 (untagged), 2026-11-13. `make ci` passes.

| Deferred | Why | Where it would go |
|---|---|---|
