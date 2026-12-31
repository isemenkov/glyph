//! Questions about lines asked where the lines are: which lines each is
//! about, its conversation, and the way of a text to that.

pub(super) mod rows;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::grapheme::next_grapheme_boundary;
use glyph_core::{ChangeSet, Edit, Rope, Selection, Transaction};

use super::box_text::plain;
use super::comments::{Place, closed, open as open_place, selected_lines};
use super::files::{LARGEST, push_fenced, push_lines, shown, told_path};
use super::message::numbers;
use super::place::{self, Anchor, Moved};
use super::prompt::{Answer, DEAF, answer_of};
use super::slash::Withheld;
use super::{NAME, Shown, conversation};
use crate::command::Context;
use crate::cursor;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::layout::Axis;
use crate::mode::Mode;
use crate::picker::PickerKind;
use crate::prompt::{Prompt, PromptKind};
use crate::request::{AgentRequest, Request};
use crate::view::ViewId;
use crate::window::WindowId;
use rows::Said;

/// The columns the code and the conversation beside it each keep.
const BESIDE_COLUMNS: usize = 60;
/// The fewest rows of a view that hold it, a conversation and a prompt.
const BELOW_ROWS: usize = 8;

/// Lines a talk is about.
#[derive(Debug)]
struct Fragment {
    place: Place,
    /// The lines last known.
    lines: Range<usize>,
    /// Their text at first, and at their place when that was lost.
    quote: String,
    last: Option<String>,
    /// What was selected of them, when that is not all.
    parts: Vec<String>,
    /// Their text as the agent last read it.
    told: Option<String>,
}

impl Fragment {
    /// Their text now; `None` once they are gone.
    fn text(&self) -> Option<&str> {
        match &self.place {
            Place::Open { text, .. } => Some(text),
            Place::Closed(place) => Some(&place.text),
            Place::File => None,
        }
    }

    fn anchor(&mut self) -> Anchor<'_> {
        Anchor {
            place: &mut self.place,
            lines: &mut self.lines,
            last: &mut self.last,
            quote: &self.quote,
        }
    }
}

/// A text on its way to the agent.
#[derive(Debug)]
struct Asking {
    window: WindowId,
    text: String,
    /// What the agent reads, and what the conversation shows for it.
    message: String,
    shown: String,
    /// The text of each fragment in the message.
    told: Vec<Option<String>>,
    root: PathBuf,
    account: Option<PathBuf>,
    /// Whether to trust the folder is still to be answered.
    untrusted: bool,
    /// A question took the place of the box, which comes back after it.
    boxed: bool,
}

#[derive(Debug)]
struct Talk {
    id: u64,
    /// Its conversation, from the first question sent.
    conversation: Option<u64>,
    path: PathBuf,
    fragments: Vec<Fragment>,
    /// Typed and not sent.
    draft: String,
    asking: Option<Asking>,
    /// The text that was not sent since it starts with no command.
    doubted: Option<String>,
    folded: bool,
    /// The first row of the answer shown.
    first: usize,
    said: Said,
}

/// The box of a talk open in a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Writing {
    talk: u64,
    view: ViewId,
}

#[derive(Debug, Default)]
pub(crate) struct Talks {
    all: Vec<Talk>,
    last_id: u64,
    /// The texts the places in open documents are of.
    texts: BTreeMap<DocumentId, Rope>,
    boxes: BTreeMap<WindowId, Writing>,
}

impl Talks {
    pub(super) const fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(super) fn clear(&mut self) {
        *self = Self {
            last_id: self.last_id,
            ..Self::default()
        };
    }

