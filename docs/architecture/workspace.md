# Workspace

Cargo workspace, edition 2024, toolchain pinned in `rust-toolchain.toml`
and the dev image. One version for all crates in `[workspace.package]`.

Toolchain: Rust 1.100.0, pinned exactly in `rust-toolchain.toml`,
`docker/dev/Dockerfile` (`rust:1.100.0-trixie`) and `rust-version =
"1.100"` (change [106](../plans/changes/106-rust-1-100.md)). The
exact pin keeps `make ci` reproducible; `rust-version` names only the
toolchain the workspace is built and checked with. Cargo's
`unused_dependencies` lint (warn by default since 1.100) is clean.

## Crates

| Crate | Role | Pure |
|---|---|---|
| `glyph-core` | Rope buffer, positions, selections, change sets, undo history | yes |
| `glyph-editor` | `Editor`, documents, views, modes, command registry, `Context`, commands | yes |
| `glyph-config` | TOML settings, keymaps, themes | yes |
| `glyph-syntax` | Tree-sitter parsing, highlights, structural text objects | yes |
| `glyph-lsp` | Sans-io JSON-RPC / LSP client state machine | yes |
| `glyph-agent` | The messages of a coding agent, Claude Code first, read into events and written ([agents.md](agents.md)); runs nothing, `glyph` runs the agent | yes |
| `glyph-remote` | `ssh://` targets, SFTP v3 packets, framing, attrs and status codes, and the hosts of an `ssh_config`, without I/O ([remote.md](remote.md)) | yes |
| `glyph-git` | `git` command lines and the parsing of their output ([git.md](git.md)); runs nothing | yes |
| `glyph-laravel` | The `laravel` experiment: Laravel's language server entry, the compose service PHP runs in, the routes picker's rows ([lsp.md](lsp.md#several-servers-per-document)); runs nothing | yes |
| `glyph-render` | `wgpu` surface, scene and renderer (quad, image, shape and text pipelines), `cosmic-text` shaping and line cache, glyph atlas, bundled font | no |
| `glyph-ui` | Compositor and components (pane, status bar, picker, popup) | no |
| `glyph` | Binary: `winit` event loop, worker pool, wiring | no |
| `glyph-bench` | Benchmarks of `glyph-core`, rendering, typing, `glyph-syntax` and the commit graph layout on large inputs (`make bench`); bench targets only, no library | no |
| `glyph-fuzz` | Fuzz targets of everything that parses text from outside (`make fuzz`, [testing.md](testing.md#fuzzing)); binaries for `cargo fuzz` only, no library | no |

Pure crates do no I/O, spawn no threads and never depend on
`glyph-render`, `glyph-ui` or windowing crates; they are unit-, property-
and mutation-tested.

Dependencies point downward:

```
glyph         → glyph-ui, glyph-editor, glyph-core, glyph-agent, glyph-lsp, glyph-git, glyph-laravel, glyph-remote, glyph-config, glyph-syntax, glyph-render
glyph-laravel → glyph-config
glyph-ui      → glyph-render, glyph-editor, glyph-core
glyph-editor  → glyph-core, glyph-agent, glyph-syntax, glyph-config, glyph-git, glyph-remote
glyph-syntax  → glyph-core
glyph-core    → (none)
glyph-config  → (none)
glyph-lsp     → (none)
glyph-agent   → (none)
glyph-git     → (none)
glyph-remote  → (none)
glyph-bench   → glyph-core, glyph-editor, glyph-config, glyph-render, glyph-ui, glyph-syntax, glyph-git (dev)
glyph-fuzz    → glyph-core, glyph-config, glyph-syntax, glyph-git, glyph-lsp, glyph-agent, glyph-remote
glyph-render  → (none)
```

`glyph-lsp` only talks to `glyph` through messages. `glyph-editor`
uses `glyph-git` for its `Repo` and `ObjectId` types only (change
[056](../plans/changes/056-git-backend.md)); the processes run in
`glyph`. It uses `glyph-remote` for `Target` only (change
[177](../plans/changes/177-recent-remote-projects.md)): labels of
recent remote projects and the hosts of typed targets. From
`glyph-agent` it takes the events and the functions that write answers
(change [349](../plans/changes/349-agent-conversation.md)).
`glyph-syntax` →
`glyph-core` is used since change
[032](../plans/changes/032-tree-sitter-highlighting.md) (rope and
change sets); `glyph-ui` reaches `glyph-config`, `glyph-syntax`,
`glyph-git`, `glyph-agent` and `glyph-remote` only as dev-dependencies of its scene
tests. Edges no code uses yet are
added to the manifests by the first change that needs them.

`glyph-bench` is its own crate so the benches build `glyph-core` as
the binary does: inside `glyph-core` they would pick up its
dev-dependency `ropey/small_chunks` and measure a different rope.

`glyph-laravel` (change
[203](../plans/changes/203-laravel-experiment.md)) keeps the
experiment's Laravel knowledge out of the core crates: removing the
experiment deletes it, `crates/glyph/src/laravel.rs` and the calls into
them. The core crates have only generic pieces it uses (required server
roots, root options, raw LSP requests, `LspRequest::Run` for a command the
binary registers, `Editor::open_locations`).

`glyph-editor` sits between the text core and the UI so that commands
can use syntax trees and settings while `glyph-core` stays small. It
does no I/O either: commands return file and process effects as
requests, and the binary carries them out.

Keymaps: `glyph-config` parses `keymap.toml` into `(mode, key sequence)
→ command name` and keeps file and line for each binding; it knows
nothing of the registry. `glyph-editor` checks the names against its
registry and reports unknown ones with that file and line.

## Dependencies

| Crate | Version | Used by | Why |
|---|---|---|---|
| `log` | 0.4.35, feature `std` | `glyph` | Logging facade: smallest option, lets pure crates log without I/O; `tracing` was revisited for profiling (change [029](../plans/changes/029-profiling.md)) and not adopted: frame phases are five fixed points on one thread, timed with `Instant`; spans pay off with a viewer (Tracy, puffin), revisit when worker pipelines need spans across threads. `std` is needed for `set_boxed_logger`. The file logger itself is own code ([files.md](files.md)) |
| `ropey` | 1.6.1, no default features, `simd` + `cr_lines` | `glyph-core` | Rope text buffer ([core.md](core.md#buffer)); `unicode_lines` left out so lines break like LSP. Dev-dependency (also of `glyph-syntax`) adds `small_chunks` so tests hit chunk edges |
| `regex-cursor` | 0.1.5, no default features, `perf-inline` + `ropey` | `glyph-core`, `glyph-bench` | Regex search over the rope's chunks without copying the text ([core.md](core.md#search)); std has no regex, and `regex` needs one contiguous `&str`, a copy of the whole file per search. It is the `regex-automata` meta engine behind a cursor over chunks, MIT OR Apache-2.0; its author calls it a prototype (last release 2025-02), so `glyph_core::search` alone names it. Its iterators lose a match starting at the previous match's end in some texts; the module iterates with single searches instead (change 048). Its literal search finds wrong matches at a chunk's edge when the literals differ in length; the module cuts them to one length ([core.md](core.md#search), change 356). Needs `ropey` `^1.6.1`. Pulls `regex-automata` 0.4 (with `aho-corasick`), `regex-syntax`, `memchr`, `log` (change 031) |
| `regex-syntax` | 0.8.11 | `glyph-core`, `glyph-bench` | The pattern's AST for smart case (literals only, not escapes such as `\W`), the parser's error kinds for one-line messages, and `escape` for `*`; already in the tree through `regex-cursor`, so it adds no package |
| `memchr` | 2.8.3, default features | `glyph-core` | Finds the next `\n` or `\r` for the [line tables](core.md#line-tables) with vector code (change [337](../plans/changes/337-line-breaks-by-memchr.md)); std has no search for two bytes, only a loop byte by byte, and own vector code would need `unsafe`. Already in the tree through `regex-cursor`, so it adds no package |
| `unicode-segmentation` | 1.13.3 | `glyph-core`, `glyph-render`, `glyph-config` | Grapheme cluster boundaries (UAX #29) through `GraphemeCursor`, which takes text in chunks; std has no segmentation. `glyph-render` splits shaped clusters by grapheme ([render.md](render.md#char-offsets-and-x-carets)); `glyph-config` checks each `jump-labels` character is a grapheme on its own (change [126](../plans/changes/126-label-jump.md)), as `glyph-core` would but without making the config crate depend on it |
| `unicode-width` | 0.2.3 | `glyph-editor` | Cells of a grapheme (East Asian wide chars two, combining marks none) for the columns and wrapping of the [inline diagnostics](editing-model.md#editor-state) rows (change [136](../plans/changes/136-inline-diagnostics.md)); std has no display width and own tables would go stale. Already in the tree through `codespan-reporting` at the same version, so it adds no package |
| `csscolorparser` | 0.9.2, default features (`named-colors`, `std`) | `glyph-editor` | Parses the colors the [color preview](editing-model.md#editor-state) scanner finds (change [139](../plans/changes/139-color-preview.md)): hex, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `color()` in comma and space syntax with every CSS Color 4 conversion, and the CSS named colors, with no allocation. Written by hand that is about 600 lines of conversions and the name table, which must track the spec. MIT OR Apache-2.0, MSRV 1.85. 0.9.2 over the planned 0.9.1, the newest patch. `named-colors` pulls `phf` 0.14 (with `phf_macros`, `phf_generator`, `phf_shared`, `siphasher`) and `uncased`, six packages new to the tree, more than the plan's two; `num-traits` with `libm` is already there |
| `unicode-script` | 0.5.9 | `glyph-render` | The `Script` type in `cosmic-text`'s `Fallback` trait, which `cosmic-text` does not re-export; `IconFallback` needs it to pass the platform's script lists through ([render.md](render.md#fonts)). Already in the tree through `cosmic-text` at the same version, so it adds no package (change [075](../plans/changes/075-nerd-font-icons.md)) |
| `divan` | 0.1.21 (dev), no default features | `glyph-bench` | Benchmarks with an argument per input, throughput counters and allocation counts (`AllocProfiler`); `criterion` is heavier and counts no allocations. No default features drops `clap`'s help and wrap code |
| `proptest` | 1.12.0 (dev) | `glyph-core`, `glyph-editor`, `glyph-config`, `glyph-syntax`, `glyph-git`, `glyph-ui` (change [138](../plans/changes/138-inline-virtual-text.md): the inlay map round trip) | Property tests against a `String` model with shrinking; std has no generator |
| `zeroize` | 1.9.2 | `glyph-editor` | Wipes the text of a secret prompt and an answer to git or ssh once dropped (change [181](../plans/changes/181-database-credentials.md)) in a way the compiler may not drop; `unsafe_code = deny` rules out own volatile writes and `black_box` is a hint. MIT or Apache-2.0, no dependencies |
| `smol` | 2.0.2 | `glyph` | Executor and channel for the worker pool ([concurrency.md](concurrency.md)); std has no executor or async channel. Language server processes run through `smol::process` (`async-process`) since change 034. One crate for both: `smol::channel` instead of a separate `crossbeam-channel`. Pulls `async-executor`, `async-channel`, `async-io` (+ `polling`), `async-task`, `blocking`, `futures-lite`, `event-listener`, `async-fs`, `async-net`, `async-process`, `async-signal`, `piper`, `parking`; no new duplicate versions. `blocking`'s pool is not used for blocking jobs (idle wakeups, see concurrency.md) |
| `serde` | 1.0.230, feature `derive` | `glyph-config`, `glyph-lsp`, `glyph-agent`, `glyph-editor`, `glyph-laravel`, `glyph` | Maps `config.toml` onto structs with `deny_unknown_fields` ([config.md](config.md)); std has no derive. `glyph-editor` derives it on the saved session types only, never on `Editor` internals ([files.md](files.md#sessions), change [045](../plans/changes/045-sessions.md)) |
| `winit` | 0.30.13, no default features, `wayland` + `wayland-dlopen` + `rwh_06` | `glyph` | Window and input on Wayland ([render.md](render.md#stack)); std cannot open windows. 0.31 is still beta. `wayland-dlopen` loads `libwayland-client` at run time as `winit` does by default; `rwh_06` is the handle version `wgpu` 30 takes. No `x11`, no client-side decorations (Locus draws borders). Pulls `smithay-client-toolkit`, `wayland-client`, `calloop`, `xkbcommon-dl`, `rustix` 0.38 next to `rustix` 1 (a `cargo deny` duplicate warning) |
| `wayland-client` | 0.31.15, no default features | `glyph` | The clipboard's own Wayland connection ([render.md](render.md#platform-integration)); std cannot speak Wayland. Already in the tree through `winit`, with the same backend (`libwayland-client` loaded at run time), so it adds no package and no feature |
| `wayland-protocols` | 0.32.13, no default features, `client` + `staging` | `glyph` | Generated `ext-data-control-v1` bindings (staging); already in the tree through `winit`. The `glyph` dev-dependency adds `server` for the fake compositor |
| `wayland-server` | 0.31.14 (dev), no default features | `glyph` | The fake compositor the clipboard tests run against ([testing](testing.md)); the only new package of change 023, test builds only |
| `wgpu` | 30.0.2, no default features, `std` + `vulkan` + `wgsl` | `glyph-render`, `glyph`, `glyph-ui` (dev) | GPU device and window surface on Vulkan ([render.md](render.md#stack)). No `gles`, `metal`, `dx12`, `webgpu`; `wgsl` compiles the quad, image, shape and text shaders (S09, change 053; on explicitly since change 166, when `glyphon`, which turned it on, left). `glyph-ui`'s tests name a texture format to get a real `ImageId` for the dashboard's logo snapshot (change 053). Async setup calls resolve at once on native, so `glyph-render` has its own 15-line `block_on` instead of `pollster`. Pulls `wgpu-core`, `wgpu-hal`, `ash`, `naga`, `gpu-allocator`, `libloading`, `parking_lot` |
| `cosmic-text` | 0.19.0, no default features, `std` + `swash` + `fontconfig` | `glyph-render`, `glyph-bench` (dev) | Font discovery, fallback, shaping, layout and raster ([render.md](render.md#text)); std has none. Pulls `fontdb` 0.23, `harfrust`, `skrifa` (0.40 and 0.44: duplicate warnings for `skrifa`, `read-fonts`, `font-types`), `smol_str` 0.3 next to `winit`'s 0.2 and `rustc-hash` 2 next to `naga`'s 1 (duplicate warnings), `swash`, `ttf-parser` (unmaintained, ignored in `deny.toml` with reason), `unicode-bidi`, `unicode-linebreak`, `unicode-script`, `sys-locale`. `fontconfig` (i.e. `fontconfig-parser`, pure Rust, reads `fonts.conf` for font directories) is on explicitly since change 166; `glyphon` turned the default features on before |
| `png` | 0.18.1; dev in `glyph-render` | `glyph`, `glyph-render` (dev) | Reads and writes the PNG references of the renderer tests ([testing](testing.md#png-references)); std has no PNG codec, and a raw pixel dump could not be viewed in an image viewer or in review. Since change [053](../plans/changes/053-start-dashboard.md) a normal dependency of `glyph`, which decodes the compiled-in dashboard logo on a worker; `glyph-render` takes plain RGBA and stays format-free. Pulls `fdeflate`, `flate2`, `crc32fast`, `miniz_oxide` (0.8 from `png`, 0.9 from `flate2`: a duplicate warning, in the binary since change 053), `zlib-rs` |
| `etagere` | 0.3.0 | `glyph-render` | Packs glyphs into the mask and color textures of the own text pass (change [166](../plans/changes/166-text-prepare-kept.md), [render.md](render.md#drawing)): its bucketed allocator suits many small same-sized rects and grows in place, which the atlas needs to keep places when it doubles; std has none, and it is what `glyphon` packed with, so it was in the tree already and adds no package. MIT or Apache-2.0. Pulls `euclid` (in the tree through it before). `glyphon` 0.12.0 (change 013 to 165) left with change 166, and `lru` with it |
| `insta` | 1.49.0 (dev), no default features | `glyph-ui` | Scene snapshots with review and update mode ([testing](testing.md#scene-snapshots)); std has no snapshot tool, and hand-kept expected strings would be rewritten by hand on every layout change. No default features drops `colors` (`console`). Pulls `similar`, `once_cell`, `tempfile` |
| `similar` | 3.2.1, no default features, `std`, `text` | `glyph-core` | Line then char diff of formatting results and the word diff of changed words (`glyph_core::diff`, change [051](../plans/changes/051-lsp-navigation.md)); std has none, a hand-written Myers would be another algorithm to test, and replacing the whole text would move every cursor to the start. Apache-2.0, no dependencies. Stays for these char and word diffs after change 060 moved the git line diff to `imara-diff`. 3.x (change [108](../plans/changes/108-similar-3.md)): line diffs about 1.4x faster on formatting results, op ranges correct; `std` is a feature since 3.0 and carries the deadline. `insta` 1.49.0 still needs `similar` ^2.1, so 2.7.0 stays in dev builds of `glyph-ui` (a `cargo deny` duplicate warning: compile time of the snapshot tests, nothing in the binary); an `insta` release on 3 drops it |
| `imara-diff` | 0.2.0 | `glyph-core` | Line diff of the git signs (`glyph_core::diff::lines`, change [060](../plans/changes/060-diff-hunks.md)): its slider postprocessing is git's and takes any scoring, so with git's indent heuristic hunk edges match `git diff`, where `similar` has none and places ambiguous hunks at the wrong closing brace; the scoring is our own (`diff/slide.rs`, change [259](../plans/changes/259-hunks-in-trailing-blank-lines.md)), since that of 0.2.0 miscounts blank lines at the end of a text; interned lines make it fast on large files (Helix uses it for the same signs). Apache-2.0. Pulls `hashbrown` 0.15 (a third version beside 0.16 and 0.17, a `cargo deny` duplicate warning: compile time, not users) with `foldhash` 0.1 (a second version, also a duplicate warning) and `memchr` (already in the tree); a release on the tree's `hashbrown` would drop the duplicate |
| `tree-sitter` | 0.27.2 | `glyph-syntax` | Incremental parsing and highlight queries ([syntax.md](syntax.md)); std has no parser, and a hand-written parser per language is out of scope. A C library built with `cc` (accepted in [risks](risks.md)); ABI 13–15, MSRV 1.90. Default feature `std` is kept: `#match?` predicates need `regex`. `tree-sitter-highlight` is not used (it wants one contiguous `&[u8]`, a copy of the file per call). Pulls `regex` 1.13 (with `regex-automata` and `regex-syntax` already in the tree), `tree-sitter-language`; build-time `cc` and `serde_json` (with `itoa`, `zmij`) |
| `streaming-iterator` | 0.1.9 | `glyph-syntax` | The trait `tree-sitter`'s query iterators implement; already in the tree through `tree-sitter`, named to call `next` |
| `tree-sitter-rust` | 0.24.2 | `glyph-syntax` | Rust grammar (ABI 15) and its `highlights.scm`, MIT, built with `cc` |
| `tree-sitter-pascal` | 0.10.2 | `glyph-syntax` | Pascal grammar (ABI 14), MIT, Isopod's (change [294](../plans/changes/294-pascal-language.md)): Pascal, Free Pascal and Delphi in one grammar, the only Pascal grammar on crates.io. No external scanner. Its query is not exported and not used (theme-less `@identifier`). Release binary +0.75 MiB (50 785 328 to 51 570 176 bytes, a 757 KB static library); clean `glyph-syntax` build unchanged within noise ([syntax.md](syntax.md#measurements)). Pulls nothing new (the tree's `tree-sitter-language`, build-time `cc`) |
| `tree-sitter-toml-ng` | 0.7.0 | `glyph-syntax` | TOML grammar (ABI 14), the maintained fork of `tree-sitter-toml`; MIT. Its query is replaced by Glyph's own |
| `tree-sitter-json` | 0.24.8 | `glyph-syntax` | JSON grammar (ABI 14), MIT. Its query is replaced by Glyph's own |
| `tree-sitter-go` | 0.25.0 | `glyph-syntax` | Go grammar (ABI 15), MIT, built with `cc` (change [120](../plans/changes/120-go-python-lua-php-js-ts.md)). Its query is replaced by Glyph's own |
| `tree-sitter-python` | 0.25.0 | `glyph-syntax` | Python grammar (ABI 15), MIT. Its query is replaced by Glyph's own |
| `tree-sitter-lua` | 0.5.0 | `glyph-syntax` | Lua grammar of tree-sitter-grammars (ABI 15), MIT. Its query is replaced by Glyph's own |
| `tree-sitter-md` | 0.5.4 | `glyph-syntax` | Markdown block and inline grammars in one crate (ABI 15), MIT, tree-sitter-grammars (change [123](../plans/changes/123-markdown.md)): `.md` files, the inline one injected per paragraph, heading and table cell. The only maintained Markdown grammar for tree-sitter (Helix, Zed and nvim use it); default features, which leave out its `MarkdownParser` wrapper (feature `parser`), as Glyph's layers do that work. Its queries (nvim-treesitter's `@text.*` names) are not used. Pulls nothing new (the tree's `tree-sitter-language`, build-time `cc`) |
| `tree-sitter-php` | 0.25.1 | `glyph-syntax` | PHP grammar (ABI 15), MIT; `LANGUAGE_PHP`, which reads the HTML around `<?php` as text, not `LANGUAGE_PHP_ONLY`, which mis-parses mixed files. Its query, then Glyph's |
| `tree-sitter-html` | 0.23.2 | `glyph-syntax` | HTML grammar (ABI 14), MIT, built with `cc` (change [121](../plans/changes/121-injections.md)): HTML files and the HTML of PHP files, with scripts and styles injected. Its highlight query, then Glyph's; its injections query is the base of Glyph's |
| `tree-sitter-css` | 0.25.0 | `glyph-syntax` | CSS grammar (ABI 15), MIT (change 121): CSS files and `<style>` blocks. Its highlight query, then Glyph's; SCSS takes it too |
| `tree-sitter-scss` | 1.0.0 | `glyph-syntax` | SCSS grammar of tree-sitter-grammars (ABI 14), MIT (change 121): SCSS files, `<style lang="scss">` and `style` attributes (CSS has no declarations outside a block). From 2024 with a `tree-sitter >=0.21` dependency and no upper bound; it resolves to the workspace's 0.27.2, one copy. Its own query is not used (theme-less capture names) |
| `tree-sitter-sequel` | 0.3.13 | `glyph-syntax` | SQL grammar (ABI 15), MIT, derekstride's `tree-sitter-sql` (change [185](../plans/changes/185-sql-language.md)): `.sql` files, one permissive grammar for the PostgreSQL, MySQL, SQLite and T-SQL syntax it knows. `tree-sitter-postgres` is exact but PostgreSQL only; `tree-sitter-sql` (m-novikov) is from 2021. Its external scanner (dollar-quoted strings, C, 190 lines) was read before use. Its query is not used (theme-less capture names). The largest grammar: 32 966 parse states, a 13.4 MB static library, release binary +12.8 MiB (37 429 264 to 50 837 832 bytes; +723 KB zstd-compressed), clean `glyph-syntax` build 20 s to 21 s; each of its queries compiles in about 40 ms ([syntax.md](syntax.md#measurements)). Kept over its plan's 8 MiB gate by the maintainer: grammars loaded as `.so` files would keep the same tables on disk and in mapped pages. Pulls nothing new (the tree's `tree-sitter-language`, build-time `cc`) |
| `tree-sitter-javascript` | 0.25.0 | `glyph-syntax` | JavaScript grammar with JSX (ABI 15), MIT. Its query and JSX query, then Glyph's; TypeScript's highlight query starts with it |
| `tree-sitter-typescript` | 0.23.2 | `glyph-syntax` | TypeScript and TSX grammars (ABI 14), MIT. Its query after JavaScript's, then Glyph's |
| `tree-sitter-vue-next` | 0.1.0 | `glyph-syntax` | Vue single-file component grammar (ABI 15), MIT (change [122](../plans/changes/122-vue.md)): `.vue` files, with template expressions, scripts and styles injected. A 2026 fork by one maintainer of tree-sitter-grammars' `tree-sitter-vue`, which publishes no crate; its C sources are the upstream parser with the scanner, read before use, and it parsed 1171 of 1173 files of a large Vue 2.6 project without an error. Vendoring the upstream sources as a workspace crate stays the fallback if the fork goes stale. Its queries (nvim-treesitter's, Lua predicates) are not used. Pulls nothing new (the tree's `tree-sitter-language`, build-time `cc`) |
| `postcard` | 1.2.0, no default features, `use-std` | `glyph-core` | Undo histories as bytes ([core.md](core.md#history), change [273](../plans/changes/273-persistent-undo.md)): varint-packed and read without copying the texts first. The session files' `serde_json` would escape every inserted text and spell each number out against a 16 MiB cap; a hand-written codec would need the same checks and more tests. MIT / Apache-2.0; adds `cobs` and two versions of `embedded-io` (its optional traits, never compiled) to the lock file. 2.0 is a release candidate |
| `semver` | 1.0.28 | `glyph-config`, `glyph` | Version requirements of the `when-package` / `unless-package` keys of `languages.toml` and the installed versions they match (change [122](../plans/changes/122-vue.md)): Cargo's own requirement syntax and precedence rules, pre-releases included; a hand-written comparison would get ranges wrong. MIT OR Apache-2.0, dtolnay's; already in the tree as a build dependency, no new package |
| `serde_json` | 1.0.157, feature `raw_value` | `glyph-lsp`, `glyph-agent`, `glyph-config`, `glyph-laravel`, `glyph`; `glyph-editor` (dev) | JSON-RPC bodies of the language server protocol ([lsp.md](lsp.md)); std has no JSON. Since change [045](../plans/changes/045-sessions.md) also the session files ([files.md](files.md#sessions)): the workspace is a tree, which a line format like recovery's would need its own parser for. Already in the tree (build-time, through `tree-sitter`), so no new package. `RawValue` decodes the envelope once and each payload once, without a `Value` tree in between; `glyph-config` reads `initialization-options` from TOML straight into a `Value`. Pulls `itoa`, `memchr`, `zmij` (change [034](../plans/changes/034-lsp-foundation.md)) |
| `jsonc-parser` | 0.34.2, no default features | `glyph-config` | Your own snippet files ([config.md](config.md#snippets), change [283](../plans/changes/283-user-snippets.md)): VS Code writes them with comments and trailing commas, which `serde_json` rejects. Its syntax tree has the range of every node, so a bad entry is reported with its line while the others load; `json5` gives no places after parsing and accepts forms VS Code does not. No dependencies of its own; MIT |
| `rustix` | 1.1.6, no default features, `std` + `process` + `fs` + `net` | `glyph` | `kill_process_group` to `SIGKILL` a language server with its children ([lsp.md](lsp.md)); std kills one process only and `libc::kill` is `unsafe`. Already in the tree through `winit` / `wgpu`, so only the `process` feature is added; the alternative, running `kill -- -<pgid>`, costs a process per kill and fails silently (change 034). `process` also gives `pidfd_open`, which tells when an agent in a terminal ends (change [388](../plans/changes/388-agents-not-open.md)). `fs` since change [074](../plans/changes/074-file-operations.md): `renameat_with(RENAME_NOREPLACE)` for moves that never replace an entry ([files.md](files.md#file-operations)); std has no no-replace rename, and checking first then renaming leaves a race. Since change [056](../plans/changes/056-git-backend.md) also `fs::inotify` for the git-dir watcher ([git.md](git.md#watcher)), read as `smol::Async` on the worker executor: no thread and no new crate, where `notify` 8 runs its own thread and adds `inotify`, `mio`, `notify-types` (and its debouncer a further crate) for platforms Glyph does not target. `net` since change [069](../plans/changes/069-git-sync.md): `sockopt::socket_peercred` (`SO_PEERCRED`) so the askpass socket answers only helpers of the same user ([git.md](git.md#push-pull-and-fetch)); std's `UnixStream::peer_cred` is unstable and `libc::getsockopt` is `unsafe` |
| `trash` | 5.4.0, no default features, `jiff` + `freedesktop` | `glyph` | Moves entries to the FreeDesktop trash ([files.md](files.md#trash), change [074](../plans/changes/074-file-operations.md)): std cannot write the spec's local-time `DeletionDate` (no time zone), and the `$topdir` rules need mount-point lookup a new implementation would get wrong in edge cases; widely used (yazi). MIT. Its source was read before use, and its delete path again at 5.3.0 (unchanged, change [107](../plans/changes/107-minor-dependency-updates.md)): it never deletes for good except after copying an entry into a trash on another file system (then removes the source), which `files/trash.rs` avoids for entries holding special files; a link is trashed as the link. Since 5.3.0 the Linux backend is the `freedesktop` feature; the new `portal` backend (`zbus`) stays off; no default features drops the Windows COM option. Since change [151](../plans/changes/151-trash-jiff.md) the `DeletionDate` comes from `jiff` 1.x (`std`, `tz-system`, `tzdb-zoneinfo`; zone from `TZ`, `/etc/localtime`, then `/etc/timezone`, else UTC with a log warning, as before): 5.3.0's `chrono` feature pulled `chrono`, unmaintained (RUSTSEC-2026-0543), with `iana-time-zone`; the 5.3.0 → 5.4.0 diff changes only the date code, the delete path is as read. Pulls `jiff` (with `jiff-core`; `jiff-static` sits in `Cargo.lock` through a never-true target pin of `jiff` and is not built) and `urlencoding`; `libc`, `log`, `once_cell`, `scopeguard` already in the tree; no new duplicate versions. Release binary with `jiff`: 30.4 MiB (31 884 672 bytes, thin LTO, not stripped); not compared against a `chrono` build |
| `jiff` | 1.0.1, no default features, `std` + `tz-system` + `tzdb-zoneinfo` | `glyph-editor`, `glyph-agent` | The local date and time of the `CURRENT_*` snippet variables (change [134](../plans/changes/134-snippet-tabstops.md)): std has no time zone; already built for `trash` with the same features, so declaring it adds no crate and no build. `glyph-agent` reads the ISO 8601 times of usage answers with it (change [367](../plans/changes/367-agent-usage.md)). MIT or Unlicense |
| `globset` | 0.4.21, no default features | `glyph-lsp`, `glyph` | The glob filters servers register for file operations ([lsp.md](lsp.md#file-operations)): `**`, `{a,b}`, `[!x]`, case folding; a hand-written matcher is a new risk for no gain. Already in the tree through `ignore`, so no new package (change [074](../plans/changes/074-file-operations.md)). Since change [177](../plans/changes/177-recent-remote-projects.md) `glyph` also matches the components of ssh `Include` patterns with it, glob(7) as ssh does ([remote.md](remote.md#host-completion)) |
| `nucleo-matcher` | 0.3.1, default features | `glyph-editor` | Fuzzy scoring of picker items (`glyph_editor::picker::rank`): best-alignment scoring with word, path-segment, camelCase and run bonuses, Unicode case folding and normalization, matched indices and fzf atoms (`'` `^` `$` `!`). An own matcher would need the same DP scoring, prefilter and Unicode handling (≈500 lines plus tuning). MPL-2.0: allowed for this crate alone by a `[[licenses.exceptions]]` entry in `deny.toml`; used unmodified, the README says where its source is, so every file in the repository stays MIT. 8 `unsafe` sites, all in its own code: the ASCII byte slice cast (`chars.rs`), the matrix slab's zeroed allocation, field pointers, dealloc and `Send`/`Sync` impls (`matrix.rs`), a `transmute` of a table index in the normalization lookup (`chars/normalize.rs`). Its `nucleo` sibling with its own thread pool is not used. No release since 2024-02. 0.3.1 has a defect (`exact_match_impl`): an ASCII `^` or `$` word with a capital letter matches an ASCII text only when it equals the whole text; `picker::pattern::WordPattern` gives those words the text as chars, whose branch is right (change [254](../plans/changes/254-picker-anchors-with-capitals.md)). `picker::rank`, the symbol outline's and git tree's filters and, since change [050](../plans/changes/050-lsp-popups.md), `completion::rank` (fuzzy atoms only, no fzf syntax) are its callers. Pulls nothing new (`memchr`, `unicode-segmentation` already in the tree) (change [037](../plans/changes/037-fuzzy-picker.md)) |
| `pulldown-cmark` | 0.13.6, no default features | `glyph-editor` | Markdown of hover text and documentation (`glyph_editor::markup`): every language server sends CommonMark, and a hand-written subset gets fences, nesting and escapes wrong. Used by Helix and rustdoc, MIT, MSRV 1.71. No default features drops `getopts` and the HTML writer; only the event parser is used. Pulls `bitflags` and `memchr` (already in the tree) and `unicase`; no new duplicate versions (change [050](../plans/changes/050-lsp-popups.md)) |
| `ignore` | 0.4.34 | `glyph` | The file picker's walk (`files/walk.rs`): `.gitignore` semantics (negation, anchoring, nested files, git's exclude and global files, parents' ignore files) are too subtle to redo; std only reads directories. MIT OR Unlicense. The serial `WalkBuilder` runs on a blocking job; since change [082](../plans/changes/082-picker-grep-and-prefixes.md) grep walks with its parallel walker (own threads, as ripgrep does). Pulls `globset`, `bstr`, `crossbeam-deque`, `crossbeam-epoch` (MIT / Apache-2.0); `walkdir`, `same-file`, `regex-automata`, `memchr`, `log` already in the tree; no new duplicate versions (change 037) |
| `grep-searcher` | 0.1.17 | `glyph` | Project grep's line search (`grep.rs`, change [082](../plans/changes/082-picker-grep-and-prefixes.md)): ripgrep's own engine, searching a whole buffer with literal prefilters and reporting matching lines with numbers and offsets, binary detection on streamed files; a search per line over a rope (`glyph_core::search`) has no prefilter and reads every file into a rope, slowest where live search matters most. MIT OR Unlicense. Pulls `encoding_rs` ((Apache-2.0 OR MIT) AND BSD-3-Clause) and `encoding_rs_io` for BOM sniffing, which grep turns off to keep char offsets as `open` decodes; `bstr`, `log`, `memchr`, `memmap2` and `grep-matcher` already in the tree or listed here; no new duplicate versions |
| `grep-regex` | 0.1.14 | `glyph` | The matcher `grep-searcher` runs: the `regex` crate's syntax (the one `/` uses), with `case_smart`, `word`, `fixed_strings` and `crlf` as grep's options need; built on the tree's `regex-automata` and `regex-syntax`, so no duplicate. MIT OR Unlicense |
| `grep-matcher` | 0.1.9 | `glyph` | The `Matcher` trait, named to find every match on a reported line (`find_iter`); already in the tree through the two above. MIT OR Unlicense |
| `toml` | 1.2.1 (TOML 1.1), no default features, `parse` + `serde` + `std` | `glyph-config` | TOML parser; `de::DeTable` keeps byte spans of keys and values, which give every binding and error its line. Without `display` it pulls no `toml_writer`; `preserve_order` is not needed since lines come from spans. Pulls `toml_parser`, `winnow`, `serde_spanned`, `toml_datetime`, `serde_core`. `serde_derive` brings `syn` 3 next to `divan`'s `syn` 2 (a `cargo deny` duplicate warning, build-time only) |
| `libfuzzer-sys` | 0.4.13 | `glyph-fuzz` | LLVM's libFuzzer and the `fuzz_target!` macro `cargo fuzz` builds on (change [298](../plans/changes/298-pipeline-tools.md)); its `arbitrary` turns bytes into edits. Compiles libFuzzer's C++ also on stable, for clippy. (MIT or Apache-2.0) and NCSA: NCSA is allowed for this crate alone in `deny.toml`, as the `glyph` binary does not hold it |
| `toml_edit` | 0.25.19, no default features, `parse` + `display` | `glyph-config` | Adds the experiments to the user's `config.toml` keeping its comments, order and formatting, in header, dotted or inline form ([config.md](config.md#experimental-features), change [088](../plans/changes/088-experiments-listed-in-config.md)); editing around `toml`'s spans by hand would re-implement it. Same parser stack as `toml` (`toml_parser`, `winnow`, `toml_datetime`); adds `toml_writer` and `indexmap` to `glyph-config` (both already in the tree) |

The six grammars of change [120](../plans/changes/120-go-python-lua-php-js-ts.md)
add no other package (one `tree-sitter-language`, build-time `cc`
already in the tree). Release binary: 25.8 MB before, 31.0 MB after
(+5.3 MB, the PHP, TypeScript and TSX parse tables most of it);
clean `make build` in the dev container: 101 s before, 98 s after
(the grammars' C compiles in parallel with the Rust crates; the
difference is noise). Runtime `.so` grammars stay a change of their
own.

Candidates from research, each adopted by its own change plan: none
left.

### Crates not taken

- `lsp-types` (change [034](../plans/changes/034-lsp-foundation.md)):
  Glyph writes its own serde types for the messages in use instead
  (`glyph_lsp::protocol`). The crate covers the whole specification
  (slower builds), pulls `fluent-uri` 0.1 and `serde_repr`, fails a
  whole message on an unknown enum value where Glyph's types keep it,
  and had its last release on 2024-06-04.

## Install and packaging

Changes [119](../plans/changes/119-install.md) and
[359](../plans/changes/359-install-only-as-arch-package.md). Glyph
installs only as the Arch package `glyph-git`; the Makefile has no
install target. `package()` in `packaging/arch/PKGBUILD` holds the list
of installed files, under `/usr`: `bin/glyph`,
`share/applications/glyph.desktop`, the icon in the `hicolor` theme
(`scalable/apps/glyph.svg`, `<N>x<N>/apps/glyph.png` for 16 to 512),
`share/doc/glyph/README.md` and the licenses (`LICENSE`, the bundled
font's `OFL.txt`) in `share/licenses/glyph-git`. pacman replaces the
binary safely while Glyph runs, and its hooks update the desktop and
icon caches.

- `dist/glyph.desktop`: `Exec=glyph -- %f` (Glyph takes one file; a
  second process joins the running window), `StartupNotify=true`
  (Glyph takes the activation token), `StartupWMClass=glyph`,
  `Categories=Utility;TextEditor;` (one main category, so the entry
  is listed once), `MimeType` for text and the source types Glyph
  highlights. The window's Wayland `app_id` is `glyph`
  (`with_name` in `App::open`), matching the desktop file's basename.
- Icon: `dist/icons/glyph.svg`, the logo's "G|" mark on a dark rounded
  tile (the word mark is unreadable at panel sizes). The PNGs are
  rendered from it once and committed, so the build needs no SVG
  renderer:
  `for n in 16 24 32 48 64 128 256 512; do rsvg-convert -w $n -h $n dist/icons/glyph.svg -o dist/icons/$n.png; done`.
- Arch: `packaging/arch/PKGBUILD` builds `glyph-git` (version
  `<workspace version>.r<commits>.g<hash>`) with Arch's `rust`, which
  must be at least the workspace's `rust-version`.
  `options=(!lto)`: makepkg's `-flto=auto` turns the Tree-sitter C
  parsers into GCC LTO objects that Rust's linker cannot read.
  `wayland`, `libxkbcommon` and `vulkan-icd-loader` are opened at run
  time, so they are named by hand and namcap reports them as possibly
  unneeded. `check()` runs the pure crates' tests.
- `make pkg` runs `docker/arch/pkg.sh` in the `arch` service (image
  `glyph-arch`, `docker/arch/Dockerfile`, `archlinux:base-devel` by
  dated tag, a `builder` user with the host UID): refuses a dirty tree,
  builds the committed `HEAD` through `git+file:///workspace`, runs
  namcap, installs the package, validates the installed desktop entry
  and checks that `glyph --bogus` exits 2 with the usage line (no
  display in the container) and that the binary has its
  [dependency list](#supply-chain). Output in `target/pkg/`; the last
  line is the `sudo pacman -U` command that installs it on the host.

## CI tools

Change [213](../plans/changes/213-cloud-ci.md) (workflows:
[testing.md](testing.md#cloud-runs)). Tools, none of them a crate
dependency:

- Dev image (`docker/dev/Dockerfile`, `dev` stage): `shellcheck` and
  `linux-perf` from Debian (perf moved from the `gui` stage, which
  inherits it); `inferno` 0.12.8 (collapsed stacks, flamegraphs,
  differential flamegraphs) and `rustfilt` 0.2.1 (demangles Rust's
  legacy and v0 symbols in `perf script` output) through
  `cargo binstall`, pinned like `cargo-nextest`.
- Static checks of `docker/ci.sh` (change
  [298](../plans/changes/298-pipeline-tools.md)), in the same stage:
  - `actionlint` 1.7.12: workflow syntax, expressions, and shellcheck
    on the `run:` blocks; `.github/actionlint.yaml` names Ubicloud's
    runner. `hadolint` 2.17.0: the Dockerfiles; `.hadolint.yaml` has the
    rules left out, with reasons.
  - `zizmor` 1.33.1, `--offline`: workflow security (template
    injection, kept credentials, permissions, unpinned actions);
    `.github/zizmor.yml` lets GitHub's own actions stay on major tags.
  - `taplo` 0.10.0: formats (`make ci`) or checks (`--check`) every
    `*.toml`, and lints it; `.taplo.toml` leaves out the frozen bench and
    test inputs and keeps the order of keys.
  - `typos` 1.53.0: spelling in code, comments, docs and the text Glyph
    shows; `_typos.toml` holds the project's words and the frozen files.
  - `lychee` 0.24.2, `--offline`: relative links and `#anchors` of the
    Markdown, no network; `lychee.toml`.
  - `cargo machete` 0.10.1: dependencies no source of a crate names.
  - `gitleaks` 8.30.1 (change
    [299](../plans/changes/299-security-checks.md)): secrets in every
    commit of the history, so one added and removed again is found too;
    `CI` therefore checks out the whole history. `.gitleaks.toml` adds
    to the default rules the values that only look like secrets, each
    by path and value. `make hooks` turns on `.githooks/pre-commit` for
    the clone: it scans the staged changes in the dev container and
    stops the commit on a find.
  - `cargo vet` 0.10.5: [supply chain](#supply-chain).

  `actionlint`, `hadolint`, `gitleaks` and `taplo` are release binaries with their
  checksum checked, pinned by `ARG <NAME>_VERSION` lines that
  `ci/pins.sh` reads (taplo publishes no checksums, so a bump writes the
  new ones into the Dockerfile); the others come through
  `cargo binstall`.
- `cargo-llvm-cov` 0.9.4 with the `llvm-tools-preview` component:
  [coverage](testing.md#coverage).
- `fuzz` stage (image `glyph-fuzz`, compose service `fuzz`): a pinned
  nightly (`ARG FUZZ_TOOLCHAIN`), which the sanitizer needs, and
  `cargo-fuzz` 0.13.2; `dev`, `CI` and mutation runs stay on stable.
  `make deps-check` does not see the nightly; bumping it is config-only.
- `ci/hetzner.sh`: the official Hetzner `hcloud` CLI (`HCLOUD_VERSION`,
  checksum checked) and the GitHub Actions runner (`RUNNER_VERSION`),
  so no third-party action sees the Hetzner or runner token.
- Workflows: `actions/checkout`, `actions/cache`,
  `actions/upload-artifact` and `actions/download-artifact` by major
  tag. `docker/setup-buildx-action` and `docker/build-push-action` by
  commit with the tag in a comment, as zizmor asks of actions not from
  GitHub: a moved tag could run anything beside the jobs' tokens.

The CI scripts are Bash (`ci/`, `docker/ci.sh`,
`docker/bench-profile.sh`, `docker/coverage.sh`, `docker/fuzz.sh`),
except `ci/mutants-diff.py`, which reads JSON; the Bash ones are
shellchecked and tested by `ci/test.sh`, like the existing
`docker/mutants.sh` and `docker/test-health.sh`; no xtask crate. `make
deps-check` reports the script, workflow and Dockerfile pins against
their newest tags (`ci/pins.sh`).

## Supply chain

`cargo deny` knows versions already reported bad; `cargo vet` (change
[299](../plans/changes/299-security-checks.md)) asks whether anyone read
the code of each locked crate. `supply-chain/`:

- `config.toml`: the organizations whose audits count (Mozilla, Google,
  Bytecode Alliance, ISRG, Zcash, Embark Studios), the criteria and the
  exemptions. What `glyph` links and its build scripts need
  `safe-to-deploy`; dev-dependencies and all of `glyph-bench` and
  `glyph-fuzz` need `safe-to-run`. Crates of other platforms (Android,
  Windows) count too: `cargo vet` has no target filter.
- `imports.lock`: the imported audits in use, so `CI` runs
  `cargo vet --locked` without fetching any.
- `audits.toml`: the maintainer's own audits (`cargo vet certify`).

An exemption is a crate version nobody we import from has audited:
recorded debt, not a statement that it is safe. They shrink as bumps get
audited and as `make deps-check` finds new imported audits. At the start
(2026-12-23) 84 of 381 crates were fully covered by imports, 3 partly,
294 exempt. How a bump passes: [process.md](../process.md#dependencies).

The package is built with Arch's `cargo auditable`: the binary
carries its dependency list in a `.dep-v0` section, which `cargo audit
bin`, Trivy and osv-scanner read, so an installed Glyph can be checked
against new advisories without its source.

Clippy's `disallowed-methods` (`clippy.toml`) refuses
`std::process::Command::new` and `smol`'s own: every place that starts a
program has an `#[expect]` saying what starts and where its arguments
come from, so a new one stands out in review.

How to report a vulnerability: `.github/SECURITY.md`.

## Dependency check

`make deps-check`: `cargo deny check advisories`, `cargo tree
--duplicates`, `cargo vet prune` (fetches the imported audits and drops
exemptions they cover, in `supply-chain/`), `cargo vet --locked` (how
many exemptions are left) and `ci/pins.sh`. A smaller `supply-chain/` is
a config-only change.

Last checked: 2026-12-30
