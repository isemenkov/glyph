//! The text of a conversation: what was said and done, one item after
//! the other, and the change each event makes to it.

use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;

use glyph_agent::{Action, Purpose};
use glyph_core::{Rope, diff};

use super::code::{Around, Painter, Side, is_quiet};
use super::look::{AgentBox, AgentLine, AgentLook, AgentTone, Block, Boxed, Marked, Marks};

/// Chars of a command or an input a row shows.
const ROW_CHARS: usize = 120;
/// Lines shown of an output, from its start and from its end.
const OUTPUT_LINES: (usize, usize) = (100, 400);
/// Lines of a command shown without asking, and the chars of each.
const COMMAND: (usize, usize) = (3, 400);
/// Bytes kept of an output, from its start and from its end.
const OUTPUT_BYTES: (usize, usize) = (56 << 10, 200 << 10);

/// What a later event finds an item by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// What the user sent.
    Asked,
    /// A block of the agent's text.
    Text(u64),
    /// Such a block that gets nothing more.
    Said,
    Call(String),
    Question(String),
    /// The messages that could not be read, counted.
    Unreadable,
    Note,
}

#[derive(Debug)]
struct Item {
    key: Key,
    block: Block,
    /// A line of a list, without a blank line between it and the next.
    row: bool,
    content: String,
    /// Chars of the content and the break before it.
    chars: usize,
    marks: Marks,
}

/// `removed` chars at `at` give way to `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) at: usize,
    pub(crate) removed: usize,
    pub(crate) text: String,
}

#[derive(Debug, Default)]
pub(crate) struct Transcript {
    items: Vec<Item>,
    chars: usize,
    /// Raised by every change.
    version: u64,
    /// Raised by every change of the text or of its marks.
    shape: u64,
}

/// The prose and the boxes of a conversation over some lines.
#[derive(Debug, Default)]
pub(crate) struct Shape {
    /// Each box whole, in no order.
    pub(crate) boxes: Vec<Boxed>,
    /// The lines of each prompt and answer.
    pub(crate) said: Vec<Range<usize>>,
}

impl Transcript {
    /// Empties the text.
    pub(crate) fn clear(&mut self) -> Change {
        self.version += 1;
        self.items.clear();
        Change {
            at: 0,
            removed: std::mem::take(&mut self.chars),
            text: String::new(),
        }
    }

    /// Adds an item at the end.
    pub(crate) fn push(&mut self, key: Key, row: bool, content: String) -> Change {
        let block = Block::of(&key);
        self.add(key, block, row, content)
    }

    /// Adds an item no later event finds.
    pub(crate) fn note(&mut self, block: Block, content: String) -> Change {
        self.add(Key::Note, block, false, content)
    }

    fn add(&mut self, key: Key, block: Block, row: bool, content: String) -> Change {
        self.version += 1;
        let gap = gap(self.items.last().map(|last| last.row), row);
        let text = format!("{gap}{content}");
        let chars = text.chars().count();
        let at = self.chars;
        self.chars += chars;
        self.items.push(Item {
            key,
            block,
            row,
            content,
            chars,
            marks: Marks::default(),
        });
        Change {
            at,
            removed: 0,
            text,
        }
    }

    /// Adds `text` to the end of the item of `key`; `None` without one.
    pub(crate) fn extend(&mut self, key: &Key, text: &str) -> Option<Change> {
        let (n, end) = self.find(key)?;
        self.version += 1;
        let chars = text.chars().count();
        let item = &mut self.items[n];
        item.content.push_str(text);
        item.chars += chars;
        self.chars += chars;
        Some(Change {
            at: end,
            removed: 0,
            text: text.to_owned(),
        })
    }