    fn get(&self, id: u64) -> Option<&Talk> {
        self.all.iter().find(|talk| talk.id == id)
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Talk> {
        self.all.iter_mut().find(|talk| talk.id == id)
    }

    /// Moves the places in `document` through `changes`, which made `new`
    /// of the text they are of.
    pub(super) fn follow(
        &mut self,
        document: DocumentId,
        path: Option<&Path>,
        new: &Rope,
        changes: &ChangeSet,
    ) {
        let Some(old) = self.texts.get_mut(&document) else {
            return;
        };
        let old = std::mem::replace(old, new.clone());
        let moved = Moved {
            document,
            old: &old,
            new,
            changes,
            fits: changes.len_before() == old.len_chars(),
        };
        for talk in &mut self.all {
            let own = path == Some(talk.path.as_path());
            for fragment in &mut talk.fragments {
                fragment.anchor().follow(&moved, own);
            }
        }
    }

    /// The file at `path` is open as `document`.
    pub(super) fn open(&mut self, document: DocumentId, path: &Path, text: &Rope) {
        let mut found = false;
        for talk in self.all.iter_mut().filter(|talk| talk.path == path) {
            found = true;
            for fragment in &mut talk.fragments {
                fragment.anchor().reopen(document, text);
            }
        }
        if found {
            self.texts.insert(document, text.clone());
        }
    }

    pub(super) fn close(&mut self, document: DocumentId) {
        let Some(text) = self.texts.remove(&document) else {
            return;
        };
        for fragment in self.all.iter_mut().flat_map(|talk| &mut talk.fragments) {
            if let Place::Open {
                document: at,
                chars,
                ..
            } = &fragment.place
                && *at == document
            {
                fragment.place = Place::Closed(closed(&text, chars));
            }
        }
    }

    /// Files got new paths; with `closed`, those without a document only.
    pub(super) fn renamed(&mut self, closed: bool, rename: &impl Fn(&Path) -> Option<PathBuf>) {
        for talk in &mut self.all {
            let is_open = |fragment: &Fragment| matches!(fragment.place, Place::Open { .. });
            if closed && talk.fragments.iter().any(is_open) {
                continue;
            }
            if let Some(new) = rename(&talk.path) {
                talk.path = new;
            }
        }
    }

    /// The document is the file at `path` from now on.
    pub(super) fn follow_document(&mut self, document: DocumentId, path: &Path) {
        for talk in &mut self.all {
            let is_in = |fragment: &Fragment| matches!(fragment.place, Place::Open { document: at, .. } if at == document);
            if talk.fragments.iter().any(is_in) {
                talk.path = path.to_path_buf();
            }
        }
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn talk(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().talk_at_lines();
    Ok(())
}

pub(super) fn open(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    let editor = ctx.editor_mut();
    if let Some(id) = editor.talk_here() {
        editor.open_whole_talk(id, now)
    } else {
        editor.set_message(NOT_HERE);
        Ok(())
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn fold(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    let id = editor.talk_here();
    match id.and_then(|id| editor.agents.talks.get_mut(id)) {
        Some(talk) => talk.folded = !talk.folded,
        None => editor.set_message(NOT_HERE),
    }
    Ok(())
}

const NOT_HERE: &str = "nothing was asked about this line, exp_agents_talk asks";

/// What was selected in the lines of `quote`, unless that is all of them.
fn part_of(selected: &str, quote: &str) -> Option<String> {
    let selected = selected.replace("\r\n", "\n");
    let text = selected.trim();
    (!text.is_empty() && text != quote.trim()).then_some(selected)
}

/// What the agent reads: the question, then the fragments it has not read
/// as they are now. With `again` it read them before.
fn message(
    text: &str,
    fragments: &[Fragment],
    path: &str,
    unsaved: bool,
    again: bool,
) -> (String, Vec<Option<String>>) {
    let mut out = text.to_owned();
    let mut told = Vec::with_capacity(fragments.len());
    let mut first = true;
    for fragment in fragments {
        let now = fragment.text();
        told.push(now.map(ToOwned::to_owned));
        if fragment.told.as_deref() == now {
            continue;
        }
        if std::mem::take(&mut first) {
            out.push_str(if again {
                "\n\nThe lines I asked about are others now:"
            } else {
                "\n\nI ask about these lines:"
            });
        }
        let _ = write!(out, "\n- {path}");
        let Some(now) = now else {
            let _ = write!(out, ", {}: they are gone", numbers(&fragment.lines));
            continue;
        };
        push_lines(&mut out, &fragment.lines, "asked", unsaved, now);
        if again {
            continue;
        }
        for part in &fragment.parts {
            out.push_str("\nThe selected part:");
            push_fenced(&mut out, part);
        }
    }
    (out, told)
}

impl super::Conversation {
    pub(super) fn is_aside(&self) -> bool {
        self.shown == Shown::AtLines
    }
}

impl Editor {
    fn talk_at_lines(&mut self) {
        let selected = {
            let text = self.focused_document().rope.slice(..);
            self.focused_view()
                .selection()
                .ranges()
                .iter()
                .any(|range| range.to() > next_grapheme_boundary(text, range.from()))
        };
        if !selected && let Some(id) = self.talk_here() {
            self.open_talk_box(self.window.focused, id);
            return;
        }
        if self.project.remote().is_some() {
            self.set_message("agents are not available over ssh");
            return;
        }
        if self.project_root().as_os_str().is_empty() {
            self.set_message("open a project first, the agent works in its folder");
            return;
        }
        let view = self.window.focused;
        let document = self.focused_view().document;
        let doc = self.focused_document();
        let Some(path) = doc.path().map(Path::to_path_buf) else {
            self.set_message("this is no file, save it to a file first");
            return;
        };
        if doc.read_only() == Some(ReadOnly::Hex) {
            self.set_message(format!("{NAME} is asked about text, not about bytes"));
            return;
        }
        let text = doc.rope.clone();
        let fragments = self.selected_fragments(document, &text);
        let talks = &mut self.agents.talks;
        talks.last_id += 1;
        let id = talks.last_id;
        talks.texts.insert(document, text);
        talks.all.push(Talk {
            id,
            conversation: None,
            path,
            fragments,
            draft: String::new(),
            asking: None,
            doubted: None,
            folded: false,
            first: 0,
            said: Said::default(),
        });
        self.open_talk_box(view, id);
    }

    /// The lines selected in the focused view, those that touch as one; the
    /// cursor's without a selection.
    fn selected_fragments(&self, document: DocumentId, text: &Rope) -> Vec<Fragment> {
        let selection = self.focused_view().selection();
        let mut found: Vec<(Range<usize>, Vec<String>)> = Vec::new();
        for range in selection.ranges() {
            if range.to() <= next_grapheme_boundary(text.slice(..), range.from()) {
                continue;
            }
            let one = Selection::single(range.from(), range.to());
            let lines = selected_lines(text.slice(..), &one);
            let part = text.slice(range.from()..range.to()).to_string();
            let part = part_of(&part, &place::text_of(text, &lines));
            match found.last_mut() {
                Some((last, parts)) if lines.start <= last.end => {
                    last.end = last.end.max(lines.end);
                    parts.extend(part);
                }
                _ => found.push((lines, part.into_iter().collect())),
            }
        }
        if found.is_empty() {
            let at = cursor::cursor_position(text.slice(..), selection.primary());
            let line = cursor::line_of(text.slice(..), at);
            found.push((line..line + 1, Vec::new()));
        }
        found
            .into_iter()
            .map(|(lines, parts)| Fragment {
                place: open_place(document, text, &lines),
                quote: place::text_of(text, &lines),
                lines,
                last: None,
                parts,
                told: None,
            })
            .collect()
    }

    /// The talk on the cursor's line, the last one there.
    fn talk_here(&self) -> Option<u64> {
        let view = self.window.focused;
        let v = self.views.get(&view)?;
        let text = self.documents.get(&v.document)?.rope.slice(..);
        let line = cursor::line_of(text, cursor::cursor_position(text, v.selection.primary()));
        let on = |talk: &&Talk| match self.talk_line(talk, view) {
            Some(0) => line == 0,
            Some(_) => talk.fragments.iter().any(|fragment| {
                matches!(fragment.place, Place::Open { .. }) && fragment.lines.contains(&line)
            }),
            None => false,
        };
        let found = self.agents.talks.all.iter().rev().find(on);
        found.map(|talk| talk.id)
    }

    /// The line the talk's rows are above of in the view: the one after its
    /// last lines, the first one once they are all gone. `None` where it
    /// does not show.
    fn talk_line(&self, talk: &Talk, view: ViewId) -> Option<usize> {
        let document = self.views.get(&view)?.document;
        let doc = self.documents.get(&document)?;
        let here = talk.fragments.iter().filter_map(|fragment| {
            let Place::Open {
                document: at,
                chars,
                ..
            } = &fragment.place
            else {
                return None;
            };
            (*at == document).then(|| place::lines_of(&doc.rope, chars).end)
        });
        here.max().or_else(|| {
            let gone = talk
                .fragments
                .iter()
                .all(|fragment| fragment.place == Place::File);
            (gone && doc.path() == Some(talk.path.as_path())).then_some(0)
        })
    }

    pub(super) fn talk_of_is_in_view(&self, conversation: u64) -> bool {
        self.agents
            .talks
            .all
            .iter()
            .filter(|talk| talk.conversation == Some(conversation))
            .any(|talk| {
                self.views
                    .keys()
                    .any(|&view| self.talk_line(talk, view).is_some())
            })
    }

    fn open_talk_box(&mut self, view: ViewId, id: u64) {
        let Some(talk) = self.agents.talks.get_mut(id) else {
            return;
        };
        talk.folded = false;
        if let Some(asking) = &mut talk.asking {
            asking.boxed = false;
        }
        let draft = talk.draft.clone();
        let kind = PromptKind::AgentTalk { talk: id };
        self.open_prompt(Prompt::with_input(kind, "", draft));
        let writing = Writing { talk: id, view };
        self.agents.talks.boxes.insert(self.window.id, writing);
    }

    /// The fixed keys of the box; `None` for those every prompt has.
    pub(crate) fn talk_box_key(
        &mut self,
        press: &KeyPress,
        id: u64,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        std::iter::once(press.key)
            .chain(press.fallback)
            .find_map(|key| self.talk_key(key, id, now))
    }

    fn talk_key(&mut self, key: Key, id: u64, now: Instant) -> Option<Result<(), EditorError>> {
        let alt = |c| Key {
            code: KeyCode::Char(c),
            mods: Modifiers::ALT,
        };
        let interrupt = Key {
            code: KeyCode::Char('c'),
            mods: Modifiers::CTRL,
        };
        if key == plain(KeyCode::Enter) {
            self.accept_talk(id);
        } else if key == plain(KeyCode::Esc) || key == interrupt {
            self.leave_talk_box();
        } else if key == alt('o') {
            return Some(self.open_whole_talk(id, now));
        } else if key == alt('d') {
            self.take_talk_off(id);
        } else if key == plain(KeyCode::PageUp) {
            self.scroll_talk(id, false);
        } else if key == plain(KeyCode::PageDown) {
            self.scroll_talk(id, true);
        } else if key.code != KeyCode::Tab {
            let view = self.agents.talks.boxes.get(&self.window.id)?.view;
            return self.box_text_key(key, view).map(Ok);
        }
        Some(Ok(()))
    }

    /// Closes the box of the active window; what was typed is kept.
    fn leave_talk_box(&mut self) {
        let typed = self.typed_in_talk_box();
        self.window
            .prompt
            .take_if(|prompt| matches!(prompt.kind(), PromptKind::AgentTalk { .. }));
        if let Some(writing) = self.agents.talks.boxes.remove(&self.window.id) {
            self.keep_talk_draft(writing.talk, typed);
        }
    }

    /// The text in the box of the active window, if its prompt is that.
    fn typed_in_talk_box(&self) -> Option<String> {
        let writing = self.agents.talks.boxes.get(&self.window.id)?;
        let prompt = self.window.prompt.as_ref()?;
        (*prompt.kind() == PromptKind::AgentTalk { talk: writing.talk })
            .then(|| prompt.input().to_owned())
    }

    /// Keeps what was typed; a talk in which nothing is or was asked goes.
    fn keep_talk_draft(&mut self, id: u64, typed: Option<String>) {
        let talks = &mut self.agents.talks;
        let Some(talk) = talks.get_mut(id) else {
            return;
        };
        if let Some(typed) = typed {
            talk.draft = typed;
        }
        let unused = talk.conversation.is_none()
            && talk.asking.is_none()
            && talk.draft.trim().is_empty()
            && !talks.boxes.values().any(|writing| writing.talk == id);
        if unused {
            self.agents.talks.all.retain(|talk| talk.id != id);
        }
    }

    /// Takes the talk off its lines. Its conversation goes on.
    fn take_talk_off(&mut self, id: u64) {
        let begun = self
            .agents
            .talks
            .get(id)
            .is_some_and(|talk| talk.conversation.is_some());
        self.forget_talk(id);
        self.leave_talk_box();
        if begun {
            self.set_message("taken off, exp_agents_list has the conversation");
        }
    }

    fn forget_talk(&mut self, id: u64) {
        self.agents.talks.all.retain(|talk| talk.id != id);
        self.agents.adding.retain(|adding| !adding.is_for_talk(id));
        self.agents
            .checking
            .take_if(|checking| checking.talk == Some(id));
    }

    /// The conversation is closed: so are the talks it is.
    pub(super) fn talk_over(&mut self, conversation: u64) {
        let over: Vec<u64> = self
            .agents
            .talks
            .all
            .iter()
            .filter(|talk| talk.conversation == Some(conversation))
            .map(|talk| talk.id)
            .collect();
        for id in over {
            self.forget_talk(id);
        }
    }

    /// Whether the talk takes a text now; says why not.
    fn talk_takes(&mut self, id: u64) -> bool {
        let Some(talk) = self.agents.talks.get(id) else {
            return false;
        };
        let Some(conversation) = talk.conversation else {
            return true;
        };
        let waits = self
            .agents
            .all()
            .find(|open| open.id == conversation)
            .is_some_and(super::Conversation::waits_for_user);
        if waits {
            self.set_message(format!("{NAME} waits for an answer first, A-o goes there"));
            return false;
        }
        self.in_conversation(conversation, Self::agent_takes_prompts)
            .unwrap_or(false)
    }

    /// `ret` in the box: the text goes to the agent, once it is known that
    /// it may.
    fn accept_talk(&mut self, id: u64) {
        let Some(text) = self.typed_in_talk_box() else {
            return;
        };
        let text = text.trim_end().to_owned();
        let Some(talk) = self.agents.talks.get(id) else {
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        if talk.asking.is_some() {
            self.set_message("the text before this one is not sent yet");
            return;
        }
        let (conversation, path) = (talk.conversation, talk.path.clone());
        let doubted = talk.doubted.as_deref() == Some(text.as_str());
        if conversation.is_none() && self.agents.checking.is_some() {
            self.set_message("another conversation is about to open, try again after it");
            return;
        }
        if !self.talk_takes(id) {
            return;
        }
        match self.withheld_command(conversation, &text) {
            Some(Withheld::Own(name)) => {
                self.set_message(format!(
                    "/{name} works in the prompt of a conversation only"
                ));
                return;
            }
            Some(Withheld::Unknown(name)) if !doubted => {
                if let Some(talk) = self.agents.talks.get_mut(id) {
                    talk.doubted = Some(text);
                }
                self.set_message(format!("no command /{name}, ret again sends it as text"));
                return;
            }
            _ => {}
        }
        let root = conversation
            .and_then(|id| self.agents.all().find(|open| open.id == id))
            .map_or_else(
                || self.project_root().to_path_buf(),
                |open| open.root.clone(),
            );
        let unsaved = self.unsaved(&path).is_some();
        let window = self.window.id;
        let Some(talk) = self.agents.talks.get_mut(id) else {
            return;
        };
        let (message, told) = message(
            &text,
            &talk.fragments,
            &told_path(&path, &root),
            unsaved,
            conversation.is_some(),
        );
        if message.len() - text.len() > LARGEST {
            self.set_message(format!("over 256 KB of lines, ask {NAME} about fewer"));
            return;
        }
        let lines = message.len() > text.len();
        let named: Vec<String> = talk
            .fragments
            .iter()
            .map(|fragment| numbers(&fragment.lines))
            .collect();
        let shown = if lines {
            let name = shown(&path, &root);
            format!("{text}\n\nabout {name} {}", named.join(", "))
        } else {
            text.clone()
        };
        talk.draft.clear();
        talk.doubted = None;
        talk.asking = Some(Asking {
            window,
            text,
            message,
            shown,
            told,
            root: root.clone(),
            account: None,
            untrusted: false,
            boxed: false,
        });
        self.window.prompt = Some(Prompt::new(PromptKind::AgentTalk { talk: id }, ""));
        if conversation.is_none() {
            let account = self.agents.accounts.only();
            self.begin_agent_check(root, None, account, Some(id));
        } else if lines {
            self.look_at_talk(id);
        } else {
            self.send_talk(id);
        }
    }

    /// It is known whether the folder of the first question is trusted.
    pub(super) fn talk_checked(&mut self, id: u64, account: Option<PathBuf>, trusted: bool) {
        let Some(asking) = self
            .agents
            .talks
            .get_mut(id)
            .and_then(|talk| talk.asking.as_mut())
        else {
            return;
        };
        asking.account = account;
        asking.untrusted = !trusted;
        if trusted {
            self.look_at_talk(id);
        } else {
            self.ask_talk_trust();
        }
    }

    /// Opens the questions whether to trust a folder, each once its window
    /// shows the lines and nothing else takes the keys there.
    fn ask_talk_trust(&mut self) {
        let waiting: Vec<(u64, WindowId)> = self
            .agents
            .talks
            .all
            .iter()
            .filter_map(|talk| Some((talk.id, talk.asking.as_ref()?)))
            .filter(|(_, asking)| asking.untrusted)
            .map(|(id, asking)| (id, asking.window))
            .collect();
        for (id, window) in waiting {
            let known = self.in_window(window, |editor| {
                if editor.may_ask_for_talk(Some(id)) && editor.talk_shows(id) {
                    editor.open_talk_trust(id);
                }
            });
            if known.is_none() {
                self.put_talk_back(id, false, None);
            }
        }
    }

    fn open_talk_trust(&mut self, id: u64) {
        let Some(asking) = self
            .agents
            .talks
            .get(id)
            .and_then(|talk| talk.asking.as_ref())
        else {
            return;
        };
        let question = format!(
            "trust {}? y yes, n no ",
            conversation::one_line(&self.root_label(&asking.root))
        );
        self.question_over_talk_box();
        let kind = PromptKind::AgentTalkTrust {
            talk: id,
            since: self.agents.last_key,
        };
        self.open_prompt(Prompt::new(kind, question));
    }

    /// Whether the focused view of the active window shows the talk.
    fn talk_shows(&self, id: u64) -> bool {
        let talk = self.agents.talks.get(id);
        self.window.panel_focus.is_none()
            && talk.is_some_and(|talk| self.talk_line(talk, self.window.focused).is_some())
    }

    /// `y` starts the agent in the folder, `n` and `esc` put the question
    /// back; a `y` too soon after the question opened does nothing.
    pub(crate) fn talk_trust_key(
        &mut self,
        press: &KeyPress,
        id: u64,
        since: Option<Instant>,
        now: Instant,
    ) {
        let Some(answer) = answer_of(press) else {
            return;
        };
        let soon = since.is_some_and(|since| now.saturating_duration_since(since) < DEAF);
        if soon && answer == Answer::Yes {
            if let Some(prompt) = &mut self.window.prompt {
                prompt.set_kind(PromptKind::AgentTalkTrust {
                    talk: id,
                    since: Some(now),
                });
            }
            return;
        }
        self.window.prompt = None;
        if answer != Answer::Yes {
            self.put_talk_back(id, true, None);
            return;
        }
        let Some(asking) = self
            .agents
            .talks
            .get_mut(id)
            .and_then(|talk| talk.asking.as_mut())
        else {
            return;
        };
        asking.untrusted = false;
        let root = asking.root.clone();
        self.requests
            .push(Request::Agent(AgentRequest::Trust { root }));
        self.look_at_talk(id);
        self.reopen_talk_boxes();
    }

    /// A question opens in the place of the box, if that is open.
    pub(super) fn question_over_talk_box(&mut self) {
        let Some(typed) = self.typed_in_talk_box() else {
            return;
        };
        let Some(writing) = self.agents.talks.boxes.remove(&self.window.id) else {
            return;
        };
        if let Some(talk) = self.agents.talks.get_mut(writing.talk) {
            talk.draft = typed;
            if let Some(asking) = &mut talk.asking {
                asking.boxed = true;
            }
        }
    }

    /// Opens the boxes again that a question took the place of.
    fn reopen_talk_boxes(&mut self) {
        let boxed: Vec<(u64, WindowId)> = self
            .agents
            .talks
            .all
            .iter()
            .filter_map(|talk| Some((talk.id, talk.asking.as_ref()?)))
            .filter(|(_, asking)| asking.boxed)
            .map(|(id, asking)| (id, asking.window))
            .collect();
        for (id, window) in boxed {
            self.in_window(window, |editor| editor.reopen_talk_box(id));
        }
    }

    fn reopen_talk_box(&mut self, id: u64) {
        if self.may_ask_for_talk(None) && self.talk_shows(id) {
            self.open_talk_box(self.window.focused, id);
        }
    }

    /// Looks whether the lines may be sent.
    fn look_at_talk(&mut self, id: u64) {
        let Some((window, root, path)) = self.agents.talks.get(id).and_then(|talk| {
            let asking = talk.asking.as_ref()?;
            Some((asking.window, asking.root.clone(), talk.path.clone()))
        }) else {
            return;
        };
        let looks = self.in_window(window, |editor| editor.look_for_talk(id, root, path));
        if looks.is_none() {
            self.put_talk_back(id, false, None);
        }
    }

    /// What came of `look_at_talk`: whether the lines may be sent, or why
    /// not when the user did not say no.
    pub(super) fn talk_looked_at(&mut self, id: u64, sends: bool, left_out: &[String]) {
        if sends {
            self.send_talk(id);
        } else {
            let why = (!left_out.is_empty()).then(|| format!("not sent: {}", left_out.join(", ")));
            self.put_talk_back(id, why.is_none(), why);
        }
    }

    fn send_talk(&mut self, id: u64) {
        if !self.talk_takes(id) {
            self.put_talk_back(id, false, None);
            return;
        }
        let Some(talk) = self.agents.talks.get_mut(id) else {
            return;
        };
        let Some(asking) = talk.asking.take() else {
            return;
        };
        for (fragment, told) in talk.fragments.iter_mut().zip(asking.told) {
            fragment.told = told;
        }
        talk.first = 0;
        let begun = talk.conversation;
        let conversation = begun.unwrap_or_else(|| self.open_aside(asking.root, asking.account));
        self.in_conversation(conversation, |editor| {
            editor.tell_agent_shown(&asking.message, &asking.shown);
            if let Some(open) = &mut editor.agents.open {
                open.asked = asking.text;
            }
        });
        if let Some(talk) = self.agents.talks.get_mut(id) {
            talk.conversation = Some(conversation);
        }
        self.in_window(asking.window, |editor| {
            if begun.is_none() {
                editor.unselect_talk(id);
            }
            if asking.boxed {
                editor.reopen_talk_box(id);
            }
        });
    }

    /// Lets go of the selection asked about, so that the command replies
    /// there from now on.
    fn unselect_talk(&mut self, id: u64) {
        if !self.talk_shows(id) || self.talk_here() != Some(id) || self.window.mode == Mode::Insert
        {
            return;
        }
        let view = self.window.focused;
        let text = self.focused_document().rope.slice(..);
        let at = cursor::cursor_position(text, self.focused_view().selection().primary());
        if self.window.mode == Mode::Select {
            self.set_mode(Mode::Normal);
        }
        self.set_selection(view, Selection::point(at)).ok();
    }

    /// The text on its way is not sent and is what is typed again, before
    /// what was typed since. With `open` its box opens when it can.
    pub(super) fn put_talk_back(&mut self, id: u64, open: bool, why: Option<String>) {
        let Some(asking) = self
            .agents
            .talks
            .get_mut(id)
            .and_then(|talk| talk.asking.take())
        else {
            return;
        };
        let window = asking.window;
        let back = |typed: &str| {
            if typed.trim().is_empty() {
                asking.text.clone()
            } else {
                format!("{}\n{typed}", asking.text)
            }
        };
        let known = self.in_window(window, |editor| {
            let here = editor
                .agents
                .talks
                .boxes
                .get(&window)
                .is_some_and(|writing| writing.talk == id);
            let typed = editor.typed_in_talk_box().filter(|_| here);
            let shows = typed.is_some();
            if let Some(talk) = editor.agents.talks.get_mut(id) {
                talk.draft = back(typed.as_deref().unwrap_or(&talk.draft));
            }
            if shows {
                editor.open_talk_box(editor.window.focused, id);
            } else if open || asking.boxed {
                editor.reopen_talk_box(id);
            }
            if let Some(why) = why {
                editor.set_message(why);
            }
        });
        if known.is_none()
            && let Some(talk) = self.agents.talks.get_mut(id)
        {
            talk.draft = back(&talk.draft);
        }
    }

    /// Shows the whole conversation, beside the code unless one shows in
    /// the window already. What was typed goes to its prompt.
    fn open_whole_talk(&mut self, id: u64, now: Instant) -> Result<(), EditorError> {
        let Some(conversation) = self.agents.talks.get(id).and_then(|talk| talk.conversation)
        else {
            self.set_message("there is no conversation before the first question is sent");
            return Ok(());
        };
        let shown = self
            .agent_views()
            .is_some_and(|(conversation, _)| conversation.is_some());
        if !shown {
            self.split_for_agent()?;
        }
        self.leave_talk_box();
        let draft = self
            .agents
            .talks
            .get_mut(id)
            .map_or_default(|talk| std::mem::take(&mut talk.draft));
        self.go_to_agent(conversation);
        if !draft.trim().is_empty() {
            self.add_to_agent_prompt(&draft, now)?;
        }
        self.open_agent_question(now);
        Ok(())
    }

    /// Makes room beside the focused view, or below it when that leaves
    /// too few columns.
    fn split_for_agent(&mut self) -> Result<(), EditorError> {
        let v = self.focused_view();
        if v.height != 0 && v.height < BELOW_ROWS {
            return Err(EditorError::NoRoom);
        }
        let axis = if v.width / 2 >= BESIDE_COLUMNS {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        self.split_view(axis).map(|_| ())
    }

    /// Adds `text` to what is in the focused prompt.
    fn add_to_agent_prompt(&mut self, text: &str, now: Instant) -> Result<(), EditorError> {
        let prompt = self.agent_documents().map(|(_, prompt)| prompt);
        if prompt != Some(self.focused_view().document) {
            return Ok(());
        }
        let rope = &self.focused_document().rope;
        let len = rope.len_chars();
        let text = if len == 0 || rope.char(len - 1) == '\n' {
            text.to_owned()
        } else {
            format!("\n{text}")
        };
        let end = Selection::point(len + text.chars().count());
        let changes = ChangeSet::from_edits(len, [Edit::replace(len, len, text)])?;
        let tx = Transaction::new(changes).with_selection(end);
        self.apply(self.window.focused, &tx, now)?;
        self.seal_focused();
        Ok(())
    }

    /// Whether the document is of a conversation that was never shown.
    pub(crate) fn is_aside(&self, document: DocumentId) -> bool {
        self.agents
            .all()
            .any(|open| open.is_aside() && open.document == document)
    }

    /// Once per round of input: boxes, questions and rows are brought up to
    /// date.
    pub(super) fn sync_talks(&mut self) {
        self.settle_talk_boxes();
        self.reopen_talk_boxes();
        self.ask_talk_trust();
        self.sync_talk_rows();
    }

    /// Closes the boxes whose lines show no longer, and keeps what was
    /// typed in one another prompt or a closed window took.
    fn settle_talk_boxes(&mut self) {
        let boxes: Vec<(WindowId, Writing)> = self
            .agents
            .talks
            .boxes
            .iter()
            .map(|(&window, &writing)| (window, writing))
            .collect();
        for (window, writing) in boxes {
            let known = self.in_window(window, |editor| editor.settle_talk_box(writing));
            if known.is_none() {
                self.agents.talks.boxes.remove(&window);
                self.keep_talk_draft(writing.talk, None);
            }
        }
        let boxes = &self.agents.talks.boxes;
        let windows: Vec<WindowId> = boxes.keys().copied().collect();
        for window in self.all_windows_mut() {
            if !windows.contains(&window.id) {
                window
                    .prompt
                    .take_if(|prompt| matches!(prompt.kind(), PromptKind::AgentTalk { .. }));
            }
        }
    }

    fn settle_talk_box(&mut self, writing: Writing) {
        let typed = self.typed_in_talk_box();
        let shows = self
            .agents
            .talks
            .get(writing.talk)
            .is_some_and(|talk| self.talk_line(talk, writing.view).is_some());
        if typed.is_some() && shows {
            self.keep_talk_draft(writing.talk, typed);
            return;
        }
        let accounts = self
            .window
            .picker
            .as_ref()
            .is_some_and(|picker| *picker.kind() == PickerKind::AgentAccount);
        self.leave_talk_box();
        if accounts
            && let Some(talk) = self.agents.talks.get_mut(writing.talk)
            && let Some(asking) = &mut talk.asking
        {
            asking.boxed = true;
        }
    }
}
