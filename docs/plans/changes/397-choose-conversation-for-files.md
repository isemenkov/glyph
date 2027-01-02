# Change 397 Implementation Plan — Choose the conversation files are added to

With several conversations with Claude open, `space i i` adds the file to the
one looked at or written to last, which the user may not have in mind. Ask
which one instead. With one conversation nothing changes.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[files for the agent](../../architecture/agents.md#files-for-the-agent),
[several conversations](../../architecture/agents.md#several-conversations)
and changes [353](353-files-for-the-agent.md),
[355](355-several-conversations.md).

## Scope recap

`space i i` in `net.rs` with lines 1-2 selected and three conversations open:

```text
┌ Add net.rs:1-2 to the conversation ──────────────────────┐
│ >                                                        │
│ ▸ ready          "Fix the retry count"       work   2m   │
│   runs cargo     "Rename the parser"         work   9m   │
│   waits for you  "Why is the build slow"     home   1h   │
└──────────────────────────────────────────────────────────┘
```

- **When it asks**: two or more conversations can take the files, and the
  focused view shows none of them.
- **When it does not**: none open starts one, one open gets the files, both
  as now. From a conversation or its prompt (`A-i` in a picker opened there)
  the files go to that one. `@` in a prompt adds to that prompt.
- **Which ways**: `agent_add` (`space i i`), `A-i` in the pickers of files,
  tabs, project search and Git status, `i` in the explorer.
- **The rows**: the current conversation first and selected, so `ret` does
  what the key did until now; then those used last. State, first prompt,
  account (with several) and age, as in `agent_list`. Typing filters by the
  first prompt.
- **Which count**: open conversations, those waiting for the user included.
  Not those shown only at lines (`agent_talk`), nor those that cannot be
  resumed, which take no prompt.
- **`ret`** adds the files and makes the conversation the current one. The
  view stays at the file, the message names the conversation as now.
- **`esc`** adds nothing and says `nothing was added`.
- **Selected lines** are those at the key press, whatever changes meanwhile.

Out of scope: `agent_new_with`, `A-I`, `I` (always a new conversation);
`space i i` in an empty document without a file, which adds nothing and goes
to the current conversation; earlier, closed conversations; where comments
are sent (`agent_send`).

## Sources of truth

- `glyph-editor`: `agent/files.rs` (`add_files`, `look_at_added`, `said`),
  `agent/list.rs` (`agent_items`, `refresh_agent_list`, `take_up`),
  `agent/talk.rs` (`is_aside`), `agent/account.rs` (a list that holds files
  back until it is answered), `pickers.rs` (`accept_for_agent`,
  `take_picker`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | |
| `A-i` and the explorer's `i` | Ask too; the maintainer left it to the best option | The same guess is made there. One rule for all keys that add |
| Focus in a conversation | No question | The target is in view |
| Kind of list | A picker kind of its own, `AgentTarget` | `agent_list` goes to a conversation and has earlier ones; a flag on it would mix two meanings of `ret` |
| First row | The current conversation | `space i i ret` is today's behaviour, and the next file mostly goes where the last one went |
| The chosen one becomes current | Yes | Commands go to the one written to last; adding to it is that. It is then first in the list the next time |
| One left while the list is open | The list stays | A choice must not happen by itself |
| Chosen one closed meanwhile | Its row goes; if `ret` is faster, nothing is added and the message says it is closed | The files must not land in another |
| `esc` | Forgets the files | As in the question about a file |
| Resuming the picker | Not resumable, as `@` and accounts | It belongs to files that are gone |
| Dependencies | None | |
| Version bump | Next minor, untagged, **Breaking:** | Default behaviour of existing keys changes |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/files.rs` | Who can take the files, holding them back per picker, adding on the choice, forgetting on `esc` |
| `crates/glyph-editor/src/agent/list.rs` | Row of an open conversation shared by both lists; the new list kept up to date |
| `crates/glyph-editor/src/agent.rs` | The files held back in `Agents` |
| `crates/glyph-editor/src/picker/{mod,action,rank}.rs`, `pickers.rs` | The kind `AgentTarget`: title, action `add`, ranking at once, accepting, closing, not resumable |
| `crates/glyph-editor/tests/agents/files.rs`, `tests/keymap.rs`, `crates/glyph-ui/tests/agent.rs` with a snapshot | Tests |
| `docs/architecture/{agents,code-map}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — The list

The picker kind, its rows and title, kept up to date while open.

## Phase B — Adding through it

`add_files` asks when it has to; `ret`, `esc`, a conversation that closes.

## Phase C — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- None, one and two conversations: new one, no list, list.
- `ret` at once adds to the current one; another row adds there and not to the
  current one, which that row then is; the focus stays at the file.
- `esc` adds nothing, and the next `agent_add` starts clean.
- One conversation beside one at lines, or beside one that cannot be resumed:
  no list.
- From a prompt, and by `@`: no list.
- `A-i` with marked rows and the explorer's `i`: list, then all files added.
- Selected lines, the text changed while the list is open: the old lines.
- The question about an unsaved file, or one that may hold secrets, comes
  after the choice and is for the chosen one.
- A conversation closes, or its state changes, while the list is open.
- Lists open in two windows keep their own files.
- `agent_new_with` never asks.
- Snapshot of the list, wide and narrow.
- Tests of `glyph-editor` and `glyph-ui`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- With several conversations open no key adds a file to one the user neither
  chose nor has in view.
- With one open, nothing differs from before.
- `CHANGELOG.md` entry (**Changed**, **Breaking:**); `Cargo.toml` at the next
  minor, untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Files wait as `For::Opening` for a new conversation. Those held back by the
  list must not be picked up by one that opens meanwhile, so they stay out of
  `Agents::adding` until the choice.
- `may_ask_about_file` wants no picker open: the list has to be closed before
  the files are looked at.
- Changes 395 and 396 touch `agent.rs` and the picker kinds too. Whichever
  lands later is adapted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waits for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| Asking where `agent_send` sends comments | Not asked for; comments have a list of their own | A change of its own |
