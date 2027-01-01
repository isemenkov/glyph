# Change 376 Implementation Plan — See what each call did

A conversation with Claude in Glyph says less than Claude Code's own
terminal: a row names the purpose of a command, and what it ran, printed and
changed stays behind `ret` or is not known at all. Show the changes to files,
the command and the end of its output under the row, unasked.

Roadmap row: [change requests](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md#rows-of-calls) (rows of calls, the
format, reading) and changes [348](348-agent-messages.md),
[355](355-several-conversations.md),
[364](364-see-what-the-agent-does.md), [373](373-rendered-markdown.md).

## What is known

Checked with Claude Code 2.1.358.

| What the terminal shows | In the messages | Glyph today |
|---|---|---|
| Command, its timeout | The call's arguments | After `ret` |
| Output of a command | The result, once it ended | After `ret`; the last 10 lines when it failed |
| Diff of `Edit`, with line numbers | `tool_use_result.structuredPatch` (recorded: `edit-whole.out.jsonl`) | Old and new text after `ret`, no line numbers |
| Diff of `Write` over a file | The same field; empty for a new file (`plan-auto.out.jsonl`) | Only the new text, after `ret` |
| Diff of the files a command changed | `tool_use_result.bashEditDiff`, only when asked for | Neither asked for nor read |

- **Asking for it**: with `CLAUDE_CODE_BASH_EDIT_DIFF=1` in its environment
  `claude -p` sent the diff of a `sed -i`; the same run without the variable
  did not. The variable is not documented.
- **Its shape**: `files` (`filePath`, `hunks` as in `structuredPatch`,
  `created`, `deleted`), `moreFiles` (a count), `changedFiles`,
  `createdFiles`, `deletedFiles`, `screened`, `unavailable`.
- **When lines may be drawn**: texts in the program say that a host draws
  them only where `screened` is false and `tool_result_meta` has neither
  `rewritten_by_plugin` nor `screened_by_plugin`, else only file names.
- **A failed command** has its diff in another field of the message. Its name
  is not known yet; Phase A records it.
- **Sizes** in the 1711 such diffs kept on the maintainer's machine for this
  project: at most 5 files with hunks, the others counted in `moreFiles`; 49
  lines at the median, 1283 at most. So a limit is needed.
- **Kept conversations** hold the same results, under `toolUseResult`.

## Scope recap

```text
- Rename the field · done 0:02 · 2 files +3 -2
    $ sed -i 's/head/first/' src/view.rs src/rows.rs
    src/view.rs +2 -1
      555    let shown = !held.text.is_empty();
      556 -  let head = start + held.chars.start;
      556 +  let first = start + held.chars.start;
      557 +  debug_assert!(first <= end);
    src/rows.rs +1 -1
      40 -  head,
      40 +  first,
- Run the tests · done 0:31
    $ cargo nextest run -p glyph-core
    … 212 lines before …
    Summary [30.1s] 214 tests run: 214 passed
- read `src/lib.rs` · done
```

