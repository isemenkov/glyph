//! Writing a comment: the box at its line, its keys, and the rows of the
//! comments under their lines.

use std::ops::Range;
use std::path::{Path, PathBuf};

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::grapheme::graphemes;
use glyph_core::{Rope, RopeSlice, Selection};
use unicode_width::UnicodeWidthStr;

use super::comments::{Comment, CommentKind, CommentOn, Place, Stage, open, selected_lines};
use super::{AgentPart, place};
use crate::command::Context;
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::diff::{ChangesBase, Hunk};
use crate::input::KeyPress;
use crate::markup::{Role, RoleSpan};
use crate::prompt::{Prompt, PromptKind};
use crate::rows::{Block, BlockSource, Guide, ROW_UNITS, RowGuide, Top, VirtualRow};
use crate::view::ViewId;
use crate::window::WindowId;

/// Cells of the bar and the space before a comment's text.
const BAR: usize = 2;
/// The fewest and the most cells of a comment's row and of its box.
const CELLS: (usize, usize) = (24, 100);
/// Rows of a box around its text, and rows of the view left beside it.
const FRAME: usize = 2;
const BESIDE: usize = 2;
const NOT_HERE: &str = "comments go on files of the project, on the conversation and on plans";

/// The box a comment is written in, laid over rows kept free for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentBox {
    pub view: ViewId,
    /// Its first row: row `index` of the block above `line`.
    pub line: usize,
    pub index: usize,
    pub title: String,
    /// The shown rows of the text.
    pub rows: Vec<String>,
    /// The row of `rows` and the char in it the cursor is before.
    pub caret: (usize, usize),
    /// The keys that do something, or the question to answer.
    pub hint: String,
    /// The cells its rows take at most.
    pub cells: usize,
}

impl CommentBox {
    /// The rows of the view it lies over.
    #[must_use]
    pub const fn height(&self) -> usize {
        self.rows.len() + FRAME
    }
}

/// A comment being written in a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Writing {
    comment: u64,
    view: ViewId,
    kind: CommentKind,
    /// What was typed when it was last looked at.
    text: String,
    /// Where the view was before a box above its first line.
    top: Option<Top>,
}

/// What a view's comment rows were last built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommentsKey {
    serial: u64,
    document: DocumentId,
    version: u64,
    width: usize,
    /// The comment written in the view and the rows of its box.
    writing: Option<(u64, usize)>,
    /// The base text beside the view.
    base: Option<DocumentId>,
}

/// Which text of a file a document holds.
enum Shown {
    Now(PathBuf),
    /// What the file held before, beside its text now.
    Before(PathBuf, DocumentId),
    Deleted(PathBuf),
}

/// `text` in rows of at most `room` cells as byte ranges, broken after
/// spaces, longer words by grapheme.
fn wrapped(text: &str, room: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        let (mut row, mut at, mut cells) = (start, start, 0);
        let mut space = None;
        for grapheme in graphemes(RopeSlice::from(line)) {
            let width = grapheme.width();
            let blank = grapheme == " ";
            while cells + width > room && at > row && !blank {
                let next = space.filter(|&after| after > row).unwrap_or(at);
                rows.push(row..next);
                row = next;
                cells = text[row..at].width();
            }
            cells += width;
            at += grapheme.len();
            if blank {
                space = Some(at);
            }
        }
        rows.push(row..end);
        start = end + 1;
    }
    rows
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

/// The row the byte is in and its place in the row's cells.
fn row_of(text: &str, rows: &[Range<usize>], byte: usize) -> (usize, usize) {
    let row = rows.partition_point(|row| row.start <= byte).max(1) - 1;
    (row, text[rows[row].start..byte].width())
}

/// The cells of a comment's text in a view `width` wide.
fn room(width: usize) -> usize {
    width.clamp(CELLS.0, CELLS.1) - 2 * BAR
}

fn bar(text: String, spans: Vec<RoleSpan>) -> VirtualRow {
    VirtualRow {
        text,
        spans,
        guides: vec![RowGuide {
            byte: 0,
            guide: Guide::Through,
            role: Role::Inlay,
        }],
        ..VirtualRow::default()
    }
}

