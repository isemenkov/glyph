//! What a talk shows under its lines, and the box to write in after it.

use std::sync::Arc;

use super::{Talk, Writing};
use crate::agent::box_text::{BAR, FRAME, bar, laid, room, wrapped};
use crate::agent::comment_box::{BESIDE, CommentBox};
use crate::agent::progress::STATUS_CHARS;
use crate::agent::{Conversation, NAME, State, conversation};
use crate::editor::Editor;
use crate::markup::{Markup, MarkupRow, Role, RoleSpan};
use crate::prompt::{Prompt, PromptKind};
use crate::rows::{Block, BlockSource, Top, VirtualRow};
use crate::view::{View, ViewId};

/// The rows a view without a size yet is taken to have.
const HEIGHT: usize = 24;
/// The sources of the rows between a line and its talks.
const BEFORE: [BlockSource; 3] = [
    BlockSource::Test,
    BlockSource::Diagnostics,
    BlockSource::Comments,
];

/// The answer a talk shows.
#[derive(Debug, Default)]
pub(super) struct Said {
    /// The version of the transcript it was read from, and whether the turn
    /// had failed.
    of: Option<(u64, bool)>,
    markup: Markup,
}

/// The rows of an answer in a view: how many there are, and the first and
/// the number of those shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    all: usize,
    first: usize,
    shown: usize,
}

impl Window {
    /// `all` rows from `first` on in the room for `most`, a row of which
    /// says how many there are more.
    fn new(all: usize, first: usize, most: usize) -> Self {
        let shown = if all <= most {
            all
        } else {
            most.saturating_sub(1)
        };
        Self {
            all,
            first: first.min(all - shown),
            shown,
        }
    }

    /// What the last row says of those not shown.
    fn rest(self) -> Option<String> {
        let rows = |count: usize| match count {
            1 => "1 more row".to_owned(),
            count => format!("{count} more rows"),
        };
        match self.all - self.first - self.shown {
            0 if self.first == 0 => None,
            0 => Some(format!("{} above", rows(self.first))),
            more => Some(rows(more)),
        }
    }
}

const fn height_of(view: &View) -> usize {
    if view.height == 0 {
        HEIGHT
    } else {
        view.height
    }
}

/// A row beside the bar, its text dim from the byte `dim` on.
fn row(text: &str, dim: Option<usize>, role: Role) -> VirtualRow {
    let text = format!("{:BAR$}{text}", "");
    let from = BAR + dim.unwrap_or_default();
    let mut spans = Vec::new();
    if from > BAR {
        spans.push(RoleSpan {
            bytes: BAR..from,
            role: Role::Inlay,
        });
    }
    if from < text.len() {
        spans.push(RoleSpan {
            bytes: from..text.len(),
            role,
        });
    }
    bar(text, spans)
}

/// `text` in one row of at most `cells`, `…` for what does not fit.
fn cut(text: &str, cells: usize) -> String {
    let rows = wrapped(text, cells.max(1));
    if rows.len() == 1 {
        return text.to_owned();
    }
    let kept = wrapped(text, cells.saturating_sub(1).max(1));
    format!("{}…", text[kept[0].clone()].trim_end())
}

fn answer_row(row: &MarkupRow) -> VirtualRow {
    let spans = row.spans.iter().map(|span| RoleSpan {
        bytes: span.bytes.start + BAR..span.bytes.end + BAR,
        role: span.role,
    });
    bar(format!("{:BAR$}{}", "", row.text), spans.collect())
}

/// The rows of the answer in the view, and which of them it shows.
fn answer_of(talk: &Talk, view: &View) -> (Arc<[MarkupRow]>, Window) {
    let rows = talk.said.markup.rows(room(view.width));
    let height = height_of(view);
    let trust = talk.asking.as_ref().is_some_and(|asking| asking.untrusted);
    let most = if trust {
        height.saturating_sub(BESIDE)
    } else {
        height / 2
    };
    let window = Window::new(rows.len(), talk.first, most.saturating_sub(2));
    (rows, window)
}

impl Editor {
    fn conversation_of(&self, talk: &Talk) -> Option<&Conversation> {
        let id = talk.conversation?;
        self.agents.all().find(|open| open.id == id)
    }

    /// What the head of the talk says it does.
    fn talk_state(&self, talk: &Talk) -> String {
        if let Some(asking) = &talk.asking {
            return if asking.untrusted {
                "waits for your trust".to_owned()
            } else {
                "not sent yet".to_owned()
            };
        }
        let Some(open) = self.conversation_of(talk) else {
            return "not sent".to_owned();
        };
        if let Some(asked) = open.questions.front() {
            return format!("asks: {}", asked.deed);
        }
        match open.state {
            State::Untrusted => "waits for your trust".to_owned(),
            State::Working => open.step(STATUS_CHARS, self.agents.clock),
            State::Stopping => "stopping".to_owned(),
            State::Ready => open.progress.ended().unwrap_or_else(|| "ready".to_owned()),
            State::Failed => open.progress.ended().unwrap_or_else(|| "failed".to_owned()),
        }
    }

