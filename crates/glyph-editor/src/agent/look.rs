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

/// What a box of a conversation is drawn around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentBox {
    Prompt,
    /// A call with all under it, or calls of one line each.
    Call,
    Command,
    /// What changed in a file.
    File,
    Output,
    Question {
        waits: bool,
    },
}

/// A line of a conversation that is none of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLine {
    pub line: usize,
    pub look: AgentLook,
    /// The chars of the line drawn in another way, in order and apart.
    pub tones: Vec<(Range<usize>, AgentTone)>,
    /// The chars of code in it with their highlight names, in order and
    /// apart, none of them in `tones`.
    pub code: Vec<(Range<usize>, &'static str)>,
    /// Whether it is the first line of what was said or done.
    pub first: bool,
    /// Whether it is of a call that failed.
    pub failed: bool,
}

/// A box around lines of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Boxed {
    pub(crate) lines: Range<usize>,
    pub(crate) of: AgentBox,
}

/// The looks of lines and of parts of them and the boxes around lines, by
/// the line in a text, the looks in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    pub(crate) looks: Vec<(Range<usize>, AgentLook)>,
    pub(crate) tones: Vec<(usize, Range<usize>, AgentTone)>,
    pub(crate) code: Vec<(usize, Range<usize>, &'static str)>,
    pub(crate) boxes: Vec<Boxed>,
    /// Whether they are of a call that failed.
    pub(crate) failed: bool,
}

/// The parts of `marked` on `line`.
fn on_line<T: Copy>(marked: &[(usize, Range<usize>, T)], line: usize) -> Vec<(Range<usize>, T)> {
    let first = marked.partition_point(|&(at, ..)| at < line);
    marked[first..]
        .iter()
        .take_while(|&&(at, ..)| at == line)
        .map(|(_, chars, of)| (chars.clone(), *of))
        .collect()
}

impl Marks {
    pub(super) fn look(&self, line: usize) -> Option<AgentLook> {
        let next = self.looks.partition_point(|(lines, _)| lines.end <= line);
        let (lines, look) = self.looks.get(next)?;
        lines.contains(&line).then_some(*look)
    }

    pub(super) fn tones(&self, line: usize) -> Vec<(Range<usize>, AgentTone)> {
        on_line(&self.tones, line)
    }

    pub(super) fn code(&self, line: usize) -> Vec<(Range<usize>, &'static str)> {
        on_line(&self.code, line)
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
        self.look(first, look);
    }

    /// Gives the lines from `first` on the look.
    pub(super) fn look(&mut self, first: usize, look: AgentLook) {
        self.marks.looks.push((first..self.lines, look));
    }

    /// Puts a box around the lines from `first` on, if there are any.
    pub(super) fn boxed(&mut self, first: usize, of: AgentBox) {
        if first < self.lines {
            self.marks.boxes.push(Boxed {
                lines: first..self.lines,
                of,
            });
        }
    }

    /// As `add`, one line with code in it.
    pub(super) fn add_code(&mut self, text: &str, code: Vec<(Range<usize>, &'static str)>) {
        let line = self.lines;
        let code = code.into_iter().map(|(chars, name)| (line, chars, name));
        self.marks.code.extend(code);
        self.add(text);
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
        let moved = |chars: &Range<usize>| set_in + chars.start..set_in + chars.end;
        let tones = below.marks.tones.iter();
        let tones = tones.map(|(line, chars, tone)| (first + line, moved(chars), *tone));
        self.marks.tones.extend(tones);
        let code = below.marks.code.iter();
        let code = code.map(|(line, chars, name)| (first + line, moved(chars), *name));
        self.marks.code.extend(code);
        let boxes = below.marks.boxes.iter().map(|inner| Boxed {
            lines: first + inner.lines.start..first + inner.lines.end,
            of: inner.of,
        });
        self.marks.boxes.extend(boxes);
    }
}