fn rows_of(comment: &Comment, width: usize) -> Vec<VirtualRow> {
    let kind = format!("{:BAR$}{}  {}", "", comment.number, comment.kind.name());
    let status = format!(" · {}", comment.status());
    let span = |bytes, role| RoleSpan { bytes, role };
    let mut rows = vec![bar(
        format!("{kind}{status}"),
        vec![
            span(BAR..kind.len(), Role::Inlay),
            span(kind.len()..kind.len() + status.len(), Role::Dim),
        ],
    )];
    rows.extend(wrapped(&comment.text, room(width)).into_iter().map(|row| {
        let text = comment.text[row].trim_end();
        bar(format!("{:BAR$}{text}", ""), Vec::new())
    }));
    rows
}

pub(super) fn comment(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().write_comment(CommentKind::Change, false)
}

pub(super) fn ask(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().write_comment(CommentKind::Question, false)
}

pub(super) fn comment_file(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().write_comment(CommentKind::Change, true)
}

pub(super) fn edit(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().edit_comment()
}

impl Editor {
    fn shown_text(&self, document: DocumentId) -> Option<Shown> {
        let doc = self.documents.get(&document)?;
        if let Some(path) = doc.path() {
            return Some(Shown::Now(path.to_path_buf()));
        }
        if let Some(of) = doc.base_of {
            let path = self.documents.get(&of)?.path()?;
            return Some(Shown::Before(path.to_path_buf(), of));
        }
        self.deleted_path(document).map(Shown::Deleted)
    }

    /// Opens the box for a new comment on the selected lines, or on the
    /// file as a whole.
    fn write_comment(&mut self, kind: CommentKind, whole: bool) -> Result<(), EditorError> {
        if self.project_root().as_os_str().is_empty() {
            self.set_message("open a project first, comments are kept with it");
            return Ok(());
        }
        let view = self.window.focused;
        let document = self.focused_view().document;
        let doc = &self.documents[&document];
        let text = doc.rope.clone();
        let lines = selected_lines(text.slice(..), self.focused_view().selection());
        let quote = place::text_of(&text, &lines);
        let new = |on, path, quote: String, lines, place| Comment {
            id: 0,
            number: 0,
            kind,
            on,
            path,
            text: String::new(),
            quote,
            last: None,
            lines,
            place,
            stage: Stage::New,
            to: None,
            plan_of: None,
        };
        let on_file = |path| {
            let file = new(
                CommentOn::File,
                Some(path),
                String::new(),
                0..0,
                Place::File,
            );
            (file, None)
        };
        let said = doc.agent.and_then(AgentPart::commented);
        if let Some(on) = said.filter(|_| !whole) {
            let place = open(document, &text, &lines);
            let mut comment = new(on, None, quote, lines, place);
            if on == CommentOn::Plan {
                self.follow_agent_focus();
                comment.plan_of = Some(self.agents.current());
            }
            self.open_comment(view, comment, Some(&text));
            return Ok(());
        }
        let (comment, texts) = match self.shown_text(document) {
            Some(Shown::Now(path) | Shown::Deleted(path)) if whole => on_file(path),
            Some(Shown::Now(path)) => {
                let place = open(document, &text, &lines);
                (
                    new(CommentOn::Lines, Some(path), quote, lines, place),
                    Some(text),
                )
            }
            Some(Shown::Deleted(path)) => (
                new(CommentOn::Removed, Some(path), quote, lines, Place::File),
                None,
            ),
            Some(Shown::Before(path, of)) => {
                let Some((current, base)) = self.diff_split_of(view) else {
                    self.set_message(NOT_HERE);
                    return Ok(());
                };
                let now = self.documents[&of].rope.clone();
                let removed = self.removed_at(of, base, &lines);
                if let (false, Ok(at)) = (whole, removed) {
                    let at = at.min(now.len_lines() - 1);
                    let place = open(of, &now, &(at..at + 1));
                    (
                        new(CommentOn::Removed, Some(path), quote, lines, place),
                        Some(now),
                    )
                } else {
                    let first = removed.err().unwrap_or(0).min(now.len_lines() - 1);
                    self.focus(current)?;
                    if whole {
                        on_file(path)
                    } else {
                        let lines = first..(first + lines.len()).min(now.len_lines());
                        let at = Selection::point(now.line_to_char(first));
                        self.set_selection(current, at)?;
                        let quote = place::text_of(&now, &lines);
                        let place = open(of, &now, &lines);
                        (
                            new(CommentOn::Lines, Some(path), quote, lines, place),
                            Some(now),
                        )
                    }
                }
            }
            None => {
                self.set_message(NOT_HERE);
                return Ok(());
            }
        };
        self.open_comment(self.window.focused, comment, texts.as_ref());
        Ok(())
    }

