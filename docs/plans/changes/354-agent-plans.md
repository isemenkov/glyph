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

## Status

Planned, waiting for approval.
