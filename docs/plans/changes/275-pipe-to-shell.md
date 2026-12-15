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

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
