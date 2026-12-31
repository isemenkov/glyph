//! What changed since the user last reviewed, whoever changed it. The
//! binary saves the state of the project as a git tree before each prompt
//! and after each answer; a review compares one of them with the files
//! now, and what was opened in it can be marked as reviewed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use glyph_agent::Action;
use glyph_core::Rope;
use glyph_git::{ChangedFile, FileChange, ObjectId};

use super::{Conversation, NAME};
use crate::command::Context;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::file_ops::FileOp;
use crate::git::Base;
use crate::git::commit_files::{CommitAt, CommitText};
use crate::git::diff::ChangesBase;
use crate::git::tree::ChangeTree;
use crate::mode::Mode;
use crate::picker::{Picker, PickerId, PickerKind, Preview};
use crate::request::{AgentRequest, Place, Request};
use crate::window::WindowId;

pub(crate) mod saved;

/// Files named in a message before the rest is counted.
const NAMED: usize = 3;
const NO_CONVERSATION: &str = "no conversation is open";

/// Where a review starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewRange {
    /// What was marked as reviewed last, the first prompt before that.
    Reviewed,
    /// The prompt of the last answer.
    Answer,
    /// The first prompt of the conversation.
    Conversation,
}

impl ReviewRange {
    /// The title of its picker; ignored files are the limit always there.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Reviewed => "Since your last review, ignored files left out",
            Self::Answer => "In the last answer, ignored files left out",
            Self::Conversation => "In the whole conversation, ignored files left out",
        }
    }

    /// What the state it starts from is called after a file's name.
    const fn state(self) -> &'static str {
        match self {
            Self::Reviewed => "last review",
            Self::Answer => "last prompt",
            Self::Conversation => "first prompt",
        }
    }

    const fn nothing(self) -> &'static str {
        match self {
            Self::Reviewed => "nothing changed since your last review",
            Self::Answer => "nothing changed in the last answer",
            Self::Conversation => "nothing changed in the conversation",
        }
    }

    const fn next(self) -> Self {
        match self {
            Self::Reviewed => Self::Answer,
            Self::Answer => Self::Conversation,
            Self::Conversation => Self::Reviewed,
        }
    }
}

/// The files of the project at one moment, saved as a git tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub tree: ObjectId,
    /// Untracked files too large to save.
    pub large: Vec<PathBuf>,
    /// What could not be read.
    pub unread: Vec<PathBuf>,
}

/// What a review compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewAsk {
    pub seq: u64,
    /// The project's folder.
    pub root: PathBuf,
    pub from: ObjectId,
    /// `None` for the files as they are now.
    pub to: Option<Snapshot>,
    /// What was marked as reviewed last.
    pub reviewed: ObjectId,
    /// Paths Glyph or the agent is known to have changed.
    pub edited: Vec<PathBuf>,
}

/// The files that differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewList {
    /// The repository's root, which the files' paths are relative to.
    pub root: PathBuf,
    /// The state asked for, or `HEAD` when that is lost.
    pub from: ObjectId,
    pub lost: bool,
    pub to: Snapshot,
    pub files: Vec<ChangedFile>,
    /// Those of `files` that also changed between the last review and
    /// `from`.
    pub partly: BTreeSet<PathBuf>,
    /// The `edited` paths in the repository, relative to its root.
    pub names: BTreeMap<PathBuf, PathBuf>,
}

/// Who is known to have changed a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangedBy {
    You,
    Agent,
    Both,
    /// Neither a save in Glyph nor an edit the agent reported.
    Unknown,
}

impl ChangedBy {
    const fn of(you: bool, agent: bool) -> Self {
        match (you, agent) {
            (true, false) => Self::You,
            (false, true) => Self::Agent,
            (true, true) => Self::Both,
            (false, false) => Self::Unknown,
        }
    }

    const fn note(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Agent => NAME,
            Self::Both => "you and Claude",
            Self::Unknown => "agent or another program",
        }
    }
}

/// A changed file of a review.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReviewFile {
    pub root: PathBuf,
    pub from: ObjectId,
    pub to: ObjectId,
    pub file: ChangedFile,
    pub range: ReviewRange,
    pub by: ChangedBy,
    /// It also changed between the last review and `from`, so what this
    /// review shows of it is not all there is to review.
    pub partly: bool,
    /// It was opened in a review already and waits to be marked.
    pub opened: bool,
    step: u64,
}

