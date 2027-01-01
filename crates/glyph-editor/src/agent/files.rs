//! Files that go to the agent with the next prompt: adding them from the
//! text, the pickers and the explorer, the questions about those that need
//! care, their rows above the prompt and what the agent reads of them.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_config::{Key as Pressed, KeyCode, Modifiers};
use glyph_core::grapheme::next_grapheme_boundary;
use glyph_core::{ChangeSet, Edit, Selection, Transaction};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::comments::selected_lines;
use super::message::numbers;
use super::prompt::{Answer, DEAF, answer_of};
use super::{Conversation, NAME, conversation, place};
use crate::command::Context;
use crate::cursor;
use crate::document::{Document, DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::{KeyPress, has_command_modifier};
use crate::markup::{Role, RoleSpan};
use crate::mode::Mode;
use crate::picker::{Items, Picker, PickerId, PickerKind, Target};
use crate::prompt::{Prompt, PromptKind};
use crate::request::{AgentRequest, Request, SearchRequest};
use crate::rows::{Block, BlockSource, ROW_UNITS, Top, VirtualRow};
use crate::view::ViewId;
use crate::window::WindowId;

/// The most bytes of a text sent in place of a path.
pub(super) const LARGEST: usize = 256 * 1024;
/// Files left out that a message names.
const NAMED: usize = 3;
/// Cells between the columns of the rows.
const GAP: usize = 2;
/// The fewest cells a path is cut to.
const LEAST_PATH: usize = 12;
const IMAGES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif"];

/// What the disk holds at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDisk {
    Missing,
    Folder,
    Text,
    Binary,
    /// Neither a file nor a folder.
    Other,
}

/// What is known of a file to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    pub path: PathBuf,
    pub on_disk: OnDisk,
    /// Whether git ignores it.
    pub ignored: bool,
    /// Where its links lead, when that is another path.
    pub real: Option<PathBuf>,
    /// Whether that is outside the folder the agent works in.
    pub outside: bool,
}

/// What is asked about a file before it is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileQuestion {
    /// Whether to add it at all.
    Care,
    /// Whether to save it first.
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Sends {
    /// Its path; the agent reads what the disk holds then.
    Path,
    Folder,
    /// The text of its open document while that is not saved.
    Unsaved,
    /// Lines as they were when added.
    Lines {
        lines: Range<usize>,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Attached {
    path: PathBuf,
    sends: Sends,
    binary: bool,
    ignored: bool,
}

/// The files that go with the next prompt of a conversation.
#[derive(Debug, Default)]
pub(super) struct Attachments {
    list: Vec<Attached>,
    /// The row chosen while each file has one.
    selected: Option<usize>,
}

impl Attachments {
    pub(super) const fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// The keys that do something at the prompt now, in insert mode when it
    /// `writes`; `mode` is the one to switch to, when that is worth its
    /// place.
    pub(super) fn hints(&self, writes: bool, mode: Option<&str>) -> String {
        if self.selected.is_some() {
            return "A-d remove · down back".to_owned();
        }
        let files = match self.list.len() {
            0 => None,
            1 => Some("up 1 file".to_owned()),
            n => Some(format!("up {n} files")),
        };
        let mode = mode
            .filter(|_| files.is_none())
            .map(|mode| format!("S-tab {mode}"));
        let hints = if writes {
            let last = files.unwrap_or_else(|| "@ file".to_owned());
            [
                Some("ret send".to_owned()),
                mode,
                Some("A-ret new line".to_owned()),
                Some(last),
            ]
        } else {
            [Some("i write".to_owned()), mode, files, None]
        };
        let hints: Vec<String> = hints.into_iter().flatten().collect();
        hints.join(" · ")
    }

    fn renamed(&mut self, rename: impl Fn(&Path) -> Option<PathBuf>) {
        for file in &mut self.list {
            if let Some(path) = rename(&file.path) {
                file.path = path;
            }
        }
    }
}

/// A file to add, with what the user answered about it.
#[derive(Debug)]
struct Wanted {
    path: PathBuf,
    lines: Option<(Range<usize>, String)>,
    /// The `@` of the prompt its name goes in place of.
    at: Option<usize>,
    agreed: bool,
    /// Whether it was saved, or else sends its unsaved text.
    saved: Option<bool>,
}

impl Wanted {
    const fn new(path: PathBuf) -> Self {
        Self {
            path,
            lines: None,
            at: None,
            agreed: false,
            saved: None,
        }
    }
}

/// What files are looked at for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum For {
    /// The prompt of the conversation about to open.
    Opening,
    Prompt(u64),
    /// The question of this talk, asked in the folder.
    Talk(u64, PathBuf),
}

/// Files added at once.
#[derive(Debug)]
pub(super) struct Adding {
    window: WindowId,
    to: For,
    files: VecDeque<Wanted>,
    /// The question about what the disk holds, once asked.
    ask: Option<u64>,
    facts: Option<BTreeMap<PathBuf, FileFacts>>,
    added: Vec<String>,
    left_out: Vec<String>,
}

impl Adding {
    pub(super) fn is_not_for(&self, conversation: u64) -> bool {
        self.to != For::Prompt(conversation)
    }

    pub(super) const fn is_for_talk(&self, talk: u64) -> bool {
        matches!(self.to, For::Talk(id, _) if id == talk)
    }
}

impl super::Agents {
    /// The files of the conversation `from` that were not sent, and those
    /// on their way to it, go to the current one.
    pub(super) fn move_files(&mut self, from: u64) {
        let to = self.current();
        let files = self
            .parked
            .iter_mut()
            .find(|parked| parked.open.id == from)
            .map(|parked| std::mem::take(&mut parked.open.files));
        if let (Some(files), Some(open)) = (files, &mut self.open) {
            open.files = Attachments {
                selected: None,
                ..files
            };
        }
        for adding in &mut self.adding {
            if adding.to == For::Prompt(from) {
                adding.to = For::Prompt(to);
            }
        }
    }

    /// Forgets the files that wait for a conversation to open.
    pub(super) fn forget_unplaced_files(&mut self) {
        self.adding.retain(|adding| adding.to != For::Opening);
    }
}

/// The picker a typed `@` opened, and that char's place in the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Naming {
    picker: PickerId,
    at: usize,
}

