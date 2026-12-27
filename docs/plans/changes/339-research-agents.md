# Change 339 Implementation Plan — Research: agents in Glyph

Change request: find out how working with coding agents fits into Glyph
before planning any code. The main feature is commenting on what an
agent made and sending the comments back to it. Files can start a
conversation or be added to one. Claude comes first, OpenAI Codex
second.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[scope.md](../../architecture/scope.md#feature-priorities),
[lsp.md](../../architecture/lsp.md), [git.md](../../architecture/git.md)
and [files.md](../../architecture/files.md#changes-on-disk).

## What is known

From reading on 2026-12-25; nothing was run.

- The Agent Client Protocol (ACP) is JSON-RPC over stdio, one message a
  line. Version 1 is stable, version 2 a preview that is not frozen. It
  sends text, tool calls, diffs and questions as data, so Glyph needs no
  terminal.
- Claude and Codex each have an adapter: `claude-agent-acp` and
  `codex-acp`.
- In the recorded tests of `claude-agent-acp`, an edit asks for
  permission with the old and new text, then the agent writes the file
  itself. A command's output comes as text once the command ended.
- Glyph checks files on disk only when its window gains focus, so an
  agent's edits would not show while the user watches.
- Glyph has parts to build on: generated documents (the git log),
  virtual rows between lines (`BlockSource`), inline and side-by-side
  diffs, and server requests answered later (`workspace/applyEdit`).
- A prompt can carry files in two ways: a link, which every agent must
  accept and reads itself, or the text inside the prompt, which is
  optional for agents and can hold unsaved changes. Claude's adapter
  takes both.
- Pickers and the explorer already mark several rows (`tab` or `space`,
  `A-a` for all), and some of their actions work on every marked row.
- `scope.md` lists embedded AI tools and a review mode with line
  annotations for AI agents under **Not**.
- CM (<https://cm.bobuk.io/>) and AgenticOS (<https://agenticos.co/>),
  known from their public pages only, describe no line comments on a
  diff that go back to the agent. CM reaches Claude and Codex through
  ACP adapters too.
- `~/code/bedrock`, meant for index and cache, holds no code yet.

## Scope recap

Answers to the questions below, with a recommendation for each, and a
proposed list of changes. Ideas come from `agterm`, `ralphex`, `revmux`,
`revdiff`, CM and AgenticOS: what they do, not how.

Out of scope: code in `crates/`, new dependencies, edits to `scope.md`,
the design of Bedrock beyond how an agent reaches it, an embedded
terminal, and CM's wider pipeline (ticket board, merge queue, own
version control, phone client, project memory).

## Sources of truth

- The ACP specification and schema; the source and recorded tests of
  both adapters.
- What the adapters do when run (Phase B). Where it differs from their
  documents, the run wins.
- Glyph's code and `docs/architecture/`.
- The documents of the six tools.
- `docs/research/` on ACP is input only; several of its claims are
  wrong.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Main feature | Comments sent to the agent | The maintainer's choice; Glyph has the diff, the files and the conversation in one window |
| Order of agents | Claude, then Codex | The maintainer's choice |
| Diff to review, to be tested | Everything since your last review; switch to the last answer or the whole task | Works for both habits: looking after each answer or once at the end |
| Where agents work, to be tested | Your files for one agent; a git worktree of its own offered when a second one is to write | One agent stays simple and visible in open files; two writers would mix their edits |
| Adding files | Two actions on the files marked in a picker or the explorer, or on the current file: start a conversation with them, add them to the current one | The maintainer's request; uses the marks Glyph already has |
| Link or text, to be tested | A link for a saved file; the text for a selection or a file with unsaved changes | A link costs little and the agent reads what it needs; unsaved text is not on disk to be read |
| Order of work | A small run of B1 and B3 first, then Phase A, then the rest of B | Either can stop the project, so they come before the mockups |
| Trying the adapters | Scripts and a small throwaway repository outside this one | No project code is sent and nothing here can be damaged |
| Results | In this plan, under `Findings` | `docs/research/` is frozen; `docs/architecture/` holds what is built |
| Experiment | No: research. The feature itself is proposed as the experiment `agents` | Nothing ships from this change |
| Version bump | None | Docs only |

## Files created / modified

- This plan (`Findings`, status), `docs/roadmap.md`.

## First check — B1 and B3 in small

Before Phase A, with Claude only: does the adapter work with the
maintainer's login and plan (B1), and can every changed file be found
after one edit by tool and one by shell command (B3). Needs the approval
of Phase B. A stop condition met here goes to the maintainer before any
mockup is drawn; the full B1 and B3 follow in Phase B.

## Phase A — How reviewing should work

The main feature, so it comes before the rest of the research. Done on
paper, with text mockups of each screen for the maintainer to choose
from.

| # | Question | How |
|---|---|---|
| A1 | What can be commented on: a diff line, a removed line, a selection, a file, a plan, the agent's answer | List each with its keys and what the agent receives |
| A2 | How a comment is written and shown | Mockups: rows under the line, a popup, a list of all comments |
| A3 | What happens to a comment when its line moves or goes | Go through edits by the user, by the agent, and by git |
| A4 | Question or order: `??` as in `revdiff`, a key of its own, or both | Compare on ten real comments |
| A5 | What is sent: path, line, quoted text, surrounding lines | Draft the message; tested in B5 |
| A6 | Which diff is shown, and what counts as reviewed | Go through four cases: one answer, five answers, user edits in between, a commit in between |
| A7 | Reviewing a plan: accept, comment, see what changed in the new one; answering its decisions one by one, each with the agent's recommendation, as in CM | Mockups of the whole plan and of single decisions; what the agents send is B4 |
| A8 | From where files are taken: the current file, a selection, open tabs, file picker, explorer, grep, changed files; whole folders too or not | List each place with its marks and free keys; mockup |
| A9 | Which conversation "the current one" is when there are several or none, and whether adding files sends at once or waits for your text | Go through none, one and three conversations, one of them working |
| A10 | How added files are shown before sending, removed again, and named by typing `@` in the prompt | Mockups |
| A11 | What to do with large, binary, ignored and secret files (`.env`), and files outside the project | Decide each: add, ask or refuse |

## Phase B — What the agents really do

Needs approval: it downloads both adapters and spends usage of the
maintainer's Claude account, later of an OpenAI one.

| # | Question | How |
|---|---|---|
| B1 | Does the adapter use the login of the installed Claude Code, and what is it billed as | Start it, ask one short question; read the current billing rules |
| B2 | What comes for text, edits, commands, errors and cancelling | Record every message of a scripted session, versions 1 and 2 |
| B3 | Does an edit always ask first, in each permission mode; what can change files without a diff | Edits by tool and by shell command, compared with `git status` |
| B4 | How a plan arrives, and how a changed one can be asked for | A session in plan mode |
| B5 | Does the agent follow the comments: right line, questions answered without edits | The message of A5 with ten comments, three runs |
| B6 | Resuming a conversation, and one begun in the terminal; what is known after a crash in the middle of an edit or a command | Stop the process, start again, resume; kill it during an edit and during a command, compare what the agent reports with the files. A step without a known end is shown as "may have run" and never repeated by itself |
| B7 | Several conversations: one process or many, memory of each | Two and four at once, measured |
| B8 | Files as links and as text: does the agent read a link by itself, and use the unsaved text rather than the older file on disk | One and five files each way, one of them with unsaved changes; usage compared |
| B9 | Is Codex the same | B2 to B6 and B8 again with `codex-acp`; a list of differences |

## Phase C — How it fits into Glyph

| # | Question | How |
|---|---|---|
| C1 | The conversation view: a generated document, or a component of its own | Check the git log's code against long, growing, folded text with diffs in it |
| C2 | Where the prompt is typed | Compare a small view below, the minibuffer and a panel; mockups |
| C3 | Keeping files in step: reloading after an edit, unsaved buffers, undo | Follow the reload code; list each conflict and its outcome |
| C4 | How to know what an agent changed since a moment, shell commands included | Compare the protocol's diffs, own snapshots and git trees; user edits told apart |
| C5 | Files or worktree: what a worktree lacks (`.env`, build output, containers), a setup command per project, reusing a worktree with its build folder, when it is removed and what happens to unmerged work in it, how work comes back | Try both by hand on Glyph and one Laravel project; measure time and disk space of a new and a reused worktree |
| C6 | Protocol code: own types as for LSP, the official crate, or `kage-client` | Compare dependencies, licenses, rate of change, unknown messages |
| C7 | Version 1, 2 or both | From B2 and the migration guide |
| C8 | Safety: what an agent can reach, what Glyph must show before a yes, and the plain warning before the first run that an agent acts with the user's rights, files and keys | List what permissions do not cover; look at sandboxes; draft the warning so that it claims no protection that is not there |
| C9 | Projects over ssh | Can the agent run on the host, or is it refused at first |
| C10 | Reaching Bedrock | Check that an MCP server given at session start works in both agents |
| C11 | From a line to the conversation turn that wrote it, as `spruce why` in CM: can it be recorded, and does it survive later edits, commits and shell commands | Follow ten lines through edits by the user, the agent and git, on the ways compared in C4; say when the answer must be "unknown" |

## Phase D — Several agents

Short, on paper: status of each conversation, jumping to the one that
waits, a line saying what each is about, desktop notifications, Codex
reviewing Claude's work, findings as a list. For each: needed in the
first version, later, or not.

## Phase E — Recommendation

- An answer with its evidence for every question above.
- What the first version holds and what it leaves out.
- The proposed edit of `scope.md`, for approval.
- The list of changes in order, each small enough for one plan, and what
  decides keeping the experiment.
- Or the advice not to build it, if a stop condition below holds.

## Tests

- Every claim about an adapter in `Findings` names the recorded message
  it rests on and the adapter's version.
- B5 counts as passed when at least nine of ten comments are handled
  right in each run and no question leads to an edit.

## Definition of done

- Every question has an answer, or says why it stays open and what
  would answer it.
- The maintainer has picked the mockups of A2, A7, A8, A10 and C2.
- Recommendation written; status and roadmap row filled.

## Stop conditions

Any one of these means telling the maintainer before going on:

- Claude cannot be used through the adapter with the maintainer's plan,
  or costs extra.
- Changes to files cannot be found reliably (B3 and C4).
- The agents do not follow comments well enough (B5).

## Open risks to watch during implementation

- Both adapters release every few days, so findings age; versions are
  written down.
- Billing of agents outside the terminal was announced to change in
  2026, then paused; it may change again.
- Text mockups do not show how it feels to use. A small prototype may be
  needed after this; it would be its own plan.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.
