# Change 363 Implementation Plan — Allow a command from now on

With each question Claude Code offers rules, such as allowing `echo red *`
in this project. Let the user take one, seeing exactly what it allows,
instead of answering the same question again and again.

Left out of [348](348-agent-messages.md#status) and of
[349](349-agent-conversation.md#decisions), which it needs first. Roadmap
row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[agents.md](../../architecture/agents.md).

## What is known

From the sessions of 2026-12-30:

| Question | Offered |
|---|---|
| `echo red >> colors.txt` | Rule `echo red *`, saved in the project's local settings; the project folder for this conversation |
| `ls missing.txt && touch never.txt` | A rule for exactly this command; the folder; the mode `acceptEdits` for this conversation |
| An edit | The mode `acceptEdits` for this conversation |

`acceptEdits` ran a shell command unasked in change
[339](339-research-agents.md#phase-b-with-claude--p-2026-12-27-claude-code-21358).
Sending a rule back was never tried.

## Scope recap

- `Question` lists the offered rules: tool, exact text, where they are
  kept.
- A third answer beside yes and no: yes, and this rule from now on.
- Before it is taken, the rule is shown whole with where it is kept.

Out of scope: writing or changing a rule yourself, a list of saved rules,
offered folders and modes, rules in Glyph's own config.

## Sources of truth

- The recorded `permission_suggestions` in
  `crates/glyph-agent/tests/fixtures/`.
- `PermissionUpdate`, `PermissionResult` and
  `suppress_always_allow_rule` in `sdk.d.ts` of
  `@anthropic-ai/claude-agent-sdk` 0.3.355.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Part of the experiment `agents`, off by default; fixed key in the question, no default key elsewhere | The maintainer's answer in change 339 |
| What is offered | Rules that allow, nothing else | A mode or folder allows far more than the question shows |
| How long a rule holds | This conversation, whatever Claude Code offers; keeping it in the project is a second, separate key | A wide rule then ends with the conversation. Glyph writes no settings file by itself |
| The key | `a`, then the rule in full and `y` | One stray key must not allow a family of commands |
| A rule with `*` | Shown with the sentence `allows every command that starts so` | `echo red *` reads narrower than it is |
| When nothing is offered | On `suppress_always_allow_rule`, on `careful` and without a rule the key is not there | Claude Code asks for the first; the second marks risky calls |
| Version | Next patch, untagged | An experiment's feature is a patch |

## Files created / modified

- `crates/glyph-agent/src/event.rs`, `incoming.rs`, `outgoing.rs`, their
  tests and one new recording.
- `crates/glyph-editor/src/agent/` and `crates/glyph-ui/src/`: the
  question, as 349 leaves it.
- `docs/architecture/agents.md`, `docs/keymap.md` (fixed keys),
  `docs/architecture/code-map.md`, `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Try it

With the real `claude` in a throwaway repository: a rule sent back for the
conversation and one for the project, the same command again, a different
one the rule covers, one it does not, a command joined with `&&`. Uses a
little of the maintainer's plan, asked for first; the result goes into
this plan before the code.

## Phase B — Messages

Reading the rules, the answer that carries one.

## Phase C — The question

The key, the rule in full, both places to keep it.

## Tests

- The recorded questions give their rules; folders and modes are left out.
- The answer equals the recorded one.
- No key without a rule, on `careful` and when Claude Code forbids it.
- One key alone never sends a rule.
- UI snapshot of the rule before it is taken, control characters visible.
- `docker compose run --rm dev cargo nextest run -p glyph-agent -p
  glyph-editor -p glyph-ui`, then `make lint`. The full check is left to
  `CI`.

## Definition of done

- A rule taken for the conversation stops the question for the commands
  it covers and is gone in the next conversation.
- `CHANGELOG.md` entry starting with **Experimental:**; `Cargo.toml` at
  the next patch, untagged; docs, roadmap row and status filled; `CI`
  green.

## Open risks to watch during implementation

- Whether a rule offered for the project can be sent back for the
  conversation only is not known. If not, stop and ask: the third row of
  the decisions rests on it.
- What a rule covers is decided by Claude Code, not Glyph; the sentence
  shown must not promise more than Phase A showed.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned, waiting for approval.
