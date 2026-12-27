# Change 339 Implementation Plan — Research: agents in Glyph

Change request: find out how working with coding agents fits into Glyph
before planning any code. The main feature is commenting on what an
agent made and sending the comments back to it. Files can start a
conversation or be added to one. Claude comes first, OpenAI Codex
second.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[scope.md](../../architecture/scope.md#feature-priorities),
[lsp.md](../../architecture/lsp.md), [git.md](../../architecture/git.md)
and [files.md](../../architecture/files.md#changes-on-disk).

## What is known

From reading on 2026-12-25; nothing was run.

- The Agent Client Protocol (ACP) is JSON-RPC over stdio, one message a
  line. Version 1 is stable, version 2 a preview that is not frozen. It
  sends text, tool calls, diffs and questions as data, so Glyph needs no
  terminal.
- Claude and Codex each have an adapter: `claude-agent-acp` and
  `codex-acp`.
- In the recorded tests of `claude-agent-acp`, an edit asks for
  permission with the old and new text, then the agent writes the file
  itself. A command's output comes as text once the command ended.
- Glyph checks files on disk only when its window gains focus, so an
  agent's edits would not show while the user watches.
- Glyph has parts to build on: generated documents (the git log),
  virtual rows between lines (`BlockSource`), inline and side-by-side
  diffs, and server requests answered later (`workspace/applyEdit`).
- A prompt can carry files in two ways: a link, which every agent must
  accept and reads itself, or the text inside the prompt, which is
  optional for agents and can hold unsaved changes. Claude's adapter
  takes both.
- Pickers and the explorer already mark several rows (`tab` or `space`,
  `A-a` for all), and some of their actions work on every marked row.
- `scope.md` lists embedded AI tools and a review mode with line
  annotations for AI agents under **Not**.
- CM (<https://cm.bobuk.io/>) and AgenticOS (<https://agenticos.co/>),
  known from their public pages only, describe no line comments on a
  diff that go back to the agent. CM reaches Claude and Codex through
  ACP adapters too.
- `~/code/bedrock`, meant for index and cache, holds no code yet.

## Scope recap

Answers to the questions below, with a recommendation for each, and a
proposed list of changes. Ideas come from `agterm`, `ralphex`, `revmux`,
`revdiff`, CM and AgenticOS: what they do, not how.

Out of scope: code in `crates/`, new dependencies, edits to `scope.md`,
the design of Bedrock beyond how an agent reaches it, an embedded
terminal, and CM's wider pipeline (ticket board, merge queue, own
version control, phone client, project memory).

## Sources of truth

- The ACP specification and schema; the source and recorded tests of
  both adapters.
- What the adapters do when run (Phase B). Where it differs from their
  documents, the run wins.
- Glyph's code and `docs/architecture/`.
- The documents of the six tools.
- `docs/research/` on ACP is input only; several of its claims are
  wrong.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Main feature | Comments sent to the agent | The maintainer's choice; Glyph has the diff, the files and the conversation in one window |
| Way to Claude | The installed, unmodified `claude -p` with the user's own login; Glyph offers no login and stores none. Replaces the choice of an API key with the adapter, made earlier the same day | The maintainer's choice of 2026-12-27; terms for a release still to be asked (`Findings`) |
| Order of agents | Claude, then Codex | The maintainer's choice |
| Diff to review, to be tested | Everything since your last review; switch to the last answer or the whole task | Works for both habits: looking after each answer or once at the end |
| Where agents work, to be tested | Your files for one agent; a git worktree of its own offered when a second one is to write | One agent stays simple and visible in open files; two writers would mix their edits |
| Adding files | Two actions on the files marked in a picker or the explorer, or on the current file: start a conversation with them, add them to the current one | The maintainer's request; uses the marks Glyph already has |
| Link or text, to be tested | A link for a saved file; the text for a selection or a file with unsaved changes | A link costs little and the agent reads what it needs; unsaved text is not on disk to be read |
| Order of work | A small run of B1 and B3 first, then Phase A, then the rest of B | Either can stop the project, so they come before the mockups |
| Trying the adapters | Scripts and a small throwaway repository outside this one | No project code is sent and nothing here can be damaged |
| Results | In this plan, under `Findings` | `docs/research/` is frozen; `docs/architecture/` holds what is built |
| Experiment | No: research. The feature itself is proposed as the experiment `agents` | Nothing ships from this change |
| Version bump | None | Docs only |

## Files created / modified

- This plan (`Findings`, status), `docs/roadmap.md`.
- With the recommendation: `docs/architecture/scope.md`, the plans 348
  to 355.

## First check — B1 and B3 in small

Before Phase A, with Claude only: does the adapter work with the
maintainer's login and plan (B1), and can every changed file be found
after one edit by tool and one by shell command (B3). Needs the approval
of Phase B. A stop condition met here goes to the maintainer before any
mockup is drawn; the full B1 and B3 follow in Phase B.

## Phase A — How reviewing should work

The main feature, so it comes before the rest of the research. Done on
paper, with text mockups of each screen for the maintainer to choose
from.

| # | Question | How |
|---|---|---|
| A1 | What can be commented on: a diff line, a removed line, a selection, a file, a plan, the agent's answer | List each with its keys and what the agent receives |
| A2 | How a comment is written and shown | Mockups: rows under the line, a popup, a list of all comments |
| A3 | What happens to a comment when its line moves or goes | Go through edits by the user, by the agent, and by git |
| A4 | Question or order: `??` as in `revdiff`, a key of its own, or both | Compare on ten real comments |
| A5 | What is sent: path, line, quoted text, surrounding lines | Draft the message; tested in B5 |
| A6 | Which diff is shown, and what counts as reviewed | Go through four cases: one answer, five answers, user edits in between, a commit in between |
| A7 | Reviewing a plan: accept, comment, see what changed in the new one; answering its decisions one by one, each with the agent's recommendation, as in CM | Mockups of the whole plan and of single decisions; what the agents send is B4 |
| A8 | From where files are taken: the current file, a selection, open tabs, file picker, explorer, grep, changed files; whole folders too or not | List each place with its marks and free keys; mockup |
| A9 | Which conversation "the current one" is when there are several or none, and whether adding files sends at once or waits for your text | Go through none, one and three conversations, one of them working |
| A10 | How added files are shown before sending, removed again, and named by typing `@` in the prompt | Mockups |
| A11 | What to do with large, binary, ignored and secret files (`.env`), and files outside the project | Decide each: add, ask or refuse |

## Phase B — What the agents really do

Needs approval: it downloads both adapters and spends usage of the
maintainer's Claude account, later of an OpenAI one.

| # | Question | How |
|---|---|---|
| B1 | Does the adapter use the login of the installed Claude Code, and what is it billed as | Start it, ask one short question; read the current billing rules |
| B2 | What comes for text, edits, commands, errors and cancelling | Record every message of a scripted session, versions 1 and 2 |
| B3 | Does an edit always ask first, in each permission mode; what can change files without a diff | Edits by tool and by shell command, compared with `git status` |
| B4 | How a plan arrives, and how a changed one can be asked for | A session in plan mode |
| B5 | Does the agent follow the comments: right line, questions answered without edits | The message of A5 with ten comments, three runs |
| B6 | Resuming a conversation, and one begun in the terminal; what is known after a crash in the middle of an edit or a command | Stop the process, start again, resume; kill it during an edit and during a command, compare what the agent reports with the files. A step without a known end is shown as "may have run" and never repeated by itself |
| B7 | Several conversations: one process or many, memory of each | Two and four at once, measured |
| B8 | Files as links and as text: does the agent read a link by itself, and use the unsaved text rather than the older file on disk | One and five files each way, one of them with unsaved changes; usage compared |
| B9 | Is Codex the same | B2 to B6 and B8 again with `codex-acp`; a list of differences |

## Phase C — How it fits into Glyph

| # | Question | How |
|---|---|---|
| C1 | The conversation view: a generated document, or a component of its own | Check the git log's code against long, growing, folded text with diffs in it |
| C2 | Where the prompt is typed | Compare a small view below, the minibuffer and a panel; mockups |
| C3 | Keeping files in step: reloading after an edit, unsaved buffers, undo | Follow the reload code; list each conflict and its outcome |
| C4 | How to know what an agent changed since a moment, shell commands included | Compare the protocol's diffs, own snapshots and git trees; user edits told apart |
| C5 | Files or worktree: what a worktree lacks (`.env`, build output, containers), a setup command per project, reusing a worktree with its build folder, when it is removed and what happens to unmerged work in it, how work comes back | Try both by hand on Glyph and one Laravel project; measure time and disk space of a new and a reused worktree |
| C6 | Protocol code: own types as for LSP, the official crate, or `kage-client` | Compare dependencies, licenses, rate of change, unknown messages |
| C7 | Version 1, 2 or both | From B2 and the migration guide |
| C8 | Safety: what an agent can reach, what Glyph must show before a yes, and the plain warning before the first run that an agent acts with the user's rights, files and keys | List what permissions do not cover; look at sandboxes; draft the warning so that it claims no protection that is not there |
| C9 | Projects over ssh | Can the agent run on the host, or is it refused at first |
| C10 | Reaching Bedrock | Check that an MCP server given at session start works in both agents |
| C11 | From a line to the conversation turn that wrote it, as `spruce why` in CM: can it be recorded, and does it survive later edits, commits and shell commands | Follow ten lines through edits by the user, the agent and git, on the ways compared in C4; say when the answer must be "unknown" |

## Phase D — Several agents

Short, on paper: status of each conversation, jumping to the one that
waits, a line saying what each is about, desktop notifications, Codex
reviewing Claude's work, findings as a list. For each: needed in the
first version, later, or not.

## Phase E — Recommendation

- An answer with its evidence for every question above.
- What the first version holds and what it leaves out.
- The proposed edit of `scope.md`, for approval.
- The list of changes in order, each small enough for one plan, and what
  decides keeping the experiment.
- Or the advice not to build it, if a stop condition below holds.

## Tests

- Every claim about an adapter in `Findings` names the recorded message
  it rests on and the adapter's version.
- B5 counts as passed when at least nine of ten comments are handled
  right in each run and no question leads to an edit.

## Definition of done

- Every question has an answer, or says why it stays open and what
  would answer it.
- The maintainer has picked the mockups of A2, A7, A8, A10 and C2.
- Recommendation written; status and roadmap row filled.

## Stop conditions

Any one of these means telling the maintainer before going on:

- Claude cannot be used through the adapter with the maintainer's plan,
  or costs extra.
- Changes to files cannot be found reliably (B3 and C4).
- The agents do not follow comments well enough (B5).

## Open risks to watch during implementation

- Both adapters release every few days, so findings age; versions are
  written down.
- Billing of agents outside the terminal was announced to change in
  2026, then paused; it may change again.
- Text mockups do not show how it feels to use. A small prototype may be
  needed after this; it would be its own plan.

## Findings

### B1, terms and billing (2026-12-27, documents and source only)

The adapter was installed outside the repository and its source read:
`claude-agent-acp` 0.120.1 with `claude-agent-sdk` 0.3.355, 394 MB with
dependencies.

- **Billing.** Signed in with a Claude plan, the Agent SDK and
  third-party apps draw from the plan's limits; the change of June 2026
  stays paused. API credits in some plans count only with an API key
  ([Anthropic, 2026-10-30](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan)).
- **Terms.** Without prior approval, third-party developers may not
  offer claude.ai login or rate limits for their products, agents built
  on the SDK included
  ([Agent SDK](https://code.claude.com/docs/en/agent-sdk/overview)), nor
  route requests through Free, Pro, Max or Ultra credentials on behalf
  of their users; they should use API keys. A user may sign in to the
  unmodified Claude Code binary with their own plan
  ([legal page](https://code.claude.com/docs/en/legal-and-compliance)).
- **Unclear.** Neither page names an editor that starts an adapter the
  user installed and signed in to. The billing article counts
  third-party apps among what plans pay for, which points to
  tolerated use but is no permission.
- **The adapter.** It offers a claude.ai login only to clients that say
  they can run a terminal login. `--hide-claude-auth` removes that login
  and refuses turns a Free, Pro, Max or Team plan would pay for; API
  keys and Enterprise plans pass (`dist/auth-methods.js`,
  `dist/hide-claude-auth.js`).

First stop condition: possibly met for plan logins, not for API keys.
The maintainer first chose API keys, then `claude -p` (`Decisions`).

### B1, start without a login (2026-12-27, `claude-agent-acp` 0.120.1)

Started with `--hide-claude-auth`, an empty configuration folder and no
key, outside the repository. No prompt was sent.

- `initialize` answers with protocol version 1 and no login methods. It
  offers text inside a prompt (`embeddedContext`), images, and to list,
  resume, fork and close sessions; its `_meta` names `promptQueueing`
  and `steering`.
- `session/new` is refused with error -32000, `Authentication required:
  Sign in with an API key or a Console account to use this
  integration.` So a missing key shows before any prompt, and Glyph can
  say so plainly.

Started again by the maintainer with a key that the API refused
(`live-1798377761435.jsonl`); nothing ran and no file changed:

- `session/new` succeeds with a wrong key: only a missing one shows
  there. The wrong one shows at the first prompt, as agent text
  `Invalid API key · Fix external API key` and then error -32000
  `Authentication required`. Glyph has to treat that error as a failed
  login, not as an answer.
- The session starts in mode `auto`; `session/set_mode` to `default`
  works. The modes are `default`, `acceptEdits`, `plan`, `auto` and
  `bypassPermissions`.
- Models, effort and mode come as options with names, descriptions and
  prices, so Glyph needs no list of its own.

Not followed further: the maintainer does not want an API key.

### B1 and B3 in small, `claude -p` (2026-12-27, Claude Code 2.1.358)

The maintainer chose the installed `claude` over the adapter with an API
key. One process, three prompts on stdin (`stream-json` both ways,
`--permission-mode manual`, `--permission-prompt-tool stdio`, Haiku 5.5,
no session saved), in a throwaway repository. Recorded in
`cli-1798377896851.jsonl`.

- **Login and billing.** The login of the installed Claude Code (Pro) is
  used; no API key. `rate_limit_event` names the plan's five-hour and
  weekly windows and no extra usage. The first condition is not met for
  the maintainer's own use.
- **Conversation.** All three prompts were answered by one process, in
  1.7 to 3.0 s each.
- **Edit by tool.** Asked first (`can_use_tool` with old and new text);
  its result carries the patch and the file's text before.
- **Shell command.** Asked first, with the command and the path it
  writes to; its result carries only the output, no changed file. `git
  status` showed both changes, so C4 is needed and is enough here.
- **Each question brings suggestions**, such as a rule to allow `echo
  blue *` from now on. Glyph must show the rule's exact text if it offers
  one.

Limits of the route:

- **Undocumented parts.** `--permission-prompt-tool` is documented for
  MCP tools only; the value `stdio` and the shape of the messages on
  stdin come from the source of the Agent SDK. They can change with any
  release. The `init` message lists `capabilities`, meant for checking
  what a version can do. The documented way is an MCP server of Glyph's
  own that answers the questions; it works too (B2).
- **Terms.** A user may sign in to the unmodified Claude Code with their
  own plan
  ([legal page](https://code.claude.com/docs/en/legal-and-compliance)),
  and Glyph would start just that, offering no login. The same page bars
  products from routing requests through plan credentials on behalf of
  users and does not say which of the two an editor is. Open for a
  release: ask Anthropic.
- **Trust.** `-p` runs a project's hooks and MCP servers without the
  trust question
  ([documentation](https://code.claude.com/docs/en/headless)), so the
  question of C8 is needed here too.
- **Codex** speaks another protocol, so it needs its own code or ACP.

What this changes: C6 stays with own types, now of `stream-json`; C7
falls away for Claude; in C8 the mode is set with `--permission-mode
manual`; C10 uses `--mcp-config`, which worked with a small test server. A small layer of Glyph's own
events (text, tool call, change, question, plan, end) keeps the way open
for ACP and Codex.

### Phase A, drafts for the maintainer to choose from (2026-12-27)

From Glyph's code and documents only; nothing here was tried with an
agent. Keys are proposals: `space i` is free as a prefix, `A-i` / `A-I`
in every picker, `i` / `I` in the explorer, `] r` / `[ r` in the text.

#### A1. What can be commented on

| Target | Key | What the agent receives |
|---|---|---|
| Line or selection, changed or not | `space i c` | Path, lines, the text itself |
| Removed line | `space i c` in the base side of `space g D` | Path, the old lines, marked as removed |
| Whole file | `space i C` | Path |
| Plan | `space i c` in the plan | The quoted part of the plan |
| The agent's answer | `space i c` in the conversation | The quoted part of the answer |

The cursor never lands on the old rows of the inline diff, so a removed
line can be reached only in the side-by-side diff, where the base is a
document of its own.

#### A2. Writing and showing a comment

**A2-1, rows under the line.** Comments stay in view while reading.

```text
 41   fn retry(&mut self) {
 42 +     for _ in 0..10 {
    │ 1  change · not sent
    │ Take the count from the config, not a literal.
 43 +         self.connect()?;
```

**A2-2, a sign in the gutter and a popup.** The text keeps its height;
a comment shows only with the cursor on its line.

```text
 41   fn retry(&mut self) {
 42●+     for _ in 0..10 {
 43 +  ┌ comment 1 · change · not sent ───────────────┐
 44    │ Take the count from the config, not a literal.│
       └ ret edit · A-d delete ────────────────────────┘
```

**A2-3, a list of all comments** in the bottom dock, like Problems.

```text
 Comments  3 not sent · 2 sent
 src/net.rs
   42  change    Take the count from the config, not a…
   57  question  Why is the lock held here?
 src/config.rs
  -12  change    Keep this check.            (removed line)
```

Recommended: A2-1 and A2-3 together, written in a small box at the line:

```text
 42 +     for _ in 0..10 {
    ┌ comment · change ──────────────────────────────┐
    │ Take the count from the config, not a literal.█│
    └ ret keep · A-ret new line · tab question · esc ┘
```

A2-1 fits what exists: virtual rows take one more source. The box is
new work, since virtual rows are read-only and the prompts have one
line. `] r` / `[ r` go to the next and previous comment.

#### A3. A comment whose line moves or goes

A comment keeps its line, the quoted text and the version it was
written on.

| What happens | Outcome |
|---|---|
| Lines added or removed elsewhere, by anyone | It moves with its line |
| You edit its line | It stays; the message quotes the text it was written on and the text now |
| The agent changes its line after it was sent | It stays, marked `changed since` |
| Its line is deleted | It moves to the file, marked `line is gone`, quote kept |
| The file is renamed | It follows when Glyph did the rename or git reports it; else as deleted |
| The file is deleted, or another branch is checked out | Kept in the list only, with its quote |
| Commit, stage, stash of other files | Nothing changes |

After a reload the line is looked for by its text near the old place.
More than one equal match, or none, means `line is gone`: a comment is
never put on a guess. A comment not sent survives a restart.

#### A4. Question or order

Ten comments, written for this comparison in the maintainer's place:

| # | Comment | Meant as | `??` at the end | Own kind |
|---|---|---|---|---|
| 1 | Take the count from the config. | change | right | right |
| 2 | Why is the lock held here? | question | wrong with one `?` | right |
| 3 | Can you rename this to `attempts`? | change | right | right |
| 4 | Is this reached when the list is empty?? | question | right | right |
| 5 | Remove this, it is unused. | change | right | right |
| 6 | Doesn't this break on Windows? | question | wrong with one `?` | right |
| 7 | Same mistake as in `net.rs`. | change | right | right |
| 8 | What happens on a timeout? If nothing, add one. | change | right | right |
| 9 | Not sure about this name. | question | wrong, no `?` | right |
| 10 | Add a test for the empty case. | change | right | right |

Recommended: a kind of its own, shown in the box and switched there
with `tab`; `space i q` starts as a question. The kind is visible before
sending, while a forgotten `?` silently turns a question into an edit.
"Right" for the own kind assumes that the user looks at it.

#### A5. The message

```text
I reviewed your changes. Handle every numbered comment.
- change: edit the files as asked.
- question: answer it and do not edit any file for it.
Line numbers are those of the files as they are now. Where a number and
the quoted text disagree, trust the text. Answer by number.

1. change, src/net.rs line 42
   > for _ in 0..10 {
   Take the count from the config, not a literal.

2. question, src/net.rs lines 57-58
   > let guard = self.state.lock();
   > self.connect()?;
   Why is the lock held here?

3. change, src/config.rs, removed line, was line 12
   > if port == 0 { return Err(Error::Port); }
   Keep this check.
```

Surrounding lines are left out: the agent can read the file. They are
added, three on each side, when the quoted text is found more than once
in the file. Quotes over 20 lines keep the first and last five. If any
comment is a change the agent may edit, so "no edit for a question" is
only a request in a mixed message; B5 has to show if it is followed.

#### A6. Which diff, and what counts as reviewed

Reviewed is a snapshot of the files as you were shown them. Sending
comments takes it, and so does `space i v` (nothing to say). A file you
did not open in the review stays unreviewed.

| Case | Since your last review | Last answer | Whole task |
|---|---|---|---|
| One answer | Its changes | The same | The same |
| Five answers, none reviewed | All five together | Only the fifth | All five |
| You edited in between | The agent's and yours, yours marked as such where known | The agent's | Both |
| A commit in between | Unchanged: the snapshot is no commit | Unchanged | Unchanged |

Recommended as proposed: since your last review. The inline diff knows
two bases today, `HEAD` and the index; this needs a third. Telling your
edits from the agent's is C4.

#### A7. Reviewing a plan

**A7-1, the whole plan** as a read-only document, commented on like a
file.

```text
 Plan · version 2 · 1 comment                    Claude · waits
 1. Read the retry count from the config.
 2. Add a wait between attempts.
    │ 1  change · Double it each time, at most 30 s.
 3. Test both.
 a accept · s send comments · d changes since version 1
```

**A7-2, one decision at a time**, with the agent's recommendation.

```text
 Decision 2 of 3                                 Claude · waits
 How long to wait between attempts?
 > 1  Doubling, at most 30 s     recommended
   2  Always 1 s
   3  Something else…
 ret choose · c comment · ] next · [ previous
```

Recommended: A7-1 for every plan. A7-2 only when the agent sends its
choices as data, which B4 has to show; reading choices out of plain text
would guess.

#### A8. From where files are taken

| Place | Marks | Add to the current one | Start one |
|---|---|---|---|
| Current file, or the selection | no | `space i a` | `space i n` |
| File picker, project search, Git status | yes | `A-i` | `A-I` |
| Open tabs | yes | `A-i` | `A-I` |
| Explorer | yes | `i` | `I` |

```text
 Files  net                                          3 marked
 ● src/net.rs
 ● src/net/retry.rs
 ● tests/net.rs
   src/netmask.rs
 ret open · A-i add to "retry count" · A-I new conversation
```

Search adds the files of the marked matches, not the lines. In Git
status a folder row takes its files, as staging does. A folder in the
explorer is added as one link to the folder, not as its files, if B8
shows that the agent handles that; else it is refused with a message.

#### A9. Which conversation is the current one

The one you last looked at or wrote to; its name is in the hint of the
picker and in the message after adding.

| Conversations | Add | Start |
|---|---|---|
| None | Starts one | Starts one |
| One | Goes to it | Starts a second |
| Three, one working | Goes to the current one, working or not | Starts a fourth |

Adding never sends: the files wait at the prompt for your text. Sending
while the agent works queues the message and shows it as queued.

#### A10. Added files before sending

**A10-1, a line above the prompt.**

```text
 ┌ retry count · Claude · ready ──────────────────────────────┐
 │ net.rs · retry.rs:10-24 · config.rs (unsaved text)         │
 │ > Use the count from @config.rs█                           │
 └ ret send · A-ret new line · A-d remove a file ─────────────┘
```

**A10-2, one row per file**, with what is sent and its size.

```text
 │ src/net.rs            link                                 │
 │ src/net/retry.rs      lines 10-24, text          0.6 KB    │
 │ src/config.rs         unsaved, whole text        3.1 KB    │
 │ > █                                                        │
```

Recommended: A10-1, opening into A10-2 with `up` from the first line of
the prompt, where `A-d` removes the row. `@` opens the file picker; the
chosen file becomes a name in the text and joins the list. Deleting the
name leaves the file in the list.

#### A11. Files that need care

| File | Outcome |
|---|---|
| Saved, any size | Link: the size costs nothing until the agent reads it |
| Unsaved, up to 256 KB | Text |
| Unsaved, larger | Refused: save it first, or add a selection |
| Image | Link; sending it as an image is for later |
| Other binary | Link, marked `binary` |
| Ignored by git | Added, marked `ignored` |
| Likely secret (`.env*`, `*.pem`, `*.key`, `id_*`, `credentials*`) | Asks each time, `no` preselected |
| Outside the project | Asks, showing the full path |

256 KB is a first guess for B8 to correct. Asking about secrets guards
against adding one by mistake; it is no protection, because the agent
may read the same file by itself (C8), and Glyph must not claim more.

#### To choose

| Mockup | Recommended |
|---|---|
| A2 | A2-1 with A2-3 |
| A7 | A7-1; A7-2 only with choices sent as data |
| A8 | `A-i` / `A-I`, `i` / `I`, `space i a` / `space i n` |
| A10 | A10-1 opening into A10-2 |

C2, the place of the prompt, comes with Phase C.

### Choices of the maintainer (2026-12-27)

A2, A7, A8 and A10 as recommended: comments under their line with a list
in the bottom dock; the whole plan commented on like a file, single
decisions only when sent as data; `A-i` / `A-I`, `i` / `I`, `space i a` /
`space i n` for adding files; one line above the prompt that opens into
rows with sizes.

### Phase C, the parts that need no agent (2026-12-27)

#### C1. The conversation view

A generated document fits: motions, search, selections, copying and
splits work in it as in the git log, and comments on an answer (A1) come
for free. Three gaps against the log:

- The log replaces its text by batches and resets its history; a
  conversation needs text appended and its last part replaced while it
  streams, without moving a reader who scrolled up.
- Diffs inside it: a row with path and counts that opens the file's
  review, rather than a diff copied into the text.
- It is not written to sessions. Reopening it asks the agent for the
  conversation again (`loadSession` is offered; B6 has to show it).

A component of its own would have to build all of the first list again.

#### C2. Where the prompt is typed

**C2-1, a small view below the conversation**, an ordinary scratch
document with every editing key.

```text
┌ retry count · Claude · ready ────────────────┐
│ I moved the count to the config.             │
│ src/net.rs +4 -2 · src/config.rs +3          │
├ net.rs · config.rs (unsaved text) ───────────┤
│ Also cover the empty case in @tests/net.rs   │
│ and keep the old name.█                      │
└──────────────────────────────────────────────┘
```

**C2-2, the `:` line.** Quick, but it has one line.

```text
│ I moved the count to the config.             │
├──────────────────────────────────────────────┤
│ to agent: Also cover the empty case in @te█  │
```

**C2-3, a panel in the right dock** with conversation and prompt.
The code stays beside it, but panels show rows, not editable text.

```text
│ fn retry(&mut self) {      │ retry count     │
│     for _ in 0..self.n {   │ I moved the …   │
│                            │ > Also cover█   │
```

Recommended: C2-1. Prompts run over several lines, and it is the only
one where Glyph's own editing works. The commit message is typed in a
document already. Placed in a split, it gives what C2-3 offers.

#### C3. Keeping files in step

Reading a changed file again exists (`Editor::reload`: one undo step,
cursors kept) but runs only when the window gains focus. Work tree files
are not watched.

| Case | Outcome |
|---|---|
| Agent changed a file open without unsaved text | Reload at once, undoable |
| Agent changed a file with unsaved text | Not reloaded; a message, and the next save refuses, as today |
| Agent deleted an open file | As today: kept as modified, a save creates it |
| Undo after a reload | Brings the old text back unsaved; the agent is told with the next prompt |
| Several changes in one reload | One replaced span: cursors and comments between them move. Needs a line diff instead (`diff::lines`) |

Proposed trigger: run the existing disk check after each finished tool
call and at the end of an answer. Watching the directories of open files
with the existing watcher would add shell commands still running.
Unsaved text in a file an agent is about to edit is shown before the
prompt is sent.

#### C4. What changed since a moment

Tried in throwaway repositories with changes made by shell, no agent:
the index copied, `git add -A` and `git write-tree` on the copy, two such
trees compared with `git diff-tree -r -M`.

| Way | Finds | Misses |
|---|---|---|
| Diffs of the protocol | What the edit tool reports | Everything done by a command |
| Own copies of open files | Those files | All others |
| Git trees | Edits, new, deleted, moved, untracked and mode changes; still right after a commit and a switch of branch; a change with equal size and time was found in the one try made | Ignored files (`.env`), empty folders, projects without git |

- Repository, index and `git status` are as before when the new objects
  go to a folder of Glyph's own (`GIT_OBJECT_DIRECTORY` with the
  repository's as alternate): every file in `.git` was unchanged.
- Time, all in memory, so a disk is slower: 1326 files (Glyph) 10 to
  19 ms, 20 000 files 46 to 74 ms.
- Not tried: submodules, files with filters such as LFS, very large
  untracked files, a first snapshot from a cold disk.
- Whose edit it was: Glyph knows its own saves. A change by neither a
  save nor a reported edit is "agent or another program" and shown so.

Recommended: a tree before each prompt and at the end of each answer;
the protocol's diffs only to name the tool call behind a change. Ignored
files are named as a limit in the review. The second half of the stop
condition (B3) stays open until an agent ran.

#### C5. Worktrees, measured in part

`git worktree add` in memory: Glyph 0.1 s and 21 MB, 20 000 files 0.9 s
and 79 MB. Build folders, `.env`, a Laravel project and a reused
worktree are still to try.

#### C6. Protocol code

| | Own types | Official crate 5.10.0 | `kage-client` 0.7.0 |
|---|---|---|---|
| License | none | Apache-2.0 | MIT |
| Needs | `serde`, `serde_json`, here already | 9 direct crates and a derive, without the optional ones | 2 crates of its own, `log`, `serde` |
| Change | ours | 5.0.0 on 2026-11-02, ten more releases by 2026-12-22 | six releases, the last on 2026-11-24 |
| Runtime | none | `futures`; `tokio` only in its tests | none |
| Unknown messages | ours to keep, as for LSP | not checked | not checked |

Recommended: own types. `glyph-lsp` already has the JSON-RPC message
with its payload left undecoded, ids and answers; only the framing
differs, one message a line. The official schema crate (1.26.1) can
serve to check our types in tests.

C2 chosen by the maintainer on 2026-12-27: C2-1, the small view below
the conversation.

#### C7. Version 1, 2 or both

Version 1 first. Version 2 is in preview and not frozen
([overview](https://agentclientprotocol.com/protocol/v2/overview)), and
its changes reach every part a client has: the answer to a prompt no
longer means the end of the turn, tool calls and messages are created by
updates, diffs become a list of changes with a patch, permission
requests get a title and subject
([migration](https://agentclientprotocol.com/protocol/v2/migration), in
part read as a summary). An agent of version 2 only refuses version 1
with an error, which Glyph shows plainly. This adapter serves both.

To keep the step small, the types of the protocol stay in one module and
the editor sees Glyph's own events: text, tool call, change, question,
plan, end of turn. B2 decides whether something needed exists only in 2.

#### C8. Safety

From the source of `claude-agent-acp` 0.120.1:

- It starts Claude Code without the question whether the folder is
  trusted, and applies the folder's `.claude/settings.json`: hooks named
  there run. Its README leaves the question to the client. **Glyph must
  ask before the first session in a folder**, and has no such step today.
- Without a mode set, a session starts in `auto` where the model offers
  it, else in `default`. **Glyph must set `default` itself** and show the
  mode at the prompt. `bypassPermissions` is offered too; Glyph should
  leave it out.
- Rules of the user or the folder that allow a tool answer in Glyph's
  place, so fewer questions than expected may come.

A yes to a command covers all the command does: other files, network,
keys in the environment. Glyph's file checks (A11) do not limit it. No
sandbox is started by Glyph; what Claude Code's own one covers was not
looked at. The adapter should get the environment of the user's shell,
as language servers do, since tools need it; its keys are then readable
by the agent.

Draft of the text before the first session in a folder:

```text
 Start Claude in ~/code/net?
 It runs as you: it can read your files, use the network and the keys in
 your environment. Commands it runs can do all of this. Settings in this
 folder can run commands at the start, without asking.
 Glyph does not limit any of it.
 > no
   yes, trust this folder
```

#### C9. Projects over ssh

Refused at first: `agents are not available over ssh`. Glyph reaches a
host over SFTP only, without running commands there; git and language
servers are missing for the same reason. An agent on this machine would
work on the wrong files.

#### C10. Reaching Bedrock

The adapter passes MCP servers given at `session/new` to Claude Code:
stdio, http, sse and one kind served over the connection itself. So
Bedrock needs to be an MCP server and nothing more. A managed setting of
an organization can keep such servers out. From source only; whether a
tool call arrives, and Codex, stay open.

#### C11. From a line to its turn

Tried by shell: each snapshot of C4 stored as a commit outside any
branch, its author naming the turn or the user, then `git blame -w -M`
over that chain.

| Line | Answer |
|---|---|
| Written by a turn, lines added above it later | The turn |
| Written by a command | The turn |
| Changed by the user afterwards | The user |
| Reindented by a formatter, file renamed | The turn (without `-w`: the formatter) |
| Moved within the file by the user | The user: `-M` ignores a line that short |
| Older than the first snapshot | Unknown; `git blame` of the repository can go on from there |

The same mechanism as C4, so it costs little once that exists. Not tried:
rebases, long chains. Not for the first version.

### Phase D, several agents (2026-12-27)

| Part | First version | Why |
|---|---|---|
| Status of a conversation: ready, working, waits for you, failed | Yes | Without it a waiting question is missed |
| List of conversations, jump to the one that waits | Yes, as a picker | A picker is there; two conversations are normal soon |
| A line on what each is about | Yes, its first prompt | The adapter offers titles; used when they come |
| Desktop notification when one waits or ends | Later | Glyph sends none today; the status line comes first |
| Two agents writing, a worktree for the second | Later | C5 is open; until then a second writer in the same files gets a warning |
| Codex | Later, as its own change | B9 is open |
| Codex reviewing Claude's work, findings as a list | Later | Needs both; findings can use the comment list of A2-3 |

### Phase B with `claude -p` (2026-12-27, Claude Code 2.1.358)

About twenty short sessions in throwaway repositories, the comment test
on Sonnet, the rest on Haiku. The five-hour window went from 58 % to
61 %, the weekly one stayed at 66 %. Recordings are named after the test
(`b5-1`, `mode-auto`, `plan`, …) and lie outside this repository.

#### B2. Messages

- Text comes whole or, with `--include-partial-messages`, in pieces; tool
  calls as `tool_use`, their results as `tool_result` with `is_error` and
  the exit code in the text; each turn ends with one `result`.
- **Cancelling** (`cancel`): an `interrupt` request ended a running
  command within 0.1 s, the `result` says `error_during_execution`, the
  command wrote nothing afterwards, and the conversation went on.
- **Permission questions through an MCP server** (`mcp`), the documented
  way, work as well: tool, input and call id arrive, the answer is
  followed. Shown over stdin only: suggested rules and the blocked path.

#### B3. Who asks first

| Mode | Edit by tool | `echo blue >> b.txt` |
|---|---|---|
| `manual` | Asks | Asks |
| `acceptEdits` | Does it | **Does it**, unasked |
| `auto` | Does it | Does it, unasked |
| `plan` | Not done, offers a plan | Not done |
| `dontAsk` | Refused | Refused |

So `acceptEdits` covers more than edits, and Glyph must say so where it
is chosen.

#### B4. Plans

The plan arrives as a question for the tool `ExitPlanMode` with the plan
as Markdown. Refusing it with comments as the message gave a second plan
with both comments followed. A choice arrives as `AskUserQuestion` with
question, options and a description of each, so A7-2 is possible. No
option was marked as recommended. Claude Code also keeps the plan as a
file in the user's Claude folder. Not tried: accepting a plan, and the
mode after it.

#### B5. Following comments

Passed: ten of ten in each of three runs, no question led to an edit.
Changes were checked by script, answers read. Among the ten: a line
number that was wrong on purpose (found by its text), a line that exists
twice (the right one changed), a removed line put back, a change worded
as a question, and a question without a question mark. Limits: two small
files, one model, comments written for the test and not the
maintainer's.

#### B6. Resuming and crashes

The process was killed with `SIGKILL`, then resumed by id. The
conversation was remembered each time.

| Killed | Files | What the agent said, tools forbidden |
|---|---|---|
| While its question waited | Unchanged | Not done |
| Right after a yes to an edit | Unchanged | Does not know |
| During a command | **The command ran on and wrote its line** | Does not know |

Nothing was repeated by itself. "May have run" is right, and a snapshot
after resuming shows what did happen. Glyph must also stop running
commands when it ends an agent: killing its process group was not enough.
Not tried: a conversation begun in the interactive terminal.

#### B7. Several conversations

One process each. Memory after one short answer, shared parts split:
80 MB for one, 128 MB for two, 215 MB for four. Long conversations will
need more; not measured.

#### B8. Files as links and as text

| Way | Read by itself | Tokens written, read from cache |
|---|---|---|
| One file as path | Yes, one more step | 8790, 30136 |
| One file as `@path` | Already in the prompt | 8676, 11052 |
| One file as text | Already in the prompt | 8456, 11052 |
| Five files as paths | Yes, all five | 11402, 30166 |
| Five files as text | Already in the prompt | 10238, 11052 |
| A folder as path | Yes, both files in it | not compared |

Correct every time. For files this small (1.4 KB) text costs less than a
path; a path pays off when the agent does not need the whole file.
Unsaved text was used instead of the older file. **But an edit then
changed the file on disk**, not the unsaved text, and the agent warned
that one of the two would be lost. So when a file with unsaved text is
attached, Glyph offers to save it first; sent unsaved, it is for
questions, and the message says so.

#### B9. Codex

Open: it needs the maintainer's OpenAI account and an approval of its
own.

#### Stop conditions

| Condition | State |
|---|---|
| Claude not usable with the maintainer's plan, or at extra cost | Not met. For other users Anthropic's terms are open |
| Changes cannot be found reliably | Not met, but for ignored files and projects without git |
| Comments not followed well enough | Not met |

### Phase E, recommendation (2026-12-27)

Build it, as the experiment `agents`, for Claude through the installed
`claude`.

**The first version holds** one or more conversations as documents with
a prompt view below; permission questions in mode `manual`; the trust
question per folder; changes found by snapshots and shown since the last
review; comments under their line with a list, sent as in A5; adding
files; reviewing a plan; resuming.

**It leaves out** Codex, worktrees, notifications, ssh, Bedrock, the turn
behind a line, single decisions of a plan, and modes that act unasked.

**Changes, in order**, each with a plan of its own:

1. A pure crate for the messages: one message a line, own types, unknown
   ones kept, turned into Glyph's own events; tested on recordings.
2. The process, the experiment switch, the trust question, one
   conversation with its prompt view, permission questions, cancelling.
3. Reloading after each step of the agent, by line diff, unsaved text
   left alone.
4. Snapshots and the third base: changes since the last review.
5. Comments: writing, rows, list, moving with their lines, sending.
6. Adding files from the text, pickers and explorer.
7. Plans: showing, commenting, accepting.
8. Several conversations, their states, jumping, resuming.

After step 5 the main feature can be used, so that is the first point to
judge it. As an experiment its commands are `exp_agents_…` without
default keys; the keys chosen in Phase A come with promotion, and the
picker keys work only while it is on.

**Keep it if**, after four weeks of the maintainer's use from step 5 on,
most agent work of those weeks was reviewed in Glyph, no change of an
agent was missed in a review, and no update of Claude Code broke it for
longer than a day.

**Proposed edit of `scope.md`**, for approval: under **Not**, "embedded
AI tools, review mode with line annotations for AI agents" becomes "AI
completion and chat of Glyph's own"; and a new line: "**Experiment:**
working with coding agents the user has installed (`agents`): reviewing
what they changed and sending comments back."

**Before a release with it**: ask Anthropic whether an editor may start
the user's own signed-in Claude Code.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| First check through the adapter | Through `claude -p` with the maintainer's login, after a try with a refused API key | The maintainer's choice |
| B1 and B3 in small before Phase A | Phase A drafted while B3 waits for an API key | The drafts cost nothing and do not depend on the login; a stop in B3 would waste only them |
| Rest of B before C and D | C and D answered first, as far as no agent is needed | They need no agent; C4 is half of a stop condition |
| Both protocol versions, both adapters in B | `claude -p` only | The route chosen; Codex needs its own approval |
| `scope.md` out of scope | Edited | Approved with the recommendation |
| A4 on ten real comments | Ten comments written for the comparison | No real ones at hand; B5 should use the maintainer's |

## Status

Done. The maintainer took the recommendation on 2026-12-27 and asked for
the plans only: changes 348 to 355, one per step. `scope.md` edited with
it. No code was written.

| Deferred | Why | Where it would go |
|---|---|---|
| B9, Codex | Needs an OpenAI account and approval | A research change of its own |
| Rest of C5: worktrees with build folders, `.env`, Laravel | Not in the first version | The plan for worktrees |
| C4 on submodules, LFS, a cold disk | Not tried | Change 351 |
| Accepting a plan, conversations begun in the terminal | Not tried | Changes 354 and 355 |
| Anthropic's terms for other users | Only Anthropic can answer | Before a release with the feature |
