//! Blame: who last changed the cursor's line, read with `git blame` over
//! the document's text as it is, once per version and base. `git_blame_line`
//! shows it in a popup; `toggle_inline_blame` shows a note after the
//! focused view's cursor line.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_core::Rope;
use glyph_git::{Blame, BlameCommit, ObjectId, Repo};

use crate::command::{Command, Context, Scope};
use crate::cursor::cursor_position;
use crate::document::{DocumentId, Encoding};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::log::civil_date;
use crate::markup::{Markup, Role};
use crate::mode::Mode;
use crate::popup::PopupTarget;
use crate::register::CLIPBOARD;
use crate::request::{GitRequest, Request};
use crate::view::ViewId;
use crate::window::WindowId;

/// How long the cursor rests on a line before the note asks for a blame
/// it has not read.
pub const BLAME_REST: Duration = Duration::from_millis(500);
const HASH_CHARS: usize = 7;

pub(crate) const BUILTIN: [Command; 2] = [
    Command {
        name: "git_blame_line",
        doc: "Show who last changed the cursor's line, in which commit and when.",
        run: git_blame_line,
        scope: Scope::Text,
    },
    Command {
        name: "toggle_inline_blame",
        doc: "Show who last changed the cursor's line after its text, or stop showing it.",
        run: toggle_inline_blame,
        scope: Scope::Global,
    },
];

/// A blame as the binary read it, with the path git knows the file by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameRead {
    pub blame: Blame,
    pub path: String,
}

/// What a blame was read for: the document's version and base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    version: u64,
    generation: u64,
}

/// A document's blame: the last answer and the one asked for.
#[derive(Debug, Clone, Default)]
pub(crate) struct DocBlame {
    read: Option<(Key, Arc<Result<BlameRead, String>>)>,
    asking: Option<(u64, Key)>,
}

/// The note after the cursor line: what it shows and on which line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameNote {
    pub line: usize,
    pub text: String,
}

/// Where the focused view's cursor was last seen and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    window: WindowId,
    view: ViewId,
    document: DocumentId,
    line: usize,
    version: u64,
    insert: bool,
}

/// A popup waiting for its blame.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    window: WindowId,
    view: ViewId,
    document: DocumentId,
    line: usize,
}

#[derive(Debug, Default)]
pub(crate) struct BlameState {
    seq: u64,
    note: bool,
    rest: Option<(Spot, Instant)>,
    popup: Option<Waiting>,
}

impl BlameState {
    pub(crate) const fn leave(&mut self) {
        self.popup = None;
        self.rest = None;
    }
}

/// The commit a blame popup names: `ret` opens it in the git log, `y`
/// copies its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlameTarget {
    pub(crate) repo: Repo,
    pub(crate) id: ObjectId,
}

fn short(id: &ObjectId) -> &str {
    &id.as_str()[..HASH_CHARS]
}

/// `2026-10-02 14:03 +0200`: Unix seconds `time` in the zone `zone`
/// minutes from UTC.
fn zoned_time(time: i64, zone: i32) -> String {
    let local = time + i64::from(zone) * 60;
    let minutes = local.rem_euclid(86_400) / 60;
    let sign = if zone < 0 { '-' } else { '+' };
    let offset = zone.unsigned_abs();
    format!(
        "{} {:02}:{:02} {sign}{:02}{:02}",
        civil_date(local),
        minutes / 60,
        minutes % 60,
        offset / 60,
        offset % 60
    )
}