pub(super) fn add(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().add_shown_file(false)
}

pub(super) fn new_with(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().add_shown_file(true)
}

fn looks_secret(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    [".env", "id_", "credentials"]
        .iter()
        .any(|start| name.starts_with(start))
        || [".pem", ".key"].iter().any(|end| name.ends_with(end))
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| IMAGES.contains(&extension.to_lowercase().as_str()))
}

/// The path from the folder the agent works in.
fn from_root<'a>(path: &'a Path, root: &Path) -> &'a Path {
    path.strip_prefix(root)
        .ok()
        .filter(|rest| !rest.as_os_str().is_empty())
        .unwrap_or(path)
}

pub(super) fn shown(path: &Path, root: &Path) -> String {
    conversation::one_line(&from_root(path, root).to_string_lossy())
}

/// The path as the agent reads it: in quotes, as in JSON, unless none of
/// its chars could end it or start something else.
pub(super) fn told_path(path: &Path, root: &Path) -> String {
    let text = from_root(path, root).to_string_lossy();
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "/._-+=@~%#".contains(c));
    if bare {
        return text.into_owned();
    }
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Lines after the path of their file, as they were when the user did
/// `what`.
pub(super) fn push_lines(
    out: &mut String,
    lines: &Range<usize>,
    what: &str,
    unsaved: bool,
    text: &str,
) {
    let _ = write!(out, ", {}, as they were when {what}", numbers(lines));
    out.push_str(if unsaved {
        ". The user has changes in this file that are not saved: do not edit it. The lines:"
    } else {
        ":"
    });
    push_fenced(out, text);
}

/// `text` between fences longer than any in it, so that nothing in it can
/// pass for what follows.
pub(super) fn push_fenced(out: &mut String, text: &str) {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    let end = if text.ends_with('\n') { "" } else { "\n" };
    let _ = write!(out, "\n{fence}\n{text}{end}{fence}");
}

/// `0.6 KB`, a tenth at least for a text that is not empty.
fn size(bytes: usize) -> String {
    let tenths = (bytes * 10).div_ceil(1024);
    format!("{}.{} KB", tenths / 10, tenths % 10)
}

/// The end of `text` in at most `cells`, `…` before it when cut.
fn end_of(text: &str, cells: usize) -> String {
    if text.width() <= cells {
        return text.to_owned();
    }
    let mut room = cells.saturating_sub(1);
    let mut start = text.len();
    for (at, c) in text.char_indices().rev() {
        let width = c.width().unwrap_or(0);
        if width > room {
            break;
        }
        room -= width;
        start = at;
    }
    format!("…{}", &text[start..])
}

fn padded(text: &str, cells: usize) -> String {
    let rest = cells.saturating_sub(text.width());
    format!("{text}{:rest$}", "")
}

impl Editor {
    /// Whether pickers and the explorer offer to add files for the agent.
    pub(crate) fn offers_agent(&self) -> bool {
        self.project.remote().is_none()
    }

    /// Adds the focused file, or its selected lines. From an empty document
    /// without a file it only goes to the conversation.
    fn add_shown_file(&mut self, show: bool) -> Result<(), EditorError> {
        let doc = self.focused_document();
        let Some(path) = doc.path().map(Path::to_path_buf) else {
            let empty = doc.rope.len_chars() == 0 && !doc.is_generated();
            if !empty || !self.offers_agent() {
                self.set_message("this is no file, save it to a file first");
                return Ok(());
            }
            return match self.agents.current() {
                current @ 1.. if !show => {
                    self.go_to_agent(current);
                    Ok(())
                }
                _ => self.open_agent(),
            };
        };
        let text = doc.rope.clone();
        let mut blocks: Vec<Range<usize>> = Vec::new();
        if doc.read_only() != Some(ReadOnly::Hex) {
            for range in self.focused_view().selection().ranges() {
                if range.to() <= next_grapheme_boundary(text.slice(..), range.from()) {
                    continue;
                }
                let one = Selection::single(range.from(), range.to());
                let lines = selected_lines(text.slice(..), &one);
                match blocks.last_mut() {
                    Some(last) if lines.start <= last.end => last.end = last.end.max(lines.end),
                    _ => blocks.push(lines),
                }
            }
        }
        let files = if blocks.is_empty() {
            vec![Wanted::new(path)]
        } else {
            blocks
                .into_iter()
                .map(|lines| Wanted {
                    lines: Some((lines.clone(), place::text_of(&text, &lines))),
                    ..Wanted::new(path.clone())
                })
                .collect()
        };
        self.add_files(files, show)
    }