impl ReviewFile {
    /// `file` of `list`, a review since the last one, with nothing known
    /// about who changed it.
    #[must_use]
    pub fn new(list: &ReviewList, file: ChangedFile) -> Self {
        Self {
            root: list.root.clone(),
            from: list.from.clone(),
            to: list.to.tree.clone(),
            range: ReviewRange::Reviewed,
            by: ChangedBy::Unknown,
            partly: list.partly.contains(&file.path),
            opened: false,
            step: 0,
            file,
        }
    }

    /// What its row says beside the name.
    pub(crate) fn notes(&self) -> String {
        let old = self.file.old.as_ref();
        let mut notes: Vec<String> = old
            .map(|old| old.to_string_lossy().into_owned())
            .into_iter()
            .collect();
        notes.push(self.by.note().to_owned());
        if self.opened {
            notes.push("opened".to_owned());
        }
        notes.join(" · ")
    }

    fn path(&self) -> PathBuf {
        self.root.join(&self.file.path)
    }

    pub(crate) fn preview(&self) -> Preview {
        if self.file.change == FileChange::Deleted {
            return Preview::Text {
                title: self.file.path.display().to_string(),
                text: "deleted, ret shows what it held".to_owned(),
            };
        }
        Preview::File {
            path: self.path(),
            line: 0,
            range: None,
        }
    }
}

/// What is marked as reviewed.
#[derive(Debug, Clone)]
enum Reviewed {
    /// Nothing since the state of this step.
    Step(u64),
    Tree {
        tree: ObjectId,
        step: u64,
    },
}

/// The steps in which a path was changed.
#[derive(Debug, Default)]
struct Edits {
    you: BTreeSet<u64>,
    agent: BTreeSet<u64>,
}

/// A file opened in a review and not marked yet.
#[derive(Debug, Clone)]
struct Opened {
    tree: ObjectId,
    step: u64,
    old: Option<PathBuf>,
    partly: bool,
}

#[derive(Debug)]
struct Listing {
    seq: u64,
    window: WindowId,
    range: ReviewRange,
    /// The step its files changed after, and the one they are of.
    steps: (u64, u64),
    /// No state from the start of the range could be saved.
    gap: bool,
    replaces: Option<PickerId>,
}

/// The states of the project saved for a conversation. A step is one
/// saving asked for; what changes later belongs to it until the next.
#[derive(Debug)]
pub(super) struct Review {
    root: PathBuf,
    /// The repository's root, once a review named it.
    repo: Option<PathBuf>,
    states: BTreeMap<u64, Result<Snapshot, String>>,
    /// The steps before the first and the last prompt, and after the last
    /// answer.
    first: Option<u64>,
    before: Option<u64>,
    after: Option<u64>,
    reviewed: Option<Reviewed>,
    /// The steps of files marked on their own, by path in the repository.
    marked: BTreeMap<PathBuf, u64>,
    edits: BTreeMap<PathBuf, Edits>,
    /// The files of the agent's edits without a result.
    calls: BTreeMap<String, PathBuf>,
    opened: BTreeMap<PathBuf, Opened>,
    /// The bases of files being read, by absolute path.
    opening: BTreeMap<PathBuf, (Base, &'static str)>,
    listing: Option<Listing>,
    reading: Option<(u64, WindowId)>,
    marking: Option<Marking>,
    /// The documents holding what deleted files held.
    deleted: BTreeSet<DocumentId>,
    /// The documents compared with a state of this review.
    based: BTreeSet<DocumentId>,
    /// What changed since the last state before a step without a known end
    /// is being asked for: the question and the step of its state.
    since: Option<(u64, u64)>,
}

#[derive(Debug)]
struct Marking {
    seq: u64,
    files: BTreeMap<PathBuf, Opened>,
    /// What the message says before how many files were marked.
    said: Option<String>,
}

/// A saved state, its step, and whether it is later than the one wanted.
struct State {
    snapshot: Snapshot,
    step: u64,
    late: bool,
}

impl Review {
    pub(super) const fn new(root: PathBuf) -> Self {
        Self {
            root,
            repo: None,
            states: BTreeMap::new(),
            first: None,
            before: None,
            after: None,
            reviewed: None,
            marked: BTreeMap::new(),
            edits: BTreeMap::new(),
            calls: BTreeMap::new(),
            opened: BTreeMap::new(),
            opening: BTreeMap::new(),
            listing: None,
            reading: None,
            marking: None,
            deleted: BTreeSet::new(),
            based: BTreeSet::new(),
            since: None,
        }
    }

