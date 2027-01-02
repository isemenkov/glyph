//! The choices the agent asks for: each question as a list of its options,
//! with an answer of the user's own last.

use std::fmt::Write as _;
use std::time::Instant;

use glyph_agent::{Choice, ChoiceQuestion};
use glyph_config::{KeyCode, Modifiers};

use super::conversation::{self, Key};
use super::look::Marks;
use super::prompt::DEAF;
use super::{Asked, Asks, NAME};
use crate::editor::Editor;
use crate::input::KeyPress;
use crate::picker::{Cell, CellStyle, Item, Items, Picker, PickerKind, Preview, Target};
use crate::prompt::{Prompt, PromptKind};

/// Chars of a question the list's title shows; its preview shows all.
const TITLE_CHARS: usize = 60;
const OWN: &str = "something else…";

/// A choice and what was answered so far.
#[derive(Debug)]
pub(super) struct Choosing {
    choice: Choice,
    /// For each question answered, in their order.
    answers: Vec<Vec<String>>,
    /// The options marked beside an answer of the user's own.
    marked: Vec<String>,
}

impl Choosing {
    fn question(&self) -> Option<&ChoiceQuestion> {
        self.choice.questions.get(self.answers.len())
    }

    /// The text of the question to answer next.
    pub(super) fn text(&self) -> Option<&str> {
        self.question().map(|question| question.text.as_str())
    }

    fn title(&self, question: &ChoiceQuestion) -> String {
        let text = conversation::name_of(&question.text, TITLE_CHARS);
        match self.choice.questions.len() {
            1 => text,
            all => format!("{} of {all}: {text}", self.answers.len() + 1),
        }
    }
}

/// The question and its options as the conversation shows them.
fn asked(question: &ChoiceQuestion) -> String {
    let mut out = conversation::prose(&question.text);
    if question.several {
        out.push_str(" (several answers possible)");
    }
    out.push('\n');
    for option in &question.options {
        let _ = write!(out, "\n- **{}**", conversation::one_line(&option.label));
        if !option.description.trim().is_empty() {
            let _ = write!(out, ": {}", conversation::one_line(&option.description));
        }
    }
    out
}

fn items(question: &ChoiceQuestion) -> Items {
    let options = question.options.iter().enumerate().map(|(n, option)| {
        Item::new(
            [
                Cell::matched(conversation::one_line(&option.label)),
                Cell::styled(conversation::one_line(&option.description), CellStyle::Dim),
            ],
            Target::AgentOption(Some(n)),
        )
    });
    let own = Item::new(
        [
            Cell::styled(OWN, CellStyle::Normal),
            Cell::styled("type your own answer", CellStyle::Dim),
        ],
        Target::AgentOption(None),
    );
    options.chain([own]).collect()
}

impl Editor {
    pub(super) fn agent_choice(&mut self, choice: Choice, now: Instant) {
        if choice.questions.is_empty() {
            self.agent_unreadable(Some(choice.id));
            return;
        }
        let questions: Vec<String> = choice.questions.iter().map(asked).collect();
        let text = format!(
            "**{NAME} asks you to choose**\n\n{}",
            questions.join("\n\n")
        );
        let (id, call) = (choice.id.clone(), choice.call.clone());
        let choosing = Choosing {
            choice,
            answers: Vec::new(),
            marked: Vec::new(),
        };
        let asked = Asked::new(&id, &call, "choose", Asks::Choice(Box::new(choosing)));
        self.agent_asks(asked, text, Marks::default(), now);
    }

    fn choosing(&self, id: &str) -> Option<&Choosing> {
        let mut questions = self.agents.all().flat_map(|open| &open.questions);
        match &questions.find(|asked| asked.id == id)?.kind {
            Asks::Choice(choosing) => Some(choosing),
            Asks::Leave | Asks::Plan => None,
        }
    }

    fn choosing_mut(&mut self, id: &str) -> Option<&mut Choosing> {
        let open = self.agents.open.as_mut()?;
        let asked = open.questions.iter_mut().find(|asked| asked.id == id)?;
        match &mut asked.kind {
            Asks::Choice(choosing) => Some(choosing),
            Asks::Leave | Asks::Plan => None,
        }
    }

    /// Asks the questions of the choice from the first one on.
    pub(super) fn open_choice(&mut self, id: &str, now: Instant) {
        if let Some(choosing) = self.choosing_mut(id) {
            choosing.answers.clear();
            self.open_choice_question(id, now);
        }
    }

    fn open_choice_question(&mut self, id: &str, now: Instant) {
        let Some(choosing) = self.choosing_mut(id) else {
            return;
        };
        choosing.marked.clear();
        let Some(question) = choosing.question() else {
            return;
        };
        let kind = PickerKind::AgentChoice {
            id: id.to_owned(),
            title: choosing.title(question),
            several: question.several,
        };
        let items = items(question);
        self.agents.choice_since = Some(now);
        self.place_picker(|picker| Picker::new(picker, kind, items, false));
    }