    /// Gives the item of `key` other content, changing only what differs;
    /// `None` without one, or when it is the same.
    pub(crate) fn replace(&mut self, key: &Key, content: &str) -> Option<Change> {
        let (n, end) = self.find(key)?;
        let item = &mut self.items[n];
        let old = item.content.as_str();
        if old == content {
            return None;
        }
        let same = |(a, b): &(char, char)| a == b;
        let before = old.chars().zip(content.chars()).take_while(same);
        let (start, start_chars) = before.fold((0, 0), |(bytes, chars), (c, _)| {
            (bytes + c.len_utf8(), chars + 1)
        });
        let (old_rest, new_rest) = (&old[start..], &content[start..]);
        let after = old_rest.chars().rev().zip(new_rest.chars().rev());
        let kept: usize = after.take_while(same).map(|(c, _)| c.len_utf8()).sum();
        let removed = old_rest[..old_rest.len() - kept].chars().count();
        let text = new_rest[..new_rest.len() - kept].to_owned();
        let at = end - old.chars().count() + start_chars;
        let chars = text.chars().count();
        self.version += 1;
        content.clone_into(&mut item.content);
        item.chars = item.chars - removed + chars;
        self.chars = self.chars - removed + chars;
        Some(Change { at, removed, text })
    }

    /// Gives the item of `key` the looks `marks`, and no others.
    pub(crate) fn mark(&mut self, key: &Key, marks: Marks) {
        if let Some((n, _)) = self.find(key)
            && self.items[n].marks != marks
        {
            self.items[n].marks = marks;
            self.shape += 1;
        }
    }

    /// Another number whenever the boxes may be others.
    pub(crate) const fn shape(&self) -> (u64, u64) {
        (self.version, self.shape)
    }

    /// Whether `text` is that of the conversation, not one from before its
    /// last change.
    pub(crate) fn is_shown_by(&self, text: &Rope) -> bool {
        text.len_chars() == self.chars
    }

    /// What `lines` of `text`, which shows the conversation, are boxed in;
    /// `waits` as for `looks_in`.
    pub(crate) fn shape_in(
        &self,
        text: &Rope,
        lines: &Range<usize>,
        waits: impl Fn(&Key) -> bool,
    ) -> Shape {
        let mut shape = Shape::default();
        if !self.is_shown_by(text) || lines.start >= text.len_lines() {
            return shape;
        }
        let from = text.line_to_char(lines.start);
        let to = text.line_to_char(lines.end.min(text.len_lines()));
        let whole =
            |chars: &Range<usize>| text.char_to_line(chars.start)..text.char_to_line(chars.end) + 1;
        // The calls of one line in a row that end with the last one met.
        let mut row: Option<Range<usize>> = None;
        let mut end = self.chars;
        for (n, item) in self.items.iter().enumerate().rev() {
            let lone = item.block == Block::Call && item.marks.boxes.is_empty();
            if !lone && let Some(chars) = row.take_if(|row| row.start <= to && row.end >= from) {
                shape.boxes.push(Boxed {
                    lines: whole(&chars),
                    of: AgentBox::Call,
                });
            }
            if end < from && !lone {
                row = None;
                break;
            }
            let before = n.checked_sub(1).map(|before| self.items[before].row);
            let start = end - item.chars;
            let chars = start + gap(before, item.row).len()..end;
            end = start;
            if lone {
                row = Some(chars.start..row.map_or(chars.end, |row| row.end));
                continue;
            }
            row = None;
            if chars.start > to || chars.end < from {
                continue;
            }
            let lines = whole(&chars);
            let of = match item.block {
                Block::Prompt => Some(AgentBox::Prompt),
                Block::Question => Some(AgentBox::Question {
                    waits: waits(&item.key),
                }),
                _ => None,
            };
            shape.boxes.extend(of.map(|of| Boxed {
                lines: lines.clone(),
                of,
            }));
            shape
                .boxes
                .extend(item.marks.boxes.iter().map(|inner| Boxed {
                    lines: lines.start + inner.lines.start..lines.start + inner.lines.end,
                    of: inner.of,
                }));
            if item.block.is_said() {
                shape.said.push(lines);
            }
        }
        if let Some(chars) = row.filter(|row| row.start <= to && row.end >= from) {
            shape.boxes.push(Boxed {
                lines: whole(&chars),
                of: AgentBox::Call,
            });
        }
        shape
    }