    /// Where the old `lines` of a document are now: the line that took the
    /// place of the removed ones, or as an error the first of lines still
    /// there.
    fn removed_at(
        &self,
        document: DocumentId,
        base: ChangesBase,
        lines: &Range<usize>,
    ) -> Result<usize, usize> {
        let hunks: &[Hunk] = self
            .documents
            .get(&document)
            .and_then(|doc| doc.changes_against(base))
            .map_or(&[], |changes| changes.shown(base));
        let next = hunks.partition_point(|hunk| hunk.base.end <= lines.start);
        match hunks.get(next) {
            Some(hunk) if hunk.base.start < lines.end => Ok(hunk.current.start),
            _ => Err(next.checked_sub(1).map_or(lines.start, |last| {
                let last = &hunks[last];
                last.current.end + (lines.start - last.base.end)
            })),
        }
    }

    fn open_comment(&mut self, view: ViewId, comment: Comment, text: Option<&Rope>) {
        let id = self.agents.comments.add(comment, text);
        self.open_comment_box(view, id);
    }

    fn open_comment_box(&mut self, view: ViewId, id: u64) {
        let Some(comment) = self.agents.comments.get(id) else {
            return;
        };
        let kind = comment.kind;
        let text = comment.text.clone();
        let top = (self.comment_line(comment, view) == Some(0))
            .then(|| self.views.get(&view).map(|view| view.top))
            .flatten();
        self.open_prompt(Prompt::with_input(
            PromptKind::AgentComment {
                comment: id,
                kind,
                dropping: false,
            },
            "",
            text.clone(),
        ));
        let writing = Writing {
            comment: id,
            view,
            kind,
            text,
            top,
        };
        self.agents.comments.boxes.insert(self.window.id, writing);
        self.agents.comments.wanted = None;
    }

    fn edit_comment(&mut self) -> Result<(), EditorError> {
        let Some(id) = self.comment_here() else {
            return Ok(());
        };
        let Some(comment) = self.agents.comments.get(id) else {
            return Ok(());
        };
        if comment.stage != Stage::Draft {
            self.set_message("this comment was sent already, write another one");
            return Ok(());
        }
        let view = self.window.focused;
        if self.window.panel_focus.is_none() && self.comment_line(comment, view).is_some() {
            self.open_comment_box(view, id);
            return Ok(());
        }
        let Some(spot) = self.comment_spot(comment) else {
            self.set_message("what this comment is on is gone, delete it or send it as it is");
            return Ok(());
        };
        self.open_spot_from_panel(spot)?;
        self.agents.comments.wanted = Some((self.window.id, id));
        self.open_wanted_comment();
        Ok(())
    }

    /// Opens the box of the comment gone to, once its file shows.
    fn open_wanted_comment(&mut self) {
        let Some((window, id)) = self.agents.comments.wanted else {
            return;
        };
        if window != self.window.id {
            return;
        }
        let view = self.window.focused;
        let shows = self
            .agents
            .comments
            .get(id)
            .is_some_and(|comment| self.comment_line(comment, view).is_some());
        if shows && self.window.prompt.is_none() {
            self.open_comment_box(view, id);
        } else if self.window.pending_jump.is_none() {
            self.agents.comments.wanted = None;
        }
    }

    /// The fixed keys of the box; `None` for those every prompt has.
    pub(crate) fn comment_box_key(
        &mut self,
        press: &KeyPress,
        dropping: bool,
    ) -> Option<Result<(), EditorError>> {
        let keys = || std::iter::once(press.key).chain(press.fallback);
        if dropping {
            let yes = keys().any(|key| key == plain(KeyCode::Char('y')));
            if yes {
                self.drop_comment();
            } else {
                self.set_comment_box(|_, dropping| *dropping = false);
            }
            return Some(Ok(()));
        }
        keys()
            .find_map(|key| self.comment_key(key))
            .map(|()| Ok(()))
    }

