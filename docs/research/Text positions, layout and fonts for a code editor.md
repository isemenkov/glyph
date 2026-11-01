# Text positions, layout and fonts for a code editor

Written 2026-11-01. Covers three gaps the two earlier research docs
leave open: what unit a cursor moves by, how `cosmic-text` lays out an
editor's text, and how fonts are found.

## Positions: char index vs grapheme

`core.md` stores positions as char indices (Unicode scalar values).
That is a good storage unit (ropey indexes by char), but a bad motion
unit:

- `é` written as `e` + U+0301 is two chars, one visible character.
- Emoji with modifiers or ZWJ sequences (`👩‍💻`) are several chars.
- `\r\n` is two chars and one line break.

If `l`, `h`, backspace and delete move by char, the cursor stops inside
these and edits split them. Helix and most editors move by extended
grapheme cluster (UAX #29).

Proposal:

- Keep char indices as the storage unit.
- Motions, deletes and selection edges snap to grapheme boundaries.
  `unicode-segmentation` provides the iterator; on a rope it has to run
  on chunks with a boundary check across chunk edges (Helix has
  `next_grapheme_boundary` over `RopeSlice` for this).
- Property test: every selection a command produces lies on a grapheme
  boundary.

Separate question for the `ropey` 1 vs 2 decision: ropey 2 switches the
primary index to bytes. `regex-cursor` (see the search research)
depends on ropey `^1.6.1`. Latest ropey releases checked on crates.io:
`1.6.1` (2023-10-18, stable), `2.0.0-beta.1` (2025-08-02).

## Layout with cosmic-text

`cosmic-text` 0.19.0 (2026-04-22, MIT OR Apache-2.0) is current. Its
`Buffer` holds the full text and lays out lines lazily, with a shape
cache per line. Two ways to use it:

| Option | How | For | Against |
|---|---|---|---|
| A. One `Buffer` per document | Copy the rope into the buffer, keep it in sync per transaction | Simple; `cosmic-edit` does this | Two copies of the text; sync bugs; memory doubles for big files |
| B. Shape visible lines only | Per frame, for each visible line, take a `RopeSlice`, shape it with a per-line cache keyed by line content hash + font settings | Text lives once (the rope); cost bounded by screen size | Glyph owns the cache and the cursor ↔ glyph mapping |

Proposal: B. It matches "UI reads document state from `glyph-core`".

What B has to own:

- **Cursor ↔ x mapping.** From shaped glyph clusters to char offsets
  and back (mouse clicks, cursor drawing, vertical motion keeping a
  column).
- **Tabs.** Expand to tab stops before or during shaping; `cosmic-text`
  has a tab width setting, check that it uses columns, not pixels.
- **Ligatures.** Allowed by fonts such as JetBrains Mono. A cursor
  inside a ligature needs the cluster split evenly, or ligatures off by
  default (a `config.toml` key).
- **Bidi.** `cosmic-text` does bidi per line. Visual cursor motion in
  mixed-direction lines is hard; Helix ignores it. Proposal: logical
  order motion only, documented as a limit.
- **Soft wrap.** Wrapped lines change what "line down" means and how
  many screen rows a document line takes. Phase 1 without soft wrap,
  horizontal scroll only.
- **Monospace grid assumption.** Do not assume one: CJK and emoji are
  wider and fallback fonts have other metrics. Column = cluster, x
  from shaping.

### Long lines

The 1 GB single-line benchmark in `testing.md` cannot be shaped:
shaping is linear in the line and a shape cache keyed by line would
hold one gigantic entry. Proposal:

- Shape only the visible horizontal window of a line (from the scroll
  offset, plus a margin) when the line is over a limit, e.g. 10 000
  chars. Start shaping at a grapheme boundary; accept wrong kerning at
  the cut.
- Past a second limit, turn off highlighting for that line too
  (Tree-sitter on huge lines is also slow).
- Keep the benchmark, measuring "open and move cursor to end", not
  "render whole line".

## Fonts: fontdb alone vs fontconfig

| | `fontdb` (in `cosmic-text`) | fontconfig |
|---|---|---|
| Pure Rust | yes | C library (`-sys` crate) |
| Finds system fonts | scans standard dirs | yes, with user config |
| Fallback order | `cosmic-text`'s own per-script lists | the user's configured order |
| Aliases (`monospace`) | no | yes |

On a single-user Arch setup the maintainer controls the installed
fonts. Proposal: `fontdb` only, font family named explicitly in
`config.toml`, with a bundled default monospace font so a fresh setup
always renders. Then the dev image's `libfontconfig-dev` and
`libfreetype-dev` are not needed (drop in a later config-only change
once confirmed).

Bundled font licenses: JetBrains Mono and most coding fonts are
`OFL-1.1`. `deny.toml` checks crate licenses, not files, so a font in
`assets/` passes `cargo deny`, but the OFL text must ship with it.

## To verify in a spike

- Shape and draw 200 visible lines from a rope at 4K with option B:
  frame time on the maintainer's GPU and on lavapipe.
- Cluster to char mapping for a ligature, a ZWJ emoji and Arabic text.
- `cosmic-text` tab handling.
