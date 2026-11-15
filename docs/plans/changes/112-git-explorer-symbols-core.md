# Change 112 Implementation Plan — Explorer, git and symbols as core features

The five remaining experiments leave the gate: `explorer` (073, 074,
090), `git` (067–071), `git_diff` (056, 061, 062, 065, 066), `git_log`
(059) and `symbols` (079, 110) are always on, their `exp_` commands get
core names, and the ones used daily get default keys. `EXPERIMENTS`
becomes empty again; the mechanism of change 043 stays.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [054](054-dashboard-core.md) (the last promotion),
[config.md](../../architecture/config.md#experimental-features) and
[process.md](../../process.md#experimental-features) (promotion).

## Scope recap

In scope:

- **No gate:** the five entries leave `EXPERIMENTS`; every
  `self.experiment(…)` / `editor.experiment(…)` check of them goes
  (git state of opened files, gutter and scrollbar signs, inline
  changes, status picker change counts, commit message handling,
  conflict commands, branch in the status line, git log, the
  dashboard's explorer row, the `@` and `#` picker prefixes). The
  consts `GIT`, `GIT_DIFF`, `GIT_LOG`, `SYMBOLS` and
  `Menu::Experimental` go. A config still holding
  `[experimental] git = true` gets the existing warning `config.toml:N:
  no experimental feature named git, ignored`, and the sync of change
  088 drops lines set to `false` from `config.toml`.
- **Command names:** the Helix name where Helix has the same command
  (the registry already uses Helix names), else the name without
  `exp_`; typed commands follow the typed style (`-`):

  | Old | New |
  |---|---|
  | `exp_explorer_root` | `file_explorer` |
  | `exp_explorer` | `file_explorer_in_current_buffer_directory` |
  | `:exp_explorer_move`, `_copy`, `_delete`, `_new` | `:explorer-move`, `:explorer-copy`, `:explorer-delete`, `:explorer-new` |
  | `exp_symbols` | `symbol_picker` |
  | `exp_symbols_workspace` | `workspace_symbol_picker` |
  | `exp_git_diff_next_hunk`, `_prev_hunk`, `_first_hunk`, `_last_hunk` | `goto_next_change`, `goto_prev_change`, `goto_first_change`, `goto_last_change` |
  | `exp_git_diff_select_hunk`, `_stage_hunk`, `_unstage_hunk`, `_revert_hunk` | `git_select_hunk`, `git_stage_hunk`, `git_unstage_hunk`, `git_revert_hunk` |
  | `exp_git_diff_toggle` | `git_diff_toggle` |
  | `:exp_git_add`, `:exp_git_unstage` | `:git-add`, `:git-unstage` |
  | every other `exp_git_*` / `exp_git_log_*` | the same without `exp_` (`git_status`, `git_commit`, `git_log`, `git_log_branches`, `git_conflict_next`, …) |

  A `keymap.toml` binding to an old name gets the existing warning `no
  command named exp_…, ignored`.
- **Default keys** (normal mode, all free today):

  | Keys | Command | Helix |
  |---|---|---|
  | `space e` | `file_explorer` | same |
  | `space E` | `file_explorer_in_current_buffer_directory` | same |
  | `space s` | `symbol_picker` | same |
  | `space S` | `workspace_symbol_picker` | same |
  | `space g` | `git_status` | `changed_file_picker` |
  | `space G` | `git_log` | — |
  | `] g` / `[ g` | `goto_next_change` / `goto_prev_change` | same |
  | `] G` / `[ G` | `goto_last_change` / `goto_first_change` | same |

  The rest (commit, push, pull, fetch, switch, branch, conflicts,
  hunk staging, inline toggle, git-log view keys already in its own
  mode) stay palette, `:` and `keymap.toml` only and join the
  documented list of built-in commands without a default key.
- **Docs:** `config.md` (five rows removed, table says none),
  `git.md`, `editing-model.md` (explorer, pickers, git log,
  experimental commands, key table), `ui.md`, `files.md`,
  `concurrency.md`, `workspace.md` and `testing.md` where they say
  "experiment" of these five, `scope.md` if it does, `roadmap.md`,
  `CHANGELOG.md`. Landed plans stay as written.

Out of scope:

- A config key to turn any of them off (maintainer: always on, no key).
- Keys for commit, push, pull, switch, conflicts and hunk staging.
- New behaviour in any of the five features.

## Sources of truth

- [process.md](../../process.md#experimental-features): promotion drops
  the gate, renames `exp_` commands, is a patch before 1.0, removes the
  row in `config.md`.
- `crates/glyph-config/src/experimental.rs` (`EXPERIMENTS`),
  `crates/glyph-config/src/default_keymap.toml`,
  `crates/glyph-editor/src/{commands,typed,dashboard,explorer,file_ops,git,git_diff,git_status,git_commit,git_sync,git_branch,git_conflict,git_log,symbols}.rs`,
  `picker/prefix.rs`, `crates/glyph-ui/src/{gutter,pane,panes,picker}.rs`,
  `crates/glyph/src/{git_log,list_dir}.rs`, `lsp/tests.rs`.
- Helix keymap and command names (`space e/E/s/S/g`, `]g`, `[g`, `]G`,
  `[G`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Switchable | No config key; always on | Maintainer's answer; a repo without git or a missing `git` binary already degrades to one message |
| Command names | Helix name where Helix has the same command, else drop `exp_`; typed ones with `-` | The registry already follows Helix (`file_picker`, `goto_next_diagnostic`), so Helix users find them; typed commands are `quit-all`, `lsp-restart` |
| `git_status` name | Kept, not `changed_file_picker` | It also stages and unstages, which Helix's picker does not; same key as Helix |
| Default keys | The table above | Maintainer: "make the best". The Helix keys are free here and match muscle memory; `space G` for the log is free and next to `space g`. Rarer or write actions (push, commit, conflicts, hunk staging) stay unbound so no key does a write by accident |
| `EXPERIMENTS` | Empty list, mechanism kept | As in 054; change 043's gate serves future experiments |
| Version | 0.5.31, patch, untagged | Promoting before 1.0 is a patch; new default keys are a compatible feature (patch) |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.5.31 |
| `crates/glyph-config/src/experimental.rs` | `EXPERIMENTS` empty |
| `crates/glyph-config/src/config.rs` | Test that read `git_diff` / `explorer` uses its own list |
| `crates/glyph-config/src/default_keymap.toml` | The new keys |
| `crates/glyph-editor/src/*.rs` (as in the sources) | Gates and experiment consts removed, commands renamed, `Menu::Experimental` gone |
| `crates/glyph-ui/src/{gutter,pane,panes,picker}.rs` | Gates removed |
| `crates/glyph/src/{git_log,list_dir}.rs`, `lsp/tests.rs` | Names and test set-up |
| `crates/glyph-editor/tests/*.rs`, `crates/glyph-ui/tests/*.rs` | No experiment set-up; new names; unbound-commands list; tests for old-name warnings and the keys |
| Snapshots | Palette counts and names, status line branch, gutter signs where they appear by default |
| Docs | As in the scope; `CHANGELOG.md`, `docs/roadmap.md`, this plan |

## Phase A — Code

Drop the gates and consts, rename commands, add the keys; adjust the
tests and snapshots.

## Phase B — Docs and release

Docs, changelog, version, `make ci`.

## Tests

- `glyph-config`: `[experimental] git = true` (and each other name) is
  a warning; `EXPERIMENTS` is empty; default keymap resolves.
- `glyph-editor`: every new name is registered and runs with default
  `Experiments`; no `exp_` command is registered; a keymap binding
  `exp_git_status` warns and is ignored; the new keys resolve to their
  commands; the dashboard shows the explorer row by default; `@` and
  `#` prefixes work by default; git state is read for opened files by
  default.
- `glyph-ui`: gutter signs and the status line branch show without an
  experiment set.
- Existing explorer, git, git log and symbols tests pass with only the
  names and set-up changed.

## Definition of done

- Version 0.5.31; `## [0.5.31] - 2026-11-15 (untagged)` in
  `CHANGELOG.md` (Changed: the five features no longer experimental,
  commands renamed; Added: default keys).
- `config.md` experiment table has no rows; docs updated.
- Roadmap row filled; this plan's status set.
- `make ci` passes.

## Open risks to watch during implementation

- Many snapshot tests may change once git signs and the branch show
  by default (a test repo or the workspace itself being a git repo);
  each changed snapshot is reviewed, not blindly accepted.
- Background git reads on by default could slow tests that open files
  in a temp dir; watch the test timings.
- The "every built-in command has a key" test grows its exception list
  by the unbound git commands; the list stays explicit.
- An empty `EXPERIMENTS` may trip a lint; fix in the test, not by
  keeping a fake name.

## Deviations

- With the gates gone, the plumbing that only carried them went too:
  the binary's `Git::new` takes no `Experiments` and its `Reads`
  flags are gone (bases and `HEAD` always read), `Gutter::width` and
  the scrollbar's tick cache take no diff and conflict flags,
  `Prefix::command` and `split`'s filter are gone, and the pane's
  inline changes take no editor.
- Tests that only checked an experiment being off were removed (git,
  git log, hunks, status, commit, sync, branches, conflicts, explorer,
  file operations, symbols, the binary's `with_git_diff_alone…` and
  `with_the_experiment_off…`). Tests that compare requests exactly now
  drop the `GitRepo` / `GitForget` requests opening a file with a path
  makes (`common::taken`, `Setup::requests` in `disk.rs`).
- The default keymap grows by 20 bindings, not 10: select mode takes
  the normal-mode ones as for every other key.
- `editing-model.md` gets a section "Explorer, git and symbol
  commands" with the keys and the unbound list in place of the
  experimental commands list.
- Found, not fixed (out of scope):
  `line_spans::tests::kept_lines_equal_a_fresh_query_with_the_edited_tree`
  failed once on a random proptest case
  (`cc e04e269dd0901e324d8f2160c22094f2119d527ccacde74d1faf5ce2bf95cf9e`,
  text `" \r{a{ //fn {/*\r/* \r/*\r  \rfn \rfn a  /////*fn \n{"`, edit
  `(235, 3, None)`); it fails the same on `HEAD` before this change.

## Status

Done in 0.5.31 (untagged). 76 snapshots changed and were reviewed:
the 4 px diff column moves text right in every pane, the dashboard has
its File explorer row, the palette counts 44 more commands and the
diff3 conflict shows its conflict bar in the diff column.

| Deferred | Why | Where it would go |
|---|---|---|
| Keys for commit, push, pull, switch, conflicts, hunk staging | Write actions; not asked | Follow-up if wanted |
| Config key to turn git signs or reads off | Maintainer: always on | Follow-up if asked |
| The `line_spans` proptest failure above | Not caused here | Its own fix change |
