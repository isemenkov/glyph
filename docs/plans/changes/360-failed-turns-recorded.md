# Change 360 Implementation Plan — Failed turns, recorded

Failed logins and reached limits are read from the types of the Agent SDK
alone ([348](348-agent-messages.md#status)). Put recordings behind what
can be recorded, and stop an error from showing twice.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md). Best before
[349](349-agent-conversation.md), which shows these errors.

## What is known

Tried on 2026-12-30 with Claude Code 2.1.358, an empty configuration
folder and no account, so nothing was billed:

- Not signed in: an `assistant` message with `error:
  "authentication_failed"`, model `<synthetic>` and the text `Not logged
  in · Please run /login`, then a `result` with `is_error: true`, subtype
  `success`, `terminal_reason: "api_error"` and the same text.
- A wrong API key: the same, with `Invalid API key · Fix external API
  key` and `api_error_status: 401`.
- So `End::Failed` with `Login` is right for both. But the error also
  comes as `Text`, which looks like an answer of the agent.

A reached limit was not seen.

## Scope recap

- Two recorded sessions: not signed in, wrong key.
- A text Claude Code made up to report an error gives no `Text`; the
  message of `End::Failed` has it.
- Reached limits: read as the types say, `agents.md` says that no
  recording exists and how to add one when it happens.

Out of scope: what the conversation shows (349), signing in, repeated
tries while the service is overloaded (`system/api_retry`, stays
`Unknown`).

## Sources of truth

- The two recordings above.
- `SDKAssistantMessageError`, `TerminalReason` and `SDKRateLimitInfo` in
  `sdk.d.ts` of `@anthropic-ai/claude-agent-sdk` 0.3.355.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Which texts are left out | Those of a message with both an `error` and the model `<synthetic>` | An error can also stand on a real answer that was cut (`max_output_tokens`); that text must stay |
| If the turn then ends as done | The text left out is given as `Text` before `End` | Nothing the agent sent may be lost |
| Recording a reached limit | Not provoked | It would use up the maintainer's plan |
| Kind | Core code of `glyph-agent`, seen only through the experiment `agents` | Nothing shows it before 349 |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-agent/src/incoming.rs`, `incoming/tests.rs`,
  `tests/fixtures/login-none.*.jsonl`, `login-wrong-key.*.jsonl`.
- `docs/architecture/agents.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Recordings

Record both again without an account, replace ids and paths.

## Phase B — Reading

Leave out the made-up text, keep it for a turn that ends as done.

## Tests

- Both sessions give `Started`, then `End::Failed` with `Login` and the
  text, and no `Text`.
- A cut answer with an `error` and a real model keeps its text.
- A made-up error text before a turn that ends as done is given once.
- Any split of both sessions gives the same events.
- `docker compose run --rm dev cargo nextest run -p glyph-agent`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- The two recordings read as above; `agents.md` says what is recorded and
  what is not.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `<synthetic>` is not documented. Should it change, the error shows
  twice again; nothing is lost.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The text left out is given only if the turn ends as done | Given whenever the message of `End::Failed` does not have it: also when the turn is stopped, fails for another reason, or the stream ends without an end | Otherwise it would be lost |

## Status

Implemented 2026-12-30, 0.13.110 (untagged). All 42 tests of
`glyph-agent` pass and `make lint` is clean. The full check is left to
`CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| A recording of a reached limit | Provoking one would use up the maintainer's plan | [agents.md](../../architecture/agents.md#recordings) says how to add it when it happens |
