# Change 247 Implementation Plan — shared editor test fixtures

Phase G of the refactor program in change
[239](239-refactor-program.md#phase-g--shared-test-fixtures): 23 of
72 test files in `glyph-editor/tests` build their own `editor()` /
`editor_with()` instead of `tests/common`. Replace the copies with one
builder in `tests/common`. No test changes what it asserts.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [testing.md](../../architecture/testing.md).

## Scope recap

In scope: a builder in `tests/common/mod.rs`; the 23 files use it;
local helpers that only repeat setup are removed; helpers that add a
feature's own setup (e.g. served symbols) stay, built on the builder.

Out of scope: `glyph` and `glyph-ui` tests, test content, test names,
splitting test files.

## Sources of truth

- Files with a local `fn editor` / `fn editor_with` at 14b9f8e:
  `breadcrumbs`, `experimental`, `keys`, `dashboard`, `hex`, `labels`,
  `jumps`, `motions`, `leave_project`, `recovery`, `search`, `session`,
  `splits`, `registers`, `windows`, `panels`, `surround`, `scroll`,
  `select`, `symbols`, `remote`, `tabs`, `wrap`.
- `tests/common/mod.rs`: `setup(mode, marked)`, `file_editor`, `case`,
  `keys`, … (kept).
- Variants seen: builtin commands only and requests taken; default
  keymap resolved; directories and home set; one document from source
  and path with a cursor; picker room; a feature switch on.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Neither: test refactor | No behaviour changes |
| Shape | `EditorBuilder` with `new()`, `.default_keymap()`, `.keymap(text)`, `.dirs(root)`, `.home(path)`, `.file(path, text)`, `.marked(mode, marked)`, `.cursor(byte)`, `.picker_room(rows)`, `.build() -> Editor` and `.build_doc() -> (Editor, DocumentId)`; builder takes the initial requests | Covers every variant seen without one function per combination |
| Existing `setup` / `file_editor` | Become one-line wrappers over the builder | Callers across 49 other files stay unchanged |
| Feature switches | Not in the builder (`set_breadcrumbs(true)` stays at the call site) | Keeps the builder generic; the test shows what it turns on |
| Version bump | Next **patch**, untagged | Test refactor counts as refactor |
| Changelog | `### Changed`: "Internal: editor tests share one setup builder." | Program definition of done |

## Files created / modified

- Modified: `crates/glyph-editor/tests/common/mod.rs` and the 23 files;
  `docs/architecture/testing.md` (fixture line), `docs/roadmap.md`,
  `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`.

## Phase A — builder, `setup` / `file_editor` over it

## Phase B — the 23 files, a few per commit

## Phase C — docs, version

## Tests

Same tests, same count (`cargo nextest list -p glyph-editor` before and
after), same assertions; `cargo nextest run -p glyph-editor`, `make
lint`. Full check left to `CI`.

## Definition of done

- No `fn editor`/`fn editor_with` in `glyph-editor/tests` builds an
  `Editor` from scratch; all go through the builder.
- Test list identical before and after; all pass.
- `testing.md` names the builder; version, changelog.

## Open risks to watch during implementation

- Order of setup calls matters (keymap after commands, directories
  before opening a file): the builder applies them in one fixed order;
  a test needing another order keeps its local setup, recorded in
  Deviations.
- Tests sensitive to initial requests: builder takes them, as all
  local copies that check requests already do; check each file.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `.file(path, text)` | `.text(text)` and `.path(path)` | `.marked` gives a text too, and `file_editor` needs it with a path; `scroll` and `wrap` have a text without one |
| No `.in_place()` or `.size(rows, columns)` | Added | `breadcrumbs` and `symbols` show the document in the scratch's view (`show_document`), `setup` in one next to it (`open_view`); `breadcrumbs` sizes the view before it sets the cursor |
| 23 files | 20 of them and `picker` | `picker` has a `pub(crate) fn editor`, which the search for the copies missed, and `windows` and `explorer` build on it; `labels`, `surround` and `windows` had no setup of their own and stay as they are |
| `setup` and `file_editor` wrap the builder | Also `setup_keys` (default keymap, primary selection off) | `motions`, `registers` and `select` had the same `editor`, removed; `search` wraps it |
| Local helpers that only repeat setup are removed | `hex`, `remote`, `recovery`, `tabs`, `leave_project`, `session`, `keys` and `scroll` keep theirs as one builder chain | Their tests call it many times; the name says it once per file |
| Every fixture through the builder alone | `experimental` registers its command, then calls `bind` | A keymap resolves only against commands already registered |
| Same | `symbols` parses, then sets the cursor itself | The tree adds code block edge rows; a cursor set before it leaves the scroll stale and failed `cancelling_the_outline_leaves_the_selection_as_it_was` |
| Same | `jumps`, `panels` and `splits` open their document themselves | They use `open_file`, or close the scratch after |
| A few files per commit | One pass, no commits | Commits wait for an explicit request |

## Status

done (0.13.11, untagged)

Actuals: 1 815 tests before and after, the same list, all passing.

| Deferred | Why | Where it would go |
|---|---|---|
| Same builder for `glyph-ui` scene tests | Their setup includes the compositor; separate seam | A follow-up if duplication shows there |