    /// Adds the files of the rows an open picker's action applies to.
    pub(crate) fn add_rows_to_agent(
        &mut self,
        targets: &[Target],
        show: bool,
    ) -> Result<(), EditorError> {
        if targets.is_empty() {
            return Ok(());
        }
        let unnamed = targets.iter().any(|target| {
            matches!(target, Target::Document(id)
                if self.documents.get(id).is_some_and(|doc| doc.path().is_none()))
        });
        let paths = self.files_of_rows(targets);
        self.close_picker();
        if paths.is_empty() {
            if unnamed {
                self.set_message("this is no file, save it to a file first");
            }
            return Ok(());
        }
        self.add_paths_to_agent(paths, show)
    }

    pub(crate) fn add_paths_to_agent(
        &mut self,
        paths: Vec<PathBuf>,
        show: bool,
    ) -> Result<(), EditorError> {
        self.add_files(paths.into_iter().map(Wanted::new).collect(), show)
    }

    /// Adds the files to the current conversation, a new one when there is
    /// none; with `new` to a new one, which is gone to.
    fn add_files(&mut self, files: Vec<Wanted>, new: bool) -> Result<(), EditorError> {
        if files.is_empty() || !self.offers_agent() {
            return Ok(());
        }
        self.agents.adding.push_back(Adding {
            window: self.window.id,
            to: For::Opening,
            files: files.into(),
            ask: None,
            facts: None,
            added: Vec::new(),
            left_out: Vec::new(),
        });
        if new || self.agents.open.is_none() {
            let opened = self.open_agent();
            if self.agents.checking.is_some() {
                return opened;
            }
            if opened.is_err() || self.agents.open.is_none() {
                self.agents.forget_unplaced_files();
                return opened;
            }
        }
        self.look_at_added();
        Ok(())
    }

    /// Asks what the disk holds of the files added since the last time.
    pub(super) fn look_at_added(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let (id, root) = (open.id, open.root.clone());
        for adding in &mut self.agents.adding {
            if adding.ask.is_some() {
                continue;
            }
            adding.to = For::Prompt(id);
            self.agents.asks += 1;
            adding.ask = Some(self.agents.asks);
            let mut paths: Vec<PathBuf> =
                adding.files.iter().map(|file| file.path.clone()).collect();
            paths.dedup();
            self.requests.push(Request::Agent(AgentRequest::LookAt {
                ask: self.agents.asks,
                root: root.clone(),
                paths,
            }));
        }
    }

    /// The answer to `AgentRequest::LookAt`.
    pub fn agent_files(&mut self, ask: u64, result: Result<Vec<FileFacts>, String>) {
        let Some(n) = self
            .agents
            .adding
            .iter()
            .position(|adding| adding.ask == Some(ask))
        else {
            return;
        };
        match result {
            Ok(facts) => {
                self.agents.adding[n].facts = Some(
                    facts
                        .into_iter()
                        .map(|facts| (facts.path.clone(), facts))
                        .collect(),
                );
            }
            Err(message) => {
                let adding = self.agents.adding.remove(n);
                if let Some(For::Talk(talk, _)) = adding.map(|adding| adding.to) {
                    let why = format!("cannot look at the file: {message}");
                    self.put_talk_back(talk, false, Some(why));
                } else {
                    self.set_message(format!("cannot add the files: {message}"));
                }
            }
        }
        self.go_on_adding();
    }

    /// Adds files until one needs an answer or a free window to ask in.
    fn go_on_adding(&mut self) {
        while let Some(adding) = self.agents.adding.front() {
            if adding.facts.is_none() {
                return;
            }
            let window = adding.window;
            let added = match adding.to {
                For::Opening => return,
                For::Prompt(to) => self
                    .in_conversation(to, |editor| editor.in_window(window, Self::add_next))
                    .flatten(),
                For::Talk(..) => self.in_window(window, Self::add_next),
            };
            match added {
                Some(true) => {}
                Some(false) => return,
                None => {
                    let gone = self.agents.adding.pop_front();
                    if let Some(For::Talk(talk, _)) = gone.map(|adding| adding.to) {
                        self.put_talk_back(talk, false, None);
                    }
                }
            }
        }
    }

