# Change 354 Implementation Plan — Review the agent's plans

Read the plan an agent proposes as a document, comment on it as on a
file, accept it or send the comments and see what changed in the next
version.

Step 7 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Needs [352](352-comments-to-the-agent.md) first.
Roadmap row: [roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- Asking for a plan first: a switch at the prompt between `plan` and
  `manual`.
- The plan as a read-only document with its version, highlighted as
  Markdown; comments as in 352.
- `a` accepts, `s` sends the comments, `d` shows the changes against the
  version before.
- Choices the agent asks for: question, options with their descriptions,
  an answer of your own.

Out of scope: single decisions of a plan taken from its text, editing
the plan yourself, keeping plans in the project.

## Sources of truth

- Findings A7 and B4 of change 339: the plan arrives as the question
  `ExitPlanMode`, choices as `AskUserQuestion`; refusing with comments
  gave a second version that followed both.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; commands `exp_agents_…` without default keys | The maintainer's answer in change 339 |
| Showing the plan | The whole plan as a document (A7-1) | The maintainer's choice |
| Choices | As a list like the code actions, options in the agent's order | They arrive as data; none was marked as recommended, so Glyph marks none |
| Sending comments | As the message of a no to the plan | Worked in the test |
| After accepting | Mode `manual`, set by Glyph itself | The mode after a yes was not tried; it must not become one that acts unasked |
| Changes between versions | Line diff with the inline changes | There already |
| Leaving a plan unanswered | It waits; the conversation shows `waits for you` | No answer is no yes |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/outgoing.rs` (setting the mode);
  `crates/glyph-editor/src/agent/plan.rs`, `agent/choice.rs`,
  `agent/prompt.rs`, `commands.rs`; `crates/glyph-ui/src/`.
- `docs/architecture/agents.md`; `docs/keymap.md` (fixed keys of a
  plan).
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Try accepting

With the real `claude` in a throwaway repository: what follows a yes,
and which mode holds. Uses the maintainer's plan, asked for first; the
result goes into this plan before the code.

### Result (2026-12-31, Claude Code 2.1.358)

Two short sessions on Haiku in a throwaway repository, started in
`manual` as Glyph starts them.

| Tried | What happened |
|---|---|
| `set_permission_mode` before a prompt, between turns and three times in a row | Each answered with the mode, then a `status` with it; the next turn starts in the last one |
| A no with a comment | A second plan that follows it |
| A yes, then the mode `manual` | The agent starts the work; its edit asked |
| The mode `manual`, then a yes | The same; the mode was `default` before the yes was taken up |
| A choice with two answers and one of my own words | Both read as given |

A third session, with the final code's order and message: `default` as the
name of the mode is taken like `manual`; a no with one change and one
question was followed and answered by number, and the second plan had the
change; after the yes the edit asked.

So Glyph sets `manual` first and says yes after it: no moment is left in
which another mode could hold. The recording of change
[348](348-agent-messages.md) shows a yes alone: the mode was `default`
too, in a session begun in `plan`.

## Phase B — The plan document

Versions, comments, accepting, sending.

## Phase C — Choices

One and several answers, an answer of your own.

## Tests

- With the scripted program: two versions, comments on the first,
  accepted second; no edit before the yes.
- After accepting, an edit still asks.
- A choice with several answers and one with a typed answer.
- UI snapshots of plan, changes and choice.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check
  is left to `CI`.

## Definition of done

- A plan can be commented on, changed and accepted without leaving
  Glyph.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- Claude Code also writes each plan to a file in the user's Claude
  folder; Glyph neither reads nor removes it.
- An agent may ask to leave the plan mode for work that was no plan, as
  one test did: a yes there allows the work, and the text must say so.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `s` sends the comments | A prompt sent while a plan waits is its no too; the message of the comments has a head of its own for a plan, and marks no files as reviewed | The head of [352](352-comments-to-the-agent.md) asks to change files, which a plan must not lead to |
| `a` accepts | With comments on the plan not sent, the first `a` only says so. The command shows a plan not in view instead of accepting it. `a` and `s` do nothing in the first 0.3 s | No yes to what was not read, and no comments forgotten |
| A switch at the prompt | `S-tab` in insert mode, in place of `unindent` there, and `exp_agents_mode`; also during a turn | The key Claude Code itself uses |
| The whole plan as a document | Other arguments of the plan stand below it | Claude Code knows one named `allowedPrompts`; a yes must hide nothing |
| Choices as a list like the code actions | Ranked at once, not on a worker | `ret` right after typing would answer with the row of the older query |
| Not planned | Commands `exp_agents_plan`, `exp_agents_plan_accept`, `exp_agents_plan_changes` | To bind keys, and to open a closed plan |
| Not planned | Hints in the status line that do not fit are left out | They ran into the text on the left in a narrow pane, before this change too |
| Files as listed | Also `event.rs`, `incoming.rs` in `glyph-agent`; `agent.rs`, `agent/comments.rs`, `agent/comment_box.rs`, `agent/list.rs`, `agent/message.rs`, `agent/files.rs`, `picker/`, `pickers.rs`, `prompt.rs`, `editor/prompt.rs`, `editor/input.rs` in `glyph-editor`; `status_bar.rs` in `glyph-ui`; `app.rs` in `glyph`; `docs/architecture/editing-model.md`, `testing.md`; no `commands.rs`: commands are in `agent/` | Wiring |

## Status

Implemented 2026-12-31, 0.13.117 (untagged), except for trying it in the
window. The messages were tried with the real `claude` in three short
sessions, not through Glyph itself. Tested without a window: versions with
comments, accepting, the mode before the start, during a turn and refused,
prompts as the no, closing and opening again, choices with several and
with typed answers, the whole way with a scripted agent, snapshots of
plan, changes and choice. The tests of `glyph-agent`, `glyph-editor`,
`glyph-ui` and `glyph` pass, `make lint` is clean. The full check is left
to `CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| The run by hand: a plan commented on, changed and accepted, and a choice, in the window with the real `claude` | Needs the maintainer at the window and their plan | Here |
| Single decisions of a plan, editing it, keeping plans in the project | Out of scope | None planned |
