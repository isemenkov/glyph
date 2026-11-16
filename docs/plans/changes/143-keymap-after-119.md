# Change 143 Implementation Plan — Keymap for changes 120–142

The maintainer asked to analyze every feature after change 119, make
the best keymap for them and update `docs/keymap.md`. The toggles move
under a `space t` prefix, every command the planned changes add gets a
key (design rule 4), and `docs/keymap.md` gains the keys it misses
today and a section with the keys planned changes will bind.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [114](114-keymap-redesign.md) (design rules, `keymap.md`
test), [editing-model.md](../../architecture/editing-model.md#keymap),
[config.md](../../architecture/config.md#keymaptoml).

## Analysis

| Change | Keys | Finding |
|---|---|---|
| 120–123, 124, 130, 138, 140, 141, 142 | none | No command, nothing to bind |
| 125 soft wrap (done) | `space w` | A rarely used toggle on a top-level `space` key |
| 126 label jump (done) | `g w` | Keys while labels show (`space`, `backspace`, `ret`, `esc`) are missing from the fixed keys of `keymap.md` |
| 127 page and screen motions (done) | `C-f` `C-b` `C-d` `C-u`, `g t` `g c` `g b` `g s`, `A-.` | Fine |
| 128 text objects (done) | `m i` / `m a` + `i q s n u x k v` | `keymap.md` lists no text-object or surround character |
| 129 node labels (planned) | `m n` | Fine; `m` is select by structure |
| 131 move text (planned) | `A-h` `A-j` `A-k` `A-l` | Fine; free in Glyph and Helix, the mini.move keys |
| 132 code blocks (done) | `space i` | A second rare toggle on a top-level key; `i` has no link to blocks |
| 133, 135 completion sources (planned) | `C-x` | Fine; insert mode already has it |
| 134 snippets (planned, experiment) | `tab` / `S-tab` in the popup layer | Fine; no `exp_` command bound |
| 136 inline diagnostics (planned) | `space D` | A third toggle on a top-level key; rule 3 reads `D` as a stronger `space d`, which a toggle is not |
| 137 diagnostic docs (planned) | none | Breaks rule 4 and `builtin_keymap_resolves_against_builtin_commands`: `make ci` would fail |
| 139 color preview (planned) | none | Same as 137 |

## Scope recap

In scope:

- **Toggle prefix** `space t` (design rule 1 gains it): `space t w`
  `toggle_soft_wrap`, `space t b` `toggle_code_blocks`. `space w` and
  `space i` are unbound.
- **Planned changes' keys** (their plans' key decisions edited here;
  each binds its keys when it lands):
  - 136: `toggle_inline_diagnostics` on `space t d`.
  - 137: `open_diagnostic_docs` on `space K`, `copy_diagnostic` on
    `space D`.
  - 139: `toggle_color_preview` on `space t c`.
- **`docs/keymap.md`**:
  - Rule 1 names `space t`; a `### Toggles (space t)` table.
  - Fixed keys: label jump keys, the text-object characters after
    `m i` / `m a` and the surround characters after `m s` / `m d` /
    `m r`, each table short with a link to `editing-model.md`.
  - `## Planned keys`: every key a planned change binds, with its
    change number; outside the `[table]` headings, so the doc test
    reads only the default keymap.
- Architecture docs naming `space w` / `space i`.

Out of scope:

- `git_diff_toggle` stays `space g d` (git prefix, rule 1).
- The dock toggles `space [` `space ]` `space -` stay: used often.
- New uses of the freed `space w`, `space i`: none. `space c` stays
  free for toggling comments (Helix's key), listed under "Not yet a
  command".
- Next / previous object motions (`] f`, `] i`), deferred by 128 and
  132.

## Sources of truth

- `crates/glyph-config/src/default_keymap.toml`,
  `crates/glyph-editor/tests/keymap.rs`.
- Plans 120–142 (key decisions listed in the analysis).
- Spacemacs / Doom Emacs `SPC t` toggles, LazyVim `<leader>u` UI
  toggles: prior art for one toggle prefix.
- Helix `space c` toggle comments.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Toggles | One prefix `space t` | Maintainer's choice. One job per prefix; four rare toggles cost one top-level key instead of four; new toggles do not eat the leader |
| Toggle letters | `w` wrap, `b` blocks, `d` diagnostics, `c` colors | The word each toggle is about |
| Rule 4 for 137 / 139 | Keep it; give them keys | Maintainer: "make the best". Every command stays findable by key and the test keeps guarding forgotten keys; an exception list would grow with every rare command |
| `open_diagnostic_docs` | `space K` | Rule 3: the stronger form of `space k` hover, which shows the same diagnostic and, with 137, its link |
| `copy_diagnostic` | `space D` | `d` names diagnostics (`space d`, `] d`); `D` acts on the one under the cursor. Freed by moving 136's toggle |
| Planned keys in `keymap.md` | A `## Planned keys` section | Shows the whole target map so later plans do not clash; each change moves its rows into the tables when it lands |
| Experiment or core | Core | A keymap change, no new feature |
| Version bump | Next minor, untagged | Breaking: `space w` and `space i` move (before 1.0) |

## Files created / modified

Created: this plan.

Modified:

- `crates/glyph-config/src/default_keymap.toml` (two keys).
- `crates/glyph-editor/tests/keymap.rs` (`redesigned_keys_run_their_commands`
  gains `space t w`, `space t b`; `space w`, `space i` unbound).
- `docs/keymap.md`.
- `docs/architecture/config.md`, `docs/architecture/editing-model.md`
  (key names).
- `docs/plans/changes/136-inline-diagnostics.md`,
  `137-diagnostic-docs.md`, `139-color-preview.md` (key decisions);
  their roadmap rows.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — Keys

1. `default_keymap.toml`: `"space t w"`, `"space t b"`.
2. Keymap test rows.

## Phase B — Docs

1. `keymap.md`: rule 1, toggles table, fixed-key tables, planned keys,
   "Not yet a command".
2. `config.md`, `editing-model.md`.
3. Plans 136, 137, 139 and their roadmap rows.

## Tests

- `the_keymap_doc_lists_every_default_binding` passes with the new
  tables.
- `redesigned_keys_run_their_commands`: `space t w`, `space t b` run
  the toggles; `space w`, `space i` look up nothing.
- `builtin_keymap_resolves_against_builtin_commands` unchanged (400
  bindings).

## Definition of done

- `space t w` and `space t b` toggle wrap and code blocks; `space w`,
  `space i` do nothing.
- `keymap.md` lists the label jump, text-object and surround keys and
  the planned keys.
- Plans 136, 137, 139 name the new keys.
- Version one minor step up, `CHANGELOG.md` section with
  "**Breaking:** `toggle_soft_wrap` moves from `space w` to `space t w`
  and `toggle_code_blocks` from `space i` to `space t b`, under the
  new toggle prefix `space t`."
- `make ci` passes; incremental cache cleared; roadmap row `done`.

## Open risks to watch during implementation

- A user binding `space t` alone drops the default `space t …` keys
  (user bindings remove defaults that extend them); the changelog says
  where the toggles went.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Fixed keys: label jump, text objects, surround | Also `ret` as the first or second label-jump key | They are label-jump keys too |
| Planned keys of 136, 137, 139 | Also 129, 131 and 134's popup-layer `tab` / `S-tab` | The section lists every key a planned change binds |

## Status

Done in 0.8.0 (untagged). `space t w` and `space t b` toggle wrap and
code blocks, `space w` and `space i` are unbound; `keymap.md` has the
toggle table, label jump, text-object and surround keys and the
planned keys; plans 136, 137 and 139 name their keys. `make ci`
passes (2644 tests).

| Deferred | Why | Where it would go |
|---|---|---|
| Toggle line comments on `space c` | Not yet a command | Its own change |
| `] f` / `] i` object and block motions | Deferred by 128 and 132 | A motion change |
