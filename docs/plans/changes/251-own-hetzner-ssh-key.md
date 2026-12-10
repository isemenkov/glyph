# Change 251 Implementation Plan — Glyph's own Hetzner SSH key

The `Profile` run 48490387568 failed in `ci/hetzner.sh up`, before any
server existed:

```
hcloud: SSH key not unique (uniqueness_error, ...)
hcloud: SSH Key not found: glyph-ci
```

Hetzner takes each public key once per project, whatever its name.
Querion's `ci/hetzner.sh` started as a copy of Glyph's: it names its key
`querion-ci` but kept Glyph's key material. With that key registered as
`querion-ci` and `glyph-ci` gone from the project, `ensure_resources`
finds no `glyph-ci` and cannot create it. `Mutants` runs the same `up`
and would fail the same way.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md#cloud-runs) and
change [213](213-cloud-ci.md).

## Scope recap

In scope:

- A new ed25519 public key in `SSH_PUBLIC_KEY` of `ci/hetzner.sh`.
- A note in `testing.md` that projects sharing a Hetzner project each
  need their own key material.
- Version bump and changelog.

Out of scope:

- Querion's script: it keeps the old key, which is then its alone.
- Deleting or renaming keys in the Hetzner project.

## Sources of truth

- `gh run view 48490387568 --log-failed` (above).
- `ci/hetzner.sh:15` in Glyph and in Querion: same key material,
  different comment. Locus's differs.
- Querion's `Profile` run 48348652347 (2026-12-09) passed, so its key is
  registered. That it is named `querion-ci` is inferred from its script,
  not read from the Hetzner project.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: a tooling fix | No editor behaviour changes |
| Fix | New key for Glyph | Works on the next run, needs no Hetzner access and leaves Querion working |
| Delete `querion-ci` instead | No | Querion's next run would fail the same way |
| Look the key up by fingerprint and use whatever name it has | No | Glyph would depend on a key another project owns and may delete |
| Private half | Generated in a temporary directory and deleted at once, never printed | As now: nobody logs in, and the firewall drops inbound traffic |
| Test | No new case | The value is a constant; only a real `up` shows that Hetzner accepts it |
| Version bump | Next **patch**, untagged | Tooling fix (`docs/process.md`) |

## Files created / modified

- `ci/hetzner.sh`: `SSH_PUBLIC_KEY`, and its comment on uniqueness.
- `docs/architecture/testing.md`: the SSH key sentence in "Cloud runs".
- `Cargo.toml`, `Cargo.lock`: workspace version (next patch).
- `CHANGELOG.md`, `docs/roadmap.md`, this plan's status.

## Phase A — Replace the key

- Generate the pair, put the public half with the comment
  `glyph-ci-no-private-key` in the script, delete both files.
- Extend the comment above it: Hetzner rejects a key already in the
  project, so a copy of this script needs a new one.

## Phase B — Record

- `testing.md`, version, `cargo update --workspace --offline`,
  changelog, roadmap row, status.

## Tests

- `ssh-keygen -lf` reads the new key; its fingerprint differs from
  Querion's and Locus's.
- `ci/test.sh` and shellcheck over `ci/hetzner.sh` in the container.
- `make lint` (the version moved); full check left to `CI`.
- After landing, a `Profile` run the maintainer approves gets past `up`.

## Definition of done

- Checks above pass, the `Profile` run excepted: it needs the change on
  `master`.
- Version raised one patch, `CHANGELOG.md` `### Fixed` entry,
  `testing.md` and roadmap row updated.

## Open risks to watch during implementation

- If a key named `glyph-ci` with other material appears in the project,
  `up` uses it as is; that works, since the key is never used to log in.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| None | | |

## Status

done (0.13.12, untagged)

| Deferred | Why | Where it would go |
|---|---|---|
| A `Profile` run getting past `up` | Needs the change on `master` and the maintainer's approval | This change, after landing |