(Added and removed lines in the theme's colors for them.)

In scope:

- **Changes to files** by `Edit`, `Write` and commands: files, counts, lines
  with their numbers, in color.
- **The command** as it ran, and the end of its output.
- **`ret`** shows all of it, as today, now with the diffs; `ret` again goes
  back to the short form.
- **Conversations taken up again** show the same.

Out of scope: output while a command runs (the messages have none), the
thinking (its text is empty in every recording), which mode allowed a call,
syntax colors inside diffs, going from a line of a diff to the file, a
setting for the limits, the boxes of talks at the lines, the review of
changes (`agent_review`).

## Sources of truth

- Recordings in `crates/glyph-agent/tests/fixtures/` and those Phase A adds.
- `glyph-agent`: `incoming.rs` (`results`, `User`), `event.rs`
  (`ToolResult`), `history.rs`; `glyph`: `agent/task.rs` (`spawn`).
- `glyph-editor`: `agent/progress.rs` (`Call::row`, `details`, `weight`,
  `make_room`), `agent/conversation.rs` (`given`, `change`, `output`,
  `tail`, `plain`, `Transcript`), `agent/list.rs` (rows taken up again).
- `glyph-ui`: `theme.rs` (`DiffMark`), `pane.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core, shown by default, as the maintainer agreed | It completes what a core feature shows |
| Where diffs come from | What Claude Code reports with each result | It knows which call changed what. Comparing Glyph's own snapshots around each call costs a snapshot per call, and mixes in the user's edits and other agents' |
| Asking for a command's diff | `CLAUDE_CODE_BASH_EDIT_DIFF=1` for the agent's process, unless the environment already sets the variable. Not for the process only asked about usage | The one way found. A user who set it to off keeps that |
| It is not documented | A diff that is missing, `unavailable` or of another shape gives a row without one, and the result is still read. `agents.md` names the variable among what a release may change | An update may take the diff away, never the conversation |
| Lines not to be drawn (`screened`, or a mark of a plugin in `tool_result_meta`; also when `screened` is missing) | Only names of files | Follows what Claude Code asks of a host. Such lines may hold what was meant to stay hidden |
| Glyph's own event | `ToolResult` gets `changes: Option<Changes>`: files with path, kind (changed, created, deleted), hunks with line numbers, whether lines may be shown; and the count of files left out | `event.rs` names nothing after Claude's words |
| In the row | ` · +3 -2`, with `2 files` before it when there are several. With files left out only their number: `7 files` | The size of a change at a glance. A sum over part of the files would be wrong |
| Lines of diffs shown unasked | 24 for each call over all its files, then `… 39 more lines, ret shows all`; files without room as names with counts, at most 5, then `… 3 more files` | About half of the diffs kept here are longer. The conversation stays readable beside them |
| Command shown unasked | Its first 3 lines after `$`, each cut to 400 chars, then `… 9 more lines` | The purpose is written by the agent; what ran is the fact |
| Output shown unasked | The last 5 lines after success, 10 after failure as today, each cut to 400 chars; nothing for an empty one | Results stand at the end. The terminal shows the first lines, which for builds and tests say least |
| New file by `Write` | Its first 10 lines, all counted as added | The start says what it is |
| `Read`, searches, web, other tools | One row, as today | What the agent looked at is not a result |
| Calls of helper agents | One row with its counts; `ret` shows the rest | There can be hundreds |
| Form of a line | Line number right-aligned (the new one, the old for a removed line), sign, text; `⋯` between hunks | As in the terminal. The number names the place in the file |
| Drawing | Plain text of the document, as the details are; backgrounds of `diff-added` and `diff-deleted` over whole lines, from marks the transcript keeps for its calls | It can be searched, copied and commented on. Reading the signs back out of the text would color outputs that only look like a diff |
| Text of a diff and a command | Through `plain`, never rendered as Markdown | As every other text of a call: control characters are named, and a file's text can write nothing into the conversation |
| Limits | Diffs count into the 16 MiB of a conversation. What the short form shows is always kept, as the command is; a diff given up says `changes no longer kept` after `ret` | Giving up must not change rows above the reader |
| Edits and `Write` after `ret` | The diff in place of old and new text once there is one | The same said twice otherwise |
| Following | A row that grows keeps a view at the end at the end, and holds what a view scrolled up shows | As today for a failed command |
| Order | After [373](373-rendered-markdown.md), whose code is unfinished in the working tree. Independent of 374; with [375](375-agent-page-as-one.md) whichever lands second adapts | Both 373 and this change how lines of a conversation are drawn |
| Dependencies | None | |
| Version | Next patch, untagged | New and backwards compatible before 1.0: no key, command or setting changes |

## Files created / modified

| File | Change |
|---|---|
| `crates/glyph-agent/src/changes.rs` (new), `event.rs`, `incoming.rs`, `history.rs`, `lib.rs` | `Changes`, read from both kinds of result, live and kept |
| `crates/glyph-agent/tests/fixtures/shell-changes.{in,out}.jsonl`, `shell-changes-failed.{in,out}.jsonl` (new) | Recordings |
| `crates/glyph/src/agent/task.rs`, `agent/tests.rs` | The variable |
| `crates/glyph-editor/src/agent/changes.rs` (new) | Counts and lines of a diff, short and whole |
| `crates/glyph-editor/src/agent/{progress,conversation,list}.rs`, `agent.rs` | The short form, limits, marks of lines, rows taken up again |
| `crates/glyph-ui/src/pane.rs` | Backgrounds of marked lines in a conversation |
| `crates/glyph-editor/tests/agents/changes.rs` (new), `tests/agents.rs`, `tests/agents/progress.rs`, `crates/glyph-ui/tests/agent.rs` with snapshots | Tests |
| `docs/architecture/{agents,code-map}.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan | Docs, version, status |

## Phase A — Messages

Record two sessions in a throwaway repository: commands that change, create
and delete files, and one that fails after changing a file. They use the
maintainer's plan, so they are asked for first. Then `Changes`, its reading,
the variable. Nothing to be seen yet.

## Phase B — Changes under the rows

Counts in the row, the short diff, the whole one after `ret`, limits, colors.

## Phase C — Commands and outputs

The first lines of the command, the last of the output.

## Phase D — Conversations taken up again

The same rows from kept files, `ret` included, under the same limits.

## Phase E — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- **Reading**: the recordings give the expected events; `Edit`, `Write` over
  a file and to a new one; several files, created and deleted ones,
  `moreFiles`, `unavailable`; `screened` true or missing and each mark of a
  plugin give names only; a field missing or of another type gives the
  result without changes; the failed command.
- **Reading** (proptest): any JSON in place of `tool_use_result` still gives
  the result's text.
- **Variable**: the script in place of `claude` sees it set; a value the
  environment has stays; the process asked about usage has none.
- **Lines**: numbers over several hunks, five-digit numbers, a file without
  a last line break, CRLF, tabs, an empty hunk list; exactly at each limit,
  one over it, and one line longer than the limit of chars.
- **Safety**: a diff, command and output holding ` ``` `, `**`, escape codes
  and a text that looks like a row are drawn char by char; an output that
  looks like a diff has no colors.
- **Rows**: each kind of call, helper agents, refused, stopped, failed and
  in the background; `ret` twice gives the short form back; a comment on a
  line of a diff stays and blocks `ret`, as today.
- **Limits**: past 16 MiB the oldest whole diffs go, their short form and
  the rows around them do not change.
- **Views**: one at the end follows, one scrolled up holds still when a row
  above and one below it grows.
- **Taken up again**: a kept conversation shows the rows it had when live,
  but for times.
- **UI**: snapshots with colors, wrapped lines and a narrow view.
- By hand in the window with the real `claude`: an edit, a script that
  changes several files, a long test run. Asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui -p glyph`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- Without a key one sees which files a call changed, how, what ran and how
  its output ended; `ret` shows all that is kept.
- With a Claude Code that sends no diffs, conversations work and rows are
  without them.
- No lines are shown that Claude Code marks as not to be drawn.
- `CHANGELOG.md` entry (**Added** changes under rows, **Changed** the look of
  commands); `Cargo.toml` at the next patch, untagged; docs, roadmap row and
  status filled; `CI` green.

## Open risks to watch during implementation

- Claude Code takes snapshots of the repository to make a command's diff.
  What that costs in a large one is not measured; if commands get noticeably
  slower, stop and ask whether it stays on by default.
- A command's diff may hold what the user or another agent changed at the
  same time. Then the row must not claim more than "changed while it ran";
  Phase A tries it.
- Commands in the background end after their result; whether a diff ever
  comes for them is not known. Without one the row has none.
- Long conversations get several times longer. Watch the time of a frame
  and of taking up a large one again.
- The marks of lines must move with the text when rows above change, and go
  when a call is taken back.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| The diff of a failed command read from a field Phase A finds | None is read; its row has no changes | Claude Code 2.1.358 sent none in two runs, one with three commands. Its texts describe such a field for hosts that ask for it at the start, but neither the variable nor guessed options of `initialize` brought it. `shell-changes-failed` records it |
| Two recordings | Also three runs without fixtures | They tried what others change meanwhile (it is in the diff), a command in the background (no diff) and the failed one again |
| ` · +3 -2` in every row | `Edit` and `Write` have the reported counts in place of those in their label | The label had them already |
| Names of files over every diff | Not for `Edit` and `Write` | Their row names the file |
| The command under every row | Not when the row shows all of it, and not before it runs or when it was refused | The same said twice, or something that did not run |
| The last lines of every output | Not for a command in the background | Its text only says that it goes on |
| `tool_result_meta` read for the marks of a plugin | Their names are looked for in the whole message | Where a kept file has them is not known; inside a text their quotes are escaped |
| | Words of Claude Code for a command without output are read as an empty text | They would be shown as output |

## Status

Done, untagged. The checks by hand in the window, the cost of Claude Code's
comparison in a large repository and the time of a frame in a long
conversation are still to do.

| Deferred | Why | Where it would go |
|---|---|---|
| Syntax colors inside diffs | Needs a parse of each piece in its own language | A follow-up change |
| Going from a line of a diff to the file | Needs the views for files of [374](374-agent-views-of-their-own.md) | A follow-up change after 374 |
| Changes of a failed command | Claude Code does not send them in a way that is known | A follow-up change once it does |
| A setting for the limits | Fixed ones are to be tried first | A follow-up change if they do not fit |
