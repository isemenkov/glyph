# Change 390 Implementation Plan — The start check of `make pkg` and the usage line

Change request: `make pkg` fails on `f1e364e` with "the installed glyph
did not start: exit 2", though the installed `glyph` starts.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[workspace.md](../../architecture/workspace.md) and change
[119](119-install.md).

## What happens now

- `docker/arch/pkg.sh` runs `glyph --bogus` and wants exit 2 and a line
  starting with `usage: glyph [--] [FILE`.
- Change [388](388-agents-not-open.md) (`a60b0ab`) put `[--resume ID]`
  into that line. The exit code is right, the pattern no longer matches.

## Scope recap

The check accepts the usage line whatever options it lists.

Out of scope: the usage line, the other checks of `make pkg`, the two
tests that failed in `CI` run 53256540078.

## Sources of truth

- `docker/arch/pkg.sh`, `USAGE` in `crates/glyph/src/main.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Pattern | `^usage: glyph ` | Proves that the program links and starts, which is what the check is for; `crates/glyph/tests/cli.rs` looks for the same text |
| Alternative: add `[--resume ID]` to the pattern | Not taken | Breaks again with the next option |
| Experiment | No | Tooling |
| Version bump | Next patch, untagged | Tooling fix |

## Files created / modified

- `docker/arch/pkg.sh`: the pattern.
- `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The pattern

One phase: the pattern, then version, changelog and status.

## Tests

- The new pattern matches the usage line of today, the old one does not.
- `make lint`.
- `make pkg` once committed: it refuses a tree with changes.

## Definition of done

- `make pkg` ends with the `sudo pacman -U` line.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled.

## Open risks to watch during implementation

- The check after it, for the dependency list, has not run on `f1e364e`.

## Deviations

None.

## Status

Done, but for `make pkg` itself. Landed as 0.14.9 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Running `make pkg` to its end | It builds only a committed tree | Right after the commit |
