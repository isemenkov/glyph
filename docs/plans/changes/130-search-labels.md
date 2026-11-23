# Change 130 Implementation Plan — Labels on search matches

While a `/` or `?` prompt is open, the focused view previews the first
match, and reaching another visible match means `ret` and then `n`
several times. With this change, when `search-labels` is on, each
visible match gets a label while typing, as in flash's search mode.
Typing a label accepts the search at that match. Roadmap row:
[docs/roadmap.md](../../roadmap.md#change-requests). Builds on change
[126](126-label-jump.md) (label module and drawing) and
[editing-model.md](../../architecture/editing-model.md#search).

## Scope recap

In scope:

- **Config**: `search-labels` in `config.toml`, a boolean, default
  `false`. It is applied on reload.
- **Labels while typing** (`search` and `rsearch` prompts only):
  1. After each edit of a valid pattern, the visible matches in the
     focused view get labels. Matches are ordered by distance from the
     prompt's starting selection, the same order as 126.
  2. A label character must not be one that could continue the query.
     Any character that comes right after a visible match is excluded
     (in both cases while the pattern is case-insensitive), as flash
     does. Typing such a character therefore extends the query, and
     typing a label jumps.
  3. The match the preview already shows (the one `ret` would pick)
     gets no label.
  4. With more matches than labels, the nearest ones get labels and the
     rest none. There are no groups, because `space` is query text.
- **Label pressed**: the prompt is accepted as `ret` would be, except
  that the labelled match is the one selected. In normal mode it is the
  only range. In select mode it is added as the primary range, as `n`
  does. The pattern is stored in `/` and the history, a jump is pushed,
  and `n` / `N` go on from there.
- **Other pattern prompts** (`s`, `S`, `K`, `A-K`) get no labels: they
  work on every match, not one.
- **Drawing**: the 126 label colors, one cell after each match. No
  labels when the pattern is empty or invalid, or the document has no
  whole-file features.
- **Docs**: `editing-model.md` (search), `config.md` (`search-labels`),
  `CHANGELOG.md`.

Out of scope:

- Labels on `n` / `N` after the prompt closes.
- Matches in other views.
- A key that turns labels on or off inside one prompt.

## Sources of truth

- flash.nvim search mode (`modes.search.enabled`, off by default):
  labels on `/` matches, label characters that would continue a match
  skipped.
- Glyph code: `crates/glyph-editor/src/search.rs` (prompt preview,
  accept, history), `prompt.rs`, `label.rs` from change 126,
  `crates/glyph-config/src/config.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment | No, core | Maintainer's answer |
| Default | `search-labels = false` | With labels on, a character typed into the query can jump instead of extending it when no visible match is followed by it. That changes what typing does in a prompt users rely on. flash ships this off by default for the same reason. Off keeps today's behaviour and lets users opt in |
| Excluded label chars | Characters right after each visible match | Flash's rule. It keeps a label from being a character the user may type next for the visible matches |
| No groups | Nearest matches only | `space` and `backspace` are query keys in the prompt |
| Depends on | Change 126 | Reuses assignment and drawing |
| Version bump | Next patch, untagged | New backwards-compatible feature, off by default, before 1.0 |

## Files created / modified

Created:

- `docs/plans/changes/130-search-labels.md` (this file)

Modified:

- `crates/glyph-editor/src/search.rs`, `prompt.rs`, `label.rs`,
  `editor.rs`
- `crates/glyph-config/src/config.rs` (`search-labels`)
- `crates/glyph-ui/src/pane.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/editing-model.md`, `config.md`, `docs/roadmap.md`,
  `CHANGELOG.md`

## Phase A — Labels in the prompt

1. Visible matches of the preview pattern; excluded label chars; label
   assignment without groups.
2. A label key in the search prompt accepts at that match; storing,
   jump, mode rules.

## Phase B — Config, drawing, docs

1. `search-labels` config with reload; pane drawing.
2. Docs.

## Tests

- `glyph-editor` integration:
  - With the option off, nothing changes: a test types a full query
    whose characters are label characters.
  - With it on, labels skip the characters after visible matches.
  - A label accepts at its match, stores `/` and history and pushes a
    jump. `n` continues after it.
  - Select mode adds the match as primary. `?` works the same.
  - An invalid or empty pattern shows no labels.
  - `s` / `S` / `K` prompts show no labels.
- `glyph-config`: `search-labels` default false and parse error for a
  non-boolean.
- `glyph-ui`: labels drawn after the matches during a prompt.

## Definition of done

- With `search-labels = true`, `/` plus a few characters plus a label
  selects any visible match. With it off, behaviour is unchanged.
- `make ci` passes.
- `Cargo.toml` version one patch up, `CHANGELOG.md`
  `## [x.y.z] - <date> (untagged)` with an Added entry. Roadmap row
  `done`. Docs updated.

## Open risks to watch during implementation

- Regex patterns: the character after a match does not always decide
  what the next typed character does (`fo.`, alternation). The exclusion
  is a good guess, not a guarantee. The docs say a label can take a
  character the user meant as query text, and `backspace` does not undo
  an accepted search (`C-o` does).
- Preview cost: labels add a pass over the visible matches per
  keystroke. This must stay within the typing budget (change 029).

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Files: `glyph-editor` and `glyph-config` only for the logic | `glyph-core/src/search.rs` gets `Query::ignores_case` | The exclusion needs the pattern's real case rule (`\W` or `\p{Greek}` do not make it case-sensitive); guessing from the pattern text would differ from the search |
| `glyph-ui/src/pane.rs` modified | Unchanged; the labels come through `jump_marks` as change 126's do | The 126 drawing already puts a mark's label on the cell after its target |
| Config applied by `glyph-config` alone | `crates/glyph/src/app.rs` hands `search-labels` to the editor in `apply_settings`, with a start and reload test | Every editor setting is applied there; the plan's file list missed it |
| Jump pushed, `n` continues (tested on one line) | The jump test uses matches on separate lines | The jump list keeps one place per line, as for `ret` |

## Status

Done in 0.11.21 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Labels on `n` / `N` | Not asked | A change when asked |
| Per-prompt toggle key | Not asked | A change when asked |
| Matches in other views | The preview is per focused view | A change when asked |