    /// Adds the next file or leaves it out, or says what came of them all;
    /// false when it waits for the user.
    fn add_next(&mut self) -> bool {
        let root = self.adding_root();
        let Some(adding) = self.agents.adding.front_mut() else {
            return false;
        };
        let Some(file) = adding.files.pop_front() else {
            if let Some(adding) = self.agents.adding.pop_front() {
                self.say_added(&adding);
            }
            return true;
        };
        let Some(facts) = adding
            .facts
            .as_ref()
            .and_then(|facts| facts.get(&file.path))
            .cloned()
        else {
            return true;
        };
        let name = shown(&file.path, &root);
        let unsaved = self
            .document_at(&file.path)
            .and_then(|id| self.documents.get(&id))
            .filter(|doc| doc.is_modified())
            .map(|doc| doc.rope.len_bytes());
        let mut left_out = |why: &str| {
            if let Some(adding) = self.agents.adding.front_mut() {
                adding.left_out.push(format!("{name} {why}"));
            }
            true
        };
        if from_root(&file.path, &root).to_str().is_none() {
            return left_out("has a name that is not UTF-8");
        }
        match facts.on_disk {
            OnDisk::Missing if unsaved.is_none() => return left_out("is not on the disk"),
            OnDisk::Other => return left_out("is neither a file nor a folder"),
            _ => {}
        }
        if let Some((_, text)) = &file.lines
            && text.len() > LARGEST
        {
            return left_out("has over 256 KB selected, add the whole file");
        }
        let real = facts.real.as_deref().unwrap_or(&file.path);
        let secret = looks_secret(&file.path) || looks_secret(real);
        let question = if (secret || facts.outside) && !file.agreed {
            let secret = secret.then(|| {
                format!("may hold secrets, which {NAME} can also read by itself without this")
            });
            let outside = facts
                .outside
                .then(|| format!("is {}, outside the project", shown(real, Path::new(""))));
            let why: Vec<String> = secret.into_iter().chain(outside).collect();
            let question = format!("add {name}? it {}; n no, y yes ", why.join(" and "));
            Some((FileQuestion::Care, question))
        } else {
            match unsaved {
                Some(_) if file.lines.is_some() || file.saved.is_some() => None,
                Some(bytes) if bytes > LARGEST => {
                    return left_out("has over 256 KB not saved, save it first or add a selection");
                }
                Some(_) => Some((
                    FileQuestion::Save,
                    format!(
                        "save {name} first? y yes, n send its unsaved text, esc do not add it "
                    ),
                )),
                None => None,
            }
        };
        if let Some((question, text)) = question {
            if let Some(adding) = self.agents.adding.front_mut() {
                adding.files.push_front(file);
            }
            if self.may_ask_about_file() {
                self.question_over_talk_box();
                let kind = PromptKind::AgentFile {
                    question,
                    since: self.agents.last_key,
                };
                self.open_prompt(Prompt::new(kind, text));
            }
            return false;
        }
        if let Some(adding) = self.agents.adding.front_mut()
            && matches!(adding.to, For::Talk(..))
        {
            adding.added.push(name);
        } else {
            self.attach(file, &facts, &root);
        }
        true
    }

    /// Says what came of the files, or has the question of a talk go on.
    fn say_added(&mut self, adding: &Adding) {
        if let For::Talk(talk, _) = adding.to {
            self.talk_looked_at(talk, !adding.added.is_empty(), &adding.left_out);
            return;
        }
        let to = self
            .agents
            .open
            .as_ref()
            .filter(|_| !self.agents.parked.is_empty())
            .map(Conversation::label);
        self.set_message(said(adding, to.as_deref()));
    }

    /// The folder the agent works in that the files now looked at are for.
    fn adding_root(&self) -> PathBuf {
        match self.agents.adding.front().map(|adding| &adding.to) {
            Some(For::Talk(_, root)) => root.clone(),
            Some(For::Prompt(to)) => self
                .agents
                .all()
                .find(|open| open.id == *to)
                .map_or_default(|open| open.root.clone()),
            Some(For::Opening) | None => self.agent_root(),
        }
    }

    /// Looks whether lines of the file may be sent with the question of a
    /// talk; `talk_looked_at` gets the answer.
    pub(super) fn look_for_talk(&mut self, talk: u64, root: PathBuf, path: PathBuf) {
        let ask = self.agents.next_ask();
        self.agents.adding.push_back(Adding {
            window: self.window.id,
            to: For::Talk(talk, root.clone()),
            files: VecDeque::from([Wanted {
                lines: Some(Default::default()),
                ..Wanted::new(path.clone())
            }]),
            ask: Some(ask),
            facts: None,
            added: Vec::new(),
            left_out: Vec::new(),
        });
        self.requests.push(Request::Agent(AgentRequest::LookAt {
            ask,
            root,
            paths: vec![path],
        }));
    }

    fn may_ask_about_file(&self) -> bool {
        let talk = match self.agents.adding.front().map(|adding| &adding.to) {
            Some(For::Talk(talk, _)) => Some(*talk),
            _ => None,
        };
        self.may_ask_for_talk(talk)
    }

    /// Whether a question can open: nothing else takes the keys but the
    /// empty box of `talk`.
    pub(super) fn may_ask_for_talk(&self, talk: Option<u64>) -> bool {
        let window = &self.window;
        window
            .prompt
            .as_ref()
            .is_none_or(|prompt| talk.is_some_and(|talk| prompt.is_empty_box_of(talk)))
            && window.picker.is_none()
            && window.explorer.is_none()
            && window.labels.is_none()
            && window.waiting.is_none()
            && window.pending.is_empty()
    }

