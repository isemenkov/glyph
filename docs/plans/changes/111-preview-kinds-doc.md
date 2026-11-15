# Change 111 Implementation Plan — Picker kinds without previews, in the docs

The Preview entry of `editing-model.md` says every picker kind has
previews "all but projects and code actions". `PickerKind::previews()`
also leaves out the branch and tag picker (`Refs`, change
[059](059-git-log-view.md)) and the remote picker (`Remotes`, change
[070](070-git-branches.md)). Found while landing change
[110](110-outline-centered-picker.md); the maintainer asked for a plan
to fix the doc.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#pickers).

## Scope recap

In scope: the parenthesis of the Preview entry in
`docs/architecture/editing-model.md` names the four kinds without
previews: projects, code actions, branches and tags, remotes.

Out of scope: any code change; which kinds have previews; other
wording of the Preview entry.

## Sources of truth

- `crates/glyph-editor/src/picker/action.rs`: `PickerKind::previews()`
  (`Projects`, `CodeActions`, `Refs { .. }`, `Remotes { .. }` give
  false) and its test `marks_and_previews_per_kind`.
- `docs/architecture/git.md`: the remote picker already reads "no
  preview".

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Fix the doc, not the code | Doc names the four kinds | The code is the intended behaviour: refs and remotes rows are names with no file place to show; the doc fell behind 059 and 070 |
| Wording | "(all but projects, code actions, branches and tags, and remotes)" | The names users see, as the parenthesis already uses |
| Version | No bump, no changelog | Docs-only change (Markdown alone) |

## Files created / modified

| File | Change |
|---|---|
| `docs/architecture/editing-model.md` | Preview entry's list of kinds without previews |
| `docs/roadmap.md`, this plan | Row, status |

## Phases

## Phase A — Doc

Edit the parenthesis; check its relative links still resolve (none
added).

## Tests

None: Markdown alone, no build (`docs/process.md` check table).

## Definition of done

- The Preview entry names the four kinds that `previews()` leaves out.
- Roadmap row and this plan's status filled. No version or changelog
  line (docs-only).

## Open risks to watch during implementation

- Other docs listing kinds with or without previews; fixed in this
  change if they contradict `previews()`, recorded under Deviations.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| — | — | — |

## Status

Done. The Preview entry names the four kinds without previews; the
paragraph was rewrapped. The other docs that mention previews per kind
(`git.md` remote picker, the refs picker entry in `editing-model.md`)
already agree with `previews()`. No build (Markdown alone).

| Deferred | Why | Where |
|---|---|---|
| — | — | — |
