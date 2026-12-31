# Change 365 Implementation Plan — Choose the Claude account

Someone with two Claude accounts keeps each in a config folder of its own
(`~/.claude`, `~/.claude-2`) and picks one in a terminal with
`CLAUDE_CONFIG_DIR`. In Glyph the account is the one of the environment it
was started in: another one needs a restart, and conversations of two
accounts cannot be open together. Name the accounts in `config.toml` and
choose one for a conversation.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md),
[config.md](../../architecture/config.md) and change
[355](355-several-conversations.md).

## What is known

| What | Today |
|---|---|
| Start of the agent (`agent/task.rs`) | `claude` with Glyph's environment, unchanged |
| Earlier conversations (`Texts::find` in `agent/records.rs`) | Read from one folder, `CLAUDE_CONFIG_DIR` or `~/.claude`, found once at start |
| What Glyph keeps of a conversation | Not which config folder it belongs to. Resumed under another one, its text is not found |
| `~/.claude` as a value of the variable | Not the same as no variable. Seen on the maintainer's machine with Claude Code 2.1.358: without it the state is in `~/.claude.json`, with it in `<folder>/.claude.json` |
| Not signed in | The message says to run `claude` in a terminal, which signs in to the wrong account when the conversation uses another |

## Scope recap

- **Accounts in `config.toml`**, a name and a config folder each:

  ```toml
  [agent-accounts]
  personal = "~/.claude"
  work = "~/.claude-2"
  ```

- **`exp_agents_account`** lists them, the one in use marked. In a
  conversation without a prompt yet the choice applies to it; otherwise it
  starts a new one with that account.
- **New conversations** take the account last chosen in the project. With
  two or more accounts and none chosen there yet, Glyph asks first.
- **Which one is in use** stands in the status line of the prompt
  (`Claude work · manual · working`) and in the rows of the list, when
  there are two or more.
- **The list** has the earlier conversations of all accounts. Each is
  taken up again with its own.
- **Not signed in** names the account and the command to sign in to it.

Without `[agent-accounts]` everything stays as it is.

Out of scope: signing in or out in Glyph, taking a conversation that has
begun to another account, switching by itself at a usage limit, usage
shown per account, accounts of other agents, other settings per account.

## Sources of truth

