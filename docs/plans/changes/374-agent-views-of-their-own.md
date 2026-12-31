# Change 374 Implementation Plan — Files stay out of the agent's views

A file opened while the keys are in the prompt to Claude replaces the
prompt. It should open in a view for files; the agent's views are not for
anything else. And from the start dashboard there is no visible way to a
conversation with Claude: give it one.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#in-the-editor),
[editing-model.md](../../architecture/editing-model.md#tabs) (tabs, splits,
jumps, [dashboard](../../architecture/editing-model.md#dashboard)) and
changes [349](349-agent-conversation.md), [372](372-agents-core.md).

## What is known

Read in the code, not yet reproduced by a test; Phase A begins with the
failing tests.

- **Files.** `Editor::show` (`editor/spots.rs`) puts any document in the
  focused view, whatever that view shows. Pickers, `:open`, the explorer,
  tabs, jumps, reviews and the git log all end there. With the focus in the
  prompt, five rows high, the file takes the prompt's place, and the mode
  stays insert.
- **Closing a file** shows the most recently shown other tab in its view
  (`close_buffer_of`). That can be the conversation, then shown twice.
- **Dashboard.** Its menu has no row for the agent. `space i n`
  (`agent_new`) passes through it to the keymap, and by the code the
  conversation opens and the dashboard closes. `space i i` (`agent_add`)
  only says `this is no file, save it to a file first`, since an empty
  scratch is under the dashboard.
- **The maintainer's `keymap.toml`** binds `space i i` to `exp_agents_new`,
  a name that change 372 removed. The binding is ignored with a warning, so
  the key now runs `agent_add`: the likely cause of the report.

## Scope recap

- Documents that are not the agent's never replace a conversation, its
  prompt, a plan or the usage page. They open in another view.
- Going to the tab of a conversation goes to where it is shown, instead of
  showing it a second time in the view of a file.
- A row `a` on the dashboard starts a conversation with Claude.
- `space i i` and `space i I` with nothing to add open the conversation.

Out of scope: where a new conversation opens (in the focused view, prompt
below it, as today), keeping conversations in the session, views reserved
for other documents such as the git log, old `exp_agents_…` names as
aliases.

## Sources of truth

- `Editor::show`, `show_at`, `open_file`, `go_to_spot`, `close_buffer_of`,
  `show_agent`; `Layout::split_before`, `move_to_edge`.
- `Document::agent` (`AgentPart`), which marks the agent's documents.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Core, no experiment | A fix of a core feature |
| Which views are the agent's | Those showing a document with an `AgentPart`: conversation, prompt, plan, usage page | One mark, already there |
| Where a file opens from there | In the view of this window used last that is not the agent's | It is where files were read before |
| Without such a view | In a new one left of the conversation and its prompt, over their whole height; the conversation stays in sight | The file gets room, the agent can be followed beside it. **Alternative**: the file takes the whole place of both, and its tab brings them back |
| No room for a new one | The file takes the conversation's place and the prompt's view closes; the agent goes on, its tab brings both back | The file still opens, and never in the prompt |
| A split asked for (`C-s`, `C-v` in a picker) | Splits off the view for files; without one the new view beside the agent is the split | Half a prompt is no place for a file |
| When the view is chosen | When the file has been read, not when it is asked for | A file that cannot be opened changes no layout |
| Mode | Normal after leaving the prompt this way | Else keys meant for the prompt are typed into the file |
| Jumps (`C-o`, `C-i`) out of an agent's view | Follow the same rule | They would replace the prompt too |
| Tab of a conversation: click, `g n` / `g p`, buffer picker | Goes to its view when this window shows it; else shows it with its prompt, as the list does | Otherwise it takes the file's view and is there twice |
| Closing a file | Its view shows the last other file. When only the agent's documents are left and the window shows them, the view closes | No conversation in two views |
| Dashboard row | `a`, `Ask Claude`, after `Command palette`, with the keys of `agent_new`; left out over ssh | The menu shows what can be done, and agents do not run over ssh |
| `space i i`, `space i I` on an empty document without a file, and so on the dashboard | Open the conversation: `i` the current one or the first, `I` a new one | Nothing to add, but what is wanted is plain. A text without a file still says to save it |
| Old names in `keymap.toml` | Stay ignored with a warning | Experiments make no promise. The maintainer's file is changed on request, outside this change |
| Dependencies | None | |
| Version | Next patch, untagged | Fixes and a row that is new |

## Files created / modified

- `crates/glyph-editor/src/agent/views.rs` (new): which views are the
  agent's, the view for a file, going to a conversation's tab.
- `crates/glyph-editor/src/editor/spots.rs` (`show`, `show_at`,
  `show_document`, `go_to_spot`), `editor/documents.rs` (`open_file`,
  `open_path`, `restore`, `close_buffer_of`), `editor/views.rs`
  (`step_tab`), `pickers.rs` (`open_spot`), `mouse.rs` (`click_tab`),
  `agent.rs`, `agent/files.rs`, `dashboard.rs`.
- `crates/glyph-editor/tests/agents/views.rs` (new), `tests/agents.rs`,
  `tests/dashboard.rs`; `crates/glyph-ui/tests/snapshots/scene__dashboard_*`.
- `docs/keymap.md`, `docs/architecture/agents.md`, `editing-model.md`
  (tabs, dashboard), `code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Files open outside the agent's views

Failing tests first. Then one function that moves the focus to the view
for a file, called where a document that is not the agent's is about to
be shown.

## Phase B — Tabs and closing

## Phase C — Dashboard row, `space i i` without a file

If the test of `space i n` on the dashboard fails, contrary to what the
code says, its cause is fixed here.

## Tests

- From the prompt, the conversation, a plan and the usage page: a file
  opens in the view for files; both views of the agent keep their documents
  and the text typed. By `:open`, picker, explorer, tab, `C-o`, review.
- A file already open and one read from disk go to the same view.
- Without such a view a new one is left of both; without room the
  conversation's place is taken and its tab brings both back.
- From insert mode in the prompt the file is in normal mode.
- A file that cannot be read leaves layout and focus alone.
- A split from the prompt splits the view for files.
- Preview from the Problems panel leaves the focus in the panel.
- The tab of a conversation in view focuses it; one not in view comes with
  its prompt.
- Closing the last file beside a conversation closes its view; with another
  file open that one shows.
- Dashboard: `a`, a click on it, `space i n` and `space i i` open the
  conversation and close the dashboard, in a trusted folder and in one that
  is not; no row over ssh.
- `space i i` on a text without a file still says to save it.
- By hand in the window, with the real `claude`: open files from the prompt
  and start from the dashboard.
- `docker compose run --rm dev cargo nextest run -p glyph-editor -p
  glyph-ui -p glyph`, then `make lint`. The full check is left to `CI`.

## Definition of done

- No way of opening a file replaces a view of the agent, but for the one
  case without room, which keeps the prompt free of it.
- A conversation can be started from the dashboard by a row it shows.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; docs,
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- `Editor::focus` takes the focus from a panel; the move must not when a
  panel shows a preview.
- A waiting jump (`PendingJump`) names the view it was asked from; it must
  land in the view the file gets.
- Showing changes (`show_changes_at`, `changes_shown`) is tied to the
  focused view after opening.
- [373](373-rendered-markdown.md) touches views of conversations too;
  whichever lands second adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| A tab of a conversation in no view is shown as the list does, keys in the prompt | So for a click and the buffer picker; `g n` / `g p` and jumps go to the conversation, in normal mode | In the prompt the next `g n` would be typed as text |
| Tabs of a conversation | Also of a plan and the usage page: where they are shown, else in the conversation's place | They would take the view for files as well |
| Closing the last file, conversation in no view | It comes with its prompt | A conversation alone cannot be answered |
| Snapshots of the dashboard only | Two of `glyph-ui/tests/agent.rs` too, and `tests/hit.rs` | Their files now open beside the conversation; the dashboard has a row more |
| `git/status.rs`, `session.rs` not named | Changed | The check for room before a diff beside, and a jump landing in a restored file, assumed the focused view |

## Status

Done as 0.13.130 (untagged). The narrow tests and `make lint` pass; the full
check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| Trying it in the window with the real `claude`: files from the prompt, start from the dashboard | Needs the maintainer's session | By hand, by the maintainer |
