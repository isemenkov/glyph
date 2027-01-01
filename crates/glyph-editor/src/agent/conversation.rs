//! The text of a conversation: what was said and done, one item after
//! the other, and the change each event makes to it.

use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;

use glyph_agent::{Action, Purpose};
use glyph_core::{Rope, diff};

use super::changes::Marked;
use crate::git::diff::DiffMark;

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
    /// A line of a list, without a blank line between it and the next.
    row: bool,
    content: String,
    /// Chars of the content and the break before it.
    chars: usize,
    /// The lines of the content that are those of a diff.
    marks: Vec<(usize, DiffMark)>,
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
        self.version += 1;
        let gap = gap(self.items.last().map(|last| last.row), row);
        let text = format!("{gap}{content}");
        let chars = text.chars().count();
        let at = self.chars;
        self.chars += chars;
        self.items.push(Item {
            key,
            row,
            content,
            chars,
            marks: Vec::new(),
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

    /// Marks lines of the item of `key` as those of a diff, and no others.
    pub(crate) fn mark(&mut self, key: &Key, marks: Vec<(usize, DiffMark)>) {
        if let Some((n, _)) = self.find(key) {
            self.items[n].marks = marks;
        }
    }

    /// The marked ones among `lines` of `text`, which shows the
    /// conversation, in order.
    pub(crate) fn marks_in(&self, text: &Rope, lines: &Range<usize>) -> Vec<(usize, DiffMark)> {
        let mut found = Vec::new();
        if text.len_chars() != self.chars || lines.start >= text.len_lines() {
            return found;
        }
        let from = text.line_to_char(lines.start);
        let to = text.line_to_char(lines.end.min(text.len_lines()));
        let mut end = self.chars;
        for (n, item) in self.items.iter().enumerate().rev() {
            if end < from {
                break;
            }
            end -= item.chars;
            if item.marks.is_empty() || end >= to {
                continue;
            }
            let last = n.checked_sub(1).map(|before| self.items[before].row);
            let first = text.char_to_line(end + gap(last, item.row).len());
            let marks = item.marks.iter().rev();
            let marks = marks.map(|&(line, mark)| (first + line, mark));
            found.extend(marks.filter(|(line, _)| lines.contains(line)));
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
            key: into,
            row,
            content,
            chars: 0,
            marks: Vec::new(),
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
            .filter(|item| item.key == Key::Note)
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

    /// The chars of the last item of `key`, without the break before it.
    pub(crate) fn place(&self, key: &Key) -> Option<Range<usize>> {
        let (n, end) = self.find(key)?;
        Some(end - self.items[n].content.chars().count()..end)
    }

    /// The item the char is in, and its chars.
    pub(crate) fn at(&self, char: usize) -> Option<(&Key, Range<usize>)> {
        let mut end = self.chars;
        for item in self.items.iter().rev() {
            let start = end - item.chars;
            if start < char || start == 0 {
                let content = item.content.chars().count();
                return Some((&item.key, end - content..end));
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

/// What a call is for, on one line; paths and code set as such with
/// `code`.
pub(crate) fn label(action: &Action, root: &Path, marks: bool) -> String {
    let set = |text: String| if marks { code(&text) } else { text };
    let file = |path: &str| set(one_line(&shown_path(path, root)));
    match action {
        Action::Read { path } => format!("read {}", file(path)),
        Action::Edit { path, old, new, .. } => {
            let (added, deleted) = counts(old, new);
            format!("edit {} +{added} -{deleted}", file(path))
        }
        Action::Write { path, text } => {
            format!("write {} +{}", file(path), text.lines().count())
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
            Some(Purpose::Helper(task)) => format!("helper agent: {}", clipped(&task)),
            Some(Purpose::Tools) => "look up its tools".to_owned(),
            None => format!("use {}", one_line(name)),
        },
    }
}

/// The label of a call that changed the file it names, with the lines
/// `added` and `deleted` in it; `None` for any other.
pub(crate) fn changed_label(
    action: &Action,
    root: &Path,
    (added, deleted): (usize, usize),
) -> Option<String> {
    let (deed, path) = match action {
        Action::Edit { path, .. } => ("edit", path),
        Action::Write { path, .. } => ("write", path),
        _ => return None,
    };
    let file = code(&one_line(&shown_path(path, root)));
    let gone = match (action, deleted) {
        (Action::Write { .. }, 0) => String::new(),
        _ => format!(" -{deleted}"),
    };
    Some(format!("{deed} {file} +{added}{gone}"))
}

/// All a call was given, each part under its name, and what it changed.
pub(crate) fn given(
    action: &Action,
    root: &Path,
    reason: Option<&str>,
    about: Option<&str>,
    changes: Option<&Marked>,
) -> Marked {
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
                None => parts.add(&prefixed(&change(old, new).join("\n"), "  ")),
            }
        }
        Action::Write { path, text } => {
            parts.add(&file(path));
            if let Some(changes) = changes {
                parts.add("Change:");
                parts.add_all(changes, "  ");
            } else {
                let lines = change("", text).join("\n");
                parts.add(&format!("Text:\n{}", prefixed(&lines, "  ")));
            }
        }
        Action::Command {
            command,
            note,
            background,
            unsandboxed,
            more,
        } => {
            parts.add(&format!("Command:\n{}", set(command)));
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
pub(crate) fn asked(
    action: &Action,
    root: &Path,
    reason: Option<&str>,
    about: Option<&str>,
) -> String {
    let mut out = format!("**Claude asks to {}**\n\n", deed(action));
    match action {
        Action::Read { path } => out.push_str(&verbatim(&shown_path(path, root))),
        Action::Edit { path, old, new, .. } => {
            let _ = write!(
                out,
                "{}\n\n{}",
                verbatim(&shown_path(path, root)),
                prefixed(&change(old, new).join("\n"), "    ")
            );
        }
        Action::Write { path, text } => {
            let _ = write!(
                out,
                "{}\n\n{}",
                verbatim(&shown_path(path, root)),
                prefixed(&change("", text).join("\n"), "    ")
            );
        }
        Action::Command {
            command,
            note,
            more,
            ..
        } => {
            out.push_str(&verbatim(command));
            if let Some(note) = note {
                let _ = write!(out, "\n\nIt says: {}", one_line(note));
            }
            for (name, value) in more {
                let _ = write!(out, "\n\n{}:\n\n{}", one_line(name), verbatim(value));
            }
        }
        Action::Other { input, .. } => out.push_str(&verbatim(input)),
    }
    if let Some(reason) = reason {
        let _ = write!(out, "\n\nWhy it asks: {}", one_line(reason));
    }
    if let Some(about) = about {
        let _ = write!(out, "\n\nPath: {}", one_line(about));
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
/// that come.
fn change(old: &str, new: &str) -> Vec<String> {
    let (old, new) = (Rope::from_str(old), Rope::from_str(new));
    let mut rows = Vec::new();
    let mut add = |text: &Rope, lines: std::ops::Range<usize>, mark: char| {
        for n in lines {
            let line = text.line(n).to_string();
            let line = line.strip_suffix('\n').unwrap_or(&line);
            rows.push(format!("{mark} {}", plain(line)));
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
    rows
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

fn code(text: &str) -> String {
    if text.is_empty() || text.contains('`') {
        text.to_owned()
    } else {
        format!("`{text}`")
    }
}

#[cfg(test)]
mod tests;