    /// Where on the line that starts at `char` the mark of a call stands,
    /// in chars from there; `None` on a line that is no row of a call.
    pub(crate) fn dot(&self, char: usize) -> Option<usize> {
        let (item, end) = self.item_at(char)?;
        if item.block != Block::Call || end - item.content.chars().count() != char {
            return None;
        }
        let set_in = item.content.chars().take_while(|&c| c == ' ').count();
        item.content[set_in..].starts_with("- ").then_some(set_in)
    }

    /// The looks of `lines` of `text`, which shows the conversation, in
    /// order; `waits` says whether the question of a key does.
    pub(crate) fn looks_in(
        &self,
        text: &Rope,
        lines: &Range<usize>,
        waits: impl Fn(&Key) -> bool,
    ) -> Vec<AgentLine> {
        let mut found = Vec::new();
        if !self.is_shown_by(text) || lines.start >= text.len_lines() {
            return found;
        }
        let from = text.line_to_char(lines.start);
        let to = text.line_to_char(lines.end.min(text.len_lines()));
        let mut end = self.chars;
        for (n, item) in self.items.iter().enumerate().rev() {
            if end < from {
                break;
            }
            let last = end;
            end -= item.chars;
            if end > to {
                continue;
            }
            let Some(look) = item.block.look(waits(&item.key)) else {
                continue;
            };
            let before = n.checked_sub(1).map(|before| self.items[before].row);
            let first = text.char_to_line(end + gap(before, item.row).len());
            let shown = first.max(lines.start)..(text.char_to_line(last) + 1).min(lines.end);
            for line in shown.rev() {
                let mut tones = item.marks.tones(line - first);
                if item.block == Block::Question && line == first {
                    let chars = text.line(line).chars().take_while(|&c| c != '\n').count();
                    tones.push((0..chars, AgentTone::Strong));
                }
                found.push(AgentLine {
                    line,
                    look: item.marks.look(line - first).unwrap_or(look),
                    tones,
                    code: item.marks.code(line - first),
                    first: line == first,
                    failed: item.marks.failed,
                });
            }
        }
        found.reverse();
        found
    }

    /// Takes the item of `key` out.
    pub(crate) fn remove(&mut self, key: &Key) -> Option<Change> {
        let (n, end) = self.find(key)?;
        Some(self.swap(n, end, None))
    }

    /// Puts another item in the place of the one of `key`.
    pub(crate) fn turn(
        &mut self,
        key: &Key,
        into: Key,
        row: bool,
        content: String,
    ) -> Option<Change> {
        let (n, end) = self.find(key)?;
        let item = Item {
            block: Block::of(&into),
            key: into,
            row,
            content,
            chars: 0,
            marks: Marks::default(),
        };
        Some(self.swap(n, end, Some(item)))
    }

    /// Puts `new` in the place of item `n`, which ends before the char
    /// `end`, and sets the breaks on both sides anew.
    fn swap(&mut self, n: usize, end: usize, new: Option<Item>) -> Change {
        self.version += 1;
        let old = self.items.remove(n);
        let at = end - old.chars;
        let mut removed = old.chars;
        let mut last = n.checked_sub(1).map(|before| self.items[before].row);
        let mut text = String::new();
        let mut next = n;
        if let Some(mut item) = new {
            text.push_str(gap(last, item.row));
            text.push_str(&item.content);
            item.chars = text.chars().count();
            last = Some(item.row);
            self.items.insert(n, item);
            next += 1;
        }
        if let Some(item) = self.items.get_mut(next) {
            let content = item.content.chars().count();
            let gap = gap(last, item.row);
            removed += item.chars - content;
            item.chars = content + gap.len();
            text.push_str(gap);
        }
        self.chars = self.chars - removed + text.chars().count();
        Change { at, removed, text }
    }

