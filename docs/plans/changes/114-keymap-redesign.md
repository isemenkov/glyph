# Change 114 Implementation Plan — Keymap redesign and reference

The maintainer asked to analyze the whole keymap, make it the best for
every function that makes sense to have a key (not a copy of Vim,
Emacs or Helix) and write one document with every key. Every built-in
command gets a default key, each prefix gets one job, next/previous
pairs use one bracket letter per kind, the git log gets its own keys
through a new keymap layer, list navigation is the same in every list,
and `docs/keymap.md` lists every key, checked by a test.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [010](010-config-and-keymap.md) (keymap),
[027](027-multiple-selections-and-select-mode.md) (`[select]`),
[080](080-panels.md) (`[panel]` layer),
[112](112-git-explorer-symbols-core.md) (git keys deferred there),
[editing-model.md](../../architecture/editing-model.md#keymap),
[config.md](../../architecture/config.md#keymaptoml).

## Analysis

What the keymap is today (`crates/glyph-config/src/default_keymap.toml`,
0.5.32): 150 lines, 298 resolved bindings, Helix-derived.

| Finding | Evidence | Effect |
|---|---|---|
| 34 built-in commands have no key (`insert_register` aside) | `tests/keymap.rs` exception list | Git (commit, push, pull, fetch, branches, hunks, conflicts), the git log, `format`, `buffer_close`, `copy_location`, `dashboard`, `save_selection`, `signature_help` reachable only through the palette or `:` |
| Docs say the git log has its own keys; it has none | `editing-model.md` ("the log's own keys run them there") vs `git_log.rs` `log_key` (handles `esc` only) | The six `git_log_*` commands have no key at all |
| Bracket pairs do not match their pickers | `space d` ↔ `] d`, `space g` ↔ `] g`, but `space l` ↔ `] q` | `q` is a Vim quickfix leftover; nothing else in Glyph is called quickfix |
| No bracket pair for tabs or conflicts | `g n` / `g p` only; `git_conflict_next/prev` unbound | Next/previous has no single place |
| `space g` / `space G` take two leader keys for two of 25 git commands | default keymap | No room left for the rest of git under the leader |
| List keys differ by list | picker and popups: `C-n`/`C-p`; panels and panel filter: none; dashboard: `j`/`k`/`tab` only | `C-n`/`C-p` work in some lists and not others |
| Insert mode asks for completion with `C-x` alone | default keymap | `C-space`, the key most editors use, does nothing |
| `C-w` moves between views with `h j k l` only | default keymap | Arrow users have no view moves |

What stays, and why: the core editing letters (`h j k l`, `w b e`,
`f t`, `d c y p`, `u U`, `i a o`, `/ ? n N`, `x`, `v`, `%`, `;`)
sit on or next to the home row, are mnemonic (`d`elete, `y`ank,
`f`ind), and are shared by Vim, Helix and Kakoune users. A new
assignment gains no keystrokes, costs everyone their muscle memory
and has nothing in this editor to justify it. Decision is the
maintainer's "make the best" on the question; the analysis keeps them.

## Scope recap

In scope:

- **Design rules** the new map follows (written into
  `docs/keymap.md`):
  1. One job per prefix: `space` = pickers and project-wide actions,
     `space g` = git, `g` = go to, `]` / `[` = next / previous, `m` =
     select by structure, `C-w` = views and docks.
  2. A bracket letter names a kind and matches its picker where one
     exists: `d` diagnostics (`space d`), `g` changes (`space g`),
     `l` locations (`space l`), `b` tabs (`space b`), `x` conflicts,
     `p` paragraphs. Upper case goes to the first or last.
  3. Shift is the stronger or reverse form of the same letter
     (`c` commit / `C` amend, `p` pull / `P` push, `b` switch / `B`
     create).
  4. Every built-in command has a default key, `insert_register` (read
     by input after `C-r`) aside. Repository writes sit behind the
     three-key `space g` prefix, so no single key writes; `git_abort`
     still asks.
  5. Every list takes `up`/`down` and `C-n`/`C-p`, `pageup`/`pagedown`;
     lists without a text input also `j`/`k`. `esc` leaves; `ret` acts.
- **New default keys** (normal mode, select mode inherits):

  | Keys | Command | Was |
  |---|---|---|
  | `space g g` | `git_status` | `space g` |
  | `space g l` | `git_log` | `space G` |
  | `space g c` / `space g C` | `git_commit` / `git_commit_amend` | — |
  | `space g f` | `git_fetch` | — |
  | `space g p` / `space g P` | `git_pull` / `git_push` | — |
  | `space g x` | `git_cancel` | — |
  | `space g b` / `space g B` | `git_switch` / `git_branch_create` | — |
  | `space g s` / `space g u` | `git_stage_hunk` / `git_unstage_hunk` | — |
  | `space g r` | `git_revert_hunk` | — |
  | `space g d` | `git_diff_toggle` | — |
  | `space g o` / `space g t` | `git_conflict_ours` / `git_conflict_theirs` | — |
  | `space g O` / `space g T` | `git_conflict_both` / `git_conflict_both_reverse` | — |
  | `space g m` | `git_conflict_base` (merge base) | — |
  | `space g ret` / `space g A` | `git_continue` / `git_abort` | — |
  | `m g` | `git_select_hunk` | — |
  | `] x` / `[ x` | `git_conflict_next` / `git_conflict_prev` | — |
  | `] l` / `[ l` | `next_location` / `prev_location` | `] q` / `[ q` |
  | `] b` / `[ b` | `buffer_next` / `buffer_previous` | (`g n` / `g p` stay) |
  | `space x` | `buffer_close` | — |
  | `space Y` | `copy_location` (yank where) | — |
  | `space =` | `format` (whole document; `=` stays the selections) | — |
  | `space h` | `dashboard` (home) | — |
  | `space J` | `save_selection` (add to the jump list; `space j` picks) | — |
  | `C-w left` `down` `up` `right` | `jump_view_*` | — |
  | insert `C-space` | `completion` (`C-x` stays) | — |
  | insert `C-k` | `signature_help` | — |
  | panel `C-n` / `C-p` | `panel_down` / `panel_up` | — |

  `space G` and `] q` / `[ q` become unbound.
- **Git log layer**: a `[git-log]` table in `keymap.toml`, looked up
  first while the focused view shows the git log in normal or select
  mode; keys it leaves unbound reach that mode's bindings (as `[panel]`
  over global commands). Any command may be bound there; the digit and
  `"` checks of normal mode apply. Defaults, all on keys that only edit
  text, which the read-only log refuses anyway:

  | Keys | Command |
  |---|---|
  | `ret` | `git_log_details` |
  | `y` | `git_log_copy_hash` |
  | `r` | `git_log_refresh` |
  | `p` / `P` | `git_log_branches` (pick a ref, go to it) / `git_log_filter` (show only its history) |
  | `o` | `git_log_order` |

  The command palette shows a `[git-log]` key after the command's
  other keys, marked `(git log)`.
- **Hardcoded list keys**: the panel filter and the dashboard take
  `C-n` / `C-p` like pickers; nothing else changes there.
- **`docs/keymap.md`**: the user reference: design rules, then one
  table per mode and layer (`Keys | Command | What it does`), then the
  fixed keys of pickers (per kind), explorer, popups, prompts and `:`
  line, questions, dashboard, git questions, and how to change keys in
  `keymap.toml`. Linked from `docs/README.md` and `README.md`.
- **Test** that `docs/keymap.md` lists exactly the default bindings of
  every table of `default_keymap.toml`, with their commands.
- **Docs**: `editing-model.md` keeps the keymap mechanism and replaces
  its binding table and the git unbound list with a link to
  `docs/keymap.md`; its wrong "the log's own keys" line goes;
  `config.md` documents `[git-log]`; `git.md` names the keys.

Out of scope:

- New commands (insert-mode word delete, replace character, toggle
  comment, extend line above). `docs/keymap.md` lists them under
  "Not yet a command" so nothing is lost; each would be its own change.
- Making the fixed keys of pickers, explorer, popups and prompts
  configurable.
- Other layers (per language, explorer, status picker).

## Sources of truth

- `crates/glyph-config/src/default_keymap.toml`, `keymap.rs` (parse,
  merge), `crates/glyph-editor/src/keymap.rs` (resolve, layers),
  `input.rs` (dispatch), `git_log.rs`, `panel.rs` (filter keys),
  `dashboard.rs`, `picker/action.rs`, `picker/mod.rs`, `explorer.rs`,
  `popup.rs`, `editor.rs` (prompt keys), `git_sync.rs` (questions),
  palette rows in `pickers.rs`.
- `crates/glyph-editor/tests/keymap.rs` (bound-commands test).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Core letters | Kept | See Analysis: no keystroke gain, high relearning cost |
| Git write keys | Bound under `space g` | Maintainer: "make the best". Unbound git is palette-only, which nobody uses for daily commits; three keys cannot be hit by accident; abort still asks; revert hunk is undoable |
| `space g` as prefix | Status `space g g`, log `space g l` | 25 git commands need a group; `g g` is the fastest second key for the most used one |
| Git log keys | `[git-log]` layer | Maintainer: "make the best". Global `space g` keys for six log-only commands would fill the git prefix with keys that fail everywhere but in the log; a layer puts one-key actions where they apply, as `[panel]` does |
| Layer name | `git-log` | Kebab-case like every config key |
| `] q` → `] l` | Changed | Matches `space l`; "quickfix" is not a Glyph word |
| `g n` / `g p` | Kept beside `] b` / `[ b` | Both are cheap; `] b` completes the bracket family |
| `format` | `space =` | Next to `=` (selections); the whole-file form under the leader |
| Docs layout | Bindings in `docs/keymap.md` only, tested; `editing-model.md` links | One place for the table, kept true by a test |
| Version | 0.6.0, minor, untagged | Changed keys users rely on (`space g`, `space G`, `] q`) are breaking before 1.0 |

## Files created / modified

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Version 0.6.0 |
| `crates/glyph-config/src/default_keymap.toml` | New keys, `[git-log]` table |
| `crates/glyph-config/src/keymap.rs` | Tests only, if the parser needs none |
| `crates/glyph-editor/src/keymap.rs` | `[git-log]` layer: resolve, checks, `lookup_git_log`, `git_log_bindings` |
| `crates/glyph-editor/src/input.rs`, `editor.rs` | Look up the layer when the focused view shows the log |
| `crates/glyph-editor/src/pickers.rs` | Palette shows `(git log)` keys |
| `crates/glyph-editor/src/panel.rs`, `dashboard.rs` | `C-n` / `C-p` |
| `crates/glyph-editor/tests/keymap.rs` | Exception list down to `insert_register`; layer tests; doc test |
| `crates/glyph-editor/tests/*.rs`, snapshots | Moved keys (`space g`, `] q`), palette rows |
| `docs/keymap.md` | New |
| `docs/README.md`, `README.md` | Link |
| `docs/architecture/editing-model.md`, `config.md`, `git.md` | As in the scope |
| `CHANGELOG.md`, `docs/roadmap.md`, this plan | Release record |

## Phase A — Layer

`[git-log]` in resolve and lookup, dispatch from the log view, palette
display; tests.

## Phase B — Default keys and list keys

The new `default_keymap.toml`, panel filter and dashboard `C-n`/`C-p`,
tests and snapshots adjusted.

## Phase C — Document and release

`docs/keymap.md`, its test, the architecture docs, changelog, version,
`make ci`.

## Tests

- Every built-in command but `insert_register` has a default key
  (normal, select, insert, panel or git-log).
- `[git-log]`: `ret` in the log runs `git_log_details`; `y` there
  copies the hash; `y` in another view yanks; a key the layer leaves
  unbound (`j`) moves in the log; a `[git-log]` binding starting with a
  digit or `"` is an error with file and line; an unknown command in it
  is an error; a user `[git-log]` entry replaces the default; `""`
  unbinds one; works in select mode.
- `space g c`, `space g P`, `] x`, `] l`, `] b`, `space =`, insert
  `C-space` and `C-k` run their commands; `space G` and `] q` run
  nothing.
- Panel filter and dashboard step with `C-n` / `C-p`.
- Palette shows `ret (git log)` for `git_log_details`.
- `docs/keymap.md` lists exactly the default bindings, per table, with
  their commands.

## Definition of done

- Version 0.6.0; `## [0.6.0] - 2026-11-15 (untagged)` in
  `CHANGELOG.md`: Added (git keys, `[git-log]` layer and its keys,
  `] x`, `] b`, `space x`, `space Y`, `space =`, `space h`,
  `space J`, `C-w` arrows, `C-space`, `C-k`, `C-n`/`C-p` in panels,
  the panel filter and the dashboard, `docs/keymap.md`); Changed with
  **Breaking:** (`space g` → `space g g`, `space G` → `space g l`,
  `] q` / `[ q` → `] l` / `[ l`).
- `docs/keymap.md` complete and tested; architecture docs updated.
- Roadmap row filled; this plan's status set.
- `make ci` passes.

## Open risks to watch during implementation

- `C-space` may reach the editor as something else on some
  compositors (`keys.rs` maps `Space` to `' '`; Ctrl with it is
  untested): add a `keys.rs` test; if it cannot arrive, keep `C-x`
  alone and record it.
- A `[git-log]` key that overlaps a longer normal binding (`p` vs a
  user's `p x`): the layer wins and hides the longer one there, as
  `[panel]` does; documented.
- The doc test must parse tables loosely enough to survive wording
  edits and strictly enough to catch a missing key; keys column and
  command column only.
- Snapshot churn in palette tests; each reviewed.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `crates/glyph-config/src/keymap.rs`: tests only, if needed | Unchanged | The parser takes any table name already |
| `C-space` risk: a `keys.rs` test | Added in `crates/glyph/src/keys.rs` (not in the file list) | Ctrl+Space maps to `C-space` from both the named and the character key, so `C-space` stays bound |
| Docs: `editing-model.md`, `config.md`, `git.md` | Also `README.md` and `docs/README.md` links, as in the scope | — |
| Git log layer error text | `5 is the count prefix in the git log` | "in git-log mode" would call the layer a mode |

## Status

Done: 0.6.0 (untagged). `make ci` passes (2410 tests).

| Deferred | Why | Where it would go |
|---|---|---|
| New commands listed under "Not yet a command" | Keys only here | One change each |
| Configurable picker, explorer, popup and prompt keys | Not asked | Follow-up if wanted |
| Other keymap layers | No feature needs one yet | With that feature |
