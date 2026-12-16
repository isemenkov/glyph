# Change 291 Implementation Plan — Check that code-map paths exist

A script checks that every file and folder path named in
`docs/architecture/code-map.md` exists, and `CI` runs it, so the map
cannot drift after moves and renames.

Deferred in change [248](248-code-map.md). Roadmap row:
[roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md) (cloud runs) and
`docker/ci.sh`.

## Scope recap

- `ci/code-map-paths.sh`: reads the map's tables; each backticked path
  in a crate's row is resolved against that crate's `src/` (or the path
  as written when it starts at the repository root); names that are
  not paths (types, functions with `::` or `()`) are skipped.
- Missing paths are listed and the script fails. `docker/ci.sh --check`
  runs it after formatting.
- The map is corrected where the script finds drift.

Out of scope: checking other docs' paths.

## Sources of truth

- `docs/architecture/code-map.md` table layout.
- `docker/ci.sh`, other `ci/*.sh` scripts for style.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Kind | Tooling | Keeps a doc true |
| Where it runs | `CI` (`docker/ci.sh --check`) | The full check is CI's; locally `ci/code-map-paths.sh` alone |
| Language | Shell, as the other `ci/` scripts | No new tool |
| Version | Next patch, untagged | Tooling |

## Files created / modified

- `ci/code-map-paths.sh` (new), `docker/ci.sh`;
  `docs/architecture/code-map.md` if drift is found.
- `docs/architecture/testing.md`; `docs/roadmap.md`, `CHANGELOG.md`,
  `Cargo.toml`, `Cargo.lock`.

## Phase A — Script

Script with a self-test on a temp map; CI step.

## Tests

- The script passes on the corrected map; a renamed path makes it fail
  naming the path.
- `docker compose run --rm dev ci/code-map-paths.sh`. CI script change:
  the `CI` workflow is the check.

## Definition of done

- The script runs in `CI` and passes.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged;
  roadmap row and status filled; `CI` green.

## Open risks to watch during implementation

- Paths written relative to a folder named earlier in the same cell
  (`panels/dock.rs` after `panels.rs`); the resolver tries the crate's
  `src/` and the cell's folder.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Self-test on a temp map | In `ci/test.sh`, as the other `ci/` scripts' tests, on a temp tree and map, plus a check of this repo's map | `ci/test.sh` already runs every CI script's tests |
| Names that are not paths skipped by `::` or `()` | A path is a backticked name ending in an extension or `/`; a `<placeholder>` and what follows it are cut | Covers types, functions, keys and `[sections]` with one rule |
| The map corrected for drift | No drift found; the Session row's `config.toml` (the user's file, not a source path) became "the user's settings file" | It was the only name the check could not resolve |

## Status

Done in 0.13.38 (untagged). The script passes on the map; the tests
show a renamed path fails naming its line, crate and path. Full check
left to `CI`.

| Deferred | Why | Where it would go |
|---|---|---|