    /// Closes the blocks of text said so far: another process counts its
    /// own from the start again.
    pub(crate) fn seal(&mut self) {
        for item in &mut self.items {
            if matches!(item.key, Key::Text(_)) {
                item.key = Key::Said;
            }
        }
    }

    pub(crate) const fn version(&self) -> u64 {
        self.version
    }

    /// The agent's last text since the user last sent something: the blocks
    /// with nothing done between them.
    pub(crate) fn last_answer(&self) -> String {
        let mut blocks: Vec<&str> = self
            .items
            .iter()
            .rev()
            .take_while(|item| item.key != Key::Asked)
            .skip_while(|item| !matches!(item.key, Key::Text(_) | Key::Said))
            .take_while(|item| matches!(item.key, Key::Text(_) | Key::Said))
            .map(|item| item.content.as_str())
            .collect();
        blocks.reverse();
        blocks.join("\n\n")
    }

    /// Glyph's own last word since then, as why a turn failed.
    pub(crate) fn last_note(&self) -> Option<&str> {
        self.items
            .last()
            .filter(|item| item.key == Key::Note && !item.block.is_said())
            .map(|item| item.content.as_str())
    }

    /// The change that writes all of it in place of `removed` chars.
    pub(crate) fn whole(&self, removed: usize) -> Change {
        let mut text = String::new();
        let mut row = None;
        for item in &self.items {
            text.push_str(gap(row, item.row));
            text.push_str(&item.content);
            row = Some(item.row);
        }
        Change {
            at: 0,
            removed,
            text,
        }
    }

    pub(crate) const fn chars(&self) -> usize {
        self.chars
    }

    pub(crate) fn holds(&self, key: &Key) -> bool {
        self.items.iter().rev().any(|item| item.key == *key)
    }

    /// The text of the last item of `key`.
    pub(crate) fn content(&self, key: &Key) -> Option<&str> {
        let (n, _) = self.find(key)?;
        Some(&self.items[n].content)
    }

    /// The chars of the last item of `key`, without the break before it.
    pub(crate) fn place(&self, key: &Key) -> Option<Range<usize>> {
        let (n, end) = self.find(key)?;
        Some(end - self.items[n].content.chars().count()..end)
    }

    /// The item the char is in, and its chars.
    pub(crate) fn at(&self, char: usize) -> Option<(&Key, Range<usize>)> {
        let (item, end) = self.item_at(char)?;
        Some((&item.key, end - item.content.chars().count()..end))
    }

    /// Whether the char is in prose of the user or the agent.
    pub(crate) fn is_said(&self, char: usize) -> bool {
        self.item_at(char)
            .is_some_and(|(item, _)| item.block.is_said())
    }

    /// The item the char is in, and the char it ends before.
    fn item_at(&self, char: usize) -> Option<(&Item, usize)> {
        let mut end = self.chars;
        for item in self.items.iter().rev() {
            let start = end - item.chars;
            if start < char || start == 0 {
                return Some((item, end));
            }
            end = start;
        }
        None
    }

    /// The last item of `key` and the char it ends before.
    fn find(&self, key: &Key) -> Option<(usize, usize)> {
        let mut end = self.chars;
        for (n, item) in self.items.iter().enumerate().rev() {
            if item.key == *key {
                return Some((n, end));
            }
            end -= item.chars;
        }
        None
    }
}

/// What stands between an item and the one before it, each a row of a list
/// or not.
const fn gap(last: Option<bool>, row: bool) -> &'static str {
    match last {
        None => "",
        Some(true) if row => "\n",
        Some(_) => "\n\n",
    }
}

/// The agent's prose without what would change how the rest is drawn:
/// control characters and marks of the writing direction are named.
pub(crate) fn prose(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' | '\t' => out.push(c),
            c if is_control(c) => name(&mut out, c),
            c => out.push(c),
        }
    }
    out
}

/// `text` with every char that is not drawn as itself named, so that
/// nothing in it is hidden.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        push_plain(&mut out, c);
    }
    out
}

