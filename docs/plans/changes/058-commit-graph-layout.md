# Change 058 Implementation Plan — Commit graph layout (S44)

The pure part of the git log ([059](059-git-log-view.md)): reading
commits from `git log` output and laying them out as a graph. Given
commits in order with their parents, it gives each row the lane of its
dot and the line segments that cross the row, lane to lane, with a
color per branch. It works batch by batch, so the view can load while
scrolling, and follows the hierarchy rules the maintainer agreed:
the current branch's first-parent chain straight in lane 0, first
parents keep the lane, one color per branch, free lanes reused, long
lines cut with arrows, at most 12 lanes. Part of the experiment
`git_log`, though as pure code it has no switch of its own.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [055](055-phase-5-git.md), [056](056-git-backend.md)
(`glyph-git`).

## Scope recap

In scope (all in `glyph-git`, pure):

- **Log args and parser** (`log.rs`): args for `git log --topo-order
  -z --format=%H%x1f%P%x1f%D%x1f%an%x1f%at%x1f%s` over `--all` or one
  ref, with `--date-order` as the other order; a streaming parser,
  split at any byte, into `Commit { id, parents, refs, author, time,
  subject }`. `refs` parsed from `%D` into `Ref { kind: Head | Local |
  Remote | Tag, name }` (`HEAD -> master` marks the current branch).
- **Layout** (`graph.rs`): `Graph::new(head_chain)` and
  `Graph::push(&[Commit]) -> Vec<Row>`, `Row { lane, kind: Normal |
  Merge | Head, segments: Vec<Segment>, cut: Vec<Cut> }`, `Segment {
  from_lane, to_lane, color, half: Top | Bottom | Through }` meaning
  the line from the top or to the bottom of the row through its middle.
  The renderer draws straight segments for equal lanes and an S-curve
  otherwise. Rules:
  1. Lanes hold the id of the commit each one waits for. A commit takes
     the leftmost lane waiting for it; other lanes waiting for it merge
     into it (bottom-to-middle curves) and free.
  2. Its first parent takes over its lane; each other parent takes the
     lane already waiting for it, else the leftmost free lane, else a
     new one on the right (fork curves from the middle).
  3. Lane 0 is reserved for the first-parent chain of HEAD
     (`head_chain`: ids from `git rev-list --first-parent HEAD`, read
     as a stream with the log; the set grows batch by batch). A commit
     of the chain always lands in lane 0.
  4. A lane's color index is fixed when the lane starts at a tip:
     index 0 for the branch HEAD points to, else a stable hash of the
     first local branch name, else of the first ref, else the lane
     number; it is kept down the first-parent line. Colors are
     indices into 8 theme colors (059).
  5. **Cut lines**: a lane with no commit for 64 rows (`CUT_ROWS`) is
     cut: a `Cut::Down` arrow in the row it leaves and a `Cut::Up`
     arrow 2 rows above where its commit comes; the lane is freed in
     between. **Lane cap**: past 12 lanes (`LANE_CAP`), new lanes are
     cut at once the same way, so no row is wider than 12 lanes.
  6. A parent never in the output (shallow clone, filtered history)
     ends its line with `Cut::Fade` after the last row.
- **Ancestry** for the highlight: `Graph::ancestors(row) -> RowSet`
  over the rows loaded so far (first-parent and all parents), used by
  059 to dim other lines.
- **Docs**: `docs/architecture/git.md` (log format, layout rules),
  roadmap, changelog.

Out of scope:

- Running `git`, drawing, the view (059).
- Date order as default; topological is the default (agreed).
- Graph of a filtered path (`git log -- path`).

## Sources of truth

- `git-log(1)` (`--topo-order`, `--date-order`, `-z`, `%D`,
  `--first-parent`), `git-rev-list(1)`.
- Prior art: `git log --graph` lane rules, PhpStorm log (straight
  first-parent chain, long edges cut with arrows), the `git-graph`
  crate's layout description (read only, not a dependency).

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Order | `--topo-order` default, `--date-order` other | Agreed; a branch's commits stay together, fewer crossings |
| HEAD chain in lane 0 | From a parallel `git rev-list --first-parent HEAD` stream | `git log` order alone does not keep the trunk left; one extra cheap stream does |
| Cut rule | 64 rows without a commit, 12 lanes at most | Keeps old long-lived branches from turning into walls of parallel lines; both are constants, tuned in 059 by use |
| Colors | Stable index from the ref name, HEAD's branch 0 | Same branch keeps its color across refreshes |
| Separator | `%x1f` fields, `-z` records | Subjects can hold any text but NUL and unit separator are not in commit subjects in practice; a record with fewer fields is skipped and logged |
| Experiment | Part of `git_log` (059); no switch here | Pure code runs only when 059's view does |
| Version bump | Patch, `0.3.10`, untagged | Internal, nothing visible |

## Files created / modified

Created:

