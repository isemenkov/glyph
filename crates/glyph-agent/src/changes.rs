//! What a call changed in files, as Claude Code reports it beside the
//! result. The report is not documented, so one of another shape is passed
//! over and the result is still read.

use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

/// What Claude Code names the plugins by that hid or changed something of a
/// result. Inside a text its quotes would be escaped.
const PLUGIN_MARKS: [&str; 2] = ["\"rewritten_by_plugin\"", "\"screened_by_plugin\""];

/// The files that changed while a call ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    pub files: Vec<ChangedFile>,
    /// How many more there are that the agent did not name.
    pub more: usize,
    /// Whether the lines may be shown; without it there are none.
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub fate: Fate,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Changed,
    Created,
    Deleted,
}

/// Lines that stand together, those that changed and some around them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The number of its first line before the change, and after it.
    pub old: usize,
    pub new: usize,
    pub lines: Vec<ChangedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangedLine {
    Same(String),
    Added(String),
    Removed(String),
    /// The line before it is the last one and has no break.
    NoBreak,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfCommand {
    bash_edit_diff: Report,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    files: Vec<ReportedFile>,
    #[serde(default)]
    more_files: usize,
    screened: Option<bool>,
    unavailable: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportedFile {
    file_path: String,
    hunks: Vec<Hunk>,
    #[serde(default)]
    created: bool,
    #[serde(default)]
    deleted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hunk {
    old_start: usize,
    new_start: usize,
    lines: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfEdit {
    #[serde(rename = "type")]
    kind: Option<String>,
    file_path: String,
    structured_patch: Vec<Hunk>,
    content: Option<String>,
}

/// The changes `report` tells, which came in `message`; `None` when it
/// tells of none.
pub(crate) fn read(report: &RawValue, message: &str) -> Option<Changes> {
    let mut changes = match serde_json::from_str(report.get()) {
        Ok(report) => of_command(report),
        Err(_) => of_edit(serde_json::from_str(report.get()).ok()?),
    }?;
    if PLUGIN_MARKS.iter().any(|mark| message.contains(mark)) {
        changes.shown = false;
    }
    if !changes.shown {
        for file in &mut changes.files {
            file.pieces.clear();
        }
    }
    Some(changes)
}

fn of_command(OfCommand { bash_edit_diff }: OfCommand) -> Option<Changes> {
    let Report {
        files,
        more_files,
        screened,
        unavailable,
    } = bash_edit_diff;
    let missing = unavailable.is_some_and(|why| why != Value::Bool(false));
    if missing || files.is_empty() && more_files == 0 {
        return None;
    }
    let files = files.into_iter().map(|file| {
        Some(ChangedFile {
            path: file.file_path,
            fate: match (file.created, file.deleted) {
                (true, _) => Fate::Created,
                (false, true) => Fate::Deleted,
                (false, false) => Fate::Changed,
            },
            pieces: pieces(file.hunks)?,
        })
    });
    Some(Changes {
        files: files.collect::<Option<_>>()?,
        more: more_files,
        shown: screened == Some(false),
    })
}

fn of_edit(edit: OfEdit) -> Option<Changes> {
    let created = edit.kind.as_deref() == Some("create");
    let pieces = if created {
        let text = edit.content?;
        let lines = text.split_terminator('\n').map(ToOwned::to_owned);
        let lines: Vec<ChangedLine> = lines.map(ChangedLine::Added).collect();
        let whole = Piece {
            old: 0,
            new: 1,
            lines,
        };
        Some(whole)
            .filter(|whole| !whole.lines.is_empty())
            .into_iter()
            .collect()
    } else {
        pieces(edit.structured_patch).filter(|pieces| !pieces.is_empty())?
    };
    Some(Changes {
        files: vec![ChangedFile {
            path: edit.file_path,
            fate: if created {
                Fate::Created
            } else {
                Fate::Changed
            },
            pieces,
        }],
        more: 0,
        shown: true,
    })
}

fn pieces(hunks: Vec<Hunk>) -> Option<Vec<Piece>> {
    let piece = |hunk: Hunk| {
        Some(Piece {
            old: hunk.old_start,
            new: hunk.new_start,
            lines: hunk
                .lines
                .iter()
                .map(|text| line(text))
                .collect::<Option<_>>()?,
        })
    };
    hunks.into_iter().map(piece).collect()
}

fn line(text: &str) -> Option<ChangedLine> {
    let mut chars = text.chars();
    let sign = chars.next();
    let rest = chars.as_str().to_owned();
    match sign {
        None | Some(' ') => Some(ChangedLine::Same(rest)),
        Some('+') => Some(ChangedLine::Added(rest)),
        Some('-') => Some(ChangedLine::Removed(rest)),
        Some('\\') => Some(ChangedLine::NoBreak),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests;
