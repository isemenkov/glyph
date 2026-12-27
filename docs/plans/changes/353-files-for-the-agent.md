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

## Status

Planned, waiting for approval.