    fn comment_key(&mut self, key: Key) -> Option<()> {
        let prompt = self.window.prompt.as_mut()?;
        let ctrl = |c| Key {
            code: KeyCode::Char(c),
            mods: Modifiers::CTRL,
        };
        let blank = prompt.input().trim().is_empty();
        match key.code {
            KeyCode::Enter if key.mods.is_empty() => self.accept_comment(),
            KeyCode::Enter if key.mods == Modifiers::ALT => prompt.insert("\n"),
            KeyCode::Tab if key.mods.is_empty() => {
                self.set_comment_box(|kind, _| *kind = kind.other());
            }
            KeyCode::Tab => {}
            KeyCode::Esc | KeyCode::Char('c') if key == plain(KeyCode::Esc) || key == ctrl('c') => {
                if blank || self.comment_is_as_kept() {
                    self.drop_comment();
                } else {
                    self.set_comment_box(|_, dropping| *dropping = true);
                }
            }
            KeyCode::Backspace if key.mods.is_empty() && prompt.input().is_empty() => {}
            KeyCode::Up | KeyCode::Down if key.mods.is_empty() => {
                self.move_in_comment(|row, cell| {
                    let next = if key.code == KeyCode::Up {
                        row.checked_sub(1)?
                    } else {
                        row + 1
                    };
                    Some((next, cell))
                });
            }
            KeyCode::Home if key.mods.is_empty() => {
                self.move_in_comment(|row, _| Some((row, 0)));
            }
            KeyCode::End if key.mods.is_empty() => {
                self.move_in_comment(|row, _| Some((row, usize::MAX)));
            }
            _ if key == ctrl('a') => self.move_in_comment(|row, _| Some((row, 0))),
            _ if key == ctrl('e') => self.move_in_comment(|row, _| Some((row, usize::MAX))),
            _ if key == ctrl('u') => {
                let input = prompt.input();
                let before = &input[..byte_of(input, prompt.cursor())];
                let line = before.rsplit('\n').next().unwrap_or_default();
                let start = prompt.cursor() - line.chars().count();
                while prompt.cursor() > start {
                    prompt.backspace();
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// Moves the cursor to the row and the cell `to` makes of its own.
    fn move_in_comment(&mut self, to: impl FnOnce(usize, usize) -> Option<(usize, usize)>) {
        let Some(writing) = self.agents.comments.boxes.get(&self.window.id) else {
            return;
        };
        let width = self.views.get(&writing.view).map_or(0, |view| view.width);
        let Some(prompt) = &mut self.window.prompt else {
            return;
        };
        let text = prompt.input();
        let rows = wrapped(text, room(width));
        let (row, cell) = row_of(text, &rows, byte_of(text, prompt.cursor()));
        let Some((row, cell)) = to(row, cell) else {
            return;
        };
        let Some(row) = rows.get(row) else {
            return;
        };
        let mut byte = row.start;
        let mut cells = 0;
        for grapheme in graphemes(RopeSlice::from(&text[row.clone()])) {
            cells += grapheme.width();
            if cells > cell {
                break;
            }
            byte += grapheme.len();
        }
        let next_row = rows.iter().any(|next| next.start == row.end);
        if next_row && byte == row.end && byte > row.start {
            let last = graphemes(RopeSlice::from(&text[row.clone()])).last();
            byte -= last.map_or(0, |last| last.len());
        }
        let chars = text[..byte].chars().count();
        prompt.set_cursor(chars);
    }

    fn set_comment_box(&mut self, change: impl FnOnce(&mut CommentKind, &mut bool)) {
        if let Some(prompt) = &mut self.window.prompt
            && let PromptKind::AgentComment {
                comment,
                mut kind,
                mut dropping,
            } = *prompt.kind()
        {
            change(&mut kind, &mut dropping);
            prompt.set_kind(PromptKind::AgentComment {
                comment,
                kind,
                dropping,
            });
        }
    }

    /// Whether the box holds what is kept already.
    fn comment_is_as_kept(&self) -> bool {
        self.window.prompt.as_ref().is_some_and(|prompt| {
            let PromptKind::AgentComment { comment, kind, .. } = *prompt.kind() else {
                return false;
            };
            self.agents.comments.get(comment).is_some_and(|kept| {
                kept.stage != Stage::New && kept.text == prompt.input() && kept.kind == kind
            })
        })
    }

    fn accept_comment(&mut self) {
        let Some(prompt) = &self.window.prompt else {
            return;
        };
        let PromptKind::AgentComment { comment, kind, .. } = *prompt.kind() else {
            return;
        };
        let text = prompt.input().trim_end().to_owned();
        let new = self
            .agents
            .comments
            .get(comment)
            .is_none_or(|kept| kept.stage == Stage::New);
        if text.trim().is_empty() {
            if new {
                self.drop_comment();
            } else {
                self.set_message(
                    "a comment without text is not kept, exp_agents_comment_delete deletes it",
                );
            }
            return;
        }
        self.close_comment_box();
        self.keep_comment(comment, kind, text);
    }

    fn keep_comment(&mut self, id: u64, kind: CommentKind, text: String) {
        let comments = &mut self.agents.comments;
        if let Some(comment) = comments.get_mut(id) {
            comment.kind = kind;
            comment.text = text;
            if comment.stage == Stage::New {
                comment.stage = Stage::Draft;
            }
            comments.changed();
        }
    }

    /// Closes the box and leaves the comment as it was kept, if it was.
    fn drop_comment(&mut self) {
        if let Some(id) = self.close_comment_box() {
            self.forget_new_comment(id);
        }
    }

    fn forget_new_comment(&mut self, id: u64) {
        let comments = &mut self.agents.comments;
        if comments
            .get(id)
            .is_some_and(|comment| comment.stage == Stage::New)
        {
            comments.remove(id);
        }
    }

    /// Closes the box of the active window; its comment.
    fn close_comment_box(&mut self) -> Option<u64> {
        self.window
            .prompt
            .take_if(|prompt| matches!(prompt.kind(), PromptKind::AgentComment { .. }));
        let writing = self.agents.comments.boxes.remove(&self.window.id)?;
        if let Some(top) = writing.top {
            let view = writing.view;
            self.sync_view_comments(view);
            let _ = self.scroll_view_top(view, top);
        }
        Some(writing.comment)
    }

    /// Closes the boxes whose comment is gone or shows nowhere, and keeps
    /// what was typed in one another prompt or a closed window took.
    pub(super) fn settle_comment_boxes(&mut self) {
        self.open_wanted_comment();
        let windows: Vec<WindowId> = self.agents.comments.boxes.keys().copied().collect();
        for window in windows {
            let known = self.in_window(window, Self::settle_comment_box);
            if known.is_none()
                && let Some(writing) = self.agents.comments.boxes.remove(&window)
            {
                self.keep_typed(&writing);
            }
        }
        let stray = matches!(
            self.window.prompt.as_ref().map(Prompt::kind),
            Some(PromptKind::AgentComment { .. })
        ) && !self.agents.comments.boxes.contains_key(&self.window.id);
        if stray {
            self.window.prompt = None;
        }
    }

    fn settle_comment_box(&mut self) {
        let id = self.window.id;
        let Some(writing) = self.agents.comments.boxes.get(&id) else {
            return;
        };
        let typed = self.window.prompt.as_ref().and_then(|prompt| {
            let PromptKind::AgentComment { comment, kind, .. } = *prompt.kind() else {
                return None;
            };
            (comment == writing.comment).then(|| (kind, prompt.input().to_owned()))
        });
        let shows = self
            .agents
            .comments
            .get(writing.comment)
            .is_some_and(|comment| self.comment_line(comment, writing.view).is_some());
        let open = typed.is_some();
        if let Some(writing) = self.agents.comments.boxes.get_mut(&id) {
            if let Some((kind, text)) = typed {
                writing.kind = kind;
                writing.text = text;
            }
            if open && shows {
                return;
            }
            let writing = writing.clone();
            self.close_comment_box();
            self.keep_typed(&writing);
        }
    }

    fn keep_typed(&mut self, writing: &Writing) {
        let text = writing.text.trim_end();
        if text.trim().is_empty() {
            self.forget_new_comment(writing.comment);
        } else {
            self.keep_comment(writing.comment, writing.kind, text.to_owned());
        }
    }

    /// The box open in the active window.
    #[must_use]
    pub fn comment_box(&self) -> Option<CommentBox> {
        let writing = self.agents.comments.boxes.get(&self.window.id)?;
        let prompt = self.window.prompt.as_ref()?;
        let PromptKind::AgentComment {
            comment,
            kind,
            dropping,
        } = *prompt.kind()
        else {
            return None;
        };
        let comment = self.agents.comments.get(comment)?;
        let view = self.views.get(&writing.view)?;
        let line = self.comment_line(comment, writing.view)?;
        let text = prompt.input();
        let room = room(view.width);
        let rows = wrapped(text, room);
        let cursor = byte_of(text, prompt.cursor());
        let (row, _) = row_of(text, &rows, cursor);
        let most = view.height.saturating_sub(FRAME + BESIDE).max(1);
        let first = (row + 1).saturating_sub(most);
        let index: usize = self
            .comments_on(writing.view)
            .into_iter()
            .take_while(|&(at, other)| (at, other.id) < (line, comment.id))
            .filter(|&(at, _)| at == line)
            .map(|(_, other)| rows_of(other, view.width).len())
            .sum();
        let before = [BlockSource::Test, BlockSource::Diagnostics]
            .into_iter()
            .flat_map(|source| view.rows.of(source))
            .filter(|block| block.line == line)
            .map(|block| block.rows.len())
            .sum::<usize>();
        let hint = if dropping {
            "drop what you wrote? y drops it, any other key goes on".to_owned()
        } else {
            format!(
                "ret keep · A-ret new line · tab {} · esc drop",
                kind.other().name()
            )
        };
        Some(CommentBox {
            view: writing.view,
            line,
            index: before + index,
            title: format!("comment · {}", kind.name()),
            caret: (row - first, text[rows[row].start..cursor].chars().count()),
            rows: rows
                .into_iter()
                .skip(first)
                .take(most)
                .map(|row| text[row].to_owned())
                .collect(),
            hint,
            cells: room,
        })
    }

    /// The line a comment's rows are above of in the view; `None` where it
    /// does not show.
    pub(super) fn comment_line(&self, comment: &Comment, view: ViewId) -> Option<usize> {
        let document = self.views.get(&view)?.document;
        let doc = self.documents.get(&document)?;
        let here = match &comment.place {
            Place::Open {
                document: at,
                chars,
                ..
            } if *at == document => Some(place::lines_of(&doc.rope, chars)),
            _ => None,
        };
        let path = comment.path.as_deref();
        let shown = || self.shown_text(document);
        match (comment.on, here) {
            (CommentOn::Lines | CommentOn::Answer | CommentOn::Plan, Some(lines)) => {
                Some(lines.end)
            }
            (CommentOn::Removed, Some(lines)) => {
                let beside = self
                    .base_beside(view)
                    .is_some_and(|base| self.holds_removed(comment, base));
                (!beside).then_some(lines.start)
            }
            (CommentOn::Removed, None) => match shown()? {
                Shown::Before(own, _) | Shown::Deleted(own) => (path == Some(own.as_path())
                    && self.holds_removed(comment, document))
                .then_some(comment.lines.end),
                Shown::Now(own) => is_on(comment, &own).then_some(0),
            },
            (CommentOn::Lines | CommentOn::File, None) => match shown()? {
                Shown::Now(own) | Shown::Deleted(own) => is_on(comment, &own).then_some(0),
                Shown::Before(..) => None,
            },
            (CommentOn::Answer | CommentOn::Plan | CommentOn::File, _) => None,
        }
    }

    /// Whether the document's text holds the removed lines where they
    /// were.
    fn holds_removed(&self, comment: &Comment, document: DocumentId) -> bool {
        self.documents.get(&document).is_some_and(|doc| {
            comment.lines.end <= doc.rope.len_lines()
                && place::text_of(&doc.rope, &comment.lines) == comment.quote
        })
    }

    /// The view's comments and their lines, in the order they show.
    fn comments_on(&self, view: ViewId) -> Vec<(usize, &Comment)> {
        let mut shown: Vec<(usize, &Comment)> = self
            .agents
            .comments
            .all
            .iter()
            .filter_map(|comment| Some((self.comment_line(comment, view)?, comment)))
            .collect();
        shown.sort_by_key(|&(line, comment)| (line, comment.id));
        shown
    }

    pub(super) fn sync_comment_rows(&mut self) {
        self.in_every_window(|editor| {
            for view in editor.window.layout.leaves() {
                editor.sync_view_comments(view);
            }
        });
    }

    fn sync_view_comments(&mut self, view: ViewId) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        if self.agents.comments.all.is_empty() && v.rows.of(BlockSource::Comments).is_empty() {
            return;
        }
        let Some(doc) = self.documents.get(&v.document) else {
            return;
        };
        let writing = self
            .agents
            .comments
            .boxes
            .get(&self.window.id)
            .filter(|writing| writing.view == view)
            .and_then(|_| self.comment_box());
        let key = CommentsKey {
            serial: self.agents.comments.serial,
            document: v.document,
            version: doc.version,
            width: v.width,
            writing: self
                .agents
                .comments
                .boxes
                .get(&self.window.id)
                .zip(writing.as_ref())
                .map(|(own, shown)| (own.comment, shown.height())),
            base: self.base_beside(view),
        };
        if v.comments_key == Some(key) {
            return;
        }
        let mut blocks: Vec<Block> = Vec::new();
        for (line, comment) in self.comments_on(view) {
            let rows = match key.writing {
                Some((id, rows)) if id == comment.id => vec![VirtualRow::default(); rows],
                _ if comment.stage == Stage::New => continue,
                _ => rows_of(comment, v.width),
            };
            blocks.push(Block {
                line,
                rows: rows.into(),
            });
        }
        let had = !v.rows.of(BlockSource::Comments).is_empty();
        if had || !blocks.is_empty() {
            let _ = self.set_blocks_holding_cursor(view, BlockSource::Comments, blocks);
        }
        if let Some(v) = self.views.get_mut(&view) {
            v.comments_key = Some(key);
        }
        if let Some(shown) = writing {
            self.scroll_to_comment_box(&shown);
        }
    }

    /// Scrolls as little as shows the whole box.
    fn scroll_to_comment_box(&mut self, shown: &CommentBox) {
        let Some(v) = self.views.get(&shown.view) else {
            return;
        };
        let Some(layout) = self.layout_of(v) else {
            return;
        };
        let row = |index| Top {
            line: shown.line,
            skip: shown.index + index,
        };
        let highest = layout.backward_units(row(shown.height() - 1), v.height.max(1) * ROW_UNITS);
        let top = layout.clamp(v.top).min(row(0)).max(highest);
        if let Some(v) = self.views.get_mut(&shown.view) {
            v.top = top;
        }
    }
}

fn is_on(comment: &Comment, path: &Path) -> bool {
    comment.place == Place::File && comment.path.as_deref() == Some(path)
}

const fn plain(code: KeyCode) -> Key {
    Key {
        code,
        mods: Modifiers::NONE,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn rows(text: &str, room: usize) -> Vec<&str> {
        wrapped(text, room)
            .into_iter()
            .map(|row| &text[row])
            .collect()
    }

    #[test]
    fn text_breaks_after_spaces_and_long_words_anywhere() {
        assert_eq!(rows("", 8), [""]);
        assert_eq!(rows("one two three", 8), ["one two ", "three"]);
        assert_eq!(rows("one\n\ntwo", 8), ["one", "", "two"]);
        assert_eq!(rows("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(rows("ab 漢字漢字", 5), ["ab ", "漢字", "漢字"]);
        assert_eq!(rows("one two  ", 7), ["one two  "]);
    }

    proptest! {
        #[test]
        fn rows_hold_the_whole_text_in_their_room(
            text in "[a-c \n漢]{0,60}",
            room in 2..12_usize,
        ) {
            let rows = wrapped(&text, room);
            let joined: String = rows.iter().map(|row| &text[row.clone()]).collect();
            prop_assert_eq!(joined, text.replace('\n', ""));
            for row in &rows {
                prop_assert!(text[row.clone()].trim_end().width() <= room);
            }
            for byte in text.char_indices().map(|(byte, _)| byte) {
                let (row, _) = row_of(&text, &rows, byte);
                prop_assert!(rows[row].start <= byte && byte <= rows[row].end);
            }
        }
    }
}
