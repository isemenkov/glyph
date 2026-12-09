# Change 248 Implementation Plan — code map

Phase H of the refactor program in change
[239](239-refactor-program.md#phase-h--code-map): a new reader learns
where a feature lives only by grepping. Add
`docs/architecture/code-map.md`: for each feature family, its files in
each crate and the request/outcome domain it uses. Docs-only.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on changes 240–247 (the layout it describes) and
[architecture/README.md](../../architecture/README.md).

## Scope recap

In scope: `code-map.md`; links from `docs/architecture/README.md` and
the docs index line of `CLAUDE.md`; a rule in `docs/process.md` that a
change moving or adding a feature's files updates the map.

Out of scope: per-function documentation, generated maps, code changes.

## Sources of truth

- The tree after change 247 lands; `lib.rs`/`main.rs` `mod` lines;
  `request/` and `outcome/` domains from change 245.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: docs | No code |
| Shape | One table per family (git, LSP, files, search, syntax, remote, session, UI, editing, panels, rendering): rows per crate with folder or files, the `Request`/`Outcome` domain, and the architecture topic file | Answers "where do I change X" in one look |
| Granularity | Folders and top-level files, not every function | Stays true across small changes |
| Keeping it true | `docs/process.md`: a change that adds, moves or removes a feature's files updates `code-map.md` in the same change; `CLAUDE.md` copy gets the same line | Program definition of done in 239 |
| Version bump | None: Markdown only | `process.md` versioning |

## Files created / modified

- Created: `docs/architecture/code-map.md`.
- Modified: `docs/architecture/README.md`, `docs/process.md`,
  `CLAUDE.md`, `docs/roadmap.md` (rows of 248 and 239).

## Phase A — map, links, rule

## Tests

None (Markdown). Every relative link checked to resolve; every path in
the map checked to exist (`ls`).

## Definition of done

- `code-map.md` matches the tree; linked from the architecture index
  and `CLAUDE.md`.
- The rule is in `process.md` and `CLAUDE.md`.
- Roadmap: 248 done; 239 done with all phases listed.

## Open risks to watch during implementation

- Changes landing between 247 and 248 move files: map written from the
  tree at implementation time.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

planned

| Deferred | Why | Where it would go |
|---|---|---|
| A CI check that map paths exist | Small script, but a tooling change with its own bump | A follow-up if the map drifts |
