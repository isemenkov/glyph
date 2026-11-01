# Editor state ownership across crates

Written 2026-11-01. Question: where do `Editor`, `Document`, `View`
and the command `Context` live, given the crate layering in
`workspace.md`?

## The gap

- `editing-model.md`: commands take `&mut Context`, read selections,
  return a `Transaction` plus selections. The registry holds commands by
  name; keymaps map keys to names.
- `workspace.md`: `glyph-core` holds "modes and commands";
  `glyph-config` holds keymaps; `glyph-ui` depends on core, syntax,
  config; `glyph-lsp` talks to `glyph` through messages.
- Not said: which crate owns the editor state (documents, views,
  splits, registers, the active mode, pending keys), and whether
  `glyph-core` depends on `glyph-config` or the other way round.

## Constraints

1. Commands must be testable without a window (both docs).
2. Pure crates do no I/O.
3. Keymap parsing needs command names to report unknown ones
   ("unknown keys are errors with file, line and key").
4. Syntax-aware commands (expand selection, text objects) need the
   syntax tree, which lives in `glyph-syntax`.

Constraint 4 is the hard one: if commands live in `glyph-core`, and some
need the tree, then `glyph-core` depends on `glyph-syntax`, or the tree
is passed through an abstraction.

## Options

| Option | Layout | For | Against |
|---|---|---|---|
| A. All in core | `glyph-core` owns `Editor`, documents, views, registry; depends on `glyph-syntax` | One place; Helix's `helix-view` is close to this | Core is no longer the small pure text crate; mutants and tests slow down as it grows |
| B. Split text from editor | `glyph-core`: rope, selection, changeset, history only. New pure crate `glyph-editor`: `Editor`, `Document` (text + history + syntax), `View`, modes, registry, commands; depends on core and syntax | Core stays small and heavily property-tested; editor logic still pure and testable | One more crate |
| C. Commands in the binary | Core as in B, commands in `glyph` | No new crate | Commands need the binary to test; breaks constraint 1 in spirit |

Keymap direction for all options: `glyph-config` parses keymaps into
`(mode, key sequence) → command name` strings and knows nothing about
the registry. The editor crate validates names against its registry
after loading and reports unknown names with the file and line that
`glyph-config` kept in the parsed value. So config does not depend on
the editor, and the editor depends on config (or the binary joins
them).

## Proposal

Option B. Dependencies:

```
glyph            → glyph-ui, glyph-editor, glyph-lsp, glyph-config
glyph-ui         → glyph-render, glyph-editor (reads state, returns actions)
glyph-editor     → glyph-core, glyph-syntax, glyph-config   (pure)
glyph-syntax     → glyph-core                                (pure)
glyph-core       → (none)                                    (pure)
glyph-config     → (none)                                    (pure)
glyph-lsp        → (none)                                    (pure)
```

`Context` is a borrow of the `Editor` plus the count, register and
pending input for one command invocation. Effects that need I/O (save,
open, run a shell command, send to LSP) are returned as requests the
binary executes, the same pattern as UI actions.

This changes the crate table in `workspace.md`, so it needs a plan
before the first command is written; best decided before phase 1 code,
since phase 1 already has normal and insert modes.
