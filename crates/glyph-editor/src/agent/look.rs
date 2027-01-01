//! How the blocks of a conversation look. What Glyph knows when it writes
//! a block decides, never the text in it, which others write.

use std::ops::Range;

use super::conversation::{Key, prefixed};
use crate::git::diff::DiffMark;

/// What an item of a conversation is, and so who speaks in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Block {
    /// The user's.
    Prompt,
    /// The agent's.
    Answer,
    Call,
    Question,
    /// Glyph's own, as all below.
    Note,
    Failure,
    TurnEnd,
}

impl Block {
    /// What an item of `key` is unless told otherwise.
    pub(super) const fn of(key: &Key) -> Self {
        match key {
            Key::Asked => Self::Prompt,
            Key::Text(_) | Key::Said => Self::Answer,
            Key::Call(_) => Self::Call,
            Key::Question(_) => Self::Question,
            Key::Unreadable => Self::Failure,
            Key::Note => Self::Note,
        }
    }

    /// Whether it is prose, shown rendered.
    pub(crate) const fn is_said(self) -> bool {
        matches!(self, Self::Prompt | Self::Answer)
    }

    /// The look of its lines but for those marked; an answer has none.
    pub(super) const fn look(self, waits: bool) -> Option<AgentLook> {
        Some(match self {
            Self::Prompt => AgentLook::Prompt,
            Self::Answer => return None,
            Self::Call => AgentLook::Call,
            Self::Question => AgentLook::Question { waits },
            Self::Note => AgentLook::Note { failed: false },
            Self::Failure => AgentLook::Note { failed: true },
            Self::TurnEnd => AgentLook::TurnEnd,
        })
    }
}

/// How a line of a conversation is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLook {
    /// What the user sent.
    Prompt,
    /// The row of a call, or a line under it that is none of those below.
    Call,
    Command,
    /// What a call gave back.
    Output {
        failed: bool,
    },
    /// A line of a diff.
    Changed(DiffMark),
    Question {
        waits: bool,
    },
    /// What Glyph itself says.
    Note {
        failed: bool,
    },
    TurnEnd,
}

/// How a part of such a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentTone {
    Muted,
    Strong,
    Runs,
    Done,
    Failed,
    Asks,
}

/// A line of a conversation that is none of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLine {
    pub line: usize,
    pub look: AgentLook,
    /// The chars of the line drawn in another way, in order and apart.
    pub tones: Vec<(Range<usize>, AgentTone)>,
}

/// The looks of lines and of parts of them, by the line in a text, in
/// order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    pub(crate) looks: Vec<(Range<usize>, AgentLook)>,
    pub(crate) tones: Vec<(usize, Range<usize>, AgentTone)>,
}

impl Marks {
    pub(super) fn look(&self, line: usize) -> Option<AgentLook> {
        let next = self.looks.partition_point(|(lines, _)| lines.end <= line);
        let (lines, look) = self.looks.get(next)?;
        lines.contains(&line).then_some(*look)
    }

    pub(super) fn tones(&self, line: usize) -> Vec<(Range<usize>, AgentTone)> {
        let first = self.tones.partition_point(|&(at, ..)| at < line);
        self.tones[first..]
            .iter()
            .take_while(|&&(at, ..)| at == line)
            .map(|(_, chars, tone)| (chars.clone(), *tone))
            .collect()
    }
}

/// A part of a line with its tone, `None` for that of the line.
pub(super) type Toned<'a> = (&'a str, Option<AgentTone>);

/// Text of a call with the looks in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marked {
    pub(crate) text: String,
    pub(crate) marks: Marks,
    pub(super) lines: usize,
}

impl Marked {
    /// Adds `text` below what there is.
    pub(super) fn add(&mut self, text: &str) {
        if self.lines > 0 {
            self.text.push('\n');
        }
        self.text.push_str(text);
        self.lines += text.matches('\n').count() + 1;
    }

    /// As `add`, all its lines with `look`.
    pub(super) fn add_as(&mut self, text: &str, look: AgentLook) {
        let first = self.lines;
        self.add(text);
        self.marks.looks.push((first..self.lines, look));
    }

    /// Adds one line made of `parts`.
    pub(super) fn add_toned<'a>(&mut self, parts: impl IntoIterator<Item = Toned<'a>>) {
        let (mut text, mut at) = (String::new(), 0);
        for (part, tone) in parts {
            debug_assert!(!part.contains('\n'), "a part of one line: {part:?}");
            let end = at + part.chars().count();
            if let Some(tone) = tone.filter(|_| end > at) {
                self.marks.tones.push((self.lines, at..end, tone));
            }
            text.push_str(part);
            at = end;
        }
        self.add(&text);
    }

    /// Adds `below`, `prefix` before each of its lines.
    pub(super) fn add_all(&mut self, below: &Self, prefix: &str) {
        if below.lines == 0 {
            return;
        }
        let (first, set_in) = (self.lines, prefix.chars().count());
        self.add(&prefixed(&below.text, prefix));
        let looks = below.marks.looks.iter();
        let looks = looks.map(|(lines, look)| (first + lines.start..first + lines.end, *look));
        self.marks.looks.extend(looks);
        let tones = below.marks.tones.iter().map(|(line, chars, tone)| {
            let chars = set_in + chars.start..set_in + chars.end;
            (first + line, chars, *tone)
        });
        self.marks.tones.extend(tones);
    }
}
