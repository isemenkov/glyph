# Change 361 Implementation Plan — Answer questions too long to read

A line over 64 MiB is skipped. If it was a question, its id is lost and
the agent waits forever ([348](348-agent-messages.md)). Keep the id, so
that the question can be refused.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md). Best before
[349](349-agent-conversation.md), whose risks ask that a question Glyph
cannot read is refused.

## Scope recap

- `TooLong` carries the id of the request, as `Unknown` and `Malformed`
  do, when the line was one the agent waits on.

Out of scope: a higher limit, reading part of a long message, sending the
refusal (349).

## Sources of truth

- The ten questions recorded on 2026-12-30: each line starts with
  `{"type":"control_request","request_id":"…"`, before the request itself.
- `crates/glyph-agent/src/lines.rs`, `incoming.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Where the id comes from | The first 4 KiB of the skipped line, read field by field up to the first value that is cut | The id is within the first 100 bytes; the memory of a long line is still given back |
| Order of the fields | `type` and `request_id` in any order, as long as both are in that start | The order is not promised |
| No id found | `TooLong` without one, as today | Guessing an id could answer another question |
| Id inside a text | Only fields of the outermost object count | A prompt or a file can hold text that looks like a request |
| Kind | Core code of `glyph-agent`, seen only through the experiment `agents` | Nothing shows it before 349 |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-agent/src/lines.rs`, `incoming.rs`, `event.rs` and their
  tests.
- `docs/architecture/agents.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Keep the start

`Lines` gives the first 4 KiB with its error.

## Phase B — Read the id

From that start alone, any cut in it allowed.

## Tests

- A question over the limit gives `TooLong` with its id, and the next
  message is read.
- Other messages over the limit, one with a request inside a text or a
  nested object, and one whose id lies past the start: no id.
- The start cut at every byte neither fails nor gives a wrong id.
- Any split of the stream gives the same events; memory is given back
  while a line is skipped.
- The fuzz target `agent_messages` runs for a minute without a crash.
- `docker compose run --rm dev cargo nextest run -p glyph-agent`, then
  `make lint`. The full check is left to `CI`.

## Definition of done

- No question of the recorded shape is left without an id.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Messages this long were never seen; the case is tested with made-up
  ones only.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| - | `type` or `request_id` twice in the start: no id | Which one counts would be a guess; a shorter message like that gives no id either |
| - | `docs/architecture/testing.md` names the new tests | It lists what the tests of the crate cover |

## Status

Implemented 2026-12-30, 0.13.111 (untagged). All 48 tests of
`glyph-agent` pass, `make lint` is clean and `agent_messages` ran for a
minute without a crash. Its inputs stay far below 64 MiB, so it does not
reach the new code; the tests that cut the start at every byte do. The
full check is left to `CI`, which has not run on it.

| Deferred | Why | Where it would go |
|---|---|---|
| Sending the refusal | Out of scope: nothing uses the crate yet | [349](349-agent-conversation.md) |
