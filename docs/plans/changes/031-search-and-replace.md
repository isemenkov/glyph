# Change 031 Implementation Plan — Search and replace

Step S19 of the [implementation plan](../../implementation-plan.md#phase-2--programming-support).
Regex search over the rope: `/` and `?` with an incremental preview,
`n` / `N`, `*` from the selection, the `/` register for the last
pattern; regex selections `s`, `S`, `K`, `A-K` (moved here from S17 by
change 027); replace in the selections as one transaction with
`:replace`, and `c` / `A-c` so `s` then typing replaces too; every hit of the last search found on a worker over a rope
clone and drawn in the pane, with a count in the status bar.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [core.md](../../architecture/core.md#limits) (whole-file
limit, `ropey` 1 for `regex-cursor`, grapheme helpers),
[editing-model.md](../../architecture/editing-model.md) (cursor model,
select mode, registers, prompt, keymap),
[concurrency.md](../../architecture/concurrency.md) (workers, stale
results by version), [ui.md](../../architecture/ui.md) (`EditorPane`
search hits, status bar, theme), [config.md](../../architecture/config.md#colors)
and changes [022](022-minibuffer-and-commands.md) (prompt, typed
commands), [023](023-clipboard-and-primary-selection.md) (registers,
requests answered by the binary), [027](027-multiple-selections-and-select-mode.md)
(selection commands, deferred regex selections) and
[028](028-motions.md) (`span_motion`, scan bound).

## Scope recap

In scope:

- **Dependency** `regex-cursor` 0.1.5 with its `ropey` feature, in
  `glyph-core` (see Decisions).
- **`glyph-core`, new `search` module** (pure, no threads):
  - `Query::new(pattern) -> Result<Query, SearchError>`: compiles with
    multi-line `^` / `$`, CRLF-aware line anchors, Unicode on, and
    smart case (case-insensitive unless the pattern has an uppercase
    letter). The error carries the regex parser's message.
  - `find_next(text, query, from, bound)` / `find_prev(…)`: the first
    non-empty match starting after / ending before `from`, wrapping
    once around the text end; scans at most `bound` bytes; returns the
    match and whether it wrapped.
  - `find_all(text, query, bound, cap)`: every non-empty match in
    order, at most `cap`, with a flag when the cap was hit.
  - `matches_in(text, query, range)`: matches inside one range, for
    the regex selections and replace.
  - Every match is widened to grapheme boundaries (a regex can match
    the `e` of `e` + U+0301); byte offsets turn into char offsets once.
- **`glyph-editor`, new `search` module** and its commands:
  - `search` (`/`) and `rsearch` (`?`): open a prompt `search:` /
    `rsearch:`; while typing, the selection previews the next / previous
    match from where it was when the prompt opened (documents with
    whole-file features only); an invalid pattern while typing leaves
    the preview where it was. `ret` stores the pattern in `/` and keeps
    the match; `ret` on an empty line searches with the `/` register;
    `esc` / `C-c` restore the selection. The search prompt has its own
    history (`HISTORY_LEN`), `tab` does nothing.
  - `search_next` (`n`) / `search_prev` (`N`): next / previous match of
    the `/` register from the primary cursor, count repeats. Normal
    mode selects the match; select mode **adds** it as a new primary
    range (Helix `extend_search_next`). Wrapping sets the message
    `search wrapped around`; no match sets `no match for <pattern>`.
  - `search_selection_detect_word_boundaries` (`*`): the text of every
    range, regex-escaped, with `\b` added on each side where the range
    starts / ends at a word boundary (word class of change 028), joined
    with `|` into `/`; `search_selection` (`A-*`) the same without
    `\b`. Duplicate range texts appear once. Message `register / set to
    <pattern>`.
  - `change_selection` (`c`) and `change_selection_noyank` (`A-c`):
    delete each range (yanked into the register for `c`, as `d`), then
    insert mode at the gaps, one undo step with the typing that
    follows. With `s`, this is the Helix replace flow (`% s foo ret c
    bar esc`).
  - `select_regex` (`s`), `split_selection` (`S`), `keep_selections`
    (`K`), `remove_selections` (`A-K`): open prompts `select:`,
    `split:`, `keep:`, `remove:` with the same incremental preview; `s`
    turns each range into its matches, `S` into the parts between
    them, `K` / `A-K` keep / drop ranges with a match. No range left:
    the selection stays and the message is `no match for <pattern>`.
    The accepted pattern goes to `/`, as in Helix.
  - Typed command `:replace` / `:s` `<d><regex><d><replacement>[<d>]`
    with any delimiter `<d>` (`\<d>` escapes it): every match inside
    every range replaced, `$1`, `${name}`, `$$` interpolated, one
    transaction (one undo step), ranges mapped through it; message
    `replaced <n>` or `no match for <pattern>`. Read-only documents
    refused as every edit. Whole file: `% :s/a/b/`.
  - `/` becomes a register name (`"/p` pastes the last pattern).
  - Hits: `Editor` keeps the last search's hits for the focused
    document (`Hits { document, version, generation, ranges:
    Arc<[Range]>, capped }`). After any input that leaves them stale
    (new pattern, edit, focus or document change), `take_requests`
    yields one `Request::FindAll { document, version, generation,
    pattern, text: Rope }`; `Editor::search_result(…)` takes the answer
    and drops it unless document, version and generation are current.
    An edit maps the shown hits through its transaction at once (a hit
    the edit touched is dropped), marks them provisional and queues a
    new find-all, so highlights never blink; the answer replaces them.
    Only documents with whole-file features get hits. `esc` in normal
    mode (`normal_mode`) clears them until the next search.
- **`glyph` binary**: `FindAll` runs as a blocking job (`Query::new` +
  `find_all` with `HIT_CAP`), result back through the worker channel.
  At most one runs; a newer request waits and replaces any older
  waiting one (the save pattern of files.md), so typing in a 200 MB
  file never stacks scans. A job kind for the profile counters if
  change 029 has landed.
- **`glyph-ui`**: `EditorPane` draws the hits inside the view (binary
  search on the sorted ranges) under selections; `StatusBar` shows
  `<i>/<n>` when the primary range is a hit, else `<n>` (`<cap>+` when
  capped); `Theme::search_hit`.
- **`glyph-config`**: `[colors] search-hit`, default from Catppuccin
  Mocha, distinct from `selection`; default keymap rows.
- Tests (below) and docs.

Out of scope:

- Project-wide search (`space /`): needs the picker (S23).
- `search.smart-case` / `search.wrap-around` config keys: built-in on;
  deferral table.
- A live preview of `:replace` while typing: deferral table.
- Searching inside the minibuffer, in insert mode, case or regex
  toggles while typing.
- A search history kept across sessions: S29.

## Sources of truth

- `regex-cursor` 0.1.5 docs and source (`engines::meta::Regex`,
  `RopeyCursor`, `Input`), `regex-automata` 0.4 (`util::syntax::Config`,
  `util::interpolate::string`), `regex-syntax` 0.8 (`escape`).
- Helix `helix-term/src/commands.rs` (`search`, `rsearch`,
  `search_next`, `extend_search_next`, `search_selection`,
  `select_regex`, `split_selection`, `keep_selections`,
  `remove_selections`), `helix-core/src/selection.rs`
  (`select_on_matches`, `split_on_matches`, `keep_or_remove_matches`),
  `helix-term/src/ui/mod.rs` (`regex_prompt`, incremental preview) and
  `keymap/default.rs`, for comparison only: Helix is MPL-2.0 and Glyph
  MIT-only (change [018](018-mit-only-license.md)); behaviour is
  reimplemented, test cases are our own tables.
- Existing code: `glyph_editor::{prompt, typed, register, select,
  commands::{motion, span_motion}, motion}` and their scan bound,
  `Editor::{take_requests, paste_result}` (request / answer pattern),
  `glyph::workers`, `glyph_ui::{pane, status_bar}`,
  `glyph_config::Colors`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Regex engine | `regex-cursor` 0.1.5 (`ropey` feature), declared in `[workspace.dependencies]`, used by `glyph-core` only | Searches the rope's chunks without a copy; MIT OR Apache-2.0; needs `ropey` 1.6, which core.md chose for it. A `String` copy per search is O(n) per `n`; feeding `regex-automata` chunk by chunk needs a reverse search for match starts. Risk: last release 2025-02, called a prototype by its author; one module wraps it so a switch touches `search.rs` alone |
| New packages | `regex-cursor`, `regex-automata` 0.4; `regex-syntax` 0.8.11, `memchr` 2.8 and `log` already in `Cargo.lock` | `cargo deny` checked in Phase A; why recorded in workspace.md |
| Module split | Pure search in `glyph-core::search` (rope level); commands and state in `glyph-editor::search` | The binary's worker needs `find_all` without `glyph-editor` state; core already owns the rope and grapheme helpers |
| Regex syntax | Multi-line, CRLF-aware anchors, Unicode, smart case | Helix defaults; `$` must not stop before the `\r` of `\r\n` |
| Empty matches | Skipped by search, `s`, `K`, `A-K`, replace; `S` still splits on them only if non-empty | An empty match cannot be a selection in normal mode's cursor model; `^` searches would loop |
| Match boundaries | Widened to grapheme boundaries | Keeps every range on boundaries (the property test's rule) |
| `n` in select mode | Adds the match as a new primary range | Helix; this is how multiple matches are collected. Not the `cursor::extend` path of change 027, which is for motions |
| Wrap | Wrap once, message `search wrapped around` | Helix default; the message says why the view jumped back |
| Scan bound | UI-thread scans (`n`, `N`, preview, `s`/`S`/`K`/`A-K`, replace) stop after `WHOLE_FILE_LIMIT` bytes; a regex selection or replace over more selected text is refused with `selection too large to search` | Same 0.5 s worst case as change 028's finds; a 1 GB `%` then `s` would otherwise block the UI for seconds |
| Incremental preview | Only for documents with whole-file features | A miss per keystroke on a 1 GB file costs the full bound each time |
| Find-all | Blocking job over a rope clone, tagged with document, version and a generation; stale answers dropped; one job running, the newest request waiting in place of older ones; `HIT_CAP` = 100 000 | concurrency.md: results carry the version. A generation drops an old pattern's answer at the same version. One running job bounds CPU while typing in a large file (each scan up to about 0.5 s at 256 MiB); the cap bounds memory (16 B per hit) and time on dense patterns |
| Hits after an edit | Mapped through the transaction at once, touched hits dropped, marked provisional until the new answer replaces them | No blink on every keystroke; `Transaction` mapping exists (core.md). A new match the edit created shows when the answer comes; the status count shows `…` while provisional |
| Backward search | `find_prev` returns the last match of forward iteration that ends at or before the cursor, scanning windows that start at line starts and double backwards (64 KiB first) until a hit or the bound | Same matches as forward search (Helix scans from the text start, O(cursor) per `N`); geometric windows keep `N` near the cursor fast and the total cost within twice the scanned span. Differs from whole-prefix iteration only for a multi-line match crossing a window's first line, which the later wider window then finds; pinned by a property test |
| `*` | `\b` where the range starts / ends at a word boundary, plain `A-*` without | Newer Helix default; `*` on `foo` should not stop in `foobar`, while `*` on `oo` inside `foo` still works |
| `c` / `A-c` | Added: delete the ranges (yank for `c`), insert mode, one undo step with the typing | Makes `s` a replace tool (Helix flow); built from `delete_selection` and `insert_mode`, so little new code |
| Clearing hits | `esc` in normal mode clears them until the next search | Hits drawn forever after one search are noise; no new key needed. Changes what `esc` does in normal mode only when hits are shown (before: nothing) |
| Replace syntax | `:replace` / `:s` with a delimiter, `$n` / `${name}` / `$$` through `regex-automata`'s `interpolate::string` | Replace with capture groups in one step, also with multiple selections; the typed-command table takes it as is. Helix has no replace (it uses `s` then `c`, and Glyph has no `c` yet) |
| `/` register | Holds the last pattern; written by `/`, `?`, `*`, `s`, `S`, `K`, `A-K`; `is_register('/')` | Helix; lets `n` work after `*` and `s`; `"/p` pastes it |
| Status bar count | `<i>/<n>` when the primary range equals a hit, else `<n>`; `<cap>+` when capped; nothing without hits | Answers "how many" without a command; binary search over the hits |
| Color | `[colors] search-hit`, default a Mocha color picked in Phase D, drawn under selections | Must stay visible next to `selection`; config.md lists every color key |
| Keys | `/ ? n N * A-* s S K A-K c A-c` in `[normal]`; `[select]` inherits | Helix defaults; none bound today |
| Version | Patch, untagged: the next free patch after changes 029 and 030 (0.1.28 if both land first as 0.1.26 and 0.1.27), recorded in Deviations otherwise | New commands, keys, a typed command, a register and a config key, backwards compatible; `esc` clearing hits changes nothing that existed before |
| Mutation testing | Diff run over `glyph-core` and `glyph-editor` (new modules), only when the maintainer asks | process.md: runs only on request |

## Files created / modified

Created:

- `crates/glyph-core/src/search.rs`
- `crates/glyph-editor/src/search.rs`
- `crates/glyph-editor/tests/search.rs`
- `docs/plans/changes/031-search-and-replace.md` (this file)
- `crates/glyph/src/find.rs`, `crates/glyph-bench/benches/search.rs`

Modified:

- `Cargo.toml` (version, `regex-cursor`), `Cargo.lock`,
  `crates/glyph-core/Cargo.toml`, `crates/glyph-core/src/lib.rs`
- `crates/glyph-editor/src/`: `editor.rs` (search state, hits,
  `search_result`, requests, prompt dispatch), `prompt.rs`
  (`PromptKind::Search { … }`, search history), `register.rs` (`/`),
  `request.rs` (`FindAll`), `typed.rs` (`:replace`), `commands.rs`
  (`normal_mode` clearing hits, `change_selection`, builtin list),
  `error.rs` (messages),
  `lib.rs`
- tests in `crates/glyph-editor/tests/` (`commands.rs` property test,
  `prompt.rs`, `registers.rs`, `keymap.rs`)
- `crates/glyph/src/app.rs`, `workers.rs` (job), `profile.rs` (job
  kind, if change 029 landed), `config_files.rs` / theme conversion
- `crates/glyph-ui/src/pane.rs`, `status_bar.rs`, theme
- `crates/glyph-config/src/config.rs` (`search-hit`),
  `default_keymap.toml`
- `crates/glyph-bench` (a search bench target, see Tests)
- `docs/architecture/core.md`, `editing-model.md`, `concurrency.md`,
  `ui.md`, `config.md`, `testing.md`, `workspace.md`;
  `docs/roadmap.md`; `CHANGELOG.md`

## Phase A — Dependency and core search

`regex-cursor` in the workspace; `make deny`. `glyph_core::search`:
`Query` (smart case, syntax config, error), `find_next` / `find_prev`
with wrap and bound, `find_all` with cap, `matches_in`, grapheme
widening, byte → char conversion. Unit tests.

## Phase B — Search commands

`/` register; `PromptKind::Search` with its history and preview (the
selection at open kept for `esc`); `search`, `rsearch`, `search_next`,
`search_prev` (normal selects, select adds), `*` with word
boundaries and `A-*`; the preview scrolls the view to the match and
back on `esc`; messages.

## Phase C — Regex selections and replace

`select_regex`, `split_selection`, `keep_selections`,
`remove_selections` through the same prompt and preview; the size
refusal; `:replace` / `:s` parser (delimiter, escapes) and the one
transaction; `change_selection` / `_noyank`.

## Phase D — Hits on a worker

`Hits` and generation in `Editor`, `Request::FindAll`,
`search_result`, `esc` clearing, hits mapped through edits and marked
provisional; the binary's job with one running and the newest
waiting; pane drawing, status bar count, `search-hit` color; measure
find-all on 1 MB and 100 MB while typing.

## Phase E — Keymap and docs

Default rows and keymap tests; architecture files, CHANGELOG, roadmap
row, plan status.

## Tests

- `glyph_core::search` unit tables: smart case both ways, Unicode
  classes, `^` / `$` on LF, CRLF and lone-CR lines, invalid patterns;
  next / previous from inside, before and after matches, at both text
  ends, wrapping and its flag, no match, the bound (a parameter) cut
  short; empty matches skipped; matches widened over `e` + U+0301, a
  ZWJ emoji and `\r\n`; matches across rope chunks (ropey
  `small_chunks` in dev, as the existing core tests); `find_all` order,
  cap and flag; `matches_in` at range edges. `proptest`: `find_all`
  equals `regex` over the text as a `String` for random literal
  patterns, widened to boundaries; `find_prev` with a small first
  window equals the last whole-prefix match for random single-line
  and multi-line patterns.
- `tests/search.rs` (key level): `/foo ret` selects the match, `n`
  `N`, `3n`, wrap message, no match message, `?`; preview while typing
  and `esc` restoring; an invalid pattern while typing and on `ret`
  (error message, selection kept); empty `ret` using `/`; search
  history apart from the `:` history; `*` on one and several ranges
  with regex characters, a whole word (`\b` added), part of a word
  (none), duplicates once; `A-*` plain; `c` and `A-c` on one and
  several ranges, the register, one undo step with the typed text,
  `% s foo ret c bar esc`; select mode `n` adding ranges; `s` on one and
  several ranges, `S` with leading / trailing / adjacent separators,
  `K`, `A-K`, nothing left; the size refusal with a small bound;
  `:s/a/b/`, `:s#a/b#c#`, `\/` inside, `$1`, `${name}`, `$$`, no
  closing delimiter, a bad pattern, one undo step, a read-only
  document, several ranges, `% :s`; `"/p`; hits requested after a
  search, an edit, a focus change; hits mapped through an edit before
  and after them, one inside dropped, provisional until the answer;
  a stale version, an old generation and a closed document dropped;
  `esc` clearing; no request for a document without whole-file
  features.
- Property test (`tests/commands.rs`): `n`, `N`, `*` and the regex
  selections with random literal patterns join the command set; every
  range stays on grapheme boundaries and in its mode's cursor model.
- `glyph-ui` snapshots: hits under selections, partly visible hits,
  the status count (`2/5`, `5`, `100000+`).
- `glyph-config`: `search-hit` parsed, wrong type with line; the
  default keymap resolves the new names, select inherits them.
- `glyph` binary: the `FindAll` job returns the hits for a version;
  a second request while one runs waits, a third replaces the second.
- Bench (`make bench`, not in `make ci`): `find_next` miss and
  `find_all` on 1 MB / 100 MB text, numbers into core.md.

## Definition of done

- Every command, key and the typed command above work in normal and
  select mode; insert mode unchanged.
- `cargo deny` passes with the new packages; why recorded in
  workspace.md.
- `make ci` green; incremental cache cleared.
- Version (next free patch, see Decisions) in `Cargo.toml`;
  `CHANGELOG.md` section `## [0.1.x] - YYYY-MM-DD (untagged)` with
  Added (search, `n` / `N` / `*` / `A-*`, regex selections, `c` /
  `A-c`, `:replace`, the `/` register, hits and count, `search-hit`)
  and Changed (`esc` in normal
  mode clears search hits).
- core.md (search, bench numbers), editing-model.md (commands,
  registers, prompt kinds, typed commands, keymap), concurrency.md
  (find-all job), ui.md (hits, count), config.md (`search-hit`),
  testing.md rows, workspace.md (dependency), roadmap row updated;
  plan status filled.

## Open risks to watch during implementation

- `regex-cursor` is a prototype: check its `ropey` cursor on chunk
  boundaries inside multi-byte chars and its reverse search (`?`,
  match starts) early in Phase A; a wrong result means falling back to
  `regex-automata` with an own cursor, recorded in Deviations.
- Backward windows: a match that starts before a window but is cut
  by its start can be found shorter inside it; accept a hit only when
  it starts after the window's first line, else widen. The property
  test against whole-prefix iteration must hold.
- The incremental preview must not pile up undo seals or sticky-column
  state, and `esc` must restore the exact selection, also with several
  views on the document.
- Provisional hits can be wrong for up to one scan (a new match not
  shown, a hit the edit broke shown until the answer); the count shows
  `…` meanwhile so it never states a wrong number.
- `c` in insert mode afterwards must join one undo step with the
  deletion (the seal rules of change 007), also for several ranges.
- `S` with matches at range edges and `s` with overlapping matches
  across range edges: compare with Helix and record differences.
- Capture group names in `${name}` must resolve through the regex's
  group info, not by position.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| New packages `regex-cursor`, `regex-automata`; `regex-syntax` already in the lock | `regex-syntax` 0.8.11 also declared directly in `glyph-core` (no new package); `aho-corasick` 1.1.5 comes in with `regex-automata` | The parsed pattern gives smart case without counting `\W` or `\p{Greek}` as uppercase, its error kinds give one-line messages, and it has `escape`; `regex-cursor`'s own build error type is private |
| `Hits { document, version, generation, ranges, capped }` | `Hits` without `generation`, plus `provisional`; the editor keeps the last request (document, version, pattern, generation) and every request takes a new generation | Only the answer to the last request is wanted; a hit set needs no generation once taken |
| `find_prev` property test: equal to whole-prefix iteration for single-line and multi-line patterns | Equal for single-line literals; for literals across lines the test checks a real match before the cursor is found exactly when one exists | A wider window does not always restore the prefix iteration's choice: in `a\na\na\na\na` iteration from the start takes `[0,3)`, `[4,7)`, while a window from the second line takes `[2,5)`, `[6,9)`, and `[6,9)` starts past that window's first line. Both are real matches before the cursor; for `N` the nearer one is at least as useful |
| Every match widened to grapheme boundaries | Replace (`:s`) replaces the exact match, not widened | Widening would delete what the pattern did not match (the accent after a replaced `e`); the edits need no boundaries, the ranges are snapped after |
| Matches become ranges as found | A match of one grapheme becomes the mode's cursor there (`cursor::place`), for searches, `s` / `S` results and replaced ranges | A match of a lone line break would be a block on the break of a line with content, outside the cursor model (found by the property test) |
| `S` / `s` at range edges: compare with Helix | The text around a range counts for `^`, `$` and `\b` (an input span); Helix slices the range, so its `^` matches at every range start | `s` inside a range then matches what `/` matches there |
| Labels `search:`, `rsearch:`, … | `search: `, `rsearch: `, `select: `, `split: `, `keep: `, `remove: ` | The minibuffer draws the input right after the label |
| `:replace` syntax as planned | An empty pattern takes the `/` register; a missing second delimiter (`:s/a`) or text after the third is an error; `\<d>` is unescaped in both parts, other backslashes are kept | Vim's `:s//x/`; `:s/a` deleting every `a` would surprise more than an error |
| `typed` parser unchanged | `TypedCommand::delimited`: the argument of `replace` / `s` may follow the name with no space (`:s/a/b/`) | The `name argument` split needs a space; `:s/a/b/` is the planned form |
| Preview kept for the prompt's life | The selection is put back and previews run only while the mode and the document's version are the ones the prompt found | A command run from outside while the prompt is open (only possible through `Editor::run`) or a reload must not get a selection from another mode or text (found by the property test) |
| Bound as a constant | `Editor::scan_limit` / `set_scan_limit` (default `WHOLE_FILE_LIMIT`) | The size refusal is tested with a small bound |
| The job in `workers.rs`, a job kind in `profile.rs` if change 029 landed | `crates/glyph/src/find.rs` with `FindJob` and `Finder`; `workers.rs` unchanged; no profile kind | The queue is search's own, as `disk.rs` is the saves'; change 029 has not landed |
| Key-level tests also in `prompt.rs` and `registers.rs` | All in `tests/search.rs`; `keymap.rs` and the property test in `commands.rs` updated | One file for the change's key-level tests |
| Bench numbers as the slower median of two runs | One run | The numbers are far inside their budget except `?` near the limit, which is recorded |
| Version: next free patch after changes 029 and 030 | 0.1.26 | Neither has landed: 029's planned 0.1.26 and 030's 0.1.25 need new numbers when they land |

## Status

Planned 2026-11-05, approved 2026-11-05. Implemented 2026-11-05:
`glyph_core::search` over `regex-cursor` (checked early on chunk edges
inside multi-byte chars and on match starts: unit tables and the
`find_all` property test over `small_chunks` ropes pass, so no
fallback to `regex-automata` was needed); `glyph_editor::search` with
ten commands, the pattern prompts and preview, `c` / `A-c`, `:replace`,
the `/` register and the hits; the binary's find-all job; pane hits,
status bar count and `search-hit`. `make ci` green (813 tests, `cargo
deny` ok); search bench in core.md.

| Deferred | Why | Where it would go |
|---|---|---|
| Project-wide search | Needs the picker | S23 |
| `search.smart-case`, `search.wrap-around` keys | Built-in defaults suffice for now | A follow-up change when asked |
| Live preview of `:replace` | Needs a preview transaction undone on `esc`; `s` + `c` already shows the result as you type | A follow-up change when asked |
| Search history across sessions | Sessions | S29 |
| Escapes such as `\n` in the `:s` replacement | Not planned; the replacement is literal apart from `$` groups | A follow-up change when asked |
| Hits and preview drawn on Locus | Checked through scene snapshots only, no session with a window here | By hand, with the next Locus check |
| Diff mutation run over `glyph-core` and `glyph-editor` | Only when the maintainer asks | `make mutants ARGS="--in-diff mutants.diff"` |
