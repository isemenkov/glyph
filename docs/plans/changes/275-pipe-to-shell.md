# Change 275 Implementation Plan — Pipe selections through shell commands

`|` asks for a shell command and replaces each selection with what the
command prints when given the selection as input; `A-|` runs it with
the selection as input and keeps the text; `!` inserts the command's
output before each selection and `A-!` after it. Sorting lines,
formatting a table or inserting a date without leaving Glyph.

Phase 4 of the [roadmap](../../roadmap.md) and the **Could** tier of
[scope.md](../../architecture/scope.md#feature-priorities). Roadmap
row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[concurrency.md](../../architecture/concurrency.md) (workers) and the
prompt of [editing-model.md](../../architecture/editing-model.md#prompt).

## Scope recap

- `shell_pipe` (`|`), `shell_pipe_to` (`A-|`), `shell_insert_output`
  (`!`), `shell_append_output` (`A-!`): a prompt with its own history;
  the command runs once per range on a worker through `shell` (default
  `["sh", "-c"]`) in the project root, with the range's text on stdin
  for the pipes.
- All results are applied in one transaction when every run finishes;
  a non-zero exit or output on stderr with no stdout changes nothing
  and shows the first line of stderr. `C-c` or `esc` while running
  stops the processes.
- A trailing line break of the output is dropped when the input had
  none. The loader shows a run longer than a moment.
- In a remote project the command runs locally, in the home directory;
  the status bar says so.

Out of scope: running commands on the remote host, a terminal, `:sh`
with output in a buffer.

## Sources of truth

- Helix and Kakoune `|`, `A-|`, `!`, `A-!`.
- `crates/glyph/src/` worker jobs (format runs a process the same way:
  `lsp/format` external formatter path).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core functionality | Maintainer's answer |
| Keys | `\|`, `A-\|`, `!`, `A-!` | Free; Helix's and Kakoune's keys |
| Shell | `shell` key in `config.toml`, default `["sh", "-c"]` | Predictable across login shells; users can choose `bash` or `fish` |
| Working directory | Project root | Commands see the project's files |
| Failure | No change, stderr shown | A failed `sort` must not wipe the selection |
| Time limit | None; stoppable | Slow is not failed |
| Version | Next patch, untagged | A new feature |

## Files created / modified

- `crates/glyph-editor/src/shell.rs` (new: commands, prompt, applying
  results), `src/request/`, `crates/glyph/src/` (process job),
  `crates/glyph-config/src/config.rs` (`shell`),
  `src/default_keymap.toml`.
- `docs/keymap.md`, `docs/architecture/editing-model.md`,
  `concurrency.md`, `config.md`, `code-map.md`; `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Running

The process job: stdin, stdout, stderr, exit, stop; tests with `sort`,
`false`, `cat`.

## Phase B — Commands

Prompt, the four commands, one transaction, keys, docs.

## Tests

- `|` `sort` on three lines; several selections each piped once.
- `!` `echo hi` before and `A-!` after; `A-|` leaves the text.
- `false` and a command writing only stderr change nothing.
- Stopping a `sleep 100` kills it.
- `cargo nextest run -p glyph-editor -p glyph -p glyph-config` in the
  dev container, then `make lint`. The full check is left to `CI`.

## Definition of done

- The four commands work as above.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch,
  untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Many selections spawn many processes; cap concurrent runs at the
  worker count.
- Output that is not UTF-8: decoded lossily and noted in the status.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Concurrent runs capped at the worker count | Capped at the number of cores | The workers are 2 threads; the runs are processes, waited for by one job of its own |
| `src/request/` and a process job | A `Shell` domain: `request/shell.rs`, `app/shell.rs`, `outcome/shell.rs`, the runner in `crates/glyph/src/shell.rs` | None of the domains fits; `format.rs` has a 5 s limit and one run |
| A prompt with its own history | The history is also kept across runs, `shell` in `history.json` | As the `:` and search histories |
| `config.rs` only | Also `settings.rs`: a list kind of value, so `:set shell ["bash", "-c"]` works | Every key is listed for `:set` since change [284](284-set-command.md) |
| Not named | An edit to the document while the command runs drops the output; a run over 64 MiB is killed | The ranges would no longer be those asked for; memory |
| Not named | A run ends when the shell exits; programs left in the background are neither waited for nor killed | `A-\| wl-copy` leaves one running that holds the clipboard |
| Not named | `esc` / `C-c` reach a prompt, picker, panel or popup first; `.` does not repeat a shell command and a macro does not wait for one | Closing what is open comes first; both replay keys at once |
| Tests in three crates | Also the count in three `glyph-ui` palette snapshots, and the keymap test's table reader takes `\|` in a cell | Every command is counted there; the test could not read the new rows |

## Status

Done 2026-12-22, 0.13.43 (untagged). `cargo nextest run -p glyph-editor
-p glyph -p glyph-config -p glyph-ui` passes in the dev container but
for `commands_keep_the_cursor_model`, and `make lint` is clean. That
test's random cases found a bug from before this change, seen on the
commit before it too: `join_selections` with a second cursor on the
blank line it joins leaves that cursor on the line break. Not tried in the GUI; the full check is left to
`CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| The `join_selections` bug above | Not part of this change | A change of its own |
| Commands on the remote host, `:sh` with output in a buffer | Out of scope | Changes of their own |