/// How long before `now` `time` was: `now`, `5 min ago`, `3 h ago`,
/// `2 d ago`, `4 mo ago`, `2 y ago`.
pub(crate) fn age(now: i64, time: i64) -> String {
    let seconds = now.saturating_sub(time).max(0);
    let days = seconds / 86_400;
    match seconds {
        0..60 => "now".to_owned(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        _ if days < 30 => format!("{days} d ago"),
        _ if days < 365 => format!("{} mo ago", days / 30),
        _ => format!("{} y ago", days / 365),
    }
}

/// The note's text: `Ann Author, 3 d ago · Subject`.
fn note_text(commit: &BlameCommit, now: i64) -> String {
    if !commit.committed() {
        return "not committed yet".to_owned();
    }
    format!(
        "{}, {} · {}",
        commit.author,
        age(now, commit.time),
        commit.summary
    )
}

/// The popup: short hash, author with mail, date, the summary, the path
/// when the commit had the file under another one, and the keys.
fn popup_markup(commit: &BlameCommit, path: &str, now: i64) -> Markup {
    let mut markup = Markup::default();
    if !commit.committed() {
        markup.push_paragraph(vec![("not committed yet".to_owned(), Role::Dim)]);
        return markup;
    }
    markup.push_paragraph(vec![
        (short(&commit.id).to_owned(), Role::Code),
        (format!("  {}", commit.author), Role::Text),
        (format!(" <{}>", commit.mail), Role::Dim),
    ]);
    markup.push_paragraph(vec![(
        format!(
            "{} ({})",
            zoned_time(commit.time, commit.zone),
            age(now, commit.time)
        ),
        Role::Dim,
    )]);
    if commit.filename != path {
        markup.push_paragraph(vec![
            ("as ".to_owned(), Role::Dim),
            (commit.filename.clone(), Role::Code),
        ]);
    }
    markup.push_rule();
    markup.push_plain(&commit.summary);
    markup.push_rule();
    markup.push_paragraph(vec![
        ("ret".to_owned(), Role::Code),
        (" open in the git log  ".to_owned(), Role::Dim),
        ("y".to_owned(), Role::Code),
        (" copy the hash".to_owned(), Role::Dim),
    ]);
    markup
}

impl Editor {
    fn blame_key(&self, document: DocumentId) -> Option<Key> {
        let doc = self.documents.get(&document)?;
        Some(Key {
            version: doc.version,
            generation: doc.git.compared.generation,
        })
    }

    /// The blame read for the document as it is now.
    fn current_blame(&self, document: DocumentId) -> Option<&Arc<Result<BlameRead, String>>> {
        let key = self.blame_key(document)?;
        let (read, result) = self.documents.get(&document)?.git.blame.read.as_ref()?;
        (*read == key).then_some(result)
    }

    fn now_unix(&self) -> i64 {
        i64::try_from((self.pickers.clock)()).unwrap_or(i64::MAX)
    }

    /// Asks for the document's blame as it is now unless that is asked
    /// already; `commanded` shows the loader.
    fn ask_blame(&mut self, document: DocumentId, commanded: bool) {
        let Some(key) = self.blame_key(document) else {
            return;
        };
        let Some(doc) = self.documents.get(&document) else {
            return;
        };
        if doc.git.blame.asking.is_some_and(|(_, asked)| asked == key) {
            return;
        }
        let (Some(repo), Some(path)) = (doc.git_repo().cloned(), doc.path().map(PathBuf::from))
        else {
            return;
        };
        let text: Rope = doc.rope.clone();
        let bom = doc.encoding() == Encoding::Utf8Bom;
        self.git.blame.seq += 1;
        let seq = self.git.blame.seq;
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.git.blame.asking = Some((seq, key));
        }
        self.requests.push(Request::Git(GitRequest::Blame {
            seq,
            document,
            repo,
            path,
            text,
            bom,
            commanded,
        }));
    }

    /// `git_blame_line`: the popup for the primary cursor's line, at
    /// once when the blame of the text as it is was read, else once it is.
    fn blame_line(&mut self) {
        let view = self.window.focused;
        let document = self.focused_view().document;
        if self.focused_repo_file().is_none() {
            return;
        }
        let doc = self.focused_document();
        let text = doc.rope.slice(..);
        let line = text.char_to_line(cursor_position(
            text,
            self.focused_view().selection.primary(),
        ));
        if self.current_blame(document).is_some() {
            self.git.blame.popup = None;
            self.show_blame_popup(view, document, line);
            return;
        }
        self.git.blame.popup = Some(Waiting {
            window: self.window.id,
            view,
            document,
            line,
        });
        self.ask_blame(document, true);
    }

    /// The popup at the primary cursor of `view` for `line`, or the
    /// failure in the status bar.
    fn show_blame_popup(&mut self, view: ViewId, document: DocumentId, line: usize) {
        let Some(result) = self.current_blame(document).cloned() else {
            return;
        };
        let read = match result.as_ref() {
            Ok(read) => read,
            Err(message) => {
                self.set_message(message.clone());
                return;
            }
        };
        let Some(commit) = read.blame.line(line) else {
            self.set_message("no blame for this line");
            return;
        };
        let markup = popup_markup(commit, &read.path, self.now_unix());
        let target = commit.committed().then(|| {
            self.documents[&document]
                .git_repo()
                .cloned()
                .map(|repo| BlameTarget {
                    repo,
                    id: commit.id.clone(),
                })
        });
        let anchor = {
            let text = self.documents[&document].rope.slice(..);
            cursor_position(text, self.views[&view].selection.primary())
        };
        self.open_info_popup(view, document, anchor, markup);
        self.window
            .popups
            .set_hover_target(target.flatten().map(PopupTarget::Blame));
    }

    /// The answer to `GitRequest::Blame` `seq` for `document`, kept for
    /// the version and base it was asked at; a popup waiting for it
    /// opens in the window that asked when the cursor is still on its
    /// line. True when taken.
    pub fn git_blame(
        &mut self,
        seq: u64,
        document: DocumentId,
        result: Result<BlameRead, String>,
    ) -> bool {
        let Some(doc) = self.documents.get_mut(&document) else {
            return false;
        };
        let Some((_, key)) = doc.git.blame.asking.take_if(|(asked, _)| *asked == seq) else {
            return false;
        };
        doc.git.blame.read = Some((key, Arc::new(result)));
        let Some(waiting) = self.git.blame.popup.filter(|w| w.document == document) else {
            return true;
        };
        if self.blame_key(document) != Some(key) {
            self.ask_blame(document, true);
            return true;
        }
        self.git.blame.popup = None;
        self.in_window(waiting.window, |editor| {
            if editor.window.focused != waiting.view {
                return;
            }
            let Some(view) = editor.views.get(&waiting.view) else {
                return;
            };
            if view.document != document {
                return;
            }
            let text = editor.documents[&document].rope.slice(..);
            let line = text.char_to_line(cursor_position(text, view.selection.primary()));
            if line == waiting.line {
                editor.show_blame_popup(waiting.view, document, line);
            }
        });
        true
    }

    /// Whether the note after the cursor line is on; `toggle_inline_blame`
    /// flips it for the run.
    #[must_use]
    pub const fn inline_blame_shown(&self) -> bool {
        self.git.blame.note
    }

    pub fn set_inline_blame_shown(&mut self, shown: bool) {
        self.git.blame.note = shown;
        self.git.blame.rest = None;
    }

    /// Where the focused view's cursor is.
    fn blame_spot(&self) -> Option<Spot> {
        let view = self.views.get(&self.window.focused)?;
        let doc = self.documents.get(&view.document)?;
        doc.git_repo()?;
        let text = doc.rope.slice(..);
        Some(Spot {
            window: self.window.id,
            view: self.window.focused,
            document: view.document,
            line: text.char_to_line(cursor_position(text, view.selection.primary())),
            version: doc.version,
            insert: self.window.mode == Mode::Insert,
        })
    }

    /// Notes where the focused view's cursor is at `now`; the note asks
    /// for a blame once it rested there for `BLAME_REST`. Called after
    /// every batch of input and answers.
    pub fn settle_blame(&mut self, now: Instant) {
        if !self.git.blame.note {
            return;
        }
        let spot = self.blame_spot();
        match (spot, self.git.blame.rest) {
            (Some(spot), Some((rested, _))) if rested == spot => {}
            (Some(spot), _) => self.git.blame.rest = Some((spot, now)),
            (None, _) => self.git.blame.rest = None,
        }
    }

    /// When the note asks for the blame of the line the cursor rests on.
    pub(crate) fn blame_deadline(&self) -> Option<Instant> {
        let (spot, since) = self.git.blame.rest?;
        if !self.git.blame.note || spot.insert || self.blame_spot() != Some(spot) {
            return None;
        }
        let doc = self.documents.get(&spot.document)?;
        if doc.git.blame.asking.is_some() || self.current_blame(spot.document).is_some() {
            return None;
        }
        Some(since + BLAME_REST)
    }

    pub(crate) fn blame_tick(&mut self, now: Instant) {
        if self.blame_deadline().is_some_and(|at| at <= now)
            && let Some((spot, _)) = self.git.blame.rest
        {
            self.ask_blame(spot.document, false);
        }
    }

    /// The note after the cursor line of `view` when the note is on and
    /// `view` is focused in its window and not typing: who last changed
    /// the line, read for the text as it is. None on a line whose
    /// diagnostics show on rows under it.
    #[must_use]
    pub fn blame_note(&self, view: ViewId) -> Option<BlameNote> {
        if !self.git.blame.note {
            return None;
        }
        let window = self.all_windows().find(|window| window.focused == view)?;
        if window.mode == Mode::Insert {
            return None;
        }
        let v = self.views.get(&view)?;
        let result = self.current_blame(v.document)?;
        let read = result.as_ref().as_ref().ok()?;
        let text = self.documents.get(&v.document)?.rope.slice(..);
        let line = text.char_to_line(cursor_position(text, v.selection.primary()));
        if v.diagnostic_lines.binary_search(&line).is_ok() {
            return None;
        }
        let commit = read.blame.line(line)?;
        Some(BlameNote {
            line,
            text: note_text(commit, self.now_unix()),
        })
    }

    /// `ret` in a blame popup: the git log at its commit.
    pub(crate) fn open_blame_commit(&mut self, target: BlameTarget) {
        let name = short(&target.id).to_owned();
        self.open_git_log_at(target.repo, target.id, name);
    }

    /// `y` in a blame popup: its commit's full hash to the clipboard.
    pub(crate) fn copy_blame_hash(&mut self, target: &BlameTarget) {
        self.write_register(CLIPBOARD, vec![Rope::from(target.id.as_str())]);
        self.set_message(format!("copied {}", short(&target.id)));
    }
}