    /// The last step known, which later ones have to come after.
    pub(super) fn last_step(&self) -> u64 {
        let edits = self
            .edits
            .values()
            .flat_map(|edits| edits.you.iter().chain(&edits.agent));
        self.states
            .keys()
            .chain(edits)
            .chain(self.marked.values())
            .copied()
            .max()
            .unwrap_or_default()
    }

    /// The files the agent reported to have changed.
    pub(super) fn edited(&self) -> usize {
        self.edits
            .values()
            .filter(|edits| !edits.agent.is_empty())
            .count()
    }

    /// The state of `step`, else the first one saved after it.
    fn state(&self, step: u64) -> Result<State, String> {
        if !self.states.contains_key(&step) {
            return Err("the project is still being saved, try again".to_owned());
        }
        let mut why = None;
        for (&at, state) in self.states.range(step..) {
            match state {
                Ok(snapshot) => {
                    return Ok(State {
                        snapshot: snapshot.clone(),
                        step: at,
                        late: at != step,
                    });
                }
                Err(message) => {
                    why.get_or_insert(message);
                }
            }
        }
        let why = why.map_or("no reason given", String::as_str);
        Err(format!("the project could not be saved: {why}"))
    }

    fn reviewed(&self) -> Result<(ObjectId, u64, bool), String> {
        match &self.reviewed {
            None => Err("nothing was sent yet".to_owned()),
            Some(Reviewed::Tree { tree, step }) => Ok((tree.clone(), *step, false)),
            Some(Reviewed::Step(step)) => {
                let state = self.state(*step)?;
                Ok((state.snapshot.tree, state.step, state.late))
            }
        }
    }

    /// The state `range` starts from, as `reviewed` gives it.
    fn from(&self, range: ReviewRange) -> Result<(ObjectId, u64, bool), String> {
        let step = match range {
            ReviewRange::Reviewed => return self.reviewed(),
            ReviewRange::Answer => self.before,
            ReviewRange::Conversation => self.first,
        };
        let state = self.state(step.ok_or("nothing was sent yet")?)?;
        if range == ReviewRange::Answer && state.late {
            return Err("the project could not be saved before the last answer".to_owned());
        }
        Ok((state.snapshot.tree, state.step, state.late))
    }