    /// The first row: the agent, what it may do and what it does.
    fn talk_head(&self, talk: &Talk) -> String {
        let mut parts = Vec::new();
        if let Some(open) = self.conversation_of(talk) {
            let account = self
                .account_shown(open.account.as_deref())
                .map_or_default(|account| format!(" {account}"));
            parts.push(format!("{NAME}{account}"));
            parts.push(open.mode_shown());
        } else {
            parts.push(NAME.to_owned());
        }
        parts.push(self.talk_state(talk));
        let places = &talk.fragments;
        let gone = places.iter().filter(|part| part.text().is_none()).count();
        if gone > 0 && gone == places.len() {
            parts.push("lines are gone".to_owned());
        } else if gone > 0 {
            parts.push("some lines are gone".to_owned());
        }
        parts.join(" · ")
    }

    /// The text last asked, or about to be.
    fn talk_question<'a>(&'a self, talk: &'a Talk) -> &'a str {
        match (&talk.asking, self.conversation_of(talk)) {
            (Some(asking), _) => &asking.text,
            (None, Some(open)) => &open.asked,
            (None, None) => &talk.draft,
        }
    }

    /// The rows of the talk before its box; none while the first question
    /// is written in the view.
    fn talk_rows(&self, talk: &Talk, view: &View, written: bool) -> Vec<VirtualRow> {
        let begun = talk.conversation.is_some() || talk.asking.is_some();
        if !begun && (written || talk.draft.trim().is_empty()) {
            return Vec::new();
        }
        let cells = room(view.width);
        let head = self.talk_head(talk);
        let question = conversation::one_line(self.talk_question(talk));
        if talk.folded && !written {
            let text = cut(&format!("{head} · > {question}"), cells);
            return vec![row(&text, Some(NAME.len()), Role::Dim)];
        }
        let mut rows = vec![row(&cut(&head, cells), Some(NAME.len()), Role::Dim)];
        if height_of(view) / 2 < 2 {
            return rows;
        }
        rows.push(row(
            &cut(&format!("> {question}"), cells),
            None,
            Role::Emphasis,
        ));
        let (answer, window) = answer_of(talk, view);
        let shown = answer.iter().skip(window.first).take(window.shown);
        rows.extend(shown.map(answer_row));
        if height_of(view) / 2 > 2 {
            rows.extend(window.rest().map(|rest| row(&rest, None, Role::Dim)));
        }
        rows
    }

    /// `pageup` and `pagedown` in the box.
    pub(super) fn scroll_talk(&mut self, id: u64, down: bool) {
        let window = self.agents.talks.boxes.get(&self.window.id);
        let Some((talk, view)) = self
            .agents
            .talks
            .get(id)
            .zip(window.and_then(|writing| self.views.get(&writing.view)))
        else {
            return;
        };
        let (_, window) = answer_of(talk, view);
        let page = window.shown.max(1);
        let first = if down {
            (window.first + page).min(window.all - window.shown)
        } else {
            window.first.saturating_sub(page)
        };
        if let Some(talk) = self.agents.talks.get_mut(id) {
            talk.first = first;
        }
    }

    /// The view's talks and their lines, in the order they show.
    fn talks_on(&self, view: ViewId) -> Vec<(usize, &Talk)> {
        let mut shown: Vec<(usize, &Talk)> = self
            .agents
            .talks
            .all
            .iter()
            .filter_map(|talk| Some((self.talk_line(talk, view)?, talk)))
            .collect();
        shown.sort_by_key(|&(line, talk)| (line, talk.id));
        shown
    }

    /// The box open in the active window.
    pub(in crate::agent) fn talk_box(&self) -> Option<CommentBox> {
        let writing = self.agents.talks.boxes.get(&self.window.id)?;
        let prompt = self.window.prompt.as_ref()?;
        if *prompt.kind() != (PromptKind::AgentTalk { talk: writing.talk }) {
            return None;
        }
        let talk = self.agents.talks.get(writing.talk)?;
        let view = self.views.get(&writing.view)?;
        let line = self.talk_line(talk, writing.view)?;
        let others: usize = self
            .talks_on(writing.view)
            .into_iter()
            .filter(|&(at, other)| at == line && other.id < talk.id)
            .map(|(_, other)| self.talk_rows(other, view, false).len())
            .sum();
        let before: usize = BEFORE
            .into_iter()
            .flat_map(|source| view.rows.of(source))
            .filter(|block| block.line == line)
            .map(|block| block.rows.len())
            .sum();
        let most = view.height.saturating_sub(FRAME + BESIDE).max(1);
        let laid = laid(prompt, view.width, most);
        let begun = talk.conversation.is_some() || talk.asking.is_some();
        let (title, hint) = if begun {
            (
                "reply",
                "ret send · A-o whole conversation · esc back to text",
            )
        } else {
            ("question", "ret send · A-ret new line · esc back to text")
        };
        Some(CommentBox {
            view: writing.view,
            line,
            index: before + others + self.talk_rows(talk, view, true).len(),
            title: title.to_owned(),
            rows: laid.rows,
            caret: laid.caret,
            hint: hint.to_owned(),
            cells: room(view.width),
        })
    }

