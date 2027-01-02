# Code map

Where a feature lives: one section per feature family, one row per
crate. Crate roles and layering are in [workspace.md](workspace.md#crates),
the design of each family in the topic files its section links.

Paths are relative to `crates/<crate>/src/`; a `../` path is next to
that `src/`. A path ending in `/` covers every file below it. A file two
families share is listed in both. Tests are not listed: those of
`glyph-editor` are in its `../tests/`, one file per feature, the rest
and `glyph-bench` are in [testing.md](testing.md), the targets of
`glyph-fuzz` in its [Fuzzing](testing.md#fuzzing) section.

A change that adds, moves or removes a feature's files updates this map
in the same change ([process.md](../process.md#where-docs-go)).
`ci/code-map-paths.sh`, run by `CI`, fails on a backticked path in a
crate's row that exists neither under that crate's `src/`, under a
folder named before it in the same cell, nor at the repository root;
backticked names without an extension or a trailing `/` are not paths.

| Looking for | Section |
|---|---|
| How a request reaches a worker and comes back | [Requests and outcomes](#requests-and-outcomes) |
| Status, hunks, log, commit, sync, branches, conflicts | [Git](#git) |
| Servers, completion, hover, diagnostics, rename, formatting | [LSP](#lsp) |
| Messages of coding agents | [Agents](#agents) |
| Open, save, explorer, file operations, previews | [Files](#files) |
| Search in a file, grep, pickers | [Search and pickers](#search-and-pickers) |
| Grammars, highlights, code blocks, symbols | [Syntax](#syntax) |
| `ssh://` projects | [Remote](#remote) |
| Sessions, recovery, projects, config, logs | [Session and config](#session-and-config) |
| Windows, prompt, status bar, dashboard, clipboard, theme | [UI](#ui) |
| Text, motions, selections, registers, keys | [Editing](#editing) |
| Docks, Problems, Locations | [Panels](#panels) |
| GPU, text shaping, frames | [Rendering](#rendering) |

## Requests and outcomes

`Editor` does no I/O: it queues a `Request`, `App` hands it to its
domain's module, a worker answers with an `Outcome`, and the same module
gives the result back to `Editor` ([concurrency.md](concurrency.md)).

| Domain | Request (`glyph-editor`) | Handler (`glyph`) | Outcome (`glyph`) |
|---|---|---|---|
| `Git` | `request/git.rs` | `app/git.rs` | `outcome/git.rs` |
| `Lsp` | `request/lsp.rs` | `app/lsp.rs` | `LspDone` in `lsp.rs` |
| `File` | `request/file.rs` | `app/file.rs` | `outcome/file.rs` |
| `Search` | `request/search.rs` | `app/search.rs` | `outcome/search.rs` |
| `Syntax` | `request/syntax.rs` | `app/syntax.rs` | `outcome/syntax.rs` |
| `Remote` | `request/remote.rs` | `app/remote.rs` | `outcome/remote.rs` |
| `Session` | `request/session.rs` | `app/session.rs` | `outcome/session.rs` |
| `Shell` | `request/shell.rs` | `app/shell.rs` | `outcome/shell.rs` |
| `Agent` | `request/agent.rs` | `app/agent.rs` | `AgentDone` in `agent.rs` |
| `Ui` | `request/ui.rs` | `app/ui.rs` | `outcome/ui.rs` |

Shared by every domain:

| Crate | Files |
|---|---|
| `glyph-editor` | `editor.rs` (the `Editor` struct), `editor/serials.rs` (counters that tell stale answers), `request.rs`, `route.rs` (answers to the window that asked), `activity.rs` (what the loader says), `error.rs`, `lib.rs` |
| `glyph` | `main.rs`, `app.rs` (events, dispatch), `app/window.rs` (the event loop and windows of `winit` behind `Desktop` and `Screen`), `app/host.rs` (environment and programs), `app/tests/` (`App` without a window, `harness.rs` its fakes), `crates/glyph/tests/cli.rs` (the built binary), `outcome.rs`, `workers.rs`, `activity.rs` (loader guards), `app/ssh.rs` (what a remote Glyph carries out) |

## Git

Domain `Git`; previews of diffs and commits are `File`. Topic:
[git.md](git.md).

| Crate | Files |
|---|---|
| `glyph-git` | All of it: one file per `git` command family, `history.rs` reads one file's history, `graph.rs` lays out the log |
| `glyph-editor` | `git.rs` (repository and base texts per document), `git/diff.rs` (hunks, inline changes, staging), `git/diff_split.rs` (side-by-side diff), `git/status.rs` and `git/tree.rs` (status picker), `git/explorer.rs` (marks in the explorer), `git/log.rs`, `git/commit_files.rs`, `git/commit.rs`, `git/reword.rs`, `git/sync.rs` (push, pull, fetch), `git/branch.rs`, `git/stash.rs`, `git/conflict.rs`, `git/blame.rs` (popup and note) |
| `glyph` | `git.rs` (repositories, base texts, git-dir watch), `git/` (jobs, files named as in `glyph-editor`), `askpass.rs` (git's and ssh's questions) |
| `glyph-ui` | `gutter.rs` (diff signs), `graph.rs` (log graph and ref badges), `status_bar.rs` (branch, stopped merge or rebase), `pane.rs` (blame note after the cursor line) |
| `glyph-core` | `diff.rs`, `diff/slide.rs` (where a hunk that can slide lands) |

## LSP

Domain `Lsp`; word completion is `Search`, path completion `File`, the
outline of a document without a server `Syntax`. Topics:
[lsp.md](lsp.md), [editing-model.md](editing-model.md#language-servers).

| Crate | Files |
|---|---|
| `glyph-lsp` | All of it: `client.rs` (state machine), `protocol.rs` (messages), `framer.rs`, `file_ops.rs`, `uri.rs` |
| `glyph-editor` | `lsp.rs` and `lsp/` (completion, signature, diagnostics, inline diagnostics, inlays, `inlay_hints.rs` (type and parameter hints), `code_lens.rs` (code lenses), `hierarchy.rs` (call and type hierarchies), colors, `semantic.rs` (semantic tokens), symbols, formatting, workspace edits, server messages), `popup.rs` and `popup/` (completion menu, hover, signature), `navigate.rs` (definition, references), `sync.rs` (text changes for a server), `markup.rs` (markdown of popups), `edit/snippet.rs` (snippets of servers and your own, whose files `crates/glyph-config/src/snippets.rs` reads), `edit/words.rs`, `path_complete.rs` |
| `glyph` | `lsp.rs` (the `Lsp` struct), `lsp/servers.rs` (processes), `lsp/task.rs` (one server's async task), `lsp/documents.rs` (sync), `lsp/requests.rs`, `lsp/gather.rs` (several servers per document), `lsp/lenses.rs` (code lens commands), `lsp/hierarchy.rs` (call and type hierarchies), `lsp/answer.rs`, `lsp/convert.rs`, `lsp/roots.rs`, `lsp/progress.rs`, `lsp/fault.rs`, `lsp/component.rs` and `module_path.rs` (Vue components), `package.rs` (package conditions), `format.rs` (external formatters), `laravel.rs` |
| `glyph-laravel` | All of it: the `laravel` experiment |
| `glyph-config` | `languages.rs` (servers, formatters), `default_languages.toml`, `config.rs` (`[lsp]`) |
| `glyph-ui` | `popup.rs`, `inlay_map.rs`, `pane.rs` (diagnostics in the text, semantic token colors), `theme.rs` (`semantic_style`), `status_bar.rs` (server mark, error counts) |

## Agents

Domain `Agent`. Topic: [agents.md](agents.md).

| Crate | Files |
|---|---|
| `glyph-agent` | All of it: `event.rs` (Glyph's own events), `incoming.rs` (Claude Code's messages to events), `changes.rs` (what a call changed in files), `outgoing.rs` (prompts, answers, mode, interrupt, questions about usage), `usage.rs` (answers about usage, context and login), `commands.rs` (which commands there are), `lines.rs`, `history.rs` (the file Claude Code keeps of a conversation), `running.rs` (the one it keeps of a process) |
| `glyph-editor` | `agent.rs` (commands, state, events to text, documents), `agent/conversation.rs` (the text of a conversation, questions shown whole), `agent/progress.rs` (the step and its time, rows of calls, their details), `agent/step_row.rs` (the row at the end of a conversation with the step), `agent/changes.rs` (the changes of files under the rows), `agent/look.rs` (the looks of lines and ranges and the boxes that tell the blocks apart), `agent/code.rs` (the colors of code in changes), `agent/progress/tasks.rs` (what runs in the background, how it ended), `agent/tasks.rs` (the list of what runs in the background, stopping one), `agent/prompt.rs` (prompt keys, questions, answers, trust), `agent/rules.rs` (what is allowed from now on), `agent/slash.rs` (commands after a `/`) with `popup/commands.rs` (their menu), `agent/list.rs` (several conversations, their list, the one that waits, resuming), `agent/review.rs` (the project's saved states, the review of what changed), `agent/review/saved.rs` (what is kept of a review), `agent/comments.rs` (comments, their list, sending), `agent/place.rs` (lines followed through changes), `agent/comment_box.rs` (writing one, its rows), `agent/box_text.rs` (the text and the keys of a box), `agent/talk.rs` (questions about lines at the lines, sending them), `agent/talk/rows.rs` (their rows and box), `agent/message.rs` (the message of the comments), `agent/files.rs` (files added to the prompt, their questions and rows), `agent/plan.rs` (plans, their versions), `agent/mode.rs` (what the agent may do unasked, when a mode is told), `agent/account.rs` (the accounts, the one a conversation uses, their list), `agent/choice.rs` (choices as lists), `agent/usage.rs` (limits of each account, when they are asked for, the warning), `agent/page.rs` (the text of the page with usage), `agent/status_box.rs` (what the box over a conversation says, by room, and when it changes), `agent/tasks_box.rs` (the same for the box with the tasks in the background), `agent/elsewhere.rs` (agents in terminals and closed conversations on that page), `agent/report.rs` (what an editor says of its conversations to others), `agent/board.rs` (the page with those of all editors), `agent/views.rs` (which views are the agent's, the conversation and its prompt as a pair, where files open instead, going to a conversation's tab) |
| `glyph` | `agent.rs` (the `Agents` struct), `agent/task.rs` (one agent's process), `agent/processes.rs` (what it started), `agent/trust.rs` (trusted folders), `agent/accounts.rs` (config folders, the variable of an account, the one last chosen in a project), `agent/store.rs` (comments not sent), `agent/records.rs` (what is kept of conversations, reading Claude Code's files, the list), `agent/look.rs` (what the disk holds of files to add), `agent/usage.rs` (the process that is only asked about usage), `agent/peers.rs` (following other editors and being followed), `agent/terminals.rs` (the agents running in terminals), `app/agent.rs` (also going to a conversation in another editor and taking one up there), `git/snapshot.rs` (saves and compares the project's states) |
| `glyph-git` | `snapshot.rs` (the calls that save a state) |
| `glyph-ui` | `status_bar.rs` (state and keys of the prompt, the conversation that waits), `comment_box.rs` (the box of a comment), `agent_status.rs` (the boxes with the status and the tasks over a conversation) |

## Files

Domain `File`; the listing of every file is `Search`, the explorer's git
marks `Git`, renames a server hears of `Lsp`. Topics:
[files.md](files.md), [editing-model.md](editing-model.md#explorer).

| Crate | Files |
|---|---|
| `glyph-editor` | `document.rs`, `editor/documents.rs` (open, save, close), `hex.rs`, `explorer.rs` and `explorer/`, `file_ops.rs` (create, rename, copy, move, trash), `file_icon.rs`, `path_text.rs`, `path_complete.rs`, `picker/preview.rs` |
| `glyph` | `files.rs`, `files/file.rs` (reading, writing), `files/disk.rs` (saves, changes on disk), `files/follow.rs` (watches on open files), `files/list_dir.rs`, `files/file_op.rs`, `files/trash.rs`, `files/preview.rs`, `files/walk.rs` (file picker's listing), `files/watch.rs` |
| `glyph-ui` | `picker.rs` (draws the explorer and previews), `icons.rs` |

## Search and pickers

Domain `Search`; a picker's preview is `File`, its source's own requests
are in that feature's domain. Topics:
[editing-model.md](editing-model.md#pickers) and its
[Search](editing-model.md#search), [core.md](core.md#search).

| Crate | Files |
|---|---|
| `glyph-core` | `search.rs` (regex over the rope) |
| `glyph-editor` | `search.rs` and `editor/search.rs` (search, replace, hits), `grep.rs` (project grep, go to line), `replace_files.rs` (replace across files from grep: review, apply), `pickers.rs` (the pickers and their actions), `picker/` (the picker itself: rows, columns, ranking, filters, tree, keys), `frecency.rs`, `edit/words.rs` |
| `glyph` | `find.rs` (matches of the last search, far match of a search prompt, one-at-a-time jobs), `grep.rs`, `files/walk.rs` (file listing, ranking), `words.rs` |
| `glyph-ui` | `picker.rs`, `guides.rs` (tree guides), `scrollbar.rs` (hit ticks) |

## Syntax

Domain `Syntax`. Topic: [syntax.md](syntax.md).

| Crate | Files |
|---|---|
| `glyph-syntax` | All of it: `grammar.rs` (grammars), `parse.rs`, `edit.rs`, `inject.rs` and `layers.rs` (injections), `highlight.rs`, `indent.rs`, `object.rs` (text objects), `conceal.rs` (what rendered Markdown hides), `block.rs`, `symbol.rs`, `imports.rs`; queries in `../queries/<grammar>/` (`pascal/` since change 294), sample sources in `../tests/fixtures/<grammar>/` |
| `glyph-editor` | `editor/highlight.rs` (languages, parses, highlights), `line_spans.rs` (spans per line), `lsp/semantic.rs` (semantic tokens per line), `line_blocks.rs` (values per line in blocks, for the tokens), `code_block.rs`, `breadcrumbs.rs`, `lsp/symbols.rs` (outline), `edit/indent.rs`, `edit/object.rs`, `edit/object_motion.rs` (next and previous object, block edges), `edit/comment.rs` (toggle comments) |
| `glyph` | `parse.rs` |
| `glyph-config` | `languages.rs` |
| `glyph-ui` | `code_block.rs`, `breadcrumbs.rs` |

## Remote

Domain `Remote`; files on the host go through the `File` and `Search`
domains. Topic: [remote.md](remote.md).

| Crate | Files |
|---|---|
| `glyph-remote` | All of it: `target.rs` (`ssh://`), `sftp.rs`, `framer.rs`, `ssh_config.rs` |
| `glyph-editor` | `remote.rs` |
| `glyph` | `remote.rs` (local or remote backend), `remote/client.rs` (SFTP session), `remote/files.rs`, `remote/walk.rs`, `remote/ssh_config.rs`, `app/ssh.rs`, `askpass.rs` |
| `glyph-ui` | `status_bar.rs` (host and connection) |

## Session and config

Domain `Session`; `:theme` and `:log` are `Ui`. Topics:
[config.md](config.md), [files.md](files.md#sessions),
[editing-model.md](editing-model.md#sessions).

| Crate | Files |
|---|---|
| `glyph-config` | `config.rs` (the user's settings file), `settings.rs` (every key with its description, `:set` values over the file), `experimental.rs`, `languages.rs` with `default_languages.toml`, `keymap.rs` and `key.rs` with `default_keymap.toml`, `theme.rs` and `color.rs`, `snippets.rs` (your own snippet files), `error.rs`, `lib.rs`; built-in themes in `../themes/` |
| `glyph-editor` | `session.rs` (workspace and shared history), `project.rs` (leaving a project), `projects.rs` (recent projects), `editor/settings.rs`, `editor/history.rs`, `undo_file.rs` (a kept undo history's bytes) |
| `glyph` | `session.rs` (session files), `recovery.rs`, `undo.rs` (undo histories kept between runs), `project.rs`, `switch.rs` (another project in this run), `instance.rs` (one Glyph per project, what Glyphs ask each other), `config_files.rs`, `config_watch.rs`, `paths.rs`, `log_file.rs` |

## UI

Domain `Ui`. Topics: [ui.md](ui.md),
[editing-model.md](editing-model.md#windows) and its
[Prompt](editing-model.md#prompt), [Dashboard](editing-model.md#dashboard)
and [Mouse](editing-model.md#mouse).

| Crate | Files |
|---|---|
| `glyph-editor` | `window.rs`, `layout.rs` (splits, pairs of views), `view.rs` and `editor/views.rs`, `rows.rs`, `wrap.rs`, `line_map.rs` (chars to drawn text, for inlays and stand-ins), `markdown_view.rs` and `markdown_view/table.rs` (rendered Markdown), `editor/rows.rs` and `editor/caches.rs` (what a view shows per row), `prompt.rs`, `editor/prompt.rs`, `line.rs` (one-line input) and `typed.rs` (`:` commands), `dashboard.rs`, `breadcrumbs.rs`, `activity.rs`, `mouse.rs` |
| `glyph-ui` | `compositor.rs`, `component.rs` (trait, options), `hit.rs`, `lines.rs`, `theme.rs`, `panes.rs`, `pane.rs`, `gutter.rs`, `scrollbar.rs`, `tab_bar.rs`, `breadcrumbs.rs`, `status_bar.rs`, `minibuffer.rs`, `spinner.rs`, `dashboard.rs`, `popup.rs`, `picker.rs`, `dock_pane.rs`, `icons.rs`, `guides.rs`, `rounded.rs`, `lib.rs` |
| `glyph` | `clipboard.rs`, `keys.rs` and `mouse.rs` (`winit` events), `blink.rs`, `logo.rs`, `link.rs` (web links) |

## Editing

Mostly no domain: commands change `Editor` in place. Parses and edits a
server hears of go out as `Syntax` and `Lsp`, the system clipboard as
`Ui`, shell commands as `Shell`. Topics: [editing-model.md](editing-model.md), [core.md](core.md).

| Crate | Files |
|---|---|
| `glyph-core` | All of it: `text.rs` (the rope), `change.rs`, `transaction.rs`, `selection.rs`, `history.rs`, `history/saved.rs` (the history as bytes), `position.rs`, `line_table.rs`, `grapheme.rs`, `diff.rs`, `diff/slide.rs`, `search.rs` |
| `glyph-editor` | `command.rs` (registry, `Context`), `commands.rs` (built-in commands), `keymap.rs`, `input.rs` and `editor/input.rs` (keys, counts, pending keys), `mode.rs`, `cursor.rs`, `clock.rs` (clock times of edits), `register.rs`, `edit.rs`, `edit/` (motions, objects, surround, pairs, indentation, moving text, comments, joining lines, numbers, snippets, labels, jumps, selections), `tag.rs` (HTML and XML elements), `editor/spots.rs` (jump lists, marks), `repeat.rs` (`.`: recording and repeating the last change), `edit/history.rs` (`earlier`, `later`), `macros.rs` (`Q` / `q`: recording keys into a register and replaying them), `shell.rs` (selections through shell commands) |
| `glyph-config` | `keymap.rs` and `key.rs`, `default_keymap.toml` |
| `glyph` | `shell.rs` (running a shell command once per selection), `app/shell.rs` |
| `glyph-ui` | `status_bar.rs` (mode, pending keys, the register a macro records into) |

## Panels

No domain of their own: panels show what the editor already holds. Topics:
[editing-model.md](editing-model.md#panels), [config.md](config.md#panels).

| Crate | Files |
|---|---|
| `glyph-editor` | `panels.rs` (focus, keys, commands), `panels/dock.rs`, `panels/panel.rs` (list, filter), `panels/problems.rs`, `panels/locations.rs` |
| `glyph-ui` | `dock_pane.rs` |

## Rendering

No domain; fonts and the logo load as `Ui` outcomes. Topic:
[render.md](render.md).

| Crate | Files |
|---|---|
| `glyph-render` | All of it: `gpu.rs`, `surface.rs`, `renderer.rs`, `scene.rs`, `quad.rs`, `shape.rs`, `image.rs`, `resize.rs`, `text.rs` and `text/` (shaping, line cache), `text_draw.rs`, `glyph_atlas.rs`, `block_on.rs`, shaders beside them; fonts in `../fonts/` |
| `glyph-ui` | `compositor.rs`, `panes.rs` and `pane.rs` (what is redrawn) |
| `glyph` | `app.rs` (frames), `profile.rs` (frame and job times), `logo.rs` |