    /// The keys of the question about a file. A `y` too soon after the
    /// question opened does nothing, as it may be meant for a text.
    pub(crate) fn agent_file_key(
        &mut self,
        press: &KeyPress,
        question: FileQuestion,
        since: Option<Instant>,
        now: Instant,
    ) {
        let enter = Pressed::new(KeyCode::Enter, Modifiers::NONE);
        let answer = match answer_of(press) {
            None if question == FileQuestion::Care && press.key == enter => Some(Answer::No),
            answer => answer,
        };
        let soon = since.is_some_and(|since| now.saturating_duration_since(since) < DEAF);
        if soon && answer == Some(Answer::Yes) {
            if let Some(prompt) = &mut self.window.prompt {
                prompt.set_kind(PromptKind::AgentFile {
                    question,
                    since: Some(now),
                });
            }
            return;
        }
        let Some(answer) = answer else {
            return;
        };
        self.window.prompt = None;
        let root = self.adding_root();
        let Some(mut file) = self
            .agents
            .adding
            .front_mut()
            .and_then(|adding| adding.files.pop_front())
        else {
            return;
        };
        let mut failed = None;
        let keeps = match (question, answer) {
            (FileQuestion::Care, Answer::Yes) => {
                file.agreed = true;
                true
            }
            (FileQuestion::Save, Answer::Yes) => {
                let saved = self
                    .document_at(&file.path)
                    .map_or(Ok(()), |id| self.save_document(id, None, false, now));
                failed = saved
                    .err()
                    .map(|err| format!("{} was not saved: {err}", shown(&file.path, &root)));
                file.saved = Some(true);
                failed.is_none()
            }
            (FileQuestion::Save, Answer::No) => {
                file.saved = Some(false);
                true
            }
            (FileQuestion::Care, Answer::No) | (_, Answer::Later) => false,
        };
        if let Some(adding) = self.agents.adding.front_mut() {
            adding.left_out.extend(failed);
            if keeps {
                adding.files.push_front(file);
            }
        }
        self.go_on_adding();
    }

    fn attach(&mut self, file: Wanted, facts: &FileFacts, root: &Path) {
        let sends = match file.lines {
            Some((lines, text)) => Sends::Lines { lines, text },
            None if facts.on_disk == OnDisk::Folder => Sends::Folder,
            None if file.saved == Some(false) => Sends::Unsaved,
            None => Sends::Path,
        };
        let new = Attached {
            binary: facts.on_disk == OnDisk::Binary && !is_image(&file.path),
            ignored: facts.ignored,
            path: file.path,
            sends,
        };
        let name = match &new.sends {
            Sends::Lines { lines, .. } => format!("{} {}", shown(&new.path, root), numbers(lines)),
            _ => shown(&new.path, root),
        };
        if let Some(at) = file.at {
            self.name_in_prompt(at, &told_path(&new.path, root));
        }
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let same = open.files.list.iter_mut().find(|old| {
            old.path == new.path
                && match (&old.sends, &new.sends) {
                    (Sends::Lines { lines: old, .. }, Sends::Lines { lines: new, .. }) => {
                        old == new
                    }
                    (Sends::Lines { .. }, _) | (_, Sends::Lines { .. }) => false,
                    _ => true,
                }
        });
        match same {
            Some(old) => *old = new,
            None => open.files.list.push(new),
        }
        if let Some(adding) = self.agents.adding.front_mut() {
            adding.added.push(name);
        }
    }

