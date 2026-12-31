# Change 353 Implementation Plan — Files for the agent

Start a conversation with files or add them to the current one, from the
text, the pickers and the explorer.

Step 6 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [349](349-agent-conversation.md) first.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- `exp_agents_add` (current file or selection) and
  `exp_agents_new_with`; `A-i` / `A-I` on the marked rows of files,
  tabs, project search and Git status; `i` / `I` in the explorer.
- One line above the prompt naming the files, opened with `up` into one
  row per file with what is sent and its size; `A-d` removes one.
- `@` in the prompt picks a file.
- The rules of A11 for unsaved, large, binary, ignored, outside and
  likely secret files.

Out of scope: images as images, whole folders sent as text, files on an
ssh host.

## Sources of truth

- Findings A8 to A11, B8 of change 339, the chosen mockups.
- `crates/glyph-editor/src/pickers.rs`, `picker/`, `explorer.rs`;
  `docs/keymap.md` for keys in use.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Saved file | Its path; the agent reads it | It did so each time, five files at once included |
| Selection | Its text with path and lines | The agent need not look for it |
| Unsaved file | Offers to save first; else its text with a line saying the file on disk is older and must not be edited | The agent edited the older file on disk in the test |
| Folder | Its path | Both files in it were read |
| Likely secret files | Asked each time, `no` first; the text says that the agent may read the file by itself | Guards against a slip and claims no more |
| Picker keys while the experiment is off | Not there and not listed | Nothing visible of an experiment that is off |
| Adding | Never sends; names the conversation it went to | As A9 |
| Largest unsaved text | 256 KB, as in A11 | No test spoke against it |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-editor/src/agent/files.rs`, `agent/prompt.rs`,
  `pickers.rs`, `picker/`, `explorer.rs`, `commands.rs`.
- `crates/glyph-ui/src/` (line, rows, hints).
- `docs/architecture/agents.md`; `docs/keymap.md` (pickers, explorer,
  prompt).
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — The list

Files, selections, rules of A11, the text sent.

## Phase B — Prompt

The line, the rows, `@`.

## Phase C — Pickers and explorer

Marked rows, hints, no conversation yet.

## Tests

- Each row of A11 and of B8 gives the expected text.
- Marked matches of a search add each file once; a folder row of Git
  status adds its files.
- With no conversation, adding starts one and sends nothing.
- A path with spaces, a quote or a line break arrives as one path.
- With the experiment off, `A-i` does nothing new and no hint shows it.
- UI snapshots of the line and the rows.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- Files can be added from every place of A8.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- Names that look secret are a guess: some are missed, some asked about
  for nothing.
- A file changed between adding and sending: a path sends what is on
  disk then, a selection what was selected; the row says which.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `A-I` starts a conversation with the files | It starts one when there is none or it ended, else goes to the open one and adds them there; labels name Claude, not a conversation | There is one conversation at a time until [355](355-several-conversations.md) |
| `@` picks a file | The name stands without the `@`; only an `@` starting a word opens the picker; closing it leaves the `@` | Claude Code reads `@path` by itself and would take the older text on the disk |
| A path arrives as one path | Paths with unusual chars stand in quotes as in JSON; names that are no UTF-8 are left out and named | The message is text in JSON |
| Unsaved text sent | It is taken when the prompt is sent, and a file saved meanwhile goes as its path; one that grew past 256 KB stops the sending | The newest text is the useful one |
| 256 KB for unsaved texts | For selections too | Both are sent whole |
| Selection | Whole lines, an entry for each range; for a file with unsaved changes it says not to edit it | Line numbers tell the agent where it is |
| Not planned | The status line counts the files; files alone are not sent; undo after sending brings back the text only | |
| Not planned | Missing files and special ones (FIFO, socket) are left out and named; a link is judged by where it leads | A link could hide a secret or a file outside |
| Not planned | `git check-ignore` runs without literal pathspecs | It refuses to run with them |
| Files as listed | Also `agent.rs`, `agent/comments.rs`, `editor.rs`, `editor/input.rs`, `editor/prompt.rs`, `explorer/keys.rs`, `git/status.rs`, `lib.rs`, `prompt.rs`, `request/agent.rs`, `rows.rs` in `glyph-editor`; `agent.rs`, new `agent/look.rs`, `app.rs`, `app/agent.rs` in `glyph`; `docs/architecture/editing-model.md`; no `commands.rs`: commands are in `agent/` | Wiring, facts from the disk, and where the commands of the experiment are |

## Status

Implemented 2026-12-31, 0.13.115 (untagged), except for the run by hand.
Tested without a window: each row of A11 with the text it sends, the
questions, the line and the rows, `@`, every place files are added from,
the experiment off, and a file added that reaches a scripted agent. The
facts from the disk are tested on a real git repository. The tests of
`glyph-editor`, `glyph-ui` and `glyph` pass, `make lint` is clean. Not
tried in the window or with the real `claude`. The full check is left to
`CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| The run by hand: a link, a selection and an unsaved file to the real `claude`, and the keys in the window | Needs the maintainer's plan | Here |
| Several conversations to choose from when adding | One at a time for now | [355](355-several-conversations.md) |
| Images as images, folders as text, files on an ssh host | Out of scope | None planned |