/// The chars `plain` writes for `c`, which breaks no line.
pub(super) fn plain_chars(c: char) -> usize {
    if c == ' ' || c.is_ascii_graphic() {
        return 1;
    }
    let mut out = String::new();
    push_plain(&mut out, c);
    out.chars().count()
}

fn push_plain(out: &mut String, c: char) {
    match c {
        '\n' => out.push(c),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        c if is_control(c) || is_unseen(c) => name(out, c),
        c => out.push(c),
    }
}

/// As `push_plain`, but a tab stays: it only sets text apart.
fn push_output(out: &mut String, c: char) {
    if c == '\t' {
        out.push(c);
    } else {
        push_plain(out, c);
    }
}

fn output_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    text.chars().for_each(|c| push_output(&mut out, c));
    out
}

/// `text` without the codes that color it.
fn without_colors(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\u{1b}[") {
        let (before, code) = rest.split_at(at + 2);
        let end = code.find(|c: char| !matches!(c, '0'..=';'));
        if let Some(end) = end.filter(|&end| code[end..].starts_with('m')) {
            out.push_str(&before[..at]);
            rest = &code[end + 1..];
        } else {
            out.push_str(before);
            rest = code;
        }
    }
    out.push_str(rest);
    out
}

/// What a call gave back as it is shown: the start and the end of a long
/// one, and between them how much is left out.
pub(crate) fn output(text: &str) -> String {
    let text = without_colors(text);
    let text = text.trim_end_matches(['\n', '\r']);
    let breaks = text.matches('\n').count();
    let (first, last) = OUTPUT_LINES;
    let cut = breaks.checked_sub(first + last).map(|more| {
        let start = text.match_indices('\n').nth(first - 1);
        let end = text.rmatch_indices('\n').nth(last - 1);
        let (start, end) = (
            start.map_or(0, |(at, _)| at),
            end.map_or(0, |(at, _)| at + 1),
        );
        (&text[..start], &text[end..], more + 1)
    });
    let shown = match cut {
        Some((start, end, more)) => {
            let lines = if more == 1 { "line" } else { "lines" };
            let (start, end) = (output_text(start), output_text(end));
            format!("{start}\n… {more} {lines} left out …\n{end}")
        }
        None => output_text(text),
    };
    let (first, last) = OUTPUT_BYTES;
    if shown.len() <= first + last {
        return shown;
    }
    let start = &shown[..shown.floor_char_boundary(first)];
    let end = &shown[shown.ceil_char_boundary(shown.len() - last)..];
    let left_out = (shown.len() - start.len() - end.len()).div_ceil(1 << 10);
    format!("{start}\n… {left_out} KiB left out …\n{end}")
}

/// The last `lines` of what a call gave back, each cut to `chars`; `None`
/// for one that is blank.
pub(crate) fn tail(text: &str, lines: usize, chars: usize) -> Option<String> {
    let text = without_colors(text);
    let text = text.trim_end();
    let all = text.lines().count();
    let mut out: Vec<String> = Vec::with_capacity(lines + 1);
    match all.saturating_sub(lines) {
        0 => {}
        1 => out.push("… 1 line before …".to_owned()),
        more => out.push(format!("… {more} lines before …")),
    }
    let last = text.lines().skip(all.saturating_sub(lines));
    out.extend(last.map(|line| cut(line, chars, output_text)));
    (!text.is_empty()).then(|| out.join("\n"))
}

/// The first `chars` of `text` as `shown` writes them, `…` after what is
/// left out.
pub(crate) fn cut(text: &str, chars: usize, shown: impl Fn(&str) -> String) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => shown(&text[..end]) + "…",
        None => shown(text),
    }
}

/// The start of `command` as it ran; `None` when its label shows all of it.
pub(crate) fn ran(action: &Action) -> Option<String> {
    let Action::Command { command, .. } = action else {
        return None;
    };
    let command = command.trim_end();
    if purpose(action).is_none() && clipped(command) == command {
        return None;
    }
    let (lines, chars) = COMMAND;
    let mut out = String::new();
    for (n, line) in command.lines().take(lines).enumerate() {
        out.push_str(if n == 0 { "$ " } else { "\n  " });
        out.push_str(&cut(line, chars, plain));
    }
    match command.lines().count().saturating_sub(lines) {
        0 => {}
        1 => out.push_str("\n… 1 more line"),
        more => {
            let _ = write!(out, "\n… {more} more lines");
        }
    }
    Some(out)
}