    /// Puts the name in place of the `@` at `at`, if that is still there.
    fn name_in_prompt(&mut self, at: usize, name: &str) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let Some(view) = self.view_here(open.prompt) else {
            return;
        };
        let Some(doc) = self.documents.get(&open.prompt) else {
            return;
        };
        if doc.rope.get_char(at) != Some('@') {
            return;
        }
        let edit = Edit::replace(at, at + 1, name);
        let Ok(changes) = ChangeSet::from_edits(doc.rope.len_chars(), [edit]) else {
            return;
        };
        let now = self.agents.last_key.unwrap_or_else(Instant::now);
        self.apply(view, &Transaction::new(changes), now).ok();
    }

    /// Types an `@` that starts a word and opens the picker for the file
    /// it names; `None` for any other key.
    pub(super) fn agent_name_key(
        &mut self,
        press: &KeyPress,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        if press.text.as_deref() != Some("@") || has_command_modifier(press.key) {
            return None;
        }
        let selection = self.focused_view().selection();
        let text = self.focused_document().rope.slice(..);
        let at = cursor::cursor_position(text, selection.primary());
        let starts = at == 0 || text.get_char(at - 1).is_some_and(char::is_whitespace);
        if selection.len() != 1 || !starts {
            return None;
        }
        if let Err(err) = self.type_text("@", now) {
            return Some(Err(err));
        }
        self.window.popups.close_completion();
        let root = self.agent_root();
        let kind = PickerKind::AgentFile { root: root.clone() };
        let picker = self.place_picker(|id| Picker::new(id, kind, Items::default(), true));
        self.agents.naming = Some(Naming { picker, at });
        self.requests
            .push(Request::Search(SearchRequest::ListFiles { picker, root }));
        Some(Ok(()))
    }

    /// The file chosen for a typed `@`.
    pub(crate) fn name_agent_file(
        &mut self,
        picker: PickerId,
        path: PathBuf,
    ) -> Result<(), EditorError> {
        let at = self
            .agents
            .naming
            .take()
            .filter(|naming| naming.picker == picker)
            .map(|naming| naming.at);
        let file = Wanted {
            at,
            ..Wanted::new(path)
        };
        self.add_files(vec![file], false)
    }

    /// The keys of the rows of files above the prompt; `None` for others.
    pub(super) fn agent_files_key(&mut self, press: &KeyPress) -> Option<Result<(), EditorError>> {
        if self.window.mode == Mode::Select {
            return None;
        }
        let at_top = self.prompt_cursor_is_at_top();
        let files = &mut self.agents.open.as_mut()?.files;
        let last = files.list.len().checked_sub(1)?;
        let is = |code, mods| {
            let key = Pressed::new(code, mods);
            press.key == key || press.fallback == Some(key)
        };
        let Some(row) = files.selected else {
            if at_top && is(KeyCode::Up, Modifiers::NONE) {
                files.selected = Some(last);
                return Some(Ok(()));
            }
            return None;
        };
        if is(KeyCode::Up, Modifiers::NONE) {
            files.selected = Some(row.saturating_sub(1));
        } else if is(KeyCode::Down, Modifiers::NONE) {
            files.selected = Some(row + 1).filter(|&next| next <= last);
        } else if is(KeyCode::Char('d'), Modifiers::ALT) {
            files.list.remove(row.min(last));
            files.selected = last.checked_sub(1).map(|last| row.min(last));
        } else {
            files.selected = None;
            if !is(KeyCode::Esc, Modifiers::NONE) {
                return None;
            }
        }
        Some(Ok(()))
    }

    fn prompt_cursor_is_at_top(&self) -> bool {
        let view = self.focused_view();
        let text = self.focused_document().rope.slice(..);
        let at = cursor::cursor_position(text, view.selection().primary());
        self.layout_of(view)
            .is_some_and(|layout| layout.row_of_pos(at) == layout.row_of_pos(0))
    }

    /// What the agent reads of the files and what the conversation shows
    /// for that, both empty without any.
    ///
    /// # Errors
    ///
    /// Why the prompt cannot be sent with them.
    pub(super) fn files_to_send(&self) -> Result<(String, String), String> {
        let Some(open) = self
            .agents
            .open
            .as_ref()
            .filter(|open| !open.files.is_empty())
        else {
            return Ok(Default::default());
        };
        let mut told = "The user added these files:".to_owned();
        let mut names = Vec::new();
        for file in &open.files.list {
            let path = told_path(&file.path, &open.root);
            let name = shown(&file.path, &open.root);
            let unsaved = self.unsaved(&file.path);
            let _ = write!(told, "\n- {path}");
            match &file.sends {
                Sends::Folder => told.push_str(", a folder"),
                Sends::Lines { lines, text } => {
                    push_lines(&mut told, lines, "added", unsaved.is_some(), text);
                    names.push(format!("{name} {}", numbers(lines)));
                    continue;
                }
                Sends::Unsaved if let Some(id) = unsaved => {
                    let text = self
                        .documents
                        .get(&id)
                        .map_or_default(|doc| doc.rope.to_string());
                    if text.len() > LARGEST {
                        return Err(format!(
                            "{name} has over 256 KB not saved now, save it first"
                        ));
                    }
                    told.push_str(
                        ", with changes the user has not saved. The file on the disk is older: \
                         do not edit it. Its text now:",
                    );
                    push_fenced(&mut told, &text);
                    names.push(format!("{name} (unsaved text)"));
                    continue;
                }
                Sends::Path | Sends::Unsaved => {}
            }
            names.push(name);
        }
        Ok((told, format!("with {}", names.join(", "))))
    }

    /// The document of the file while it has unsaved changes.
    pub(super) fn unsaved(&self, path: &Path) -> Option<DocumentId> {
        self.document_at(path)
            .filter(|id| self.documents.get(id).is_some_and(Document::is_modified))
    }

    pub(super) fn agent_files_renamed(&mut self, rename: impl Fn(&Path) -> Option<PathBuf>) {
        for (open, _) in self.agents.reviews_mut() {
            open.files.renamed(&rename);
        }
    }

    /// Once per round of input: files that wait are added and the rows
    /// above the prompts brought up to date.
    pub(crate) fn sync_agent_files(&mut self) {
        self.go_on_adding();
        let focused = self.focused_view().document;
        let prompts: Vec<(u64, DocumentId)> = self
            .agents
            .all()
            .map(|open| (open.id, open.prompt))
            .collect();
        self.in_every_window(|editor| {
            for view in editor.window.layout.leaves() {
                let shown = editor.views.get(&view).map(|view| view.document);
                if !prompts.iter().any(|(_, prompt)| Some(*prompt) == shown) {
                    editor.sync_file_rows(view, None);
                }
            }
        });
        for (id, prompt) in prompts {
            self.in_conversation(id, |editor| {
                if let Some(open) = &mut editor.agents.open
                    && focused != prompt
                {
                    open.files.selected = None;
                }
                editor.in_every_window(|editor| {
                    for view in editor.window.layout.leaves() {
                        if editor
                            .views
                            .get(&view)
                            .is_some_and(|view| view.document == prompt)
                        {
                            editor.sync_file_rows(view, Some(prompt));
                        }
                    }
                });
            });
        }
    }

    fn sync_file_rows(&mut self, view: ViewId, prompt: Option<DocumentId>) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let shows = prompt == Some(v.document);
        let old = v.rows.of(BlockSource::AgentFiles);
        if !shows && old.is_empty() {
            return;
        }
        let (width, height) = (v.width, v.height.max(1));
        let rows = if shows {
            self.file_rows(width)
        } else {
            Vec::new()
        };
        if old.first().map_or(&[][..], |block| &block.rows) == rows.as_slice() {
            return;
        }
        let blocks = if rows.is_empty() {
            Vec::new()
        } else {
            vec![Block {
                line: 0,
                rows: rows.into(),
            }]
        };
        let _ = self.set_blocks_holding_cursor(view, BlockSource::AgentFiles, blocks);
        let selected = self
            .agents
            .open
            .as_ref()
            .and_then(|open| open.files.selected)
            .filter(|_| shows);
        let Some(skip) = selected else {
            self.scroll_to_cursor(view);
            return;
        };
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(layout) = self.layout_of(v) else {
            return;
        };
        let row = Top { line: 0, skip };
        let highest = layout.backward_units(row, height * ROW_UNITS);
        let top = layout.clamp(v.top).min(row).max(highest);
        if let Some(v) = self.views.get_mut(&view) {
            v.top = top;
        }
    }

    /// The line that names the files, or a row for each.
    fn file_rows(&self, width: usize) -> Vec<VirtualRow> {
        let Some(open) = self
            .agents
            .open
            .as_ref()
            .filter(|open| !open.files.is_empty())
        else {
            return Vec::new();
        };
        let list = &open.files.list;
        let Some(selected) = open.files.selected else {
            let names: Vec<String> = list.iter().map(|file| self.short_name(file)).collect();
            return vec![named_in(&names, width)];
        };
        let rows: Vec<(String, String, String)> = list
            .iter()
            .map(|file| {
                let (sends, bytes) = self.sends_of(file);
                let slash = if file.sends == Sends::Folder { "/" } else { "" };
                let path = format!("{}{slash}", shown(&file.path, &open.root));
                (path, sends, bytes.map_or_default(size))
            })
            .collect();
        let widest = |cells: fn(&(String, String, String)) -> usize| {
            rows.iter().map(cells).max().unwrap_or_default()
        };
        let sends = widest(|row| row.1.width());
        let sizes = widest(|row| row.2.width());
        let room = width.saturating_sub(sends + sizes + 2 * GAP);
        let paths = widest(|row| row.0.width()).min(room.max(LEAST_PATH));
        rows.iter()
            .enumerate()
            .map(|(n, (path, what, bytes))| {
                let path = padded(&end_of(path, paths), paths + GAP);
                let text = format!("{path}{}{bytes:>sizes$}", padded(what, sends + GAP));
                let text = text.trim_end().to_owned();
                VirtualRow {
                    spans: dim(path.len()..text.len()),
                    background: (n == selected).then_some(Role::Dim),
                    text,
                    ..VirtualRow::default()
                }
            })
            .collect()
    }

    /// The file's name, with the part or the text that is sent.
    fn short_name(&self, file: &Attached) -> String {
        let name = file.path.file_name().unwrap_or(file.path.as_os_str());
        let name = conversation::one_line(&name.to_string_lossy());
        match &file.sends {
            Sends::Folder => format!("{name}/"),
            Sends::Lines { lines, .. } if lines.len() > 1 => {
                format!("{name}:{}-{}", lines.start + 1, lines.end)
            }
            Sends::Lines { lines, .. } => format!("{name}:{}", lines.start + 1),
            Sends::Unsaved if self.unsaved(&file.path).is_some() => {
                format!("{name} (unsaved text)")
            }
            Sends::Path | Sends::Unsaved => name,
        }
    }

    /// What is sent of the file if it were now, and how many bytes of
    /// text.
    fn sends_of(&self, file: &Attached) -> (String, Option<usize>) {
        let unsaved = self.unsaved(&file.path);
        let (mut sends, bytes) = match &file.sends {
            Sends::Folder => ("folder".to_owned(), None),
            Sends::Lines { lines, text } => (format!("{}, text", numbers(lines)), Some(text.len())),
            Sends::Unsaved if let Some(id) = unsaved => (
                "unsaved, whole text".to_owned(),
                self.documents.get(&id).map(|doc| doc.rope.len_bytes()),
            ),
            Sends::Path | Sends::Unsaved if unsaved.is_some() => {
                ("link, without your unsaved changes".to_owned(), None)
            }
            Sends::Path | Sends::Unsaved => ("link".to_owned(), None),
        };
        for (mark, name) in [(file.binary, ", binary"), (file.ignored, ", ignored")] {
            if mark {
                sends.push_str(name);
            }
        }
        (sends, bytes)
    }
}