#[allow(clippy::unnecessary_wraps)]
fn git_blame_line(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().blame_line();
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn toggle_inline_blame(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    let shown = !editor.inline_blame_shown();
    editor.set_inline_blame_shown(shown);
    editor.set_message(if shown {
        "inline blame shown"
    } else {
        "inline blame hidden"
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_show_in_the_authors_zone() {
        assert_eq!(zoned_time(0, 0), "1970-01-01 00:00 +0000");
        assert_eq!(zoned_time(1_797_331_085, 120), "2026-12-15 12:38 +0200");
        assert_eq!(zoned_time(30 * 60, -330), "1969-12-31 19:00 -0530");
    }

    #[test]
    fn ages_grow_from_now_to_years() {
        let now = 1_000_000_000;
        assert_eq!(age(now, now + 5), "now");
        assert_eq!(age(now, now - 59), "now");
        assert_eq!(age(now, now - 300), "5 min ago");
        assert_eq!(age(now, now - 3 * 3_600), "3 h ago");
        assert_eq!(age(now, now - 2 * 86_400), "2 d ago");
        assert_eq!(age(now, now - 29 * 86_400), "29 d ago");
        assert_eq!(age(now, now - 30 * 86_400), "1 mo ago");
        assert_eq!(age(now, now - 95 * 86_400), "3 mo ago");
        assert_eq!(age(now, now - 364 * 86_400), "12 mo ago");
        assert_eq!(age(now, now - 365 * 86_400), "1 y ago");
        assert_eq!(age(now, now - 800 * 86_400), "2 y ago");
    }
}