/// What a command is for in the agent's words, on one line.
fn purpose(action: &Action) -> Option<String> {
    let Action::Command { note, .. } = action else {
        return None;
    };
    let lines = note.iter().flat_map(|note| note.lines()).map(str::trim);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

fn name(out: &mut String, c: char) {
    let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
}

fn is_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// Chars drawn as nothing or as a space they are not.
fn is_unseen(c: char) -> bool {
    (c != ' ' && c.is_whitespace())
        || matches!(
            c,
            '\u{ad}'
                | '\u{34f}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200d}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// The user's prompt as a quote.
pub(crate) fn quoted(text: &str) -> String {
    prefixed(&prose(text), "> ")
}

pub(crate) fn prefixed(text: &str, prefix: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| format!("{prefix}{line}"))
        .collect();
    lines.join("\n")
}

/// `text` as it is, every line set in.
pub(crate) fn verbatim(text: &str) -> String {
    prefixed(&plain(text), "    ")
}

/// Before what a helper agent is for in its label.
pub(super) const HELPER: &str = "helper agent: ";

/// What a call is for, on one line; paths and code set as such with
/// `code`.
pub(crate) fn label(action: &Action, root: &Path, marks: bool) -> String {
    let (label, counts) = label_parts(action, root, marks);
    label + &counts
}

/// As `label`, with the counts of the lines that change after it.
pub(crate) fn label_parts(action: &Action, root: &Path, marks: bool) -> (String, String) {
    let set = |text: String| if marks { code(&text) } else { text };
    let file = |path: &str| set(one_line(&shown_path(path, root)));
    let label = match action {
        Action::Read { path } => format!("read {}", file(path)),
        Action::Edit { path, old, new, .. } => {
            let (added, deleted) = counts(old, new);
            return (
                format!("edit {}", file(path)),
                format!(" +{added} -{deleted}"),
            );
        }
        Action::Write { path, text } => {
            return (
                format!("write {}", file(path)),
                format!(" +{}", text.lines().count()),
            );
        }
        Action::Command { command, .. } => match purpose(action) {
            Some(purpose) => clipped(&purpose),
            None => format!("run {}", set(clipped(command))),
        },
        Action::Other { name, .. } => match action.purpose() {
            Some(Purpose::Search(pattern)) => {
                format!("search for {}", set(clipped(&pattern)))
            }
            Some(Purpose::Files(pattern)) => {
                format!("look for files {}", set(clipped(&pattern)))
            }
            Some(Purpose::Fetch(address)) => format!("read {}", set(clipped(&address))),
            Some(Purpose::Web(query)) => {
                format!("search the web for {}", set(clipped(&query)))
            }
            Some(Purpose::Helper(task)) => format!("{HELPER}{}", clipped(&task)),
            Some(Purpose::Tools) => "look up its tools".to_owned(),
            None => format!("use {}", one_line(name)),
        },
    };
    (label, String::new())
}

/// The counts after the label of a call that changed the file it names,
/// with the lines `added` and `deleted` in it; `None` for any other.
pub(crate) fn changed_counts(action: &Action, (added, deleted): (usize, usize)) -> Option<String> {
    match (action, deleted) {
        (Action::Write { .. }, 0) => Some(format!(" +{added}")),
        (Action::Edit { .. } | Action::Write { .. }, _) => Some(format!(" +{added} -{deleted}")),
        _ => None,
    }
}

/// All a call was given, each part under its name, and what it changed.
pub(super) fn given(
    action: &Action,
    around: Around<'_>,
    reason: Option<&str>,
    about: Option<&str>,
    changes: Option<&Marked>,
) -> Marked {
    let root = around.root;
    let mut parts = Marked::default();
    let set = |text: &str| prefixed(&plain(text), "  ");
    let file = |path: &str| format!("File: {}", one_line(&shown_path(path, root)));
    match action {
        Action::Read { path } => parts.add(&file(path)),
        Action::Edit {
            path,
            old,
            new,
            all,
        } => {
            parts.add(&file(path));
            let every = if *all { ", at every such place" } else { "" };
            parts.add(&format!("Change{every}:"));
            match changes {
                Some(changes) => parts.add_all(changes, "  "),
                None => parts.add_all(&boxed_change(old, new, path, around), "  "),
            }
        }
        Action::Write { path, text } => {
            parts.add(&file(path));
            if let Some(changes) = changes {
                parts.add("Change:");
                parts.add_all(changes, "  ");
            } else {
                parts.add("Text:");
                parts.add_all(&boxed_change("", text, path, around), "  ");
            }
        }
        Action::Command {
            command,
            note,
            background,
            unsandboxed,
            more,
        } => {
            parts.add("Command:");
            let mut shown = Marked::default();
            shown.add_as(&plain(command), AgentLook::Command);
            shown.boxed(0, AgentBox::Command);
            parts.add_all(&shown, "  ");
            if let Some(note) = note {
                parts.add(&format!("It says: {}", one_line(note)));
            }
            if *background || *unsandboxed {
                parts.add(&format!("It asks to: {}", deed(action)));
            }
            for (name, value) in more {
                parts.add(&format!("{}:\n{}", one_line(name), set(value)));
            }
            if let Some(changes) = changes {
                parts.add("Changed while it ran:");
                parts.add_all(changes, "  ");
            }
        }
        Action::Other { name, input } => {
            parts.add(&format!("Tool: {}", one_line(name)));
            parts.add(&format!("Input:\n{}", set(input)));
        }
    }
    if let Some(reason) = reason {
        parts.add(&format!("Why it asked: {}", one_line(reason)));
    }
    if let Some(about) = about {
        parts.add(&format!("Path: {}", one_line(about)));
    }
    parts
}

/// All a yes to the action allows, under a line that says what it is.
pub(super) fn asked(
    action: &Action,
    around: Around<'_>,
    reason: Option<&str>,
    about: Option<&str>,
) -> Marked {
    let mut out = Marked::default();
    out.add(&format!("**Claude asks to {}**\n", deed(action)));
    let file = |path: &str| verbatim(&shown_path(path, around.root)) + "\n";
    let changed = |path: &str, old: &str, new: &str| {
        let mut change = change(old, new, path, around);
        change.marks.code.retain(|(.., name)| !is_quiet(name));
        change
    };
    match action {
        Action::Read { path } => out.add(&verbatim(&shown_path(path, around.root))),
        Action::Edit { path, old, new, .. } => {
            out.add(&file(path));
            out.add_all(&changed(path, old, new), "    ");
        }
        Action::Write { path, text } => {
            out.add(&file(path));
            out.add_all(&changed(path, "", text), "    ");
        }
        Action::Command {
            command,
            note,
            more,
            ..
        } => {
            out.add(&verbatim(command));
            if let Some(note) = note {
                out.add(&format!("\nIt says: {}", one_line(note)));
            }
            for (name, value) in more {
                out.add(&format!("\n{}:\n\n{}", one_line(name), verbatim(value)));
            }
        }
        Action::Other { input, .. } => out.add(&verbatim(input)),
    }
    if let Some(reason) = reason {
        out.add(&format!("\nWhy it asks: {}", one_line(reason)));
    }
    if let Some(about) = about {
        out.add(&format!("\nPath: {}", one_line(about)));
    }
    out
}

/// What the action does, after "asks to" and before a question mark.
pub(crate) fn deed(action: &Action) -> String {
    match action {
        Action::Read { .. } => "read a file".to_owned(),
        Action::Edit { all: false, .. } => "change a file".to_owned(),
        Action::Edit { all: true, .. } => "change every such place in a file".to_owned(),
        Action::Write { .. } => "write a whole file".to_owned(),
        Action::Command {
            background,
            unsandboxed,
            ..
        } => {
            let mut deed = "run a command".to_owned();
            if *background {
                deed.push_str(" in the background");
            }
            if *unsandboxed {
                deed.push_str(" outside its sandbox");
            }
            deed
        }
        Action::Other { name, .. } => format!("use {}", one_line(name)),
    }
}

/// `path` from `root` when it is in there, else whole.
pub(super) fn shown_path(path: &str, root: &Path) -> String {
    let inside = Path::new(path)
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .filter(|inside| !inside.is_empty() && !inside.split('/').any(|part| part == ".."));
    inside.unwrap_or(path).to_owned()
}

fn counts(old: &str, new: &str) -> (usize, usize) {
    let hunks = diff::lines(&Rope::from_str(old), &Rope::from_str(new));
    hunks.iter().fold((0, 0), |(added, deleted), hunk| {
        (added + hunk.current.len(), deleted + hunk.base.len())
    })
}

/// The lines of both texts, `-` before those that go, `+` before those
/// that come, with the colors of the file at `path`.
fn change(old: &str, new: &str, path: &str, around: Around<'_>) -> Marked {
    let (old, new) = (Rope::from_str(old), Rope::from_str(new));
    let mut rows = Vec::new();
    let mut add = |text: &Rope, lines: Range<usize>, mark: char| {
        for n in lines {
            let mut line = text.line(n).to_string();
            if line.ends_with('\n') {
                line.pop();
            }
            rows.push((mark, line));
        }
    };
    let mut at = 0;
    for hunk in diff::lines(&old, &new) {
        add(&old, at..hunk.base.start, ' ');
        add(&old, hunk.base.clone(), '-');
        add(&new, hunk.current, '+');
        at = hunk.base.end;
    }
    add(&old, at..diff::line_count(old.slice(..)), ' ');
    let lines = rows.iter().map(|(mark, line)| {
        let side = match mark {
            '-' => Side::Old,
            '+' => Side::New,
            _ => Side::Both,
        };
        (side, line.as_str())
    });
    let lines: Vec<(Side, &str)> = lines.collect();
    let colors = Painter::new(around.languages).paint(path, &lines);
    let mut out = Marked::default();
    for ((mark, line), code) in rows.iter().zip(colors) {
        let code = code.into_iter();
        let code = code.map(|(chars, name)| (chars.start + 2..chars.end + 2, name));
        out.add_code(&format!("{mark} {}", plain(line)), code.collect());
    }
    if rows.is_empty() {
        out.add("");
    }
    out
}

fn boxed_change(old: &str, new: &str, path: &str, around: Around<'_>) -> Marked {
    let mut out = change(old, new, path, around);
    out.boxed(0, AgentBox::File);
    out
}

/// `text` on one line, its breaks named.
pub(crate) fn one_line(text: &str) -> String {
    unbroken(text.trim())
}

/// `text` with its breaks and all that is not drawn as itself named.
pub(crate) fn unbroken(text: &str) -> String {
    plain(text).replace('\n', "\\n")
}

/// The first line of `text`, `…` after what is left out.
pub(crate) fn clipped(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut out: String = line.chars().take(ROW_CHARS).collect();
    if out.len() < text.trim_end().len() {
        out.push('…');
    }
    plain(&out)
}

/// The first line of a prompt in at most `chars`, a name for its
/// conversation.
pub(crate) fn name_of(prompt: &str, chars: usize) -> String {
    let line = prompt.trim().lines().next().unwrap_or_default();
    let mut out: String = line.chars().take(chars).collect();
    if out.len() < line.len() {
        out.push('…');
    }
    plain(&out)
}

pub(super) fn code(text: &str) -> String {
    if text.is_empty() || text.contains('`') {
        text.to_owned()
    } else {
        format!("`{text}`")
    }
}

#[cfg(test)]
mod tests;