fn dim(bytes: Range<usize>) -> Vec<RoleSpan> {
    if bytes.is_empty() {
        return Vec::new();
    }
    vec![RoleSpan {
        bytes,
        role: Role::Dim,
    }]
}

/// As many of the names as fit in one row, then how many more there are.
fn named_in(names: &[String], width: usize) -> VirtualRow {
    let mut text = String::new();
    for (n, name) in names.iter().enumerate() {
        let before = if n == 0 { "" } else { " · " };
        let left = names.len() - n - 1;
        let more = if left == 0 {
            0
        } else {
            format!(" · {left} more").width()
        };
        if n > 0 && text.width() + before.width() + name.width() + more > width {
            let _ = write!(text, " · {} more", left + 1);
            break;
        }
        let name = if n == 0 {
            end_of(name, width.saturating_sub(more).max(LEAST_PATH))
        } else {
            name.clone()
        };
        text.push_str(before);
        text.push_str(&name);
    }
    VirtualRow {
        spans: dim(0..text.len()),
        text,
        ..VirtualRow::default()
    }
}

/// What came of adding files.
/// `to` names the conversation when there are several.
fn said(adding: &Adding, to: Option<&str>) -> String {
    let to = to.map_or_else(|| format!("the conversation with {NAME}"), str::to_owned);
    let mut parts = Vec::new();
    match adding.added.as_slice() {
        [] => {}
        [name] => parts.push(format!("added {name} to {to}")),
        names => parts.push(format!("added {} to {to}", counted(names))),
    }
    parts.extend(adding.left_out.iter().take(NAMED).cloned());
    let more = adding.left_out.len().saturating_sub(NAMED);
    if more > 0 {
        parts.push(format!("{more} more left out"));
    }
    if parts.is_empty() {
        return "nothing was added".to_owned();
    }
    parts.join("; ")
}

