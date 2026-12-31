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

### Result (2026-12-31, Claude Code 2.1.358, Haiku, throwaway repositories)

| Tried | Result |
|---|---|
| `claude -p … --resume <id>`, nothing sent | Only messages of hooks; **no earlier text**, not with `--replay-user-messages` either |
| A prompt after that | Same id, same file, everything remembered |
| Resuming from another folder | Starts too |
| An unknown id | At once a `result` with `is_error` and `No conversation found with session ID`, exit status 1 |
| Begun in the interactive terminal | Resumed with `-p`: same id, same file, remembered |
| Open in the terminal and in `-p` at once | No error and no lock. Both write to one file; the one running did not know what was said in the other, one resumed later knew both |
| Killed during a command, then resumed | The command ran on. The file holds the call without a result; the next start adds the result `[Tool call interrupted: the session ended before this call's result was r…` |

So the earlier text can come only from the file Claude Code keeps:
`<config folder>/projects/<folder, other chars than letters and digits as
->/<id>.jsonl`, `<config folder>` being `CLAUDE_CONFIG_DIR` or
`~/.claude`. It is not documented. Its `user` and `assistant` lines have
the messages of the stream; `entrypoint` is `cli` for the terminal and
`sdk-cli` for `-p`.

What follows for the code: the file is read leniently, off the UI thread,
and never written. Without it the conversation `cannot be resumed`; with
one that cannot be understood it is resumed and says that the earlier
text cannot be shown. Conversations begun in a terminal are listed.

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
| Process started with the first prompt, ended after 30 minutes without use | Not ended while a command it started in the background may still run | The command would end with it |
| Text of an earlier conversation | Read from the file Claude Code keeps, at most the last 2 000 items; from a terminal the newest 200 conversations are listed | Phase A: the stream gives none; a long one would fill the view |
| After a crash, a snapshot when resuming | Also when the process ends by itself while Glyph runs | Its last step has no known end either |
| `cannot be resumed`, its review state stays | Also shown in a conversation whose text is gone once it is opened; it takes no prompt | The file can go after the list was made |
| What Glyph stores | Deleted 30 days after it was last written | The states hold untracked files; change 351 planned the same limit |
| A warning when a second one is about to write | For edits, writes and commands that ask, once a turn, in the text of the second; not for commands that run unasked | What a command writes is not known; one that asks is the user's to judge |
| The one that waits in the status line | A segment of its own, cut to the room there is; language, encoding and line ending make room for it | In a pane of 66 columns it ran over the left text and lost the name |
| Adding files | `exp_agents_new_with`, `A-I` and `I` start a new conversation, as change 353 planned them; the message names the conversation when there are several | There can be several now |
| The list as a picker | Opens in insert mode too | The prompt is always in insert mode |
| Not planned | A conversation open in another Glyph is refused | Both would write to one record |
| Not planned | Nothing is kept of an earlier conversation until its record is read again | A file saved meanwhile would have replaced the kept review with an empty one |
| Not planned | Comments are queued and numbered for each conversation | Answers are given by number |
| Files as listed | Also new `history.rs` in `glyph-agent`, `agent/review/saved.rs` in `glyph-editor`, `agent/records.rs` in `glyph` in place of `agent/store.rs`; `git/snapshot.rs`, `app/agent.rs`, the other files of `agent/`, `picker/`, `pickers.rs`, `popup.rs`, `editor.rs`, `request/agent.rs`; `docs/keymap.md`, `docs/architecture/editing-model.md`, `testing.md`; no `commands.rs`: commands are in `agent/` | Wiring; `store.rs` keeps the comments |

## Status

Implemented 2026-12-31, 0.13.116 (untagged), except for the run by hand.
Tested without a window: three conversations with their states, the list,
the jump to the one that waits, the warning, the end of an unused process;
with a scripted agent, Glyph quit during a command, a file changed
meanwhile, then the conversation taken up: the command is `may have run`,
the file named and in the review. State files of another version are left
alone. The tests of `glyph-agent`, `glyph-editor`, `glyph-ui` and `glyph`
pass, `make lint` is clean. Phase A ran with the real `claude`, the
finished feature did not, nor was it tried in the window. The full check
is left to `CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| The run by hand: several conversations with the real `claude`, one begun in a terminal, one killed during a command | Needs the maintainer's plan | Here |
| Noticing that a conversation is open in a terminal | Claude Code keeps no lock to see | None planned |