- `CLAUDE_CONFIG_DIR` in the documentation of Claude Code, to be read in
  Phase A, with the variables that go before a login
  (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`).
- `crates/glyph/src/agent/task.rs`, `agent/records.rs`;
  `crates/glyph-editor/src/agent/list.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; kept or removed with it. To be confirmed with the approval | It completes that experiment's conversations |
| What an account is | A name and a config folder | That is how Claude Code keeps accounts apart. Glyph reads and stores no login |
| Where they are named | `[agent-accounts]` in `config.toml`, in the file's order | Finding `~/.claude*` by itself would offer backups and leftovers as accounts |
| `~/.claude` | Started without the variable, also when Glyph itself was started with it | With the variable Claude Code looks for its state in another file and finds no account |
| Any other folder | Started with the variable, `~` expanded. A relative path is a config error; a missing folder is named when chosen, and nothing starts | Claude Code would make a missing folder and ask for a login, so a typing mistake would look like being signed out |
| Account of a new conversation | The last one chosen in the project, kept in the state dir; else asked for. A single account is taken without asking | Projects belong to work or home. A guess could send code to the wrong account |
| Account named in the project's files | Not offered | A cloned project must not choose the account |
| Changing it in a conversation | Until its first prompt. After that a new conversation starts | The text is in the folder of its account; Glyph never writes there |
| What is kept of a conversation | The config folder, not the name; optional in `conversation.json` | A renamed account keeps its conversations |
| Conversations kept before this change | Looked for in all accounts, taken up with the one that has the text | They would be lost otherwise |
| Account removed from the config | Its conversations kept by Glyph stay in the list with the folder as name; those from a terminal go | Work begun in Glyph must stay within reach |
| Same conversation in two folders | The kept folder decides; without one, the newest file | A folder may have been copied |
| Login variables in Glyph's environment | Left as they are; with two or more accounts the conversation says once that the variable decides, by name, never its value | Removing them would break setups with a key; saying nothing would show an account that is not used |
| Trust | By folder, as today | It is about what the project runs, whichever account |
| Reload of the config | Counts for new conversations; open ones keep their account | A running process cannot change it |
| `:set` | Refuses `agent-accounts` and says to edit the file | It takes single values |
| Key | None by default | Rule for experiments |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-config/src/config.rs`, `settings.rs`, their tests.
- `crates/glyph-editor/src/agent/account.rs` (new: the accounts, the one
  in use, the picker), `agent.rs`, `agent/list.rs`, `agent/prompt.rs`,
  `agent/review/saved.rs`, `picker/mod.rs`, `pickers.rs`, `request.rs`,
  and tests: `tests/agents/accounts.rs` (new), `commands.rs`, `keymap.rs`,
  `experimental.rs`.
- `crates/glyph/src/agent.rs`, `agent/task.rs`, `agent/records.rs`,
  `agent/accounts.rs` (new: the account last chosen in each project),
  `agent/tests.rs`, `paths.rs`.
- `crates/glyph-ui/tests/agent.rs` and its snapshots.
- `docs/architecture/agents.md`, `config.md`, `files.md`, `code-map.md`,
  `docs/keymap.md`, `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`,
  `Cargo.lock`.

## Phase A — Config

Read the documentation named above. The table, its errors, its place in
`settings()` and the reload.

## Phase B — Starting and resuming

The account goes with `AgentRequest::Start` and `Resume`, and sets or
removes the variable for the process. `Texts` for each account, the list
over all of them, the folder in `conversation.json`.

## Phase C — Choosing

The command and picker, the question for a project's first conversation,
what is remembered for the project, status line, rows and messages.

## Tests

- Config: order kept, `~` expanded, an empty name, a relative path, two
  names for one folder, no table.
- A stand-in program that prints its environment: `~/.claude` has no
  variable even when Glyph has one, another folder has its own, and
  without accounts Glyph's is passed on.
- Two conversations with different accounts at once: each keeps its own
  through a stop, an agent that ends and the next prompt.
- The list over two folders: rows name the account, each resumes with its
  own; a session in both; one kept before this change; an account renamed
  and one removed.
- A new conversation: asked for with none chosen, `esc` starts nothing,
  the last choice taken in the same project and not in another; one
  account asks nothing.
- `exp_agents_account` before and after the first prompt; files and
  comments not sent stay where they were.
- Not signed in, a missing folder and a login variable give their
  messages; no message holds the variable's value.
- UI snapshots of the status line, the picker and the list with two
  accounts, and unchanged ones without.
- By hand with the real `claude`: a prompt in each of the maintainer's
  accounts. Uses both plans, asked for first.
- `docker compose run --rm dev cargo nextest run -p glyph-config -p
  glyph-editor -p glyph -p glyph-ui`, then `make lint`. The full check is
  left to `CI`.

## Definition of done

- Both accounts can be used in one Glyph, at the same time, without
  starting it again.
- It is always visible which one a conversation uses.
- Every earlier conversation of either account can be taken up again.
- Nothing changes for those without `[agent-accounts]`.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- That `~/.claude` differs from no variable was seen, not found in a
  documentation yet; an update of Claude Code can change it.
- An older Glyph refuses a `conversation.json` with a field it does not
  know: after going back a version, conversations written since are
  missing from its list, though not deleted at once. The 30 days after
  which folders go still count.
- Change [364](364-see-what-the-agent-does.md) touches the same status
  line and list. Whichever lands second adapts.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `[agent-accounts]` has a place in `settings()` | It has none; `:set` knows the table by its name and says to edit the file | `settings()` lists single values, each of which `:set` must take |
| `~` expanded and two names for one folder refused in `glyph-config` | `glyph-config` compares the paths as written; `glyph` replaces `~` and leaves out the second of two that are one only then, with a log line | `glyph-config` reads no environment |
| Three variables that go before a login | Also `CLAUDE_CODE_USE_BEDROCK`, `_VERTEX`, `_FOUNDRY` and `ANTHROPIC_PROFILE` | The documentation of Claude Code puts them before a login too |
| Conversations kept before are looked for in all accounts | Also in the folder of Glyph's environment | It may not be among the accounts named |
| The account is shown with two or more | Also when a conversation uses one that is not named, by its folder | After a change of the config it would not be visible |
| Files listed | Also `crates/glyph-config/src/accounts.rs` (new, the table), `path_text.rs`, `typed.rs`, `error.rs`, `editor/prompt.rs`, `agent/files.rs`, `app.rs`, `editing-model.md` | Where the parts belong |

## Status

Done, except for a prompt in each of the maintainer's accounts with the
real `claude`, which uses both plans and waits for approval. `CI` runs with
the push.

| Deferred | Why | Where it would go |
|---|---|---|
| Going on with a conversation in another account, such as at a usage limit | Needs its text in the other folder, whose format is not documented | A change of its own, after trying it with Claude Code |
