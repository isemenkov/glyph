# Change 197 Implementation Plan — Hex view and ssh projects as core features

The experiments `hex` (072) and `ssh` (076, 177) leave the gate: binary
files open as their hex dump, `glyph ssh://…` works, and recent remote
projects are recorded and listed, always. Their `exp_` commands get core
names and default keys. `snippets` (134) stays the only experiment.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [112](112-git-explorer-symbols-core.md) (the last promotion),
[072](072-hex-view.md), [076](076-ssh-remote.md),
[177](177-recent-remote-projects.md),
[config.md](../../architecture/config.md#experimental-features) and
[process.md](../../process.md#experimental-features) (promotion).

## Scope recap

In scope:

- **No gate:** `hex` and `ssh` leave `EXPERIMENTS`; the three `EXPERIMENT`
  consts and every check of them go: the read of an opened file, the exit
  with code 2 on an `ssh://` argument, the recording and the listing of
  remote projects. A config still holding `ssh = true` or `hex = true`
  gets the existing warning `config.toml:N: no experimental feature named
  ssh, ignored`; a line set to `false` is dropped by the sync of change
  088.
- **Command names and keys:**

  | Old | New | Default key (normal mode) |
  |---|---|---|
  | `exp_hex_toggle` | `hex_toggle` | `space t h` |
  | `exp_ssh_connect` | `ssh_connect` | `space O` |
  | `exp_ssh_reconnect` | `ssh_reconnect` | `space R` |

  Select mode takes them from normal mode as for every other key. A
  `keymap.toml` binding to an old name gets the existing warning `no
  command named exp_…, ignored`. The connection error's hint becomes
  `; :ssh_reconnect tries again`.
- **Behaviour that changes without any config:** a file with a NUL in its
  head, up to 32 MiB, opens as a dump (over the cap: lossy text as
  today). Remote projects already in the recent list show up.
- **Docs**, as under Files.

Out of scope:

- A config key to turn either off.
- What 072 and 076 deferred (byte editing; git, language servers,
  formatting, project search and file operations over ssh).
- The experiment `snippets`.
- Old names kept as aliases.

## Sources of truth

- [process.md](../../process.md#experimental-features): promotion drops
  the gate, renames `exp_` commands, is a patch before 1.0 and removes
  the row in `config.md`.
- [keymap.md](../../keymap.md#design-rules): rule 1 (`space t` toggles
  what views show), rule 3 (shift is the stronger form), rule 4 (every
  core command has a key).
- Code: `EXPERIMENTS`, `hex::EXPERIMENT`, both `remote::EXPERIMENT`,
  `ReadAs::opening`, `need_ssh_experiment`, `Editor::touch_project`,
  `Editor::shown_projects`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer's request, 2026-11-25) | — |
| Keep criteria | Promoted before they are met | `config.md` asks for a few weeks of use of `hex`, and daily use of `ssh` on real servers, one over `ProxyJump`, with no lost save. Both landed on 2026-11-24, and 076's status says the live check is not done. Approving this plan overrides the criteria; the live check stays in Status as open |
| Switchable | No config key, always on | As 112. `hex_toggle` shows any one file as text, and ssh does nothing until a target is named |
| Command names | `exp_` dropped | As 112 for names Helix has no command for; `ssh_connect` beats `remote_connect` since the target is `ssh://` |
| `hex_toggle` key | `space t h` | `space t` toggles what views show; `h` is free there |
| `ssh_connect` key | `space O` | The stronger form of `space o`, recent projects: opens one on a host. Free today, and planned changes take only `space q …` |
| `ssh_reconnect` key | `space R` | `R` for reconnect, free. A prefix of its own (`space c c` / `space c r`) would spend a letter on two commands |
| Opening reads | `ReadAs::BinaryAsHex` at the call, `ReadAs::opening` removed | With one answer left the function says nothing; recovery and module lookups keep `Text` |
| Plan 188 (planned) | Its two mentions updated | It is not a landed record and names `exp_ssh_connect` and the experiment |
| Version | Next patch, untagged | Promoting before 1.0 is a patch by process.md, though binary files open differently by default |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version |
| `crates/glyph-config/src/experimental.rs` | `EXPERIMENTS` without `hex`, `ssh` |
| `crates/glyph-config/src/config.rs` | `promoted_features_are_no_experiments` covers both |
| `crates/glyph-config/src/default_keymap.toml` | The three keys |
| `crates/glyph-editor/src/{hex,remote,projects,commands,editor,prompt}.rs` | Const, gates, names, doc comments |
| `crates/glyph/src/{main,app,file,disk,project,remote}.rs`, `app/ssh.rs`, `remote/ssh_config.rs` | `need_ssh_experiment`, const and `ReadAs::opening` removed; names in doc comments |
| `crates/glyph-editor/tests/{hex,remote,experimental,commands,activity}.rs`, `crates/glyph-ui/tests/scene.rs` | No experiment set-up, new names |
| Snapshots | Where commands are counted or listed |
| `docs/architecture/{config,remote,files,editing-model,ui,testing}.md`, `docs/keymap.md` | Experiment wording, names, keys; `config.md` keeps only `snippets` |
| `docs/plans/changes/188-database-ssh-tunnel.md` | `ssh_connect`, no experiment |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, entry, status |

## Phase A — Code

`hex`, then `ssh`: list entry, gates, names, keys, tests. Narrow runs of
`glyph-config`, `glyph-editor`, `glyph-ui` and `glyph`.

## Phase B — Docs and release

Docs, plan 188, changelog, version, `make ci`, incremental cache cleared.

## Tests

- `glyph-config`: `hex = true` and `ssh = true` are warnings.
- `glyph-editor`: the three commands run under default `Experiments`; the
  only `exp_` commands left are the snippet ones; a binding to each old
  name warns and is ignored; the keys resolve to their commands; remote
  projects are recorded and listed by default. Removed: the tests of
  either experiment being off.
- `glyph`: a binary file opens as its dump through the app's open path by
  default, locally and over the test SFTP server; `recovery` still reads
  text.
- `keymap.md` test: the tables list the new bindings.

## Definition of done

- Version raised one patch; `## [x.y.z] - <date> (untagged)` in
  `CHANGELOG.md`: **Changed** (both no longer experimental, commands
  renamed, binary files open as a dump), **Added** (the keys).
- No `exp_hex` or `exp_ssh` outside landed plans, old changelog entries
  and the old-name warning tests.
- `config.md` lists only `snippets`; docs, plan 188 and the roadmap row
  updated; this plan's status filled.
- `make ci` passes.

## Open risks to watch during implementation

- Tests that open a binary file through the app expecting `binary`;
  each is reviewed, not blindly changed.
- Session restore opens through the same path, so a binary file restored
  from an older session becomes a dump; its saved cursor must clamp.
- The maintainer's own `config.toml` with `ssh = true` / `hex = true`
  shows a startup warning until the lines are removed.
- Remote saves now reach every user without the live check; the save path
  itself is not touched here.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A binary file opened through the app's open path, in a test | `Disk::opened` with a file read as `BinaryAsHex`, locally (existing tests, now without set-up), and the same read over the test SFTP server | `App` needs a window, so no test builds one; that `App::open` passes `BinaryAsHex` is not covered by a test |
| A new test that recovery still reads text | None added | `restore_over_a_read_only_file_uses_an_empty_base` already holds it: its note says `binary`, not `hex view` |
| — | `a_binary_file_restored_as_its_dump_clamps_the_selection` in `tests/session.rs` | The open risk on session restore |
| — | `testing.md` no longer says that no command is named `exp_` | Wrong since the snippet commands; the sentence is about the test changed here |
| `editing-model.md`: wording, names, keys | Also a section of its own, "Hex and ssh commands", and `tab` in the target prompt named (it said no completion) | They are no experimental commands any more; completion came with 177 |

## Status

Done in 0.11.41 (untagged). `make ci` passes: 3394 tests, 3 skipped.
Three palette snapshots changed, by their count alone (232 to 235).
No test expected a binary file opened through the app to be text.

| Deferred | Why | Where it would go |
|---|---|---|
| Live check of ssh on real servers, one over `ProxyJump` | Needs the maintainer's servers | Daily use; fixes as their own changes |
| Config key for either | Not asked | Follow-up if asked |
