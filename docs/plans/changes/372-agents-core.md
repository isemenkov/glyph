# Change 372 Implementation Plan — Coding agents as a core feature

The experiment `agents` (349, 351 to 355, 362 to 371) leaves the gate:
conversations with Claude Code, reviews, comments, files and talks at the
lines are always there. Its 30 `exp_agents_*` commands get core names and
default keys under a new prefix, `space i`. `laravel` and `snippets` stay
experiments.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [197](197-hex-ssh-core.md) (the last promotion),
[agents.md](../../architecture/agents.md),
[config.md](../../architecture/config.md#experimental-features) and
[process.md](../../process.md#experimental-features) (promotion).

## Scope recap

In scope:

- **No gate:** `agents` leaves `EXPERIMENTS`; `agent::EXPERIMENT`,
  `agent::is_on` and every check of them go, with what only served turning
  it off (`close_agents`, hiding the Comments panel).
- **Command names and keys** (normal mode; select mode takes them from
  it). Each `exp_agents_<x>` becomes `agent_<x>`:

  | New name | Key |
  |---|---|
  | `agent_new` | `space i n` |
  | `agent_clear` | `space i N` |
  | `agent_list` | `space i l` |
  | `agent_next_waiting` | `space i w` |
  | `agent_stop` | `space i x` |
  | `agent_tasks` | `space i b` |
  | `agent_mode` | `space i S-tab` |
  | `agent_commands` | `space i /` |
  | `agent_account` | `space i a` |
  | `agent_usage` | `space i u` |
  | `agent_add` | `space i i` |
  | `agent_new_with` | `space i I` |
  | `agent_talk` | `space i t` |
  | `agent_talk_open` | `space i T` |
  | `agent_talk_fold` | `space i z` |
  | `agent_review` | `space i r` |
  | `agent_reviewed` | `space i R` |
  | `agent_comment` | `space i c` |
  | `agent_comment_file` | `space i C` |
  | `agent_ask` | `space i q` |
  | `agent_comment_edit` | `space i e` |
  | `agent_comment_delete` | `space i d` |
  | `agent_comments` | `space i m` |
  | `agent_comment_next` / `agent_comment_prev` | `] m` / `[ m` |
  | `agent_send` | `space i s` |
  | `agent_plan` | `space i p` |
  | `agent_plan_changes` | `space i P` |
  | `agent_plan_accept` | `space i y` |
  | `agent_plan_accept_in` | `space i Y` |

- **Messages** that name a command name the new one.
- **Behaviour that changes without any config:** the Comments panel is in
  the bottom dock; the explorer offers `i` / `I`, the pickers `A-i` /
  `A-I`; the commands are in the palette; comments not sent are read when
  a project is entered. Nothing starts `claude` until the user asks for a
  conversation and trusts the folder. Without `claude` installed the
  existing message says so.
- **Docs**, as under Files.

Out of scope:

- A config key to turn it off.
- Old names kept as aliases.
- What the agent changes deferred (a default mode in the config, talks
  kept over a restart, agents over ssh, Codex).
- Moving code between crates: `glyph-agent`, `glyph-editor` and `glyph`
  keep their parts.

## Sources of truth

- [process.md](../../process.md#experimental-features): promotion drops
  the gate, renames `exp_` commands, is a patch before 1.0 and removes
  the row in `config.md`.
- [keymap.md](../../keymap.md#design-rules): rule 1 (one job per prefix),
  2 (a bracket letter matches its list), 3 (shift is the stronger form),
  4 (every core command has a key).
- Code: `EXPERIMENTS`, `agent::{EXPERIMENT, is_on, BUILTIN}`,
  `Editor::{set_experiments, close_agents, place_panels, enter_comments,
  offers_agent, agent_trust, agent_account_found, refused_remotely}`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer's request, 2026-12-31) | — |
| Keep criteria | Promoted before they are met | `config.md` asks for four weeks of use from change 352 on, which landed on 2026-12-30, and the runs by hand in the window with the real `claude` are open in most of the agent plans. Approving this plan overrides the criteria; the runs stay in Status as open |
| Switchable | No config key, always on | As 112 and 197. Nothing runs until asked for |
| Command names | `agent_…`, singular | One agent is meant each time, as in `git_…` for one repository; the module, the crate and `[agent-accounts]` are singular too |
| Prefix | `space i` | Free, and `i` / `I` in the explorer and `A-i` / `A-I` in the pickers already add files for the agent. `space a` is code actions |
| Letters | As in the table | Shift is the stronger or paired form (`n` new / `N` fresh in its place, `r` review / `R` reviewed, `c` lines / `C` file, `y` accept / `Y` accept in a mode); `x` stops as `space g x` does; `S-tab` and `/` are the prompt's own keys; `y` is the yes of the questions |
| Next and previous comment | `] m` / `[ m`, the list on `space i m` | `] c` and `] a` are taken by code comments and arguments; the letter matches the list, as rule 2 asks |
| Accepting a plan by key | Bound, behind three keys | Rule 4; a plan must be waiting, and nothing is accepted by a single key outside the plan |
| Tests of the experiment being off | Removed, or turned into tests of the default | Nothing can be off any more |
| Version | Next patch, untagged | Promoting before 1.0 is a patch by process.md |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version |
| `crates/glyph-config/src/experimental.rs`, `config.rs` | `EXPERIMENTS` without `agents`; `promoted_features_are_no_experiments` covers it |
| `crates/glyph-config/src/default_keymap.toml` | The keys |
| `crates/glyph-editor/src/agent.rs`, `agent/{account,comment_box,comments,files,list,prompt,review,slash,talk}.rs` | Names, gates and const removed, messages |
| `crates/glyph-editor/src/{editor,panels,remote}.rs`, `panels/panel.rs` | Gate and hiding removed, the ssh refusal by the new prefix, doc comments |
| `crates/glyph-editor/tests/{agents,commands,experimental}.rs`, `tests/agents/*.rs` | New names, no experiment set-up |
| `crates/glyph-ui/tests/{agent,comments}.rs`, `crates/glyph/src/agent/tests.rs` | The same |
| Snapshots | Messages with names, the palette's count, the Comments tab |
| `docs/keymap.md` | `space i` table, `] m` / `[ m`, rule 1, experiment wording |
| `docs/architecture/{agents,code-map,config,editing-model,files,remote,scope,testing}.md`, `README.md` | Names, no experiment |
| `docs/roadmap.md`, `CHANGELOG.md`, this plan | Row, entry, status |

## Phase A — Gate and names

List entry, const, checks, command names, messages and tests. Narrow runs
of `glyph-config`, `glyph-editor`, `glyph-ui` and `glyph`.

## Phase B — Keys

Default keymap, the tables of `keymap.md`, tests of the keys.

## Phase C — Docs and release

Docs, changelog, version, `make lint`, incremental cache cleared.

## Tests

- `glyph-config`: `agents = true` is a warning, the rest of the file
  applies; `agents = false` is dropped by the sync.
- `glyph-editor`: a conversation opens under default `Experiments`; each
  of the 30 keys resolves to its command in normal and select mode; a
  binding to an old name warns and is ignored; the Comments panel, the
  explorer's and the pickers' keys are there by default and those that add
  files are not over ssh; every `agent_` command is refused over ssh; the
  only `exp_` commands left built in are the snippet ones.
- `glyph`: the tests with a scripted agent run without set-up.
- The `keymap.md` test: the tables list exactly the new bindings.
- Removed: the tests that turn the experiment off.

## Definition of done

- Version raised one patch; `## [x.y.z] - <date> (untagged)` in
  `CHANGELOG.md`: **Changed** (no longer experimental, commands renamed,
  Comments panel always there), **Added** (the keys).
- No `exp_agents` outside landed plans, old changelog and roadmap entries
  and the old-name warning test.
- `config.md` lists only `laravel` and `snippets`; docs and the roadmap
  row updated; this plan's status filled.
- The tests of the four crates and `make lint` pass; the full check is
  left to `CI`.

## Open risks to watch during implementation

- The real `claude` has barely been tried through the window, and every
  user now sees the feature. Faults found there are changes of their own.
- Snapshots change in many places; each is read, not blindly accepted.
- The Comments tab is new in everyone's bottom dock; tests that count
  panels or go through its tabs may expect two.
- A `config.toml` with `agents = true` shows a warning at start until the
  line is removed, and a `keymap.toml` with old names one for each.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Test files as listed | Also `common/mod.rs` and `activity`, `git_commit`, `git_status`, `keymap`, `panels` in `glyph-editor/tests`, `scene.rs` in `glyph-ui/tests` | Every project entered now asks for its comments, hints name `A-i` / `A-I`, and counts of keys and panels moved |
| Only the gate goes | `has_agent`, `has_usage_page` and `close_usage_page` go too | Only `close_agents` used them |

## Status

Done in 0.13.128 (untagged). Not tried in the window. The tests of the four
crates and `make lint` pass; the full check is left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
| The runs by hand with the real `claude` left open in 352 to 355, 363 to 371 | They need the window and the maintainer's plan | Daily use; fixes as their own changes |
| Config key to turn it off | Not asked | Follow-up if asked |