    /// Whether an open choice does not take the key: it came too soon after
    /// the list opened, or after another such key.
    pub(crate) fn choice_is_deaf(&mut self, press: &KeyPress, now: Instant) -> bool {
        let choice = self
            .window
            .picker
            .as_ref()
            .is_some_and(|picker| matches!(picker.kind(), PickerKind::AgentChoice { .. }));
        let leaves = press.key.code == KeyCode::Esc
            || (press.key.code == KeyCode::Char('c') && press.key.mods == Modifiers::CTRL);
        let soon = self
            .agents
            .choice_since
            .is_some_and(|since| now.saturating_duration_since(since) < DEAF);
        let deaf = choice && soon && !leaves;
        if deaf {
            self.agents.choice_since = Some(now);
        }
        deaf
    }

    /// `ret` in the list of a choice: the marked options, else the selected
    /// one, answer its question. Text that fits no option is taken for an
    /// answer of the user's own.
    pub(crate) fn accept_agent_choice(&mut self, targets: &[Target], now: Instant) {
        self.follow_agent_focus();
        let Some(picker) = &self.window.picker else {
            return;
        };
        let PickerKind::AgentChoice { id, .. } = picker.kind() else {
            return;
        };
        let id = id.clone();
        let query = picker.query().trim().to_owned();
        let own = targets.is_empty() || targets.contains(&Target::AgentOption(None));
        let typed = if targets.is_empty() {
            query
        } else {
            String::new()
        };
        self.close_picker();
        let Some(choosing) = self.choosing_mut(&id) else {
            return;
        };
        let labels: Vec<String> = choosing.question().map_or_default(|question| {
            targets
                .iter()
                .filter_map(|target| match target {
                    Target::AgentOption(Some(n)) => Some(question.options.get(*n)?.label.clone()),
                    _ => None,
                })
                .collect()
        });
        if own {
            choosing.marked = labels;
            let kind = PromptKind::AgentAnswer { id };
            self.open_prompt(Prompt::with_input(kind, "your answer: ", typed));
        } else {
            self.answer_choice(&id, labels, now);
        }
    }

    /// The line typed as an answer; without any the list opens again.
    pub(crate) fn accept_agent_answer(&mut self, id: &str, line: &str, now: Instant) {
        self.follow_agent_focus();
        let line = line.trim();
        if line.is_empty() {
            self.open_choice_question(id, now);
            return;
        }
        let Some(choosing) = self.choosing_mut(id) else {
            return;
        };
        let mut labels = std::mem::take(&mut choosing.marked);
        labels.push(line.to_owned());
        self.answer_choice(id, labels, now);
    }

    /// Goes on with the next question, or sends the answers after the last.
    fn answer_choice(&mut self, id: &str, labels: Vec<String>, now: Instant) {
        let Some(choosing) = self.choosing_mut(id) else {
            return;
        };
        choosing.answers.push(labels);
        if choosing.question().is_some() {
            self.open_choice_question(id, now);
            return;
        }
        let message = glyph_agent::choose(&choosing.choice, &choosing.answers);
        let said: Vec<String> = choosing
            .answers
            .iter()
            .map(|labels| conversation::one_line(&labels.join(", ")))
            .collect();
        let said = format!("\n\nYou answered: {}", said.join("; "));
        self.with_transcript(|open| {
            open.questions.retain(|asked| asked.id != id);
            open.transcript.extend(&Key::Question(id.to_owned()), &said)
        });
        self.close_choice(id);
        self.close_agent_question(id);
        self.count_agent_wait();
        self.tell_agent(message);
        self.open_agent_question(now);
    }

    /// The question in full with the option of a row.
    pub(crate) fn choice_preview(&self, option: Option<usize>) -> Option<Preview> {
        let picker = self.window.picker.as_ref()?;
        let PickerKind::AgentChoice { id, .. } = picker.kind() else {
            return None;
        };
        let question = self.choosing(id)?.question()?;
        let mut text = conversation::prose(&question.text);
        if let Some(option) = option.and_then(|n| question.options.get(n)) {
            let _ = write!(
                text,
                "\n\n{}\n\n{}",
                conversation::one_line(&option.label),
                conversation::prose(&option.description)
            );
        }
        Some(Preview::Text {
            title: conversation::one_line(&question.header),
            text,
        })
    }

    /// Closes the lists of the choice, or of the modes for the plan, which
    /// is no longer asked.
    pub(super) fn close_choice(&mut self, id: &str) {
        self.in_every_window(|editor| {
            let shown = editor.window.picker.as_ref().is_some_and(|picker| {
                matches!(
                    picker.kind(),
                    PickerKind::AgentChoice { id: of, .. }
                    | PickerKind::AgentPlanMode { id: of } if of == id
                )
            });
            if shown {
                editor.close_picker();
            }
        });
    }
}
