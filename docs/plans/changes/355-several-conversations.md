# Change 355 Implementation Plan — Several conversations

Keep several conversations open, see which one waits for you, go there,
and take one up again after a restart or a crash.

Step 8 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [352](352-comments-to-the-agent.md) first.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- States: ready, working, waits for you, failed; the one that waits is
  named in the status line.
- `exp_agents_list`: a picker with state, first prompt, age and changed
  files; `exp_agents_next_waiting` goes to the next that waits.
- The current conversation as in A9, named where files are added.
- Resuming one of this project, those begun in a terminal included if
  they turn out to work.
- A step without a known end shown as `may have run`, with what changed
  since, never repeated by itself.
- A warning when a second conversation is about to write in the same
  folder.

Out of scope: worktrees, desktop notifications, Codex, one agent
reviewing another.

## Sources of truth

- Findings A9, B6, B7 and Phase D of change 339.
- `crates/glyph-editor/src/picker/`, `activity.rs`;
  `crates/glyph/src/session.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Processes | One per conversation, started with its first prompt, ended after 30 minutes without use and resumed with the next prompt | 80 MB for one, 215 MB for four short ones |
| What Glyph stores | Id, folder, first prompt, snapshots and review state; no text of the conversation | Claude Code keeps the text; a second copy would be one more place with private content |
| Name of a conversation | Its first prompt, cut | Always there |
| After a crash | A snapshot when resuming, compared with the last one | It shows what a step without an end did |
| Two that write | A warning with the other's name, no lock | Often they touch different files; a lock would be wrong as often |
| If the text can no longer be read | The conversation is listed as `cannot be resumed`, its review state stays | Claude Code removes old sessions by itself |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-editor/src/agent.rs`, `agent/list.rs`, `picker/mod.rs`,
  `commands.rs`; `crates/glyph/src/agent/task.rs`, `agent/store.rs`;
  `crates/glyph-ui/src/` (status line).
- `docs/architecture/agents.md`, `files.md` (state folder), `ui.md`.
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Try resuming

With the real `claude`: how the earlier text arrives, a conversation
begun in the interactive terminal, one open in both places. Uses the
maintainer's plan, asked for first; the result goes into this plan
before the code.

## Phase B — States and list

States, picker, status line, the next that waits.

## Phase C — Resuming

Storing, taking up, steps without a known end.

## Phase D — Limits

Ending unused processes, the warning for two that write.

## Tests

- With the scripted program: three conversations, one working, one
  waiting; the list and the jump are right.
- Killed during a command that goes on: after resuming, the step is `may
  have run` and its change shows in the review.
- An unused process ends and the next prompt continues the conversation.
- State files of another version are left alone with a log line.
- UI snapshots of list and status line.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- After a restart every conversation of the project can be taken up or
  says why not.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- The same conversation open in a terminal and in Glyph: both would
  write to it.
- Resuming can use more of the plan than going on, since the text is
  read again.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waiting for approval.
