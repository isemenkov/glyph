//! Comments for the agent: what each is on, where that is now, and
//! sending them all at once.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use glyph_core::{Assoc, ChangeSet, Rope, RopeSlice, Selection};
use serde::{Deserialize, Serialize};

use super::comment_box::Writing;
use super::message::{self, Subject, Told, numbers};
use super::{NAME, conversation, place};
use crate::command::Context;
use crate::cursor;
use crate::document::DocumentId;
use crate::edit::jump::{Spot, Where};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::panels::panel::{Entry, Group, PanelKind};
use crate::panels::problems::path_label;
use crate::path_text;
use crate::request::{AgentRequest, Request};
use crate::view::ViewId;
use crate::window::WindowId;

/// Lines around a text that is there more than once, on each side.
const AROUND: usize = 3;
/// Files named in a message before the rest is counted.
const NAMED: usize = 3;

/// What the agent is to do with a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommentKind {
    /// Change the files.
    Change,
    /// Answer, and change nothing.
    Question,
}

impl CommentKind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Question => "question",
        }
    }

    pub(super) const fn other(self) -> Self {
        match self {
            Self::Change => Self::Question,
            Self::Question => Self::Change,
        }
    }
}

/// What a comment is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommentOn {
    Lines,
    File,
    /// Lines of the text a file is compared with.
    Removed,
    /// Lines of the conversation.
    Answer,
    /// Lines of a plan.
    Plan,
}

/// A comment not sent, as kept for the next run. Lines count from zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedComment {
    pub kind: CommentKind,
    pub on: CommentOn,
    /// `None` for one on the conversation or a plan.
    #[serde(default, with = "optional_path")]
    pub path: Option<PathBuf>,
    pub text: String,
    /// The text it was written on.
    pub quote: String,
    /// Its lines, those of the old text for removed ones.
    pub lines: Range<usize>,
    /// The line of the file it shows under and the text there; `None`
    /// once its line is gone and for the file as a whole.
    #[serde(default)]
    pub place: Option<SavedPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedPlace {
    pub lines: Range<usize>,
    pub text: String,
    #[serde(default)]
    pub around: Option<String>,
}

mod optional_path {
    use std::path::PathBuf;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::path_text;

    #[derive(Serialize, Deserialize)]
    struct Encoded(#[serde(with = "path_text::serde")] PathBuf);

    #[expect(clippy::ref_option, reason = "what serde calls")]
    pub(super) fn serialize<S: Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        path.clone().map(Encoded).serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        Ok(Option::<Encoded>::deserialize(deserializer)?.map(|path| path.0))
    }
}

/// Where a comment shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// Whole lines of an open document, by chars, and their text.
    Open {
        document: DocumentId,
        chars: Range<usize>,
        text: String,
    },
    /// Lines of a file that is not open.
    Closed(SavedPlace),
    /// On its file as a whole, or nowhere for one on the conversation.
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    /// Being written for the first time.
    New,
    Draft,
    /// Sent during a turn, for the next one.
    Queued,
    Sent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Comment {
    pub(super) id: u64,
    /// Its number in the message, counted on through the conversation.
    pub(super) number: usize,
    pub(super) kind: CommentKind,
    pub(super) on: CommentOn,
    pub(super) path: Option<PathBuf>,
    pub(super) text: String,
    pub(super) quote: String,
    /// The text at its place when the place was lost.
    pub(super) last: Option<String>,
    /// The lines last known, those of the old text for removed ones.
    pub(super) lines: Range<usize>,
    pub(super) place: Place,
    pub(super) stage: Stage,
    /// The conversation it was sent in.
    pub(super) to: Option<u64>,
    /// The conversation whose plan it is on.
    pub(super) plan_of: Option<u64>,
}

impl Comment {
    /// Whether it is on lines that can change and go.
    const fn is_on_lines(&self) -> bool {
        matches!(
            self.on,
            CommentOn::Lines | CommentOn::Answer | CommentOn::Plan
        )
    }

    fn is_gone(&self) -> bool {
        self.is_on_lines() && self.place == Place::File
    }

    /// The text at its place when it is not the one it was written on.
    fn changed(&self) -> Option<&str> {
        let text = match &self.place {
            Place::Open { text, .. } => text,
            Place::Closed(place) => &place.text,
            Place::File => return None,
        };
        (self.is_on_lines() && *text != self.quote).then_some(text)
    }

