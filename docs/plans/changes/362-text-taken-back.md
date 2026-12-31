# Change 362 Implementation Plan — Text the agent takes back

When a model refuses in the middle of an answer, Claude Code can start the
answer again on another model and take the first part back. Glyph ignores
that today, so both would show ([348](348-agent-messages.md#status)).

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md).

## What is known

From the types only; it was never recorded.

- An `assistant` message can name earlier messages it replaces
  (`supersedes`), also after an answer Claude Code dropped because it
  could not read a tool call in it.
- After a switch of models `system/model_refusal_fallback` names the
  messages taken back (`retracted_message_uuids`), both models and a text
  for the user. The two lists can repeat each other; doing it twice is
  allowed.
- `system/model_refusal_no_fallback` says that the model refused and
  nothing was tried again.

## Scope recap

- An event `TakenBack` with the blocks of text, calls and results that no
  longer count.
- An event `Notice` with the text of both refusal messages.

Out of scope: how a conversation shows it (349), choosing the model,
sending a refused prompt again.

## Sources of truth

- `SDKAssistantMessage`, `SDKModelRefusalFallbackMessage` and
  `SDKModelRefusalNoFallbackMessage` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk` 0.3.355.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| What the event names | Block numbers and call ids, not Claude's ids of messages | Views know only those; another agent can give the same event |
| What the reader remembers | The id of each message of the turn with what it gave, dropped at the end of the turn | A few bytes per message; nothing is taken back later than the end of its turn as far as the types say |
| Pieces that never got a whole text | Taken back with the message being replaced, matched by the message they were streamed for | They have no id of their own that the lists name |
| Unknown ids | Ignored | The types say so |
| Files changed by a call taken back | The event does not undo them; `agents.md` says so | Only the text is withdrawn, the edit happened |
| Recording it | Not provoked. Made-up messages after the types, marked as such in the tests | A refusal would have to be caused on purpose |
| Kind | Core code of `glyph-agent`, seen only through the experiment `agents` | Nothing shows it before 349 |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-agent/src/event.rs`, `incoming.rs`, `incoming/tests.rs`,
  `lib.rs`.
- `docs/architecture/agents.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Remember

What each message of a turn gave.

## Phase B — Take back

Both lists to one event, the notices.

## Tests

- Whole texts, texts in pieces, a call and its result taken back, by
  either list and by both: each named once.
- Unknown ids and ids of an earlier turn give no event.
- Text of a helper agent stays when the main answer is taken back.
- After a turn nothing is remembered.
- Any split gives the same events.
- The fuzz target `agent_messages` runs for a minute without a crash.
- `docker compose run --rm dev cargo nextest run -p glyph-agent`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- Made-up streams read as above; `agents.md` says that no recording
  exists.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Built on types alone: the real order of messages may differ. If a
  recording turns up, it goes first.
- It may never be needed in practice. Waiting until it is seen in 349 is
  a fair answer to this plan.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Showing it is out of scope, left to 349 | The conversation takes the text out, marks or drops the rows of calls and shows the notices: `agent.rs` and `agent/progress.rs` of `glyph-editor`, `tests/agents/progress.rs` | 349 had landed without it, so the event alone would have changed nothing for users; decided with the maintainer |
| Kind: core code of `glyph-agent` | Also part of the experiment `agents`, and so in the changelog | Follows from the row above |
| Not planned | A made-up error held back until the end of a turn is dropped when its message is taken back | It was never given |
| Not planned | A list of ids of another shape is passed over, and the message read | It was never recorded, and the answer must not be lost for it |

## Status

Implemented 2026-12-31, 0.13.123 (untagged). The tests of `glyph-agent`,
`glyph-editor`, `glyph-ui` and `glyph` pass, `make lint` is clean, and the
fuzz target `agent_messages` ran for a minute without a crash. The full
check is left to `CI`, which has not run on it. Never seen with the real
`claude`.

| Deferred | Why | Where it would go |
|---|---|---|
| Comparing it with a real refused answer | None was recorded, and provoking one is out of scope | A recording, when one turns up |
| An answer refused before any whole text or call came, only pieces | The lists name whole messages; which pieces belong is a guess | With a recording |
| Taken back text in conversations taken up again | Not known whether the file Claude Code keeps still has it | With a recording |