    fn by(&self, list: &ReviewList, file: &ChangedFile, (from, to): (u64, u64)) -> ChangedBy {
        let (mut you, mut agent) = (false, false);
        for (path, edits) in &self.edits {
            let Some(name) = list.names.get(path) else {
                continue;
            };
            let touches = file.path.starts_with(name)
                || file.old.as_ref().is_some_and(|old| old.starts_with(name));
            if touches {
                you |= edits.you.range(from..to).next().is_some();
                agent |= edits.agent.range(from..to).next().is_some();
            }
        }
        ChangedBy::of(you, agent)
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn review(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().ask_review(ReviewRange::Reviewed, None);
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn reviewed(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().mark_reviewed(None);
    Ok(())
}

impl Editor {
    /// Asks to save the project's state; its step.
    fn save_state(&mut self) -> Option<u64> {
        let conversation = self.agents.current();
        let root = self.agents.review.as_ref()?.root.clone();
        self.agents.steps += 1;
        let step = self.agents.steps;
        self.agents.saving.insert(step, conversation);
        self.requests.push(Request::Agent(AgentRequest::Snapshot {
            conversation,
            step,
            root,
        }));
        Some(step)
    }

    /// Before a prompt that starts a turn: the step it waits for.
    pub(super) fn save_before_prompt(&mut self) -> Option<u64> {
        let step = self.save_state()?;
        let review = self.agents.review.as_mut()?;
        review.first.get_or_insert(step);
        review.before = Some(step);
        review.after = None;
        review.reviewed.get_or_insert(Reviewed::Step(step));
        Some(step)
    }

    pub(super) fn save_after_answer(&mut self) {
        let prompted = self
            .agents
            .review
            .as_ref()
            .is_some_and(|review| review.before.is_some());
        if !prompted {
            return;
        }
        let step = self.save_state();
        if let Some(review) = &mut self.agents.review {
            review.after = step;
        }
    }

    /// A turn began without a prompt just sent, as one sent during the
    /// last turn: it starts where that one ended.
    pub(super) fn turn_goes_on(&mut self) {
        if let Some(review) = &mut self.agents.review
            && let Some(after) = review.after.take()
        {
            review.before = Some(after);
        }
    }

    /// Forgets the saved states with the conversation they belong to,
    /// closed; what is kept of it stays on the disk.
    pub(super) fn end_review(&mut self, closed: &Conversation) {
        let Some(review) = self.agents.review.take() else {
            return;
        };
        self.agents
            .saving
            .retain(|_, conversation| *conversation != closed.id);
        if review.reviewed.is_none() && closed.session.is_none() {
            return;
        }
        self.requests.push(Request::Agent(AgentRequest::Leave {
            conversation: closed.id,
        }));
        for document in review.based {
            self.leave_review(document);
        }
    }

    fn leave_review(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.git.set_review(None, "");
        }
        for view in self.views.values_mut() {
            if view.changes_shown.get(&document) == Some(&ChangesBase::Review) {
                view.changes_shown.remove(&document);
            }
        }
    }

    /// The answer to `AgentRequest::Snapshot`; a prompt that waited for it
    /// is sent, also when saving failed.
    pub fn agent_snapshot(&mut self, step: u64, result: Result<Snapshot, String>) {
        if let Some(conversation) = self.agents.saving.remove(&step) {
            self.in_conversation(conversation, |editor| editor.state_saved(step, result));
        }
    }

    fn state_saved(&mut self, step: u64, result: Result<Snapshot, String>) {
        if let Some(review) = &mut self.agents.review {
            review.states.insert(step, result);
        }
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.unkept = true;
        if open.waits.take_if(|waits| *waits == step).is_none() {
            return;
        }
        for message in std::mem::take(&mut open.held) {
            self.tell_agent(message);
        }
    }

    /// Asks what changed since the last state saved, after a step that
    /// nobody knows the end of.
    pub(super) fn ask_since(&mut self) {
        let conversation = self.agents.current();
        let seq = self.agents.next_ask();
        let step = self.agents.steps + 1;
        let Some(review) = &mut self.agents.review else {
            return;
        };
        let last = review
            .states
            .values()
            .rev()
            .find_map(|state| state.as_ref().ok());
        let Some(from) = last.map(|snapshot| snapshot.tree.clone()) else {
            return;
        };
        review.since = Some((seq, step));
        let ask = ReviewAsk {
            seq,
            root: review.root.clone(),
            reviewed: from.clone(),
            from,
            to: None,
            edited: Vec::new(),
        };
        self.agents.steps = step;
        self.requests.push(Request::Agent(AgentRequest::Review {
            conversation,
            ask: Box::new(ask),
        }));
    }

    fn changed_since(&mut self, step: u64, result: Result<ReviewList, String>) {
        let said = match result {
            Ok(list) if list.lost => {
                "What changed since cannot be told: the saved state is gone.".to_owned()
            }
            Ok(list) => {
                let paths: Vec<PathBuf> = list.files.iter().map(|file| file.path.clone()).collect();
                if let Some(review) = &mut self.agents.review {
                    review.states.entry(step).or_insert(Ok(list.to));
                    review.after.get_or_insert(step);
                }
                names(&paths).map_or_else(
                    || "No file changed since.".to_owned(),
                    |names| format!("Changed since: {names}. exp_agents_review shows it."),
                )
            }
            Err(why) => format!("What changed since cannot be told: {why}."),
        };
        if let Some(open) = &mut self.agents.open {
            open.unkept = true;
        }
        self.say(format!(
            "**It is not known how the last step ended, it may have run.** {said}"
        ));
    }

    /// The user changed the file, or folder, at `path` in Glyph.
    pub(crate) fn note_own_change(&mut self, path: &Path) {
        let step = self.agents.steps;
        for (open, review) in self.agents.reviews_mut() {
            let edits = review.edits.entry(path.to_path_buf()).or_default();
            edits.you.insert(step);
            open.unkept = true;
        }
    }

    pub(crate) fn note_own_file_op(&mut self, op: &FileOp) {
        if let Some((from, _)) = op.moved() {
            self.note_own_change(from);
        }
        self.note_own_change(op.target());
    }

    pub(super) fn note_agent_call(&mut self, call: &str, action: &Action) {
        let (Action::Edit { path, .. } | Action::Write { path, .. }) = action else {
            return;
        };
        if let Some(review) = &mut self.agents.review {
            let path = review.root.join(path);
            review.calls.insert(call.to_owned(), path);
        }
    }

    pub(super) fn note_agent_result(&mut self, call: &str, failed: bool) {
        let step = self.agents.steps;
        if let Some(review) = &mut self.agents.review
            && let Some(path) = review.calls.remove(call)
            && !failed
        {
            review.edits.entry(path).or_default().agent.insert(step);
        }
    }

    /// Asks for the changed files of `range`, shown in a picker, in place of
    /// `replaces`.
    pub(crate) fn ask_review(&mut self, range: ReviewRange, replaces: Option<PickerId>) {
        let window = self.window.id;
        let (seq, step) = (self.agents.next_ask(), self.agents.steps + 1);
        let Some(review) = &mut self.agents.review else {
            self.set_message(NO_CONVERSATION);
            return;
        };
        let asked = review.from(range).and_then(|from| {
            let (reviewed, ..) = review.reviewed()?;
            Ok((from, reviewed))
        });
        let ((from, from_step, gap), reviewed) = match asked {
            Ok(asked) => asked,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        let answered = review
            .after
            .filter(|_| range == ReviewRange::Answer)
            .and_then(|after| Some((after, review.states.get(&after)?.as_ref().ok()?.clone())));
        let (to_step, to) = answered.map_or((step, None), |(after, state)| (after, Some(state)));
        review.listing = Some(Listing {
            seq,
            window,
            range,
            steps: (from_step, to_step),
            gap,
            replaces,
        });
        let ask = ReviewAsk {
            seq,
            root: review.root.clone(),
            from,
            to,
            reviewed,
            edited: review.edits.keys().cloned().collect(),
        };
        self.agents.steps = step;
        self.requests.push(Request::Agent(AgentRequest::Review {
            conversation: self.agents.current(),
            ask: Box::new(ask),
        }));
    }

    /// Shows the next range in place of the open review picker.
    pub(crate) fn switch_review(&mut self, range: ReviewRange) {
        let picker = self.window.picker.as_ref().map(Picker::id);
        self.ask_review(range.next(), picker);
    }

    /// The answer to `AgentRequest::Review`: a picker of the files opens in
    /// the window that asked. True when taken.
    pub fn agent_review(&mut self, seq: u64, result: Result<ReviewList, String>) -> bool {
        let asked = self.agents.of_review(|review| {
            review.since.is_some_and(|(asked, _)| asked == seq)
                || review
                    .listing
                    .as_ref()
                    .is_some_and(|listing| listing.seq == seq)
        });
        asked
            .and_then(|id| self.in_conversation(id, |editor| editor.review_listed(seq, result)))
            .unwrap_or(false)
    }

    fn review_listed(&mut self, seq: u64, result: Result<ReviewList, String>) -> bool {
        let Some(review) = &mut self.agents.review else {
            return false;
        };
        if let Some((_, step)) = review.since.take_if(|(asked, _)| *asked == seq) {
            self.changed_since(step, result);
            return true;
        }
        let Some(listing) = review.listing.take_if(|listing| listing.seq == seq) else {
            return false;
        };
        let window = listing.window;
        self.in_window(window, |editor| editor.review_here(&listing, result))
            .is_some()
    }

    fn review_here(&mut self, listing: &Listing, result: Result<ReviewList, String>) {
        let gone = listing.replaces.is_some()
            && self.window.picker.as_ref().map(Picker::id) != listing.replaces;
        if gone {
            return;
        }
        if self.window.mode == Mode::Insert {
            self.set_message("the review is ready, ask for it again outside insert mode");
            return;
        }
        let list = match result {
            Ok(list) => list,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        let renamed: BTreeMap<PathBuf, PathBuf> = list
            .files
            .iter()
            .filter(|file| file.change == FileChange::Renamed)
            .filter_map(|file| {
                let old = file.old.as_ref()?;
                Some((list.root.join(old), list.root.join(&file.path)))
            })
            .collect();
        self.comments_renamed(|path| renamed.get(path).cloned());
        let Some(review) = &mut self.agents.review else {
            return;
        };
        let (mut start, to) = listing.steps;
        let mut notes = Vec::new();
        if list.lost {
            start = 0;
            if listing.range == ReviewRange::Reviewed {
                review.marked.clear();
                review.reviewed = Some(Reviewed::Tree {
                    tree: list.from.clone(),
                    step: 0,
                });
            }
            notes.push("the saved state is gone, compared with HEAD".to_owned());
        } else if listing.gap {
            notes.push(
                "the project could not be saved at the start, changes until then are missing"
                    .to_owned(),
            );
        }
        review.repo = Some(list.root.clone());
        let files: Vec<ReviewFile> = list
            .files
            .iter()
            .map(|file| {
                let marked = match listing.range {
                    ReviewRange::Reviewed => review.marked.get(&file.path).copied(),
                    ReviewRange::Answer | ReviewRange::Conversation => None,
                };
                ReviewFile {
                    range: listing.range,
                    by: review.by(&list, file, (marked.unwrap_or(start), to)),
                    opened: review.opened.contains_key(&file.path),
                    step: to,
                    ..ReviewFile::new(&list, file.clone())
                }
            })
            .collect();
        if let Some(large) = names(&list.to.large) {
            notes.push(format!("over 10 MB and left out: {large}"));
        }
        if let Some(unread) = names(&list.to.unread) {
            notes.push(format!("could not be read: {unread}"));
        }
        if files.is_empty() {
            notes.insert(0, listing.range.nothing().to_owned());
        } else {
            let folds = self
                .window
                .picker
                .as_ref()
                .filter(|_| listing.replaces.is_some())
                .and_then(|picker| Some(picker.changes()?.folds().clone()))
                .unwrap_or_default();
            let mut tree = ChangeTree::new(list.root, folds);
            tree.set_review_files(&files);
            let range = listing.range;
            self.open_commit_tree(PickerKind::Review { range }, tree);
        }
        if !notes.is_empty() {
            self.set_message(notes.join("; "));
        }
    }

    /// A row chosen: asks for the state its changes are shown against.
    pub(crate) fn open_review_file(&mut self, file: Box<ReviewFile>) {
        let seq = self.agents.next_ask();
        let window = self.window.id;
        let Some(review) = &mut self.agents.review else {
            self.set_message(NO_CONVERSATION);
            return;
        };
        review.reading = Some((seq, window));
        self.requests.push(Request::Agent(AgentRequest::ReviewFile {
            conversation: self.agents.current(),
            seq,
            file,
        }));
    }

    /// The answer to `AgentRequest::ReviewFile`: the file opens with its
    /// changes, a deleted one as it was. True when taken.
    pub fn agent_review_file(
        &mut self,
        seq: u64,
        file: &ReviewFile,
        result: Result<CommitText, String>,
    ) -> bool {
        let asked = self
            .agents
            .of_review(|review| review.reading.is_some_and(|(asked, _)| asked == seq));
        asked
            .and_then(|id| {
                self.in_conversation(id, |editor| editor.review_file_read(seq, file, result))
            })
            .unwrap_or(false)
    }

    fn review_file_read(
        &mut self,
        seq: u64,
        file: &ReviewFile,
        result: Result<CommitText, String>,
    ) -> bool {
        let Some(review) = &mut self.agents.review else {
            return false;
        };
        let Some((_, window)) = review.reading.take_if(|(asked, _)| *asked == seq) else {
            return false;
        };
        self.in_window(window, |editor| editor.review_file_here(file, result))
            .is_some()
    }

    fn review_file_here(&mut self, file: &ReviewFile, result: Result<CommitText, String>) {
        let name = file.file.path.display();
        let shown = if file.file.change == FileChange::Deleted {
            match result {
                Ok(CommitText {
                    text: Some(text), ..
                }) => {
                    let title = format!("{name} @ {}", file.range.state());
                    self.show_deleted(title, file, text);
                    None
                }
                Ok(CommitText { text: None, .. }) => {
                    Some(format!("{name} was deleted, it was not text"))
                }
                Err(message) => Some(format!("{name} was deleted: {message}")),
            }
        } else if file.file.new.as_ref().is_none_or(|new| new.blob.is_none()) {
            Some(format!("{name} is a repository of its own, open it there"))
        } else {
            self.show_reviewed_file(file, result)
        };
        if let Some(review) = &mut self.agents.review {
            review.opened.insert(
                file.file.path.clone(),
                Opened {
                    tree: file.to.clone(),
                    step: file.step,
                    old: file
                        .file
                        .old
                        .clone()
                        .filter(|_| file.file.change == FileChange::Renamed),
                    partly: file.partly,
                },
            );
        }
        if let Some(message) = shown {
            self.set_message(message);
        }
    }

    fn show_deleted(&mut self, title: String, file: &ReviewFile, text: Rope) {
        let at = CommitAt {
            root: file.root.clone(),
            at: file.from.clone(),
            path: file.file.path.clone(),
        };
        if let Some(document) = self.commit_document(&at) {
            self.note_deleted(document);
            self.show_document(document).ok();
            return;
        }
        let document = self.open_document(text, None);
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.read_only = Some(ReadOnly::Generated);
            doc.generated = Some(title);
            doc.commit_file = Some(at);
        }
        self.note_deleted(document);
        self.pick_language(document);
        self.show_document(document).ok();
    }

    fn note_deleted(&mut self, document: DocumentId) {
        if let Some(review) = &mut self.agents.review {
            review.deleted.insert(document);
        }
    }

    /// The path of the deleted file whose last text the document holds.
    pub(super) fn deleted_path(&self, document: DocumentId) -> Option<PathBuf> {
        self.agents
            .of_review(|review| review.deleted.contains(&document))?;
        let at = self.documents.get(&document)?.commit_file.as_ref()?;
        Some(at.root.join(&at.path))
    }

    /// Marks what was opened, if there is any, as the comments on it are
    /// sent; `said` starts the message.
    pub(super) fn mark_shown_reviewed(&mut self, said: String) {
        let shown = self.agents.review.as_ref().is_some_and(|review| {
            review.opened.values().any(|opened| !opened.partly) && review.reviewed().is_ok()
        });
        if shown {
            self.mark_reviewed(Some(said));
        }
    }

    /// Opens the file with its changes against the review's state, or
    /// `HEAD` when that cannot be read, and says so.
    fn show_reviewed_file(
        &mut self,
        file: &ReviewFile,
        result: Result<CommitText, String>,
    ) -> Option<String> {
        let path = file.path();
        let name = file.file.path.display();
        let (base, message) = match result {
            Ok(CommitText {
                text: Some(_),
                base: Some(base),
            }) if base.head.as_ref().is_none_or(|side| side.text.is_some()) => (Some(base), None),
            Ok(_) => (
                None,
                Some(format!(
                    "{name} is or was not text, its changes are not shown"
                )),
            ),
            Err(why) => (
                None,
                Some(format!(
                    "the reviewed state is gone, {name} is compared with HEAD: {why}"
                )),
            ),
        };
        let shows = if base.is_some() {
            ChangesBase::Review
        } else {
            ChangesBase::Head
        };
        if let Some(document) = self.document_at(&path) {
            if let Some(doc) = self.documents.get_mut(&document) {
                doc.git.set_review(base, file.range.state());
            }
            self.review_owns(document);
            self.show_document(document).ok();
            if let Some(view) = self.views.get_mut(&self.window.focused)
                && view.document == document
            {
                view.changes_shown.insert(document, shows);
            }
            self.sync_change_blocks();
            return message;
        }
        if let (Some(review), Some(base)) = (&mut self.agents.review, base) {
            review
                .opening
                .insert(path.clone(), (base, file.range.state()));
        }
        self.show_changes_at(path.clone(), shows);
        if let Err(err) = self.open_path(path, Place::Focused) {
            return Some(err.to_string());
        }
        message
    }

    /// Notes that the document is compared with a state of the current
    /// conversation's review, and of no other.
    fn review_owns(&mut self, document: DocumentId) {
        for (_, review) in self.agents.reviews_mut() {
            review.based.remove(&document);
        }
        if let Some(review) = &mut self.agents.review {
            review.based.insert(document);
        }
    }

    /// The file at `path` was read: under review, it is compared with the
    /// state it was opened for.
    pub(crate) fn review_file_opened(&mut self, path: &Path) {
        let opening = self
            .agents
            .of_review(|review| review.opening.contains_key(path));
        if let Some(id) = opening {
            self.in_conversation(id, |editor| editor.review_file_shown(path));
        }
    }

    fn review_file_shown(&mut self, path: &Path) {
        let Some(review) = &mut self.agents.review else {
            return;
        };
        let Some((base, name)) = review.opening.remove(path) else {
            return;
        };
        if let Some(document) = self.document_at(path) {
            if let Some(doc) = self.documents.get_mut(&document) {
                doc.git.set_review(Some(base), name);
            }
            self.review_owns(document);
        }
    }

    /// Marks what was opened in a review, as it was listed then, as
    /// reviewed.
    fn mark_reviewed(&mut self, said: Option<String>) {
        let conversation = self.agents.current();
        let seq = self.agents.next_ask();
        let Some(review) = &mut self.agents.review else {
            self.set_message(NO_CONVERSATION);
            return;
        };
        let whole: BTreeMap<PathBuf, Opened> = review
            .opened
            .iter()
            .filter(|(_, opened)| !opened.partly)
            .map(|(path, opened)| (path.clone(), opened.clone()))
            .collect();
        if whole.is_empty() {
            let message = if review.opened.is_empty() {
                "no changed file was opened, exp_agents_review lists them"
            } else {
                "only a part of the changes was shown, open the files since your last review"
            };
            self.set_message(message);
            return;
        }
        let tree = match review.reviewed() {
            Ok((tree, ..)) => tree,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        let mut files: BTreeMap<ObjectId, Vec<PathBuf>> = BTreeMap::new();
        for (path, opened) in &whole {
            let paths = files.entry(opened.tree.clone()).or_default();
            paths.push(path.clone());
            paths.extend(opened.old.clone());
        }
        review.marking = Some(Marking {
            seq,
            files: whole,
            said,
        });
        let request = AgentRequest::Reviewed {
            conversation,
            seq,
            root: review.root.clone(),
            tree,
            files: files.into_iter().collect(),
        };
        self.requests.push(Request::Agent(request));
    }

    /// The answer to `AgentRequest::Reviewed`: the state that reviews start
    /// from now. True when taken.
    pub fn agent_reviewed(&mut self, seq: u64, result: Result<ObjectId, String>) -> bool {
        let asked = self.agents.of_review(|review| {
            review
                .marking
                .as_ref()
                .is_some_and(|marking| marking.seq == seq)
        });
        asked
            .and_then(|id| self.in_conversation(id, |editor| editor.review_marked(seq, result)))
            .unwrap_or(false)
    }

    fn review_marked(&mut self, seq: u64, result: Result<ObjectId, String>) -> bool {
        let Some(review) = &mut self.agents.review else {
            return false;
        };
        let Some(marking) = review.marking.take_if(|marking| marking.seq == seq) else {
            return false;
        };
        let files = marking.files;
        let said = marking.said.map_or_default(|said| format!("{said}, "));
        let tree = match result {
            Ok(tree) => tree,
            Err(message) => {
                self.set_message(format!("{said}cannot mark as reviewed: {message}"));
                return true;
            }
        };
        let step = review.reviewed().map_or(0, |(_, step, _)| step);
        review.reviewed = Some(Reviewed::Tree { tree, step });
        if let Some(open) = &mut self.agents.open {
            open.unkept = true;
        }
        let mut left = Vec::new();
        for (path, marked) in &files {
            review.marked.insert(path.clone(), marked.step);
            if let Some(old) = &marked.old {
                review.marked.insert(old.clone(), marked.step);
            }
            if review
                .opened
                .get(path)
                .is_some_and(|opened| opened.step == marked.step)
            {
                review.opened.remove(path);
                left.extend(review.repo.as_ref().map(|repo| repo.join(path)));
            }
        }
        let partly = review
            .opened
            .values()
            .filter(|opened| opened.partly)
            .count();
        for path in left {
            if let Some(document) = self.document_at(&path) {
                self.leave_review(document);
            }
        }
        let reviewed = match files.len() {
            1 => format!("{said}1 file reviewed"),
            n => format!("{said}{n} files reviewed"),
        };
        self.set_message(match partly {
            0 => reviewed,
            1 => format!("{reviewed}, 1 shown only in part stays unreviewed"),
            n => format!("{reviewed}, {n} shown only in part stay unreviewed"),
        });
        true
    }
}

/// The first few of `paths`, the rest counted; `None` for none.
fn names(paths: &[PathBuf]) -> Option<String> {
    let mut names: Vec<String> = paths
        .iter()
        .take(NAMED)
        .map(|path| super::conversation::one_line(&path.to_string_lossy()))
        .collect();
    if names.is_empty() {
        return None;
    }
    if paths.len() > NAMED {
        names.push(format!("{} more", paths.len() - NAMED));
    }
    Some(names.join(", "))
}