    /// What its header says after the kind.
    pub(super) fn status(&self) -> String {
        let stage = match self.stage {
            Stage::New | Stage::Draft => "not sent",
            Stage::Queued => "queued",
            Stage::Sent => "sent",
        };
        let was = numbers(&self.lines);
        let many = self.lines.len() > 1;
        let more = match self.on {
            CommentOn::File => " · whole file".to_owned(),
            CommentOn::Removed if many => format!(" · removed lines, were {was}"),
            CommentOn::Removed => format!(" · removed line, was {was}"),
            _ if self.is_gone() && many => format!(" · lines are gone, were {was}"),
            _ if self.is_gone() => format!(" · line is gone, was {was}"),
            _ if self.changed().is_some() => " · changed since".to_owned(),
            _ => String::new(),
        };
        format!("{stage}{more}")
    }

    fn saved(&self) -> SavedComment {
        SavedComment {
            kind: self.kind,
            on: self.on,
            path: self.path.clone(),
            text: self.text.clone(),
            quote: self.quote.clone(),
            lines: self.lines.clone(),
            place: match &self.place {
                Place::Closed(place) if self.path.is_some() => Some(place.clone()),
                _ => None,
            },
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Comments {
    /// The project whose comments these are, once they were asked for.
    root: Option<PathBuf>,
    /// Whether the kept ones are still being read; nothing is written
    /// until then.
    reading: bool,
    pub(super) all: Vec<Comment>,
    /// The texts the places in open documents are of.
    texts: BTreeMap<DocumentId, Rope>,
    last_id: u64,
    /// The current conversation, and the comments sent in each.
    current: u64,
    told: BTreeMap<u64, usize>,
    /// Raised on every change the panel must show.
    pub(crate) serial: u64,
    /// What is kept is not what there is.
    unkept: bool,
    pub(super) boxes: BTreeMap<WindowId, Writing>,
    /// The comment to write on once its file shows in the window.
    pub(super) wanted: Option<(WindowId, u64)>,
}

impl Comments {
    fn touched(&mut self) {
        self.serial += 1;
    }

    pub(super) fn get(&self, id: u64) -> Option<&Comment> {
        self.all.iter().find(|comment| comment.id == id)
    }

    pub(super) fn get_mut(&mut self, id: u64) -> Option<&mut Comment> {
        self.all.iter_mut().find(|comment| comment.id == id)
    }

    /// Changed by the user: it is shown and kept again.
    pub(super) fn changed(&mut self) {
        let drafts = self
            .all
            .iter_mut()
            .filter(|comment| comment.stage == Stage::Draft);
        let told = self.told.get(&self.current).copied().unwrap_or_default();
        for (comment, number) in drafts.zip(told + 1..) {
            comment.number = number;
        }
        self.unkept = true;
        self.touched();
    }

    /// Another conversation is the current one: comments not sent are
    /// numbered on from those sent there.
    pub(super) fn go_to(&mut self, conversation: u64) {
        let told = |id| self.told.get(id).copied().unwrap_or_default();
        let same = told(&self.current) == told(&conversation);
        self.current = conversation;
        if !same {
            let unkept = self.unkept;
            self.changed();
            self.unkept = unkept;
        }
    }

    pub(super) fn add(&mut self, mut comment: Comment, text: Option<&Rope>) -> u64 {
        self.last_id += 1;
        comment.id = self.last_id;
        if let (Place::Open { document, .. }, Some(text)) = (&comment.place, text) {
            self.texts.insert(*document, text.clone());
        }
        self.all.push(comment);
        self.touched();
        self.last_id
    }

    pub(super) fn remove(&mut self, id: u64) {
        self.all.retain(|comment| comment.id != id);
        self.changed();
    }

    /// In the order of the list: file by file, line by line, those on plans
    /// and on the conversation last.
    pub(super) fn ordered(&self) -> Vec<&Comment> {
        let mut out: Vec<&Comment> = self
            .all
            .iter()
            .filter(|comment| comment.stage != Stage::New)
            .collect();
        out.sort_by_key(|comment| {
            let line = match &comment.place {
                Place::Open {
                    document, chars, ..
                } => self
                    .texts
                    .get(document)
                    .map(|text| place::lines_of(text, chars).start + 1),
                Place::Closed(place) => Some(place.lines.start + 1),
                Place::File => None,
            };
            let group = match comment.on {
                CommentOn::Plan => 1,
                CommentOn::Answer => 2,
                CommentOn::Lines | CommentOn::File | CommentOn::Removed => 0,
            };
            (group, &comment.path, line, comment.id)
        });
        out
    }

    /// Moves the places in `document` through `changes`, which made `new`
    /// of the text they are of.
    fn follow(
        &mut self,
        document: DocumentId,
        path: Option<&Path>,
        new: &Rope,
        changes: &ChangeSet,
    ) {
        let Some(old) = self.texts.insert(document, new.clone()) else {
            self.texts.remove(&document);
            return;
        };
        let fits = changes.len_before() == old.len_chars();
        debug_assert!(fits, "comments missed a change");
        for comment in &mut self.all {
            match &mut comment.place {
                Place::Open {
                    document: at,
                    chars,
                    text,
                } if *at == document => {
                    let anchor = comment.on == CommentOn::Removed;
                    let moved = if fits && anchor {
                        let start = changes.map_pos(chars.start, Assoc::Before);
                        Some(place::chars_of(new, &place::lines_of(new, &(start..start))))
                    } else if fits {
                        place::follow(&old, new, changes, chars)
                    } else {
                        place::locate(new, &place::lines_of(&old, chars), text)
                            .map(|lines| place::chars_of(new, &lines))
                    };
                    if let Some(moved) = moved {
                        let lines = place::lines_of(new, &moved);
                        *text = place::text_of(new, &lines);
                        *chars = moved;
                        if !anchor {
                            comment.lines = lines;
                        }
                    } else {
                        comment.last = Some(std::mem::take(text));
                        comment.place = Place::File;
                    }
                }
                Place::File
                    if fits
                        && comment.on == CommentOn::Lines
                        && comment.path.as_deref() == path =>
                {
                    let near = comment.lines.start;
                    let mut texts = comment.last.iter().chain([&comment.quote]);
                    let found = texts.find_map(|text| place::arrived(new, changes, text, near));
                    if let Some(lines) = found {
                        comment.place = open(document, new, &lines);
                        comment.lines = lines;
                    }
                }
                _ => {}
            }
        }
        self.touched();
    }

    /// Whether a comment is on one of the chars of the document.
    pub(super) fn stand_on(&self, document: DocumentId, chars: &Range<usize>) -> bool {
        self.all.iter().any(|comment| {
            matches!(
                &comment.place,
                Place::Open { document: at, chars: on, .. }
                    if *at == document && on.start < chars.end && chars.start < on.end
            )
        })
    }

    /// Those not sent.
    pub(super) fn unsent(&self) -> usize {
        let drafts = self.all.iter();
        drafts
            .filter(|comment| comment.stage == Stage::Draft)
            .count()
    }

    /// Those not sent on the plan of the conversation.
    pub(super) fn unsent_on_plan(&self, conversation: u64) -> usize {
        let drafts = self.all.iter();
        drafts
            .filter(|comment| {
                comment.stage == Stage::Draft && comment.plan_of == Some(conversation)
            })
            .count()
    }

    /// The plan of the conversation, closed before, shows `text` in
    /// `document`.
    pub(super) fn plan_opened(&mut self, conversation: u64, document: DocumentId, text: &Rope) {
        let on_plan = self
            .all
            .iter_mut()
            .filter(|comment| comment.plan_of == Some(conversation));
        for comment in on_plan {
            let Place::Closed(place) = &comment.place else {
                continue;
            };
            comment.place = match place::locate(text, &place.lines, &place.text) {
                Some(lines) => {
                    comment.lines = lines.clone();
                    open(document, text, &lines)
                }
                None => Place::File,
            };
            self.texts.insert(document, text.clone());
        }
        self.touched();
    }

    /// `document` closed: its places are on its file, or gone without one.
    /// A plan can be opened again.
    fn close(&mut self, document: DocumentId, path: Option<&Path>) {
        let Some(text) = self.texts.remove(&document) else {
            return;
        };
        for comment in &mut self.all {
            if let Place::Open {
                document: at,
                chars,
                ..
            } = &comment.place
                && *at == document
            {
                comment.place = if path.is_some() || comment.plan_of.is_some() {
                    Place::Closed(closed(&text, chars))
                } else {
                    Place::File
                };
            }
        }
        self.unkept = true;
        self.touched();
    }

    /// The file at `path` is open as `document`.
    fn open(&mut self, document: DocumentId, path: &Path, text: &Rope) {
        let mut found = false;
        for comment in &mut self.all {
            if comment.path.as_deref() != Some(path) {
                continue;
            }
            found = true;
            let Place::Closed(place) = &comment.place else {
                continue;
            };
            let lines = place::locate(text, &place.lines, &place.text);
            comment.place = match lines {
                Some(lines) => {
                    if comment.on == CommentOn::Lines {
                        comment.lines = lines.clone();
                    }
                    open(document, text, &lines)
                }
                None if comment.on == CommentOn::Removed => {
                    let line = place.lines.start.min(text.len_lines() - 1);
                    open(document, text, &(line..line + 1))
                }
                None => Place::File,
            };
        }
        if found {
            self.texts.insert(document, text.clone());
            self.unkept = true;
            self.touched();
        }
    }

    /// Files got new paths; with `closed`, those without a document only.
    fn renamed(&mut self, closed: bool, rename: impl Fn(&Path) -> Option<PathBuf>) {
        for comment in &mut self.all {
            if closed && matches!(comment.place, Place::Open { .. }) {
                continue;
            }
            if let Some(new) = comment.path.as_deref().and_then(&rename) {
                comment.path = Some(new);
                self.unkept = true;
                self.serial += 1;
            }
        }
    }

    fn saved(&self) -> Vec<SavedComment> {
        self.all
            .iter()
            .filter(|comment| comment.stage == Stage::Draft)
            .map(|comment| {
                let mut saved = comment.saved();
                if let Place::Open {
                    document, chars, ..
                } = &comment.place
                    && comment.path.is_some()
                {
                    saved.place = self.texts.get(document).map(|text| closed(text, chars));
                }
                saved
            })
            .collect()
    }

    /// The comments the agent never came to are not sent after all.
    pub(super) fn agent_gone(&mut self, conversation: u64) {
        let mut back = 0;
        for comment in &mut self.all {
            if comment.stage == Stage::Queued && comment.to == Some(conversation) {
                comment.stage = Stage::Draft;
                comment.to = None;
                back += 1;
            }
        }
        if back > 0 {
            let told = self.told.entry(conversation).or_default();
            *told = told.saturating_sub(back);
            self.changed();
        }
    }

    /// Forgets the comments sent, whose conversation is over.
    pub(super) fn conversation_over(&mut self, conversation: u64) {
        self.agent_gone(conversation);
        for comment in &mut self.all {
            if comment.plan_of.take_if(|of| *of == conversation).is_some() {
                comment.place = Place::File;
            }
        }
        if self.told.remove(&conversation).is_none() {
            return;
        }
        self.all.retain(|comment| comment.to != Some(conversation));
        self.changed();
    }

    /// The next turn takes up those that waited for it.
    pub(super) fn turn_ended(&mut self, conversation: u64) {
        let queued = self
            .all
            .iter_mut()
            .filter(|comment| comment.stage == Stage::Queued && comment.to == Some(conversation));
        for comment in queued {
            comment.stage = Stage::Sent;
        }
        self.touched();
    }
}

pub(super) fn open(document: DocumentId, text: &Rope, lines: &Range<usize>) -> Place {
    Place::Open {
        document,
        chars: place::chars_of(text, lines),
        text: place::text_of(text, lines),
    }
}

fn closed(text: &Rope, chars: &Range<usize>) -> SavedPlace {
    let lines = place::lines_of(text, chars);
    let quote = place::text_of(text, &lines);
    SavedPlace {
        around: around(text, &lines, &quote),
        text: quote,
        lines,
    }
}

fn around(text: &Rope, lines: &Range<usize>, quote: &str) -> Option<String> {
    place::is_repeated(text, quote).then(|| {
        let from = lines.start.saturating_sub(AROUND);
        place::text_of(text, &(from..lines.end + AROUND))
    })
}

/// The path from the folder the agent works in, on one line.
fn shown_path(path: &Path, root: &Path) -> String {
    let shown = path.strip_prefix(root).unwrap_or(path);
    conversation::one_line(&shown.to_string_lossy())
}

/// The lines of the primary range, the one its end only touches left out.
pub(super) fn selected_lines(text: RopeSlice<'_>, selection: &Selection) -> Range<usize> {
    let range = selection.primary();
    let first = cursor::line_of(text, range.from());
    let last = range.to().saturating_sub(1).max(range.from());
    first..cursor::line_of(text, last) + 1
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn send(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().send_comments();
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn list(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().open_panel(PanelKind::Comments);
    Ok(())
}

pub(super) fn next(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let count = ctx.count();
    ctx.editor_mut().step_comment(true, count)
}

pub(super) fn previous(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let count = ctx.count();
    ctx.editor_mut().step_comment(false, count)
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn delete(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    if let Some(id) = editor.comment_here() {
        editor.agents.comments.remove(id);
        editor.set_message("comment deleted");
    }
    Ok(())
}

impl Editor {
    /// Once per round of input: the comments of a project just entered are
    /// asked for, boxes and rows brought up to date, and changed comments
    /// written.
    pub(crate) fn sync_comments(&mut self) {
        self.settle_comment_boxes();
        self.enter_comments();
        self.sync_comment_rows();
        self.keep_comments();
    }

    fn enter_comments(&mut self) {
        let root = self.project_root().to_path_buf();
        let on = super::is_on(self.settings.experiments())
            && self.project.remote().is_none()
            && !root.as_os_str().is_empty();
        let root = on.then_some(root);
        if self.agents.comments.root == root {
            return;
        }
        self.keep_comments();
        let comments = &mut self.agents.comments;
        *comments = Comments {
            serial: comments.serial + 1,
            last_id: comments.last_id,
            current: comments.current,
            reading: root.is_some(),
            root: root.clone(),
            ..Comments::default()
        };
        if let Some(root) = root {
            self.requests
                .push(Request::Agent(AgentRequest::ReadComments { root }));
        }
    }

    fn keep_comments(&mut self) {
        let comments = &mut self.agents.comments;
        let Some(root) = comments.root.clone().filter(|_| !comments.reading) else {
            return;
        };
        if std::mem::take(&mut comments.unkept) {
            let request = AgentRequest::KeepComments {
                root,
                comments: comments.saved(),
            };
            self.requests.push(Request::Agent(request));
        }
    }

    /// The answer to `AgentRequest::ReadComments`.
    pub fn agent_comments(&mut self, root: &Path, result: Result<Vec<SavedComment>, String>) {
        let comments = &mut self.agents.comments;
        if comments.root.as_deref() != Some(root) || !comments.reading {
            return;
        }
        let saved = match result {
            Ok(saved) => saved,
            Err(message) => {
                self.set_message(format!(
                    "cannot read the comments kept, new ones are not kept either: {message}"
                ));
                return;
            }
        };
        comments.reading = false;
        if saved.is_empty() {
            return;
        }
        let written = std::mem::take(&mut comments.all);
        for saved in saved {
            comments.last_id += 1;
            comments.all.push(Comment {
                id: comments.last_id,
                number: 0,
                kind: saved.kind,
                on: saved.on,
                path: saved.path,
                text: saved.text,
                quote: saved.quote,
                last: None,
                lines: saved.lines,
                place: saved.place.map_or(Place::File, Place::Closed),
                stage: Stage::Draft,
                to: None,
                plan_of: None,
            });
        }
        comments.all.extend(written);
        comments.changed();
        let open: Vec<DocumentId> = self.documents.keys().copied().collect();
        for document in open {
            self.comments_opened(document);
        }
    }

    pub(crate) fn map_comments(&mut self, document: DocumentId, changes: &ChangeSet) {
        if let Some(doc) = self.documents.get(&document) {
            self.agents
                .comments
                .follow(document, doc.path(), &doc.rope, changes);
        }
    }

    pub(crate) fn comments_opened(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get(&document)
            && let Some(path) = doc.path()
        {
            self.agents.comments.open(document, path, &doc.rope);
        }
    }

    pub(crate) fn comments_closed(&mut self, document: DocumentId, path: Option<&Path>) {
        self.agents.comments.close(document, path);
    }

    /// The text of `document` is that of its file: the lines its comments
    /// are kept with are worth writing.
    pub(crate) fn comments_on_disk(&mut self, document: DocumentId) {
        let comments = &mut self.agents.comments;
        comments.unkept |= comments.texts.contains_key(&document);
    }

    /// Files moved in Glyph.
    pub(crate) fn comments_moved(&mut self, rename: impl Fn(&Path) -> Option<PathBuf>) {
        self.agent_files_renamed(&rename);
        self.agents.comments.renamed(false, rename);
    }

    /// Files moved on the disk, as git tells; an open document stays where
    /// it is.
    pub(super) fn comments_renamed(&mut self, rename: impl Fn(&Path) -> Option<PathBuf>) {
        self.agent_files_renamed(&rename);
        self.agents.comments.renamed(true, rename);
        let open: Vec<DocumentId> = self.documents.keys().copied().collect();
        for document in open {
            self.comments_opened(document);
        }
    }

    /// The document is the file at `path` from now on.
    pub(crate) fn comments_follow_document(&mut self, document: DocumentId, path: &Path) {
        let comments = &mut self.agents.comments;
        let moved = comments.all.iter_mut().filter(|comment| {
            comment.path.as_deref().is_some_and(|own| own != path)
                && matches!(comment.place, Place::Open { document: at, .. } if at == document)
        });
        for comment in moved {
            comment.path = Some(path.to_path_buf());
            comments.unkept = true;
            comments.serial += 1;
        }
    }

    /// The Comments panel's groups, one per file and one for the
    /// conversation.
    pub(crate) fn comment_groups(&self) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for comment in self.agents.comments.ordered() {
            let plan = comment.on == CommentOn::Plan;
            let key = match comment.path.as_deref() {
                Some(path) => path.display().to_string(),
                None if plan => "plan".to_owned(),
                None => String::new(),
            };
            let entry = Entry {
                key: comment.id.to_string(),
                label: format!(
                    "{:<8}  {}",
                    comment.kind.name(),
                    comment.text.lines().next().unwrap_or_default()
                ),
                detail: comment.status(),
                right: match comment.on {
                    _ if comment.is_gone() => "gone".to_owned(),
                    CommentOn::File => "file".to_owned(),
                    CommentOn::Removed => format!("-{}", comment.lines.start + 1),
                    CommentOn::Lines | CommentOn::Answer | CommentOn::Plan => {
                        (comment.lines.start + 1).to_string()
                    }
                },
                severity: None,
                spot: self.comment_spot(comment),
            };
            if let Some(group) = groups.last_mut().filter(|group| group.key == key) {
                group.entries.push(entry);
                continue;
            }
            let (label, detail) = comment.path.as_deref().map_or_else(
                || {
                    let label = if plan { "Plan" } else { "Conversation" };
                    (label.to_owned(), String::new())
                },
                |path| path_label(self, path),
            );
            groups.push(Group {
                key,
                label,
                detail,
                right: String::new(),
                entries: vec![entry],
            });
        }
        for group in &mut groups {
            group.right = group.entries.len().to_string();
        }
        groups
    }

    /// What the panel's tab says beside its title.
    pub(crate) fn comment_note(&self) -> String {
        let count = |sent: bool| {
            self.agents
                .comments
                .all
                .iter()
                .filter(|comment| match comment.stage {
                    Stage::New => false,
                    Stage::Draft => !sent,
                    Stage::Queued | Stage::Sent => sent,
                })
                .count()
        };
        let parts: Vec<String> = [(count(false), "not sent"), (count(true), "sent")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, what)| format!("{count} {what}"))
            .collect();
        parts.join(" · ")
    }

    /// Where going to the comment leads; `None` for one on an answer that
    /// is gone.
    pub(super) fn comment_spot(&self, comment: &Comment) -> Option<Spot> {
        let line_of = |path: &Path, line: usize| Spot {
            at: Where::Closed {
                path: path.to_path_buf(),
                line,
                column: 0,
            },
            selection: Selection::point(0),
        };
        match &comment.place {
            Place::Open {
                document, chars, ..
            } => Some(Spot {
                at: Where::Open(*document),
                selection: Selection::point(chars.start),
            }),
            Place::Closed(place) => Some(line_of(comment.path.as_deref()?, place.lines.start)),
            Place::File => {
                let path = comment.path.as_deref()?;
                Some(self.document_at(path).map_or_else(
                    || line_of(path, 0),
                    |document| Spot {
                        at: Where::Open(document),
                        selection: Selection::point(0),
                    },
                ))
            }
        }
    }

    fn step_comment(&mut self, forward: bool, count: usize) -> Result<(), EditorError> {
        let spots: Vec<Spot> = self
            .agents
            .comments
            .ordered()
            .into_iter()
            .filter_map(|comment| self.comment_spot(comment))
            .collect();
        if spots.is_empty() {
            self.set_message("no comments");
            return Ok(());
        }
        let here = self.window.focused;
        let document = self.focused_view().document;
        let line = self.cursor_line(here);
        let line_at = |spot: &Spot| match &spot.at {
            Where::Open(at) if *at == document => {
                let text = self.focused_document().text().slice(..);
                Some(cursor::line_of(text, spot.selection.primary().from()))
            }
            _ => None,
        };
        let places: Vec<Option<usize>> = spots.iter().map(line_at).collect();
        let here = places.iter().position(Option::is_some);
        let len = spots.len();
        let step = count.max(1) - 1;
        let next = match here {
            None if forward => 0,
            None => len - 1,
            Some(first) => {
                let own = places.iter().filter(|place| place.is_some()).count();
                let own = &places[first..first + own];
                if forward {
                    first + own.partition_point(|at| at.is_some_and(|at| at <= line))
                } else {
                    let before = own.partition_point(|at| at.is_some_and(|at| at < line));
                    first + before + len - 1
                }
            }
        };
        let next = if forward {
            (next + step) % len
        } else {
            (next + len - step % len) % len
        };
        self.push_jump(self.window.focused);
        self.go_to_spot(spots[next].clone())?;
        self.set_message(format!("comment {} of {len}", next + 1));
        Ok(())
    }

    /// The comment a command is about: the one selected in the focused
    /// panel, else the last one at the cursor's line, those not sent
    /// first. Says so when there is none.
    pub(super) fn comment_here(&mut self) -> Option<u64> {
        let comments = &self.agents.comments;
        let found = if let Some(panel) = self.window.panel_focus {
            self.window
                .panels
                .get(&panel)
                .filter(|panel| panel.kind == PanelKind::Comments)
                .and_then(|panel| panel.list.selected_index())
                .and_then(|n| comments.ordered().get(n).map(|comment| comment.id))
        } else {
            let view = self.window.focused;
            let line = self.cursor_line(view);
            let at = |under: usize| {
                comments
                    .all
                    .iter()
                    .filter(|comment| comment.stage != Stage::New)
                    .filter(|comment| self.comment_line(comment, view) == Some(under))
                    .max_by_key(|comment| (comment.stage == Stage::Draft, comment.id))
                    .map(|comment| comment.id)
            };
            at(line + 1)
                .or_else(|| {
                    comments
                        .all
                        .iter()
                        .find(|comment| self.comment_covers(comment, view, line))
                        .map(|comment| comment.id)
                })
                .or_else(|| (line == 0).then(|| at(0)).flatten())
        };
        if found.is_none() {
            self.set_message("no comment here");
        }
        found
    }

    fn comment_covers(&self, comment: &Comment, view: ViewId, line: usize) -> bool {
        let document = self.views.get(&view).map(|view| view.document);
        matches!(&comment.place, Place::Open { document: at, .. } if Some(*at) == document)
            && comment.on != CommentOn::Removed
            && comment.lines.contains(&line)
    }

    fn cursor_line(&self, view: ViewId) -> usize {
        self.views
            .get(&view)
            .and_then(|v| {
                let text = self.documents.get(&v.document)?.rope.slice(..);
                let pos = cursor::cursor_position(text, v.selection.primary());
                Some(cursor::line_of(text, pos))
            })
            .unwrap_or(0)
    }

    /// Sends every comment not sent: as a prompt, or while a plan waits as
    /// what to change in it.
    pub(super) fn send_comments(&mut self) {
        self.follow_agent_focus();
        if !self.agent_takes_prompts() {
            return;
        }
        let Some(open) = &self.agents.open else {
            return;
        };
        let (id, state, root) = (open.id, open.state, open.root.clone());
        let plan = open.plans.waits.is_some();
        let drafts: Vec<&Comment> = self
            .agents
            .comments
            .all
            .iter()
            .filter(|comment| comment.stage == Stage::Draft)
            .collect();
        if drafts.is_empty() {
            self.set_message("no comments to send");
            return;
        }
        if let Some(names) = self.unsaved_under(&drafts, &root) {
            self.set_message(format!(
                "save {names} first, {NAME} reads the files from the disk"
            ));
            return;
        }
        let told: Vec<Told> = drafts
            .iter()
            .map(|comment| self.told(comment, &root))
            .collect();
        let sent = match told.len() {
            1 => "1 comment".to_owned(),
            n => format!("{n} comments"),
        };
        let waits = !state.rests() && !plan;
        self.tell_agent_text(&message::message(&told, plan));
        let comments = &mut self.agents.comments;
        if !waits {
            comments
                .all
                .retain(|comment| comment.stage != Stage::Sent || comment.to != Some(id));
        }
        for comment in &mut comments.all {
            if comment.stage == Stage::Draft {
                comment.stage = if waits { Stage::Queued } else { Stage::Sent };
                comment.to = Some(id);
            }
        }
        *comments.told.entry(id).or_default() += told.len();
        comments.changed();
        let said = if waits {
            format!("{sent} queued, {NAME} is working")
        } else {
            format!("{sent} sent")
        };
        self.set_message(said.clone());
        if !plan {
            self.mark_shown_reviewed(said);
        }
    }

    /// The files with comments whose text on the disk is another.
    fn unsaved_under(&self, comments: &[&Comment], root: &Path) -> Option<String> {
        let mut names: Vec<String> = comments
            .iter()
            .filter_map(|comment| {
                let path = comment.path.as_deref()?;
                let doc = self.documents.get(&self.document_at(path)?)?;
                doc.is_modified().then(|| shown_path(path, root))
            })
            .collect();
        names.sort_unstable();
        names.dedup();
        let more = names.len().saturating_sub(NAMED);
        names.truncate(NAMED);
        if more > 0 {
            names.push(format!("{more} more"));
        }
        (!names.is_empty()).then(|| names.join(", "))
    }

    fn told(&self, comment: &Comment, root: &Path) -> Told {
        let lines = comment.lines.clone();
        let path = comment
            .path
            .as_deref()
            .map_or_default(|path| shown_path(path, root));
        let here = match &comment.place {
            Place::Open { document, .. } => self
                .agents
                .open
                .as_ref()
                .is_some_and(|open| open.shows(*document)),
            Place::Closed(_) | Place::File => false,
        };
        let own_plan = comment.plan_of.is_some()
            && comment.plan_of == self.agents.open.as_ref().map(|open| open.id);
        let subject = match comment.on {
            CommentOn::Plan if !own_plan => Subject::EarlierPlan,
            CommentOn::Plan if comment.is_gone() => Subject::PlanGone { lines },
            CommentOn::Plan => Subject::Plan { lines },
            CommentOn::File => Subject::File { path },
            CommentOn::Removed => Subject::Removed { path, lines },
            CommentOn::Lines if comment.is_gone() => Subject::Gone { path, lines },
            CommentOn::Lines => Subject::Lines { path, lines },
            CommentOn::Answer if comment.is_gone() || !here => Subject::EarlierAnswer,
            CommentOn::Answer => Subject::Answer,
        };
        let around = match &comment.place {
            _ if comment.on != CommentOn::Lines => None,
            Place::Open { document, text, .. } => self
                .documents
                .get(document)
                .and_then(|doc| around(&doc.rope, &comment.lines, text)),
            Place::Closed(place) => place.around.clone(),
            Place::File => None,
        };
        Told {
            number: comment.number,
            kind: comment.kind,
            subject,
            quote: (comment.on != CommentOn::File).then(|| comment.quote.clone()),
            now: comment.changed().map(str::to_owned),
            around,
            text: comment.text.clone(),
        }
    }
}