fn counted(names: &[String]) -> String {
    format!("{} files", names.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_told_as_one_whatever_is_in_it() {
        let root = Path::new("/w");
        let told = |path: &str| told_path(Path::new(path), root);
        assert_eq!(told("/w/src/net.rs"), "src/net.rs");
        assert_eq!(told("/w/src/größe.rs"), "src/größe.rs");
        assert_eq!(told("/other/a.rs"), "/other/a.rs");
        assert_eq!(told("/w"), "/w");
        assert_eq!(told("/w/a b.rs"), r#""a b.rs""#);
        assert_eq!(told("/w/a\"b\\.rs"), r#""a\"b\\.rs""#);
        assert_eq!(told("/w/a\n- b.rs"), r#""a\n- b.rs""#);
        assert_eq!(told("/w/a\u{2028}\u{1}\t\r"), r#""a\u2028\u0001\t\r""#);
        assert_eq!(told("/w/a,b"), r#""a,b""#);
    }

    #[test]
    fn names_that_look_secret() {
        for name in [
            ".env",
            ".env.local",
            "server.PEM",
            "tls.key",
            "id_ed25519",
            "credentials",
            "Credentials.json",
        ] {
            assert!(looks_secret(&Path::new("/w").join(name)), "{name}");
        }
        for name in ["env.rs", "keys.rs", "key", "my_id_rsa", "pem.rs", "src"] {
            assert!(!looks_secret(&Path::new("/w").join(name)), "{name}");
        }
    }

    #[test]
    fn a_fence_is_longer_than_any_in_the_text() {
        let fenced = |text: &str| {
            let mut out = String::new();
            push_fenced(&mut out, text);
            out
        };
        assert_eq!(fenced("a"), "\n```\na\n```");
        assert_eq!(fenced("a `b`\n"), "\n```\na `b`\n```");
        assert_eq!(fenced("```\na\n```"), "\n````\n```\na\n```\n````");
    }

    #[test]
    fn sizes_are_in_tenths_of_a_kilobyte() {
        assert_eq!(size(0), "0.0 KB");
        assert_eq!(size(1), "0.1 KB");
        assert_eq!(size(600), "0.6 KB");
        assert_eq!(size(3 * 1024), "3.0 KB");
        assert_eq!(size(LARGEST), "256.0 KB");
    }

    #[test]
    fn the_line_names_what_fits_and_counts_the_rest() {
        let names: Vec<String> = ["net.rs", "retry.rs:10-24", "config.rs (unsaved text)"]
            .map(str::to_owned)
            .to_vec();
        let line = |width| named_in(&names, width).text;
        assert_eq!(
            line(50),
            "net.rs · retry.rs:10-24 · config.rs (unsaved text)"
        );
        assert_eq!(line(49), "net.rs · retry.rs:10-24 · 1 more");
        assert_eq!(line(32), "net.rs · retry.rs:10-24 · 1 more");
        assert_eq!(line(31), "net.rs · 2 more");
        assert_eq!(line(5), "net.rs · 2 more");
    }

    #[test]
    fn a_long_path_keeps_its_end() {
        assert_eq!(end_of("src/net.rs", 10), "src/net.rs");
        assert_eq!(end_of("src/net.rs", 7), "…net.rs");
        assert_eq!(end_of("目目目", 4), "…目");
    }
}
