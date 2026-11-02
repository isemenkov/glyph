# Change 012 Implementation Plan — Locus 0.5.28 protocols in the docs

Locus 0.5.28 (tag `v0.5.28`, 2026-11-02) landed the two changes Glyph's
docs list as blockers: Locus change 037 (0.5.27) adds input methods
(`zwp_text_input_v3`, `zwp_input_method_v2`, `zwp_virtual_keyboard_v1`,
behind `input.input_method`, off by default) and Locus change 038
(0.5.28) adds `wp_fifo_v1` and `wp_commit_timing_v1`, always on. The
docs still say Locus has no `text-input-v3`, that IME is blocked, and
that conformant FIFO waits for Locus. This change brings them to what
Locus offers now. No code; IME work itself stays in S11 and later.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [render.md](../../architecture/render.md),
[risks.md](../../architecture/risks.md),
[implementation plan](../../implementation-plan.md#blocked-outside-glyph).

## Scope recap

In scope:

- `docs/architecture/render.md`: Locus protocol table checked against
  0.5.28; IME row with the `input.input_method` switch; FIFO rows;
  IME line under "Platform integration"; the IME open question
  answered.
- `docs/architecture/risks.md`: IME row no longer "Locus has no
  `text-input-v3`"; the risk left is the switch being off by default
  and the input method not running.
- `docs/implementation-plan.md`: "Blocked outside Glyph" rows for IME
  and conformant FIFO marked delivered with the Locus version.
- `docs/roadmap.md`: the "IME is blocked on Locus" sentence; row for
  this change.
- `README.md`: the Platform paragraph.

Out of scope:

- Any code, and IME wiring itself (S11 keeps the `winit` IME events;
  using them is its own step).
- Plan 011 (K2), which is revised separately for `fifo-v1` since it is
  not approved yet.
- The frozen research docs.

## Sources of truth

- Locus `CHANGELOG.md` 0.5.27 and 0.5.28; Locus roadmap rows 037 and
  038 (`done`); Locus `docs/architecture/compositor.md` (protocol list,
  "Input methods", frame pacing paragraph on FIFO barriers for hidden
  surfaces).
- Locus plans 037 and 038, Status sections: open manual checks
  (fcitx5 in `make nested`; `vkcube` and Glyph FIFO checks).
- The maintainer's Locus config (`input_method: true`, `fcitx5 -d`
  autostarted): the running session has both protocols.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Version Glyph's docs check against | Locus 0.5.28 | Latest tag; has both protocols |
| IME status | Available under Locus when `input.input_method` is on; Glyph needs nothing from Locus any more. Glyph IME support is still future work (S11 wires `winit` IME events) | `winit` 0.30 speaks `text-input-v3`; Locus offers it behind a switch |
| IME open question in render.md | Answered: the app side is `text-input-v3`, the input method side (`input-method-v2`) is Locus's job and is done there | Research's "implement `zwp_input_method_v2`" was wrong for an app; Locus took both |
| FIFO | `wp_fifo_v1` and `wp_commit_timing_v1` listed as available; Mesa's Wayland WSI uses them for `FIFO` from Mesa 24.3 | What K2 (plan 011) measures; the table only records what Locus offers |
| Blocked table | Rows kept with "delivered in Locus 0.5.27 / 0.5.28" rather than removed | Keeps the history of why S11 and K2 were shaped that way |
| Version bump | None | Docs-only change (Markdown alone); skips bump and changelog |

## Files created / modified

Created:

- `docs/plans/changes/012-locus-0-5-28-protocols.md` (this file)

Modified:

- `docs/architecture/render.md`, `docs/architecture/risks.md`
- `docs/implementation-plan.md`, `docs/roadmap.md`, `README.md`

## Phases

1. Edit the five files as above.
2. Check every relative link in the touched files resolves.

## Tests

None: Markdown only. Link check by hand (`grep` the targets).

## Definition of done

- No doc outside `docs/research/` and landed plans says Locus lacks
  `text-input-v3` or `fifo-v1`.
- render.md protocol table says "checked against 0.5.28" and lists
  IME (behind `input.input_method`), `wp_fifo_v1`,
  `wp_commit_timing_v1`.
- Links resolve; plan status filled; roadmap row `landed`.
- No version bump, no changelog entry, no build.

## Open risks to watch during implementation

- `input.input_method` is off by default in Locus: users on a default
  config get no IME. The docs say so instead of "Locus has IME".
- Locus 037 left the fcitx5 manual check open; a Locus bug there shows
  up only when Glyph's IME step runs. Not this change's problem.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned 2026-11-02. Landed 2026-11-02: the five files edited as
planned; protocol list checked against Locus `v0.5.28`
`docs/architecture/compositor.md`; render.md also gets a FIFO row with
the hidden-surface barrier timer. No new links; no build, no version
bump.

| Deferred | Why | Where it would go |
|---|---|---|
| Glyph IME support (preedit, commit, cursor rectangle) | Code, not docs | S11 and a later IME step |
| FIFO measurements | Code and a session on Locus | K2 (plan 011) |
