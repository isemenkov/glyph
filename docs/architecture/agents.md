# Coding agents (`glyph-agent`)

The messages between Glyph and a coding agent the user has installed.
Claude Code comes first. Since change
[348](../plans/changes/348-agent-messages.md); nothing uses the crate yet.
What it is for: change [339](../plans/changes/339-research-agents.md).

Sans-io: bytes in, events out, and functions that return the bytes to
send. It starts no process and depends on `serde` and `serde_json` only.

## The format

Claude Code is run as `claude -p --input-format stream-json
--output-format stream-json --verbose --permission-prompt-tool stdio`:
one JSON message a line, both ways. `--include-partial-messages` adds
texts in pieces.

The messages on stdin and the questions over stdout are not documented.
They were recorded with **Claude Code 2.1.358** and compared with the
types of `@anthropic-ai/claude-agent-sdk` 0.3.355; any release can change
them. So reading is lenient: only the fields Glyph uses are declared,
others are ignored.

## Reading

`Reader::feed` takes any split of the stream, `Reader::finish` a last line
without a break. `event.rs` names nothing after Claude's words, so that
another agent can give the same events.

- **Text** has a block number. A `Piece` goes after the pieces before it,
  a `Whole` takes the place of them all. Claude Code sends both, and the
  end of a turn repeats the last text, which is left out.
- **`parent`** is the tool call of the helper agent a text, call or result
  comes from.
- **`Plan` and `Choice`** come from the question alone. Their tool call
  gives no `ToolCall`: it can hold an older plan than the one asked about.
  Their `ToolResult` names a call no `ToolCall` came for.
- **A `Question`** about a command carries every argument, those without a
  name of their own in `more`, so that a view can show all that a yes
  allows. Its `reason` may hold control characters.
- **`Started`** comes at the start of every turn, not only of the session.
- **`End`** is `Stopped` after an interrupt, and `Failed` with `Login`,
  `Limit` or `Other`. The kind comes from the error on the message before
  it; only the types show this, no recording does.
- **`Unknown`** keeps the kind and raw text of anything else, `Malformed`
  the raw text of what cannot be read. When the agent waits for an answer,
  both carry the id for `refuse`. Progress notes (`status` without a
  mode, `thinking_tokens`, `task_started`, `task_notification`) and
  thinking give no event.
- **A line over 64 MiB** is skipped with `TooLong`. If it was a question,
  its id is lost with it and the agent keeps waiting.
- **Half a surrogate pair**, left where long output was cut, becomes
  U+FFFD; `serde_json` would refuse the whole message.

## Writing

`prompt`, `allow`, `deny` (the agent reads the message and goes on),
`choose` (the choice's input goes back with the answers, several labels
joined by a comma), `refuse`, `interrupt` (answered by `Answered`, then
the turn ends). Each returns one line with its break.

## Recordings

`crates/glyph-agent/tests/fixtures/<session>.out.jsonl` is what Claude
Code printed, `.in.jsonl` what it was sent: text, an edit with and without
pieces, commands run, refused, failing and interrupted, a plan refused
once, a choice. Content is invented; ids, paths, usage and long lists are
replaced. Recording again uses the maintainer's plan and needs their
approval.
