# Change 179 Implementation Plan — Paste into the minibuffer

The `:` line, search and the other text prompts take no paste: the
system clipboard and the registers reach only document selections
(`space p`, `p`, `C-r` in insert mode), so a path, a pattern or a
token copied elsewhere has to be typed by hand. This change adds
`C-v` (and `C-V`, Ctrl+Shift+V) to paste the system clipboard into the prompt at
its cursor, and `C-r` then a register name to insert any register, as
insert mode does.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [editing-model.md](../../architecture/editing-model.md#prompt)
(Prompt, Registers: system registers and waiting) and on changes
[022](022-minibuffer-and-commands.md) and
[023](023-clipboard-and-primary-selection.md).

## Scope recap

In scope:

- **Prompts.** Every prompt with a text line: `Command`, `Search(_)`,
  `SurroundTag(_)`, `Rename`, `Branch`, `SshTarget`, `Answer`,
  `Secret`. The yes / no questions (`Quit`, `Recover`, `FileQuestion`,
  `GitAbort`) are unchanged.
- **`C-v`, `C-V`.** Paste the system clipboard (`+`) at the cursor,
  which then sits after the text. Through the key's fallback a
  non-Latin layout reaches them too (`C-м`), as `C-w` today.
- **`C-r` then a name.** Insert that register at the cursor: `+`, `*`,
  `"`, `a`–`z`, `/`. `esc` or `C-c` right after `C-r` drop the `C-r`
  only; the prompt stays open.
- **One line.** Pasted text is made one line: a trailing line break is
  cut, every other line break (`\r\n`, `\n`, lone `\r`) and every tab
  becomes a space, other control characters are dropped. A register
  with several values (a yank of many ranges) is joined with spaces.
- **Waiting.** A system register Glyph does not hold is read through
  the existing `Request::Paste` wait: keys typed meanwhile are held and
  run after the text goes in; `esc` gives up the paste as today.
- **Follow-up.** A search prompt previews the new pattern; history
  browsing and `tab` completion restart, as after typing.
- **Secret.** A `Secret` prompt takes pastes too (password managers);
  its text is still never drawn, and growing its buffer wipes the old
  one, so a long paste leaves no copy behind.
- Keymap and architecture docs, changelog, version.

Out of scope:

- Pasting into picker queries, the explorer's rename line and other
  inputs outside the minibuffer.
- Middle-click on the minibuffer to paste the primary selection.
- Copying out of the prompt (`C-c` already closes it).
- Multi-line prompts.

## Sources of truth

- `crates/glyph-editor/src/editor.rs`: `prompt_key` (fixed prompt
  keys), `line_key` / `after_line_edit` (search preview), `key` (holds
  input while `waiting`), `Waiting`, `start_paste`,
  `paste_result_here`, `paste_timeout_here`, `cancel_paste`,
  `tell_unavailable`.
- `crates/glyph-editor/src/git_sync.rs`: `question_key` (the same keys
  for `Answer` / `Secret`).
- `crates/glyph-editor/src/commands.rs`: `paste_from` (owned or
  unavailable clipboard uses the kept value at once), `paste_register`,
  `Placement`.
- `crates/glyph-editor/src/register.rs`: `Registers`, `SelectionTarget`,
  `is_register`.
- `crates/glyph-editor/src/prompt.rs`, `line.rs`: `Prompt::insert`,
  `LineInput::insert`, `reserve`, `wipe`, `SECRET_ROOM`.
- `crates/glyph-editor/src/input.rs`: `Pending` display of a waiting
  `C-r`.
- `docs/keymap.md` § The `:` line and other prompts;
  `docs/architecture/editing-model.md` § Prompt, § Registers.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core (maintainer, 2026-11-24) | Pasting into a text line is expected of every input |
| Clipboard key | `C-v`, and `C-V` (Ctrl+Shift+V) as the same (maintainer left it to the best, 2026-11-24) | `C-v` is the desktop paste key in a GUI window; Ctrl+Shift+V is what terminal users' hands do. Shift folds into the letter, so it arrives as `C-V` (`S-v` is no valid spelling). Neither means anything in a prompt today. Picker `C-v` (open in a split) is a different input and stays |
| Register key | `C-r` then a register name, as insert mode | One way to insert a register everywhere text is typed; reaches `"` (the last yank), `/` and `*`, which `C-v` does not |
| Unknown name after `C-r` | `no register named <c>` (the existing `UnknownRegister` message), prefix dropped; `esc` / `C-c` drop the prefix without closing | The insert-mode behaviour; closing the prompt on a slip would lose the typed line |
| Shown while `C-r` waits | The status bar's pending keys show `C-r`, as in insert mode | Same feedback in both places |
| Line breaks | (maintainer left it to the best, 2026-11-24) Trailing break cut; other breaks and tabs → one space each; other control chars dropped | A prompt holds one line, `printable` already refuses control chars from typing. A copied line usually ends in a break (`yy`, terminal copies, a token file) which must not end up in a password or a path. Spaces keep the words apart where joining would glue them. Keeping only the first line silently loses text; refusing forces a round trip through a buffer, the very thing this change removes. `\n` escapes in search were weighed: pasted text is not regex-escaped either, so a multi-line literal would still rarely match, and one rule for every prompt is easier to predict |
| Several values | Joined with a space | As line breaks become spaces, a joined paste looks the same either way |
| Empty register | `register <c> is empty` | The existing message |
| Size | (maintainer left it to the best, 2026-11-24) The existing 256 MiB paste cap; no new prompt limit | A prompt line is already unbounded when typed; a lower cap would be an invented number that could cut a real paste (a long token, a joined path list). Risk noted with a measured follow-up |
| Waiting for the clipboard | `Waiting` gets `into: PasteInto { Selection { placement, count }, Prompt }`; `paste_result_here` inserts into the prompt for `Prompt` | Reuses the hold-and-replay path, so keys typed during the read keep their order |
| Prompt gone when the text comes | Text dropped; `+` / `*` still keep the value | Input is held, so only a non-input close (a git question ended by its job) can do it; nothing else can take the text |
| Secret buffer | `LineInput::insert` on a reserved line (`Secret`) grows into a new buffer twice the size needed and wipes the old one | Today a line past `SECRET_ROOM` moves and leaves a copy; pastes make long secrets (tokens) common |
| Scope | (maintainer left it to the best, 2026-11-24) Minibuffer prompts only; picker queries and the explorer's rename line deferred | The request is the minibuffer. Pickers bind `C-v` to opening in a split, so their paste key is its own decision |
| Shared key code | One `Prompt`-level helper for the paste keys, called from `prompt_key` and `question_key` | The two key tables already repeat the edit keys; the new keys should not be written twice |
| Version | Next patch, untagged | New, backwards compatible: no key users rely on changes |

## Files created / modified

Modified:

- `crates/glyph-editor/src/editor.rs`: `Waiting::into`, `PasteInto`,
  `start_paste`, `paste_result_here`, `prompt_key`, the `C-r` prefix
  state.
- `crates/glyph-editor/src/git_sync.rs`: `question_key` calls the
  helper.
- `crates/glyph-editor/src/commands.rs`: `paste_from` callers pass
  `PasteInto::Selection`.
- `crates/glyph-editor/src/prompt.rs`: `insert_pasted` (one-line
  cleanup), `naming_register`.
- `crates/glyph-editor/src/line.rs`: wiping growth for reserved lines.
- `crates/glyph-editor/src/input.rs`: pending display for the prompt's
  `C-r`.
- `crates/glyph-editor/tests/registers.rs`, `src/prompt.rs` tests.
- `docs/keymap.md`, `docs/architecture/editing-model.md` § Prompt and
  § Registers.
- `CHANGELOG.md`, root `Cargo.toml` version, `Cargo.lock`,
  `docs/roadmap.md`.

## Phase A — Text into the prompt

1. `Prompt::insert_pasted(&str)`: the one-line cleanup, then `insert`.
2. `LineInput` wiping growth when the line was reserved; `Prompt::new`
   for `Secret` marks it.
3. Unit tests for the cleanup and the growth.

## Phase B — Keys and the clipboard wait

1. `PasteInto` in `Waiting`; `start_paste` takes it; `paste_from`
   passes `Selection`.
2. `paste_result_here`: for `Prompt`, insert into the open prompt, run
   `after_line_edit`, then replay the held input.
3. The prompt paste helper: `C-v` / `C-V` → `+`; `C-r` sets
   `naming_register`, the next key picks the register. Held kept
   value or unavailable clipboard → insert at once, else
   `start_paste(…, PasteInto::Prompt)`.
4. Wire into `prompt_key` and `question_key`; pending display.

## Phase C — Docs and check

1. keymap.md prompt table rows; editing-model.md § Prompt key table
   and § Registers waiting.
2. Changelog, version, roadmap row; `make ci`.

## Tests

In `crates/glyph-editor/tests/registers.rs` (system paste through the
test request queue) and prompt unit tests:

- `:` then `C-v`: `Request::Paste { Clipboard }`; the answer
  `"open a.txt\n"` gives the line `open a.txt`, cursor at its end.
- Keys typed before the answer come after the pasted text in order;
  `esc` while waiting gives up the paste and keeps the prompt.
- Clipboard held by Glyph or unavailable: the kept value goes in at
  once, no request.
- `C-V` the same as `C-v`; `C-м` (Russian layout) through the
  fallback too.
- `C-r "` after `y` of two ranges: both values, a space between.
  `C-r /` the last pattern. `C-r q` empty: `register q is empty`.
  `C-r` then `esc`: prompt open, nothing inserted; then `esc` closes.
- Cleanup: `a\r\nb\rc\td\u{7}` → `a b c d`; a lone trailing `\n` cut;
  text in the middle of the line keeps the text after the cursor.
- Search prompt: the paste updates the preview (a match selected).
- `tab` cycling and `up` browsing restart after a paste.
- `Secret`: a 1000-byte paste is the answer; the old buffer is wiped
  on growth (unit test on `LineInput`).
- Yes / no questions ignore `C-v`.
- Prompt closed by its git job before the answer: nothing inserted,
  no error, held keys run.
- Every existing test keeps its assertions; `make ci` green.

## Definition of done

- `:` `C-v` pastes the clipboard as one line; `C-r <reg>` inserts any
  register in every text prompt.
- `[workspace.package] version` one patch up; `CHANGELOG.md` gets
  `## [x.y.z] - <date> (untagged)` with an Added entry.
- keymap.md and editing-model.md updated; roadmap row `done`;
  `make ci` passes; incremental cache cleared.

## Open risks to watch during implementation

- A huge clipboard (megabytes) in a one-line prompt may slow drawing
  and grapheme walks; if it shows, a cap goes to a follow-up with a
  measured number.
- The pasted `String` for a secret passes through the binary's
  clipboard reader and the `+` register; only the prompt's copy is
  wiped. Do not widen this change to scrub those.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `question_key` in `git_sync.rs` calls the paste helper | `open_prompt_key` calls `prompt_paste_key` once for every prompt with `PromptKind::takes_text`; `git_sync.rs` unchanged | One call site instead of two; `question_key` needed no change |
| `PasteInto::Prompt` | `PasteInto::Prompt(id)` with a per-prompt `Prompt::id` | A git question closed and another opened during the read would otherwise take text meant for the first (username into a password prompt) |
| Pending display in `input.rs` | `input.rs` got the shared `register_named` (also used by `Pending`); the `C-r` lives on `Prompt` and `glyph-ui/src/status_bar.rs` shows it | State kept in `window.pending` would outlive a prompt closed by its git job and name a register for normal mode; on the prompt it closes with it |
| Secret: only the prompt's copy wiped | The cleaned copy `insert_pasted` builds and the joined register text are wiped too | Copies this change makes; `+` and the binary's reader stay out of scope as planned |

## Status

Done in 0.11.37 (untagged).

| Deferred | Why | Where it would go |
|---|---|---|
| Paste in picker queries and the explorer's rename line | Not asked; separate inputs with their own `C-v` meaning | A follow-up change for picker input |
| Middle-click paste of `*` on the minibuffer | Not asked | A mouse change |
