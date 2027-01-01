# Change 381 Implementation Plan — `space i i` from the agent's views

Change request: with a conversation with Claude open and a turn run in it,
`space i i` says `this is no file, save it to a file first` instead of
opening the agent.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#files-for-the-agent) and changes
[353](353-files-for-the-agent.md) and
[374](374-agent-views-of-their-own.md).

## What happens today

- `space i i` (`agent_add`) and `space i I` (`agent_new_with`) add the
  focused file, and both run `Editor::add_shown_file`.
- Change 374 made them open the conversation from an empty document
  without a file. The condition is `empty && !doc.is_generated()`.
- The conversation has no path, is generated and has text, so it is
  refused, and told to be saved, which nobody wants to do with it. The
  same check refuses the prompt, a plan and the usage page.
- `space i n` (`agent_new`) starts a conversation from each of them.

Read in the code, not yet reproduced; the failing tests of phase A do that.

## Scope recap

- From a view of the agent, `space i i` goes to the prompt of the current
  conversation and `space i I` opens a new conversation.

Out of scope: other keys and commands; `space i t` (`agent_talk`), which
gives the same message in a conversation; adding selected lines of an
answer, for which `space i c` comments on them; texts without a file that
are not the agent's, which still say to save them.

## Sources of truth

- `Editor::add_shown_file` (`agent/files.rs`), `open_agent` (`agent.rs`),
  `go_to_agent`, `follow_agent_focus` (`agent/list.rs`), `is_of_agent`,
  `show_agent` (`agent/views.rs`), `Agents::unused` (`agent/account.rs`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core, no experiment | A fix of a core feature |
| `space i i` from a view of the agent | To the prompt of the conversation, in insert mode | `i` is the current conversation, as from the dashboard. **Alternative**: a new one, as the report tried; not taken, since the key would then mean two things |
| `space i I` from there | A new conversation, or the one without a prompt yet, as `space i n` | `I` is a new one everywhere |
| Which views | Those showing a document with an `AgentPart`: conversation, prompt, plan, usage page | The mark change 374 uses |
| Which conversation is current | The one the focused view shows (`follow_agent_focus`) | With several open, the one looked at is meant |
| A plan or the usage page above the prompt | Stays; only the focus moves to the prompt. Without the prompt in the window, the conversation is shown with it | One reads the plan while writing about it. `go_to_agent` alone would put the conversation in its place |
| No conversation open, as on the usage page alone | Both keys open the first | As from an empty document |
| Selected lines in a conversation or plan | Ignored, nothing is added | They are no lines of a file |
| Message for other texts without a file | Unchanged | It is right there |
| Dependencies | None | |
| Version | Next patch, untagged | A fix |

## Files created / modified

- `crates/glyph-editor/src/agent/files.rs` (`add_shown_file`).
- `crates/glyph-editor/src/agent/views.rs`: going to the prompt and
  keeping what is above it.
- `crates/glyph-editor/src/agent.rs`: the `doc` of the two commands, if
  the wording needs it.
- `crates/glyph-editor/tests/agents/files.rs`.
- `docs/keymap.md`, `docs/architecture/agents.md`, `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The fix

1. Failing tests for both keys from each of the four views.
2. `add_shown_file` asks first whether the focused document is the
   agent's, then goes to the prompt or opens a new conversation. The case
   of the empty document stays as it is.

## Phase B — Docs and version

`keymap.md` and `agents.md` say what the keys do from the agent's views;
changelog, version, roadmap row, status.

## Tests

- After a sent prompt, `space i i` from the conversation and, in normal
  mode, from the prompt: the prompt has the focus, in insert mode, with the
  text typed there kept; no message, no request, no file added.
- `space i I` from the same places asks for a new conversation; with one
  that has no prompt yet it goes to that one.
- From a plan and from the usage page above the prompt: `space i i` moves
  the focus and the page stays; `space i I` opens a new conversation.
- From a conversation shown without its prompt, `space i i` brings it.
- With two conversations open, `space i i` stays with the focused one.
- The usage page without a conversation: both keys open the first.
- `text_without_a_file_is_refused` and
  `from_an_empty_document_adding_opens_the_conversation` stay unchanged.
- `docker compose run --rm dev cargo nextest run -p glyph-editor`, then
  `make lint`. The full check is left to `CI`.
- By hand in the window, with the real `claude`: run a turn, then both keys.

## Definition of done

- Neither key shows the message about saving from a view of the agent.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- The unfinished work of change 378 is in the same working tree, in the
  `glyph` crate. Builds and `make lint` include it, so a failure there is
  not this change's; the two are committed apart.
- Where a conversation has no room for its prompt, `space i i` must leave
  the layout as it is, as `go_to_agent` does today.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waiting for approval.

| Deferred | Why | Where |
|---|---|---|
| The message of `space i t` in a conversation | Not in the report | A follow-up change, on request |
