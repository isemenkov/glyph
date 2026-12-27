# Change 348 Implementation Plan — Messages of Claude Code

A crate that reads and writes the messages of `claude -p` and turns them
into Glyph's own events. It runs nothing and nothing uses it yet.

Step 1 of the eight of change
[339](339-research-agents.md#phase-e-recommendation-2026-12-27); its
findings hold here. Roadmap row:
[roadmap.md](../../roadmap.md#change-requests).

## Scope recap

- New pure crate `glyph-agent`: one JSON message a line in both
  directions, split at any byte.
- Incoming: start of a session, text (whole and in pieces), tool calls,
  their results, permission questions, usage limits, end of a turn.
- Outgoing: a prompt, an answer to a question (yes, no with a message),
  interrupt.
- Events of Glyph's own: `Text`, `ToolCall`, `ToolResult`, `Question`,
  `Choice`, `Plan`, `Limits`, `End`. An unknown message is kept as its
  kind and raw text, never an error.

Out of scope: the process, any view, Codex, ACP.

## Sources of truth

- The recordings of change 339 (Claude Code 2.1.358) and its findings
  B2, B4 and the first check with `claude -p`.
- The types in `sdk.d.ts` of `@anthropic-ai/claude-agent-sdk` 0.3.355,
  as a description; nothing is copied.
- `crates/glyph-lsp/src/framer.rs`, `protocol.rs`: size limit, payloads
  left undecoded until their kind is known.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where | A crate of its own, not in `glyph-lsp` | These messages are not JSON-RPC and share no framing with it |
| Types | Own, with only the fields Glyph uses | The format has no promise of stability; fewer fields break less often |
| Names of events | Free of Claude's words | Codex can produce the same events later |
| Longest line | 64 MiB, a longer one is skipped with an error event | As `MAX_BODY` for language servers; tool results can hold whole files |
| Fixtures | New short recordings with invented content, paths replaced | The ones of 339 lie outside the repository and name local folders. Recording again uses a little of the maintainer's plan and is asked for first |
| Dependencies | `serde`, `serde_json`, `proptest` for tests, all there already | No audit needed |
| Version | Next patch, untagged | New code, nothing visible |

## Files created / modified

- `crates/glyph-agent/`: `Cargo.toml`, `src/lib.rs`, `lines.rs`,
  `incoming.rs`, `outgoing.rs`, `event.rs`, `tests/fixtures/`.
- `crates/glyph-fuzz/`: a target for the reader; root `Cargo.toml`; the
  list of pure crates for mutation runs, where it is kept.
- `docs/architecture/workspace.md`, `testing.md`; new
  `docs/architecture/agents.md`.
- `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Lines

Splitting, the size limit, a last line without a break.

## Phase B — Incoming

Messages to events, unknown kinds, wrong shapes.

## Phase C — Outgoing

Prompt, answers, interrupt, compared with the recordings.

## Tests

- Every recorded session gives the expected list of events.
- Property: a stream cut at any bytes gives the same events.
- A message of an unknown kind, one with a missing field and one that is
  no JSON give an event each and the next message is still read.
- The fuzz target runs for a minute without a crash.
- `docker compose run --rm dev cargo nextest run -p glyph-agent`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- The recordings read and written as above; no I/O in the crate.
- `CHANGELOG.md` Added entry; `Cargo.toml` at the next patch, untagged;
  docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The messages on stdin and the permission questions over it are not
  documented; the version recorded is named in `agents.md`.
- Text in pieces and the whole message both arrive; counting text twice
  is easy.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waiting for approval.
