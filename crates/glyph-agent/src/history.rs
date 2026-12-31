//! The file Claude Code keeps of a conversation, a JSON message a line.
//! It is not documented, so what is not known in it is passed over.

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::event::{Event, ToolResult};
use crate::incoming::{MADE_UP, Reader};

/// What Claude Code writes as the result of a call that was under way when
/// its process ended.
const INTERRUPTED: &str = "[Tool call interrupted: the session ended";
/// What it writes for the user when a turn was stopped.
const STOPPED: &str = "[Request interrupted by user";
/// What texts start with that stand for the user but were not typed as a
/// prompt.
const NOT_TYPED: [&str; 7] = [
    "<command-",
    "<local-command-",
    "<bash-",
    "<task-notification>",
    "<system-reminder>",
    "Caveat: ",
    STOPPED,
];

/// Something said or done earlier in a conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Past {
    Prompt(String),
    /// `Text`, `ToolCall` or `ToolResult`.
    Said(Event),
    /// Nobody knows how the call with this id ended.
    Lost(String),
    /// The user stopped the turn.
    Stopped,
}

/// Turns the lines of such a file into what was said.
#[derive(Debug, Default)]
pub struct History {
    reader: Reader,
    folder: Option<String>,
    terminal: bool,
}

#[derive(Deserialize)]
struct Kept<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "isSidechain")]
    helper: Option<bool>,
    #[serde(rename = "isMeta")]
    meta: Option<bool>,
    #[serde(rename = "isCompactSummary")]
    summary: Option<bool>,
    entrypoint: Option<String>,
    cwd: Option<String>,
    #[serde(borrow)]
    message: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Message<'a> {
    model: Option<String>,
    #[serde(borrow)]
    content: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

impl History {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The folder the conversation began in, once a line named it.
    #[must_use]
    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    /// Whether it began in the interactive terminal.
    #[must_use]
    pub const fn in_terminal(&self) -> bool {
        self.terminal
    }

    /// What the line, without its break, tells; nothing for one that is
    /// not read.
    pub fn line(&mut self, line: &[u8]) -> Vec<Past> {
        let Ok(kept) = serde_json::from_slice::<Kept>(line) else {
            return Vec::new();
        };
        let user = kept.kind == "user";
        if !user && kept.kind != "assistant" || kept.helper == Some(true) {
            return Vec::new();
        }
        if self.folder.is_none() {
            self.folder = kept.cwd;
            self.terminal = kept.entrypoint.as_deref() == Some("cli");
        }
        let unsaid = kept.meta == Some(true) || kept.summary == Some(true);
        let message = kept
            .message
            .and_then(|message| serde_json::from_str::<Message>(message.get()).ok());
        let Some(message) = message.filter(|_| !unsaid) else {
            return Vec::new();
        };
        let mut past = Vec::new();
        if user {
            past.extend(message.content.and_then(typed));
        }
        let events = self.reader.kept(line);
        if message.model.as_deref() == Some(MADE_UP) && !events.failed {
            return past;
        }
        past.extend(events.said.into_iter().filter_map(|event| match event {
            Event::ToolResult(ToolResult { call, text, .. }) if text.starts_with(INTERRUPTED) => {
                Some(Past::Lost(call))
            }
            Event::Text(_) | Event::ToolCall(_) | Event::ToolResult(_) => Some(Past::Said(event)),
            _ => None,
        }));
        past
    }
}

/// The prompt in what the user's message holds.
fn typed(content: &RawValue) -> Option<Past> {
    let text = if let Ok(text) = serde_json::from_str::<String>(content.get()) {
        text
    } else {
        let blocks: Vec<Block> = serde_json::from_str(content.get()).ok()?;
        let texts: Vec<String> = blocks
            .into_iter()
            .filter(|block| block.kind == "text")
            .filter_map(|block| block.text)
            .filter(|text| text.starts_with(STOPPED) || is_typed(text))
            .collect();
        texts.join("\n")
    };
    if text.starts_with(STOPPED) {
        return Some(Past::Stopped);
    }
    (is_typed(&text) && !text.trim().is_empty()).then_some(Past::Prompt(text))
}

fn is_typed(text: &str) -> bool {
    !NOT_TYPED.iter().any(|start| text.starts_with(start))
}

#[cfg(test)]
mod tests;
