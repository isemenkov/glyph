# Search, picker, grammars and LSP crates

Written 2026-11-01. Crate choices for phase 2 that the earlier research
leaves open. Versions checked on crates.io the same day.

## License check first

`deny.toml` allows MIT, Apache-2.0, BSD, ISC, Zlib and Unicode-3.0. It
does **not** allow `MPL-2.0`. Several Helix-origin crates are MPL-2.0:

| Crate / source | License |
|---|---|
| `nucleo`, `nucleo-matcher` | MPL-2.0 |
| Helix's `runtime/queries/*.scm` | MPL-2.0 (Helix repository license) |
| `helix-lsp-types` | MIT (fork of `lsp-types`) |
| `regex-cursor` | MIT OR Apache-2.0 |

MPL-2.0 is file-level copyleft: using the crate unchanged is fine for a
MIT/Apache project; copying query files into the repository means
those files stay MPL-2.0 and must say so. Allowing it is a decision
for the first plan that needs it.

## Regex search over the rope (search and replace is a Must)

The `regex` crate needs a contiguous `&str`. A rope has chunks.

| Option | Notes |
|---|---|
| Convert to `String` per search | Simple; O(n) copy per search; fine to a few MB, bad for 100 MB |
| `regex-cursor` 0.1.5 (2025-02-26) | Fork of `regex-automata` that searches chunked input; has a `ropey` feature (`RopeyCursor`, needs ropey `^1.6.1`). Used by Helix. Described by its author as a prototype |
| `regex-automata` hybrid/DFA fed chunk by chunk | Supported upstream; finds match ends, start needs a reverse search; more code |

Proposal: `regex-cursor`, searched on a worker over a rope clone for
"find all", on the UI thread for "next match" from the cursor. This
ties the `ropey` 1 vs 2 decision: with ropey 2, `regex-cursor` needs a
custom cursor (its trait is small) or an update upstream.

## Fuzzy picker

| Option | Notes |
|---|---|
| `nucleo` | Background thread pool (rayon, parking_lot), streaming injector, used by Helix. MPL-2.0. Its own threads conflict with "workers are the `smol` pool" |
| `nucleo-matcher` 0.3.1 (2024-02-20) | Just the matcher, no threads, MPL-2.0. Docs warn calling it in a UI loop is slow past ~100 items |
| `fuzzy-matcher` | Older, slower; MIT |

Proposal: `nucleo-matcher` run on the `smol` workers: the UI thread
sends the query and a snapshot of candidates (an `Arc<[String]>`), a
worker scores and returns the top N with the query generation; stale
results dropped as in `concurrency.md`. Keeps one thread model. Needs
MPL-2.0 allowed. If not allowed: `fuzzy-matcher` or a small own
matcher (subsequence + bonus for word starts) in a pure crate.

File list: the `ignore` crate (ripgrep's, MIT/Unlicense; check
`Unlicense` against `deny.toml`) walks with `.gitignore` support and
can walk in parallel on its own threads; the serial walker on a worker
is enough.

## Tree-sitter grammars and queries

- `tree-sitter` 0.26.x is current; its ABI is 15, minimum compatible
  13. Grammars generated for ABI 15 need runtime ≥ 0.25. The runtime
  is not forward compatible, so the runtime version bounds which
  grammar crates load.
- Grammar crates on crates.io (`tree-sitter-rust`, …) depend on
  `tree-sitter-language`, not `tree-sitter`, so they no longer pin the
  runtime; the ABI number is checked at load (`Parser::set_language`
  returns `LanguageError`).
- Highlight names: Helix uses `keyword.control.import` style scopes,
  nvim-treesitter `@keyword.import`. The grammar repos ship their own
  `highlights.scm` (usually MIT, same as the grammar), with fewer and
  coarser captures than Helix's.

Proposal: start with the queries shipped inside each grammar crate
(license matches the grammar), map their capture names to theme keys,
and write Glyph's own queries only where those are poor. Avoid copying
Helix queries unless MPL-2.0 is accepted. Helix's newer highlighter
(`tree-house`, MPL-2.0) is a reference for injections and incremental
highlighting, not a dependency.

## LSP types

| Crate | Version / date | Notes |
|---|---|---|
| `lsp-types` | 0.97.0, 2024-06-04 | No release since; MIT |
| `helix-lsp-types` | 0.95.1 fork, in Helix's repo | Not published as a stable crate for others |
| `ls-types` | 0.0.6 | Another fork; LSP 3.17, 3.18 behind a feature |

Proposal: `lsp-types` 0.97 for now (stable, LSP 3.17 covers the
feature list in `lsp.md`), behind Glyph's own types at the
`glyph-lsp` boundary so a switch touches one crate.

Position encoding: LSP 3.17 lets the client offer
`general.positionEncodings: ["utf-8", "utf-16"]`. rust-analyzer and
clangd accept UTF-8. Offering UTF-8 first avoids the UTF-16 conversion
for those servers; UTF-16 stays as the fallback `lsp.md` requires.

## Processes (LSP servers, pipe to shell)

- `async-process` (smol-rs, MIT/Apache) spawns with async stdio on the
  `smol` executor; no extra runtime.
- Children must die with Glyph: keep `Child` handles and kill on exit.
  For crashes, either `PR_SET_PDEATHSIG` in the child (needs a
  `pre_exec` hook, which is `unsafe` in std, so it conflicts with the
  workspace lint) or a process group per child (`process_group(0)` is
  safe in std) killed on exit with a safe signal wrapper such as
  `rustix`. Locus had the same problem (its change 025).
- Pipe-to-shell: run on a worker with a timeout; output replaces the
  selections as one transaction when it comes back, dropped if the
  document version moved.