    /// Reads the answers in view again that changed.
    fn read_talks(&mut self) {
        for n in 0..self.agents.talks.all.len() {
            let talk = &self.agents.talks.all[n];
            let mut views = self.views.keys();
            if talk.folded || !views.any(|&view| self.talk_line(talk, view).is_some()) {
                continue;
            }
            let read = match (&talk.asking, self.conversation_of(talk)) {
                (Some(asking), _) if asking.untrusted => {
                    Some(((u64::MAX, false), self.trust_text(&asking.root)))
                }
                (Some(_), _) | (None, None) => Some(((u64::MAX, true), String::new())),
                (None, Some(open)) => {
                    let failed = open.state == State::Failed;
                    let of = (open.transcript.version(), failed);
                    (talk.said.of != Some(of)).then(|| {
                        let mut text = open.transcript.last_answer();
                        if let Some(why) = open.transcript.last_note().filter(|_| failed) {
                            if !text.is_empty() {
                                text.push_str("\n\n");
                            }
                            text.push_str(why);
                        }
                        (of, text)
                    })
                }
            };
            let Some((of, text)) = read.filter(|(of, _)| talk.said.of != Some(*of)) else {
                continue;
            };
            let markup = Markup::markdown(&text, self.languages());
            self.agents.talks.all[n].said = Said {
                of: Some(of),
                markup,
            };
        }
    }

    /// Brings the rows of the talks up to date in every view.
    pub(in crate::agent) fn sync_talk_rows(&mut self) {
        self.read_talks();
        self.in_every_window(|editor| {
            for view in editor.window.layout.leaves() {
                editor.sync_view_talks(view);
            }
        });
    }

    fn sync_view_talks(&mut self, view: ViewId) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let had = v.rows.of(BlockSource::Talks);
        if self.agents.talks.is_empty() && had.is_empty() {
            return;
        }
        let writing = self.agents.talks.boxes.get(&self.window.id);
        let shown = writing
            .filter(|writing| writing.view == view)
            .and_then(|writing| Some((*writing, self.talk_box()?)));
        let mut blocks: Vec<Block> = Vec::new();
        for (line, talk) in self.talks_on(view) {
            let own = shown
                .as_ref()
                .filter(|(writing, _): &&(Writing, _)| writing.talk == talk.id);
            let mut rows = self.talk_rows(talk, v, own.is_some());
            if let Some((_, shown)) = own {
                rows.resize(rows.len() + shown.height(), VirtualRow::default());
            }
            if !rows.is_empty() {
                blocks.push(Block {
                    line,
                    rows: rows.into(),
                });
            }
        }
        if had == blocks.as_slice() {
            return;
        }
        let from_start = v.top == Top::default() && blocks.first().is_some_and(|b| b.line == 0);
        let _ = if from_start {
            self.set_blocks_holding_cursor(view, BlockSource::Talks, blocks)
        } else {
            self.set_blocks(view, BlockSource::Talks, blocks)
        };
        if let Some((_, shown)) = shown {
            self.scroll_to_box(&shown);
        } else {
            self.scroll_to_talk_trust(view);
        }
    }

    /// Scrolls to all that a yes to the open question lets the agent do.
    fn scroll_to_talk_trust(&mut self, view: ViewId) {
        let Some(PromptKind::AgentTalkTrust { talk, .. }) =
            self.window.prompt.as_ref().map(Prompt::kind)
        else {
            return;
        };
        let Some((talk, v)) = self.agents.talks.get(*talk).zip(self.views.get(&view)) else {
            return;
        };
        let Some(line) = self.talk_line(talk, view) else {
            return;
        };
        let rows = v.rows.of(BlockSource::Talks);
        let height = rows.iter().find(|block| block.line == line);
        let height = height.map_or(0, |block| block.rows.len());
        if height > 0 {
            let before: usize = BEFORE
                .into_iter()
                .flat_map(|source| v.rows.of(source))
                .filter(|block| block.line == line)
                .map(|block| block.rows.len())
                .sum();
            self.scroll_to_rows(view, Top { line, skip: before }, height);
        }
    }
}
