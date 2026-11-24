# Change 192 Implementation Plan — Loader for background work

Glyph does its slow work on workers and mostly shows nothing while it
runs. On an ssh host that is worst: the window opens on the dashboard,
which covers the status bar, the only place that says `connecting to
<host>…`; a file read, a save or a listing on a slow or dead connection
then shows nothing until it ends. This change shows a loader at the
right end of the minibuffer while work the user waits for runs, says so
in the views that stay empty meanwhile, and goes through every other
background job to decide whether it gets one.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [concurrency.md](../../architecture/concurrency.md),
[remote.md](../../architecture/remote.md),
[ui.md](../../architecture/ui.md#components),
[git.md](../../architecture/git.md#push-pull-and-fetch) and
[lsp.md](../../architecture/lsp.md#servers-in-the-binary). Change
[193](193-lsp-progress.md) adds language servers' own progress to it.

## What shows nothing today

| Where | Today | Why |
|---|---|---|
| ssh connect, no file named | The dashboard, nothing else | `DashboardBox` is `Over::Panes` and covers the status lines; `StatusBar::remote` is the only sign |
| ssh connect failed, then any key | The dashboard, nothing else | The reason is a message, cleared by the next key; `<host> disconnected` is under the dashboard |
| ssh asks for a password while a picker or the explorer is open | The connect hangs | `open_question` waits for them to close and says nothing |
| Explorer opened while connecting | Empty for good | `route_remote` drops `ListDir` and nothing asks again; the file picker stops with an error instead of waiting |
| Between connected and the project entered | Nothing | `Backend::place` and the socket claim run silently |
| Session restored over ssh | Empty panes named `[scratch]` | `Waiting` views have no document until the read ends |
| Connection dead, ssh not noticing yet | Nothing for up to 45 s | `ServerAliveInterval` 15 × 3; every request waits |
| `:open`, hex, save | Nothing until the result | Plain blocking jobs |
| Quit or project switch waiting for a save | Glyph looks hung | `quit_step` answers `Wait` silently |
| Push, pull, fetch, commit, branch switch | A message that the next key clears | `window.message = None` on every key |
| Continue, abort, stage, git log load, refs | Nothing until the result | As above |
| Copy, move, trash of many files | Nothing until the final message | Deferred by 074 |
| Go to, references, hover, rename, code actions, format | Nothing until the answer | In a Vue 3 project of 3353 files the first go to is answered after 22 s, 50 s with a cold disk cache (measured 2026-11-24) |
| Language server starting | Nothing | `State::Running { ready: None }` is not shown |
| Language server ready but still loading the project | Nothing | Its `$/progress` is not asked for: [193](193-lsp-progress.md) |
| Picker preview, explorer, streamed pickers | Blank, at most a `…` after the count | `PreviewBody::Loading` draws nothing |

## Scope recap

In scope:

- **Loader** at the right end of the minibuffer, left of the linked
  windows' indicator: a spinner, the label of the oldest running
  activity, its seconds from 3 s on, `+N` for the others:
  `◌ opening main.rs  4s  +1`. Shown after an activity runs 300 ms and
  then for at least 500 ms. Over the dashboard, pickers and splits; not
  cleared by keys; in every window.
- **Activities**, one table over every `Request` (below).
- **Progress**: push, pull and fetch show theirs in the loader
  (`git pull: receiving objects 45%`), a file operation batch `copying
  3/12`, a restored session `opening 3/12 files`.
- **ssh**:
  - `connecting to <host>`, then `opening <path> on <host>` until the
    project is entered.
  - A question that cannot open: `<host> asks a question, close this
    to answer`, with no delay and before every other label.
  - Requests out and no packet for 5 s: `<host> is not answering  12s`
    in the warning color, also as the status bar's host segment; gone
    with the next packet.
  - The dashboard's project line shows the connection until a project
    is there: `connecting to <host>…`, or the failure and
    `:exp_ssh_reconnect`, kept until connected.
  - Explorer and file picker opened before the place is known wait and
    list once it is; a failed connect ends both with its reason.
- **Empty views**: a pane waiting for a restored file shows `opening
  <name>…` dimmed and its status line the file's name; a picker or
  explorer with no rows yet shows `loading…`; a preview shows
  `loading…`; each after 300 ms. The `…` after a picker's count becomes
  the spinner.
- **Waits**: `quitting once <name> is saved`, `switching once <name>
  is saved`.
- Docs, changelog, version.

Out of scope: `$/progress` of language servers (193); their errors
([194](194-lsp-messages.md)); cancelling work
from the loader; a list of running work; percentages for file reads and
saves; changing timeouts, retries or keep-alives of ssh; jobs nobody
waits for (below).

## Activities

| Request or job | Label | Notes |
|---|---|---|
| `Open`, `Reread` | `opening <name>`, restored ones together `opening n/m files` | `on <host>` added in a remote Glyph |
| `Save` | `saving <name>` | One per running save |
| Focus check | `checking open files` | The delay hides it locally; over ssh it is the first request after an idle time |
| `Recover` (restore) | `restoring documents` | The start-up scan has none |
| `Format`, formatter or server | `formatting <name>` | Also while a save waits for it |
| `ResolveFileOps`, `WillRenameFiles`, `FileOp` | `copying` / `moving` / `trashing n/m` | One activity per batch |
| `Paste` | `pasting` | Input waits for it |
| `OpenProject` claim, `SshConnect`, window token | `switching to <label>`, `starting Glyph on <target>` | |
| `GitSync` | `git push` / `pull` / `fetch` with progress | The start and progress messages go; the outcome message stays |
| `GitCommitMessage`, `GitCommit` | `opening the commit message`, `committing` | Replaces the message `committing…` |
| `GitSwitchRefs`, `GitSwitch`, `GitBranchCreate` | `reading branches`, `switching to <name>`, `creating <name>` | Replaces `switching to <name>…` |
| `GitOperation` | `continuing the rebase`, `aborting the merge`, … | |
| `GitStageFiles`, `GitWriteIndex` | `staging`, `unstaging` | |
| `GitLogLoad` first batch, `GitLogMore` under a jump, `GitLogRefs`, `GitLogShow` | `loading the log`, `loading history`, `reading refs`, `reading the commit` | Replaces `loading history…`. A load held by backpressure is not an activity |
| `Hover`, `Goto`, `PrepareRename`, `Rename`, `CodeActions`, `ChooseAction` | `<server>: hover`, `definition`, `references`, `rename`, `code actions`, … | The first server in priority order still out gives the name. Ends with the last server's answer, a newer ask, a cancel or the server's end; moving the cursor does not end it ([194](194-lsp-messages.md) says what comes then) |
| Server starting | `starting <server>`; several at once for one document share the entry, `starting <server>, <server>` | Until ready, crashed or stopped |
| `ListFiles`, `Grep`, `GitStatus`, `Symbols`, `WorkspaceSymbols`, `ListDir`, `Preview*` | In the picker or explorer, not in the minibuffer | Shown where the rows will be |
| `Connecting`, `place`, claim | As under ssh | |
| None: `Parse`, `ParseHead`, `IndexWords`, `FindAll` (its `…` stays), `RankPicker`, `PreviewColors`, `GitRepo`, `GitDiff`, `ProjectHead`, `ExplorerGitStatus`, `Completion`, `Resolve`, `SignatureHelp`, `DocumentColors`, breadcrumb symbols, `ListPathDir`, `ScanRecovery`, `SshHosts`, recovery and session writes, config and theme reads, `CopyLocation`, `OpenUrl`, document sync | — | Nobody waits for them, they start by themselves while typing, or they end at once |

## Sources of truth

- `crates/glyph/src/workers.rs`: `Workers`, `Spawner`, the outbox;
  `crates/glyph/src/app.rs`: `requests`, `job`, `about_to_wait`,
  `redraw`; `crates/glyph/src/app/ssh.rs`: `route_remote`,
  `remote_state`, `enter_remote`.
- `crates/glyph/src/remote/client.rs`: `Pending`, `start_reader`.
- `crates/glyph-ui/src/minibuffer.rs` (`indicator`, `text_area`),
  `dashboard.rs`, `picker.rs`, `status_bar.rs`.
- `crates/glyph/src/blink.rs`: a deadline-driven animation that leaves
  Glyph idle when it is over.
- `crates/glyph/src/lsp.rs`: `Asked`, `Waiting`, `apply`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer, 2026-11-24) | Missing feedback; `ssh` itself stays an experiment |
| Place | Right end of the minibuffer (maintainer, 2026-11-24) | The only row nothing covers; messages and status lines are wiped or hidden |
| How an activity ends | A guard moved into the job (or into `Waiting` in a server's task); its `Drop` sends the end through the `Spawner` | Covers return, panic, a thread that does not start, a cancelled request and a dead server with one rule. Pairing a start with an outcome would leave a loader forever on every dropped or stale answer |
| Several servers asked | The guard in an `Arc`, ended by the last | One question, one loader |
| State | `glyph-editor::activity::Activities`, pure, `Instant`s given in; changed only on the UI thread | Messages only, as [concurrency.md](../../architecture/concurrency.md) asks; tests need no window |
| Label table | One function over `Request` with no wildcard arm, as `route` | A new request needs a decision, the ones of 180–191 included |
| Delay and hold | 300 ms, 500 ms | Local work stays quiet as today; nothing flashes |
| Which label | A waiting question, a host not answering, then the oldest activity | The oldest is the one being wondered about; the first two block the rest |
| Spinner | A ring of 8 dots drawn as quads, the head bright and a fading tail | The bundled fonts have no Braille (checked: U+280B missing) and one static `cod-loading`; quads shape no text and need no text fallback with `icons = false` |
| Animation | A frame every 100 ms in the focused window only, others on a new second; a deadline in `about_to_wait`, none without a shown activity | Idle Glyph keeps zero wakeups; a minute-long wait costs 10 frames per second with one changed layer |
| Row full | The loader takes at most half the row, its label cut with `…`; with a prompt open it is the spinner and the seconds only | What is typed comes first |
| Not answering | `Session` keeps when a packet last came and since when requests are out (atomics); read on the loader's tick | No timer thread and no probe packet; ssh's own keep-alive still decides about the loss |
| Explorer and picker before the place | Kept waiting and asked again with the real directories | Replaying the request would list the empty root; ending it forces the user to reopen |
| Colors | `status-foreground`, dimmed `status-inactive-foreground` for the rest, `warning` | No new theme key |
| Version | Next patch, untagged | New feature, backwards compatible; no key, command or config changes |

## Files created / modified

Created: `crates/glyph-editor/src/activity.rs`,
`crates/glyph-editor/tests/activity.rs`,
`crates/glyph/src/activity.rs` (guard, label table),
`crates/glyph-ui/src/spinner.rs`.

Modified:

- `crates/glyph-editor/src/`: `lib.rs`, `editor.rs`, `remote.rs`
  (error kept), `git_sync.rs`, `git_commit.rs`, `git_branch.rs`,
  `git_log.rs`, `explorer.rs`, `pickers.rs`, `session.rs`
  (the waiting file of a view).
- `crates/glyph/src/`: `app.rs`, `app/ssh.rs`, `remote/client.rs`,
  `workers.rs` (only if the guard needs it), `git*.rs`, `lsp.rs`,
  `format.rs`, `file_op.rs`.
- `crates/glyph-ui/src/`: `lib.rs`, `component.rs` (spinner phase in
  `Frame`), `compositor.rs` (`FrameInput`), `minibuffer.rs`,
  `dashboard.rs`, `picker.rs`, `pane.rs`, `panes.rs`, `status_bar.rs`,
  and `tests/scene.rs`.
- `docs/architecture/`: `concurrency.md`, `ui.md`, `remote.md`,
  `git.md`, `lsp.md`, `files.md`, `editing-model.md`;
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Activities and the loader

1. `Activities`: start, progress, end, delay, hold, order, `+N`,
   seconds, deadline.
2. The guard and its outcome; the label table.
3. `Spinner`; the minibuffer's loader and its room rules; frames from
   `about_to_wait`.
4. First users: `Open`, `Reread`, `Save`, focus check, paste.

## Phase B — ssh

1. Connect, place and claim activities; the dashboard's line and the
   kept error; the question label.
2. Not answering: the session's times, label, status segment.
3. Explorer and file picker waiting for the place.

## Phase C — Views that stay empty

1. Restored panes, picker and explorer `loading…`, preview, spinner in
   the count.

## Phase D — The other jobs

1. Git: sync with progress, commit, branches, operation, staging, log.
2. File operations, format, quit and switch waits, project starts.
3. Language servers: starting, asked requests.

## Phase E — Docs and check

1. Architecture files, changelog, version, roadmap row.
2. `make ci`, incremental cache cleared.

## Tests

- `Activities` (pure): nothing before 300 ms; held 500 ms; oldest
  first; question and not answering first; `+N`; seconds from 3 s;
  progress; an end for an unknown id ignored; no deadline when empty;
  a project switch does not lose running ones.
- Guard: ends on return, on a panic, when the thread cannot start, with
  the last of two clones; order against the job's own outcome.
- Label table: each row above; background requests give none.
- Minibuffer scenes: loader with a message, with a prompt, a secret
  prompt, the windows indicator, a narrow row; `icons` on and off draw
  the same; nothing drawn without an activity.
- Dashboard scenes: connecting, failed, connected; no line locally.
- Remote (over a local `sftp-server`, a fake that stops answering):
  not answering after 5 s and gone with a packet; connect failure keeps
  its reason on the dashboard after a key; explorer and picker opened
  before the place list after it, and end on a failure; a question
  behind a picker shows its label and opens when the picker closes.
- Restored pane: `opening <name>…` until the read, gone on failure.
- Git: the sync's progress in the loader, kept through keys, gone on
  cancel; the outcome message as before.
- LSP: the loader of a go-to ends on the answer, on a newer go-to, on
  the server's crash and on a restart; two servers end it once and
  name the one still out; two servers starting for one document are one
  entry.
- Existing message tests change only where a message moved into the
  loader (named in Deviations).

## Definition of done

- `glyph ssh://host` shows on the dashboard and in the minibuffer that
  it connects, from 300 ms on until the project is entered or the
  reason it failed; checked by hand with a slow host (`tc netem`
  delay), an unreachable one and one stopped in the middle (`kill
  -STOP` of its `sshd` child).
- Every row of *What shows nothing today* shows something.
- No activity is left after its work ended, whatever way it ended.
- Idle with nothing running: no wakeups, as before. With the loader
  shown: frame CPU at 4K within 10 % of a blink frame.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with Added and Fixed entries;
  roadmap row `done`; `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- A guard kept in a structure that outlives the work (`Arc` in a
  gather, a `Latest` slot) would show a loader that never ends; guards
  live in the running job or `Waiting` only, never in queued requests.
- Two jobs of one save (format, then save) must not blink between
  them; the hold covers it.
- The picker's loading state is seen by polling `is_stale`; its 300 ms
  start with the first look that found it, not with every batch.
- A loader frame must not count as input: it must not restart the
  caret blink or the recovery deadline.
- Plan 191 puts an export's progress into the message; it should use
  the loader when it is implemented, recorded there as a deviation.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Every guard in a job or `Waiting` | A paste, a file operation batch and a jump in the git log are held on the UI thread while the editor waits for them (`App::follow`) | Each spans several jobs or none; a guard per job would restart its seconds, and the batches of a jump are each too short to show |
| A question to several servers ends with the last answer | It ends when the answer is decided (the first server with one, or all merged), and at the latest with the last answer | After a jump landed nobody waits for the other servers |
| The session's times are read and written as "packets" | Any bytes received count | A large read packet on a slow link takes longer than 5 s and is not silence |
| `quitting once` / `switching once` | They take the label of the running save | The save is the oldest activity and would hide them behind `+1` |
| `GitOperation` labels name the operation | `continuing` / `aborting` until the job read which one is stopped | The request does not know it |
| Window token | The token of a project start shows; that of a linked window does not | It is waited for 500 ms at most |
| `git_log.rs`'s `Guard` for `GitLogMore` | None; the jump is followed | As the first row |
| Files as listed | Also `glyph-bench` (`loader_4k`), `switch.rs`, `file_ops.rs`, `glyph-remote` as a dev-dependency of `glyph-ui` | The frame criterion of the definition of done; the dashboard tests need a target |
| Existing tests change where a message moved | `git_sync` (`fetch…`, progress), `git_commit` (`committing…`), `git_branch` (`switching to dev…`), `git_log` (`loading history…`); snapshots `file_picker_with_a_query_and_a_long_label` and `grep_rows_mark_the_match_and_the_title_the_options` lose the `…` | As planned |
| Checked with `tc netem` and `kill -STOP` on a real host | A stand-in `ssh` on `PATH` (6 s before the hello, `No route to host`, a server holding its 4th reply 9 s) under a headless compositor; the stopped server is also a test over `sftp-server` with `SIGSTOP` | No second host here |

## Status

Done (0.11.38, untagged). Idle: 0 context switches over 4 s, local and
remote. `loader_4k`: median 241.8 µs without and 241.7 µs with the
loader.

| Deferred | Why | Where it would go |
|---|---|---|
| `$/progress` of language servers | Its own change (maintainer, 2026-11-24) | [193](193-lsp-progress.md) |
| Cancelling a connect, read or listing from the loader | Not asked; needs a stop in every job | A later change |
| A list of everything running | `+N` is enough until it is not | A later change if asked |
| Percentages of remote reads and saves | The seconds and not-answering say whether it moves | A later change if large remote files ask for it |