- `crates/glyph-git/src/log.rs`, `src/graph.rs`
- `docs/plans/changes/058-commit-graph-layout.md` (this file)

Modified:

- `crates/glyph-git/src/lib.rs`
- `Cargo.toml` (version), `Cargo.lock`
- `docs/architecture/git.md`, `docs/roadmap.md`, `CHANGELOG.md`

## Phase A — Log parsing

1. Args, streaming parser, refs parsing.

## Phase B — Layout

1. Lanes, merges, forks, lane 0 chain.
2. Colors, cuts, lane cap, fades.
3. Ancestry set.

## Tests

- Parser: every field, refs of each kind, `HEAD -> x`, detached HEAD,
  empty subject, a record split at every byte (property).
- Layout examples as small tables (id, parents → lane, segments):
  linear history; fork and merge; octopus merge; two roots; an
  unmerged branch; a merge whose second parent is far down (cut);
  13 parallel branches (cap); missing parent (fade).
- Properties over random DAGs in topological order:
  - every parent edge is drawn: following segments row by row from a
    commit's dot reaches each parent's dot, or a cut pair joins them;
  - no two dots and no two through-segments share a lane in a row;
  - every commit of `head_chain` is in lane 0;
  - no row uses more than `LANE_CAP` lanes;
  - pushing the commits in any split into batches gives the same rows.
- Bench: 1 000 000 commits of a generated history laid out; time and
  memory recorded in `git.md`.
- `make ci`.

## Definition of done

- Rules and properties hold; bench recorded.
- Version `0.3.10`, `CHANGELOG.md` `## [0.3.10] - <date> (untagged)`
  under **Added**: commit graph layout for the upcoming git log.
- `git.md` updated, roadmap row and plan status filled, `make ci`
  passes.

## Open risks to watch during implementation

- Rule 3 with a HEAD chain commit appearing after a lane already
  waits for it elsewhere: the lane must move to 0 with a curve; covered
  by the "every parent edge" property.
- Memory per row on 1M commits: segments stored per row could reach
  hundreds of MB; if the bench shows it, store lanes per row and derive
  segments when drawn.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| Version `0.3.10` | `0.4.12` | Changes up to 0.4.11 landed after this plan was written; the next patch (maintainer, 2026-11-13) |
| `push` returns the rows of its commits | `push` holds the last `UP_ROWS` (2) rows back; new `finish()` returns them with fades | The `Up` arrow 2 rows above a commit and the fade after the last row are only known later; returned rows stay final (maintainer: "make the best") |
| `Row { lane, kind, segments, cut }` | Also `color`; `cuts`; `Segment` and `Cut` carry an `Edge` | The dot needs a color; a lane can carry edges of several children after a join, so rows alone cannot tell which lines to dim; `RowSet::contains_edge` answers exactly (maintainer: "make the best") |
| `head_chain` set kept and grown | Only used until the chain's first commit lands in lane 0, then dropped; lane 0 then follows first parents | Equivalent in both orders (a child always comes before its parent), and no set of the whole chain is kept |
| Lane cap: new lanes cut at once | Forks are; a dot with no free lane frees one by cutting the line of the row above with the fewest edges ending there that waited longest (never the trunk) | A dot cannot be cut; the plan left this case open |
| — | A fork toward a commit a cut line already waits for is cut at once; a cut line comes back in the commit's row when no lane is free in the 2 rows above; free lanes avoid one under a cut arrow | Cases the plan left open |
| — | `--no-show-signature --no-color --decorate=full`, `--exclude=refs/stash`, `--end-of-options <ref>` in the log args; refs outside heads, remotes and tags dropped | `log.showSignature` would add lines; full names tell `origin/x` from a local `feature/x`; the stash is not a branch; a ref starting with `-` stays a ref |
| Skipped records logged | Counted (`LogReader::skipped`); the caller (059) logs | `glyph-git` runs nothing and has no logger |
| `IdReader` not named | `IdReader` for the `rev-list` stream | The chain is read as a stream with the log |
| Bench location not named | `glyph-bench` target `git_graph`; `glyph-bench` depends on `glyph-git` | All benches live there |
| Color index from the hash or lane number | 0 only for the trunk and `HEAD`, others 1 to 7 | `HEAD`'s branch keeps a color no other branch takes |

## Status

Planned 2026-11-07. Implemented 2026-11-13: `log.rs` (args, streaming
parser, refs, `IdReader`), `graph.rs` (lanes, trunk, colors, cuts, cap,
fades, ancestry with edges), examples and properties over random
histories (every edge traced to its parent, trunk in lane 0, cap,
batch splits, ancestry), the `git_graph` bench (1 000 000 commits in
0.84 s, rows 128.5 MiB); `make ci` passes (1956 tests; one run of
the pre-existing `a_hung_formatter_and_its_child_are_killed` failed
under load and passed on rerun). Version 0.4.12, untagged.

| Deferred | Why | Where it would go |
|---|---|---|
| Graph of one path's history | Not asked for | Later change if asked |
