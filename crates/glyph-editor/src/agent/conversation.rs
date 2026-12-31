//! The text of a conversation: what was said and done, one item after
//! the other, and the change each event makes to it.

use std::fmt::Write as _;
use std::path::Path;

use glyph_agent::Action;
use glyph_core::{Rope, diff};

/// Chars of a command or an input a row shows.
const ROW_CHARS: usize = 120;

/// What a later event finds an item by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// A block of the agent's text.
    Text(u64),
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
}

impl Transcript {
    /// Empties the text.
    pub(crate) fn clear(&mut self) -> Change {
        self.items.clear();
        Change {
            at: 0,
            removed: std::mem::take(&mut self.chars),
            text: String::new(),
        }
    }

    /// Adds an item at the end.
    pub(crate) fn push(&mut self, key: Key, row: bool, content: String) -> Change {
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

    /// Gives the item of `key` other content; `None` without one, or
    /// when it is the same.
    pub(crate) fn replace(&mut self, key: &Key, content: &str) -> Option<Change> {
        let (n, end) = self.find(key)?;
        let item = &mut self.items[n];
        if let Some(rest) = content.strip_prefix(item.content.as_str()) {
            let rest = rest.to_owned();
            return if rest.is_empty() {
                None
            } else {
                self.extend(key, &rest)
            };
        }
        let removed = item.content.chars().count();
        let chars = content.chars().count();
        content.clone_into(&mut item.content);
        item.chars = item.chars - removed + chars;
        self.chars = self.chars - removed + chars;
        Some(Change {
            at: end - removed,
            removed,
            text: content.to_owned(),
        })
    }

    /// Closes the blocks of text said so far: another process counts its
    /// own from the start again.
    pub(crate) fn seal(&mut self) {
        for item in &mut self.items {
            if matches!(item.key, Key::Text(_)) {
                item.key = Key::Note;
            }
        }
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
        match c {
            '\n' => out.push(c),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if is_control(c) || is_unseen(c) => name(&mut out, c),
            c => out.push(c),
        }
    }
    out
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

fn prefixed(text: &str, prefix: &str) -> String {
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

/// The row of a call; `helper` for one of a helper agent.
pub(crate) fn call_row(action: &Action, root: &Path, helper: bool) -> String {
    let row = match action {
        Action::Read { path } => format!("read {}", code(&shown_path(path, root))),
        Action::Edit { path, old, new, .. } => {
            let (added, deleted) = counts(old, new);
            let path = code(&shown_path(path, root));
            format!("edit {path} +{added} -{deleted}")
        }
        Action::Write { path, text } => {
            let path = code(&shown_path(path, root));
            format!("write {path} +{}", text.lines().count())
        }
        Action::Command { command, .. } => format!("run {}", code(&clipped(command))),
        Action::Other { name, input } => {
            format!("{} {}", plain(name), code(&clipped(input)))
        }
    };
    format!("{}- {row}", if helper { "  " } else { "" })
}

/// What a failed call's row says after it.
pub(crate) fn failed(text: &str) -> String {
    let why = clipped(text.trim());
    if why.is_empty() {
        " (failed)".to_owned()
    } else {
        format!(" (failed: {why})")
    }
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
                change(old, new)
            );
        }
        Action::Write { path, text } => {
            let _ = write!(
                out,
                "{}\n\n{}",
                verbatim(&shown_path(path, root)),
                change("", text)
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
fn shown_path(path: &str, root: &Path) -> String {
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
fn change(old: &str, new: &str) -> String {
    let (old, new) = (Rope::from_str(old), Rope::from_str(new));
    let mut rows = Vec::new();
    let mut add = |text: &Rope, lines: std::ops::Range<usize>, mark: char| {
        for n in lines {
            let line = text.line(n).to_string();
            let line = line.strip_suffix('\n').unwrap_or(&line);
            rows.push(format!("    {mark} {}", plain(line)));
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
    rows.join("\n")
}

/// `text` on one line, its breaks named.
pub(crate) fn one_line(text: &str) -> String {
    plain(text.trim()).replace('\n', "\\n")
}

/// The first line of `text`, `…` after what is left out.
fn clipped(text: &str) -> String {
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
