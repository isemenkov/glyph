# Change 398 Implementation Plan — Hide the tasks box with the agent status

`space t s` hides the box with the status of Claude, but the box with the
tasks in the background stays and moves up into its place. Hide both with that
key, and bring both back with it.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[the status box](../../architecture/agents.md#the-status-box),
[the box with the tasks](../../architecture/agents.md#the-box-with-the-tasks)
and changes [386](386-agent-status-box.md), [393](393-agent-tasks-box.md).

## What is known

- The two switches know nothing of each other: `Editor::agent_status_on` and
  `Editor::agent_tasks_box_on` each read their own toggle, else their own
  setting.
- Change 393 decided so on purpose ("one may want only one of them"). This
  change replaces that decision.
- `tasks_box_in`, `has_tasks_boxes` and the clock all ask
  `agent_tasks_box_on`, so drawing, redrawing and waking up follow that one
  answer.

## Scope recap

| Before | Key | After |
|---|---|---|
| Both shown | `space t s` | Both hidden |
| Both hidden | `space t s` | Both shown |
| Both shown | `space t t` | Status alone |
| Status alone | `space t s`, twice | Hidden, then status alone again |
| Both hidden | `space t t` | Tasks alone |
| Tasks alone | `space t t` | Both hidden |
| Tasks alone | `space t s` | Both shown |

- **Settings** follow the same rule: with `agent-status = false` no tasks box
  is shown at the start, whatever `agent-tasks-box` says. `space t t` shows it.
- **Only the switch counts.** When the status box is missing for want of room
  or because of a question, the tasks box decides for itself, as now.
- **The status bar** at the prompt still says `2 in background` while the
  boxes are hidden, as it says the limits then.

Out of scope: the rows of tasks in the conversation, the `agent_tasks` list,
the page of all conversations, the look and room of both boxes.

## Sources of truth

- `glyph-editor`: `agent/status_box.rs` (`Boxes`, `toggle`,
  `agent_status_on`), `agent/tasks_box.rs` (`toggle`, `agent_tasks_box_on`).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, decided by the maintainer | |
| `space t t` while the status is hidden | Shows the tasks alone; the maintainer left it to the best option | A key that does nothing visible looks broken, and tasks alone stay possible for who asks for them |
| What `space t s` brings back | The tasks box as it was before | Who turned it off with `space t t` does not want it back |
| Tasks alone, then `space t s` | Both shown, also if the tasks box was off before | A box in view does not vanish when another is shown |
| How it is kept | A flag `tasks_alone` in `Boxes`, used only while the status is hidden and cleared by `space t s`; `tasks_on` is used only while it is shown | The wish for the tasks box is not overwritten by hiding both |
| Commands, keys, config keys | Names unchanged; docs of both commands and settings say the rule | Nothing to migrate |
| Dependencies | None | |
| Version bump | Next minor, untagged, **Breaking:** | `space t s` and `agent-status = false` do more than before |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-editor/src/agent/status_box.rs` | `tasks_alone` in `Boxes`; `toggle` clears it and keeps a box that was alone |
| `crates/glyph-editor/src/agent/tasks_box.rs` | `agent_tasks_box_on` follows the status; `toggle` by whether the status is shown |
| `crates/glyph-editor/src/agent.rs` | Docs of the two commands |
| `crates/glyph-config/src/{config,settings}.rs` | Docs of the two settings |
| `crates/glyph-editor/tests/agents/{status_box,tasks_box}.rs`, `crates/glyph/src/app/tests.rs` | Tests |
| `crates/glyph-ui/tests/common/mod.rs`, palette snapshots if a command's doc shows in them | The tasks alone by the command, not by the setting |
| `docs/architecture/{agents,config}.md`, `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — One switch for both

The flag, both toggles, `agent_tasks_box_on`, tests.

## Phase B — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- Each row of the table in the scope recap, with a task running.
- Tasks box off, tasks shown alone, then `space t s`: both shown.
- `agent-status = false` with `agent-tasks-box = true`: no box; a reload that
  sets it to `true` shows both.
- `agent-tasks-box = false`: `space t s` twice does not show the tasks.
- Status box missing for want of room, its switch on: the tasks box as now.
- Both hidden with a running task: Glyph does not wake each second, and the
  status bar at the prompt says the count.
- The tests that had the tasks box without the status by its setting get it by
  the command; what they check stays the same.
- Tests of `glyph-editor`, `glyph-config`, `glyph-ui` and `glyph`, then `make
  lint`. The full check is left to `CI`.

## Definition of done

- After `space t s` hides the status, no box is left over a conversation.
- The same key brings back what was shown before.
- `CHANGELOG.md` entry (**Changed**, **Breaking:**); `Cargo.toml` at the next
  minor, untagged; docs, roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Who has `agent-status = false` and wants the tasks box has to press `space t
  t` in each run. The changelog entry says so.
- Changes 395 to 397 touch `agent.rs` too. Whichever lands later is adapted.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waits for approval.

| Deferred | Why | Where it would go |
|---|---|---|
| A setting for the tasks box alone from the start | Not asked for | A change of its own, if someone misses it |
