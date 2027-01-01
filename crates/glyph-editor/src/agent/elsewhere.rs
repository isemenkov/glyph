//! What the page with all conversations shows beside those open in editors:
//! the agents nobody's editor started, and the conversations closed.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::list::Found;
use super::look::AgentTone;
use super::progress::clock;
use super::report::AgentReport;
use crate::editor::Editor;
use crate::git::blame::age;

/// Closed conversations shown at most, those used last.
const EARLIER: usize = 30;
const SECOND: u64 = 1_000;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// An agent running that may be of no editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    /// The id of its process.
    pub process: i32,
    /// The id of the process that started it.
    pub starter: i32,
    /// What it knows its conversation by.
    pub session: String,
    /// The folder of its project.
    pub root: PathBuf,
    /// The first prompt, once there is one.
    pub first: Option<String>,
    pub stands: TerminalStand,
    /// Since when, in milliseconds since 1970.
    pub since: Option<u64>,
    /// A program uses it, not the user.
    pub background: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalStand {
    Works,
    Rests,
    /// More is not known.
    Runs,
}

/// A conversation kept, of the project in `root`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub root: PathBuf,
    pub found: Found,
}

impl Terminal {
    /// How it stands at `now`, in milliseconds since 1970.
    pub(super) fn words(&self, now: u64) -> (String, AgentTone) {
        let since = self.since.map(|since| now.saturating_sub(since));
        match self.stands {
            TerminalStand::Works => {
                let time = since.map_or_default(|time| {
                    let time = clock(Duration::from_millis(time));
                    format!(" {time}")
                });
                (format!("works{time}"), AgentTone::Runs)
            }
            TerminalStand::Rests => {
                let time = since.map(|time| (time / SECOND).cast_signed());
                let time = time.map_or_default(|time| age(time, 0));
                let time = time
                    .strip_suffix(" ago")
                    .map_or_default(|time| format!(" {time}"));
                (format!("rests{time}"), AgentTone::Muted)
            }
            TerminalStand::Runs => ("runs".to_owned(), AgentTone::Muted),
        }
    }

    pub(super) fn works(&self) -> bool {
        self.stands == TerminalStand::Works
    }

    /// The milliseconds until `words` says something else.
    pub(super) fn changes_in(&self, now: u64) -> Option<u64> {
        let since = self.since?;
        match self.stands {
            TerminalStand::Works => Some(match now.checked_sub(since) {
                Some(passed) => SECOND - passed % SECOND,
                None => since - now + SECOND,
            }),
            TerminalStand::Rests => Some(age_changes_in(since, now)),
            TerminalStand::Runs => None,
        }
    }
}

impl Closed {
    /// The milliseconds until its age at `now` is another one.
    pub(super) fn changes_in(&self, now: u64) -> u64 {
        let used = u64::try_from(self.found.used).unwrap_or_default();
        age_changes_in(used.saturating_mul(SECOND), now)
    }
}

/// The milliseconds until `age` says something else of `time`.
const fn age_changes_in(time: u64, now: u64) -> u64 {
    let passed = now.saturating_sub(time);
    let step = match passed / SECOND {
        0..HOUR => MINUTE * SECOND,
        HOUR..DAY => HOUR * SECOND,
        _ => DAY * SECOND,
    };
    step - passed % step + time.saturating_sub(now)
}

/// Something of a project that may have no editor, with how that is named.
#[derive(Debug)]
pub(super) struct Placed<'a, T> {
    pub(super) project: String,
    pub(super) place: String,
    pub(super) of: &'a T,
}

/// What is shown beside the conversations open in editors.
#[derive(Debug, Default)]
pub(super) struct Others<'a> {
    pub(super) terminals: Vec<Placed<'a, Terminal>>,
    /// The one used last first.
    pub(super) closed: Vec<Placed<'a, Closed>>,
}

/// Those of `terminals` no editor started or has open, and those of `closed`
/// open nowhere.
pub(super) fn not_in_editors<'a>(
    reports: &[(Option<&str>, &AgentReport)],
    terminals: &'a [Terminal],
    closed: &'a [Closed],
) -> (Vec<&'a Terminal>, Vec<&'a Closed>) {
    let editors: BTreeSet<u32> = reports
        .iter()
        .filter_map(|(_, report)| report.process)
        .collect();
    let mut open = sessions(reports);
    let free = terminals
        .iter()
        .filter(|terminal| {
            let starter = u32::try_from(terminal.starter).ok();
            !open.contains(terminal.session.as_str())
                && starter.is_none_or(|starter| !editors.contains(&starter))
        })
        .collect();
    open.extend(terminals.iter().map(|terminal| terminal.session.as_str()));
    let mut closed: Vec<&Closed> = closed
        .iter()
        .filter(|closed| !open.contains(closed.found.session.as_str()))
        .collect();
    closed.sort_by_key(|closed| Reverse(closed.found.used));
    closed.truncate(EARLIER);
    (free, closed)
}

/// What the agents know the conversations open in editors by.
pub(super) fn sessions<'a>(reports: &[(Option<&str>, &'a AgentReport)]) -> BTreeSet<&'a str> {
    reports
        .iter()
        .flat_map(|(_, report)| &report.conversations)
        .filter_map(|open| open.session.as_deref())
        .collect()
}

impl Editor {
    /// The name of the project in `root`, as its own editor says it.
    fn name_of_project(&self, root: &Path) -> String {
        let label = self.root_label(root);
        match root.file_name() {
            Some(name) if label != "~" => name.to_string_lossy().into_owned(),
            _ => label,
        }
    }

    pub(super) fn placed<'a, T>(&self, root: &Path, of: &'a T) -> Placed<'a, T> {
        Placed {
            project: self.name_of_project(root),
            place: self.root_label(root),
            of,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(stands: TerminalStand, since: Option<u64>) -> Terminal {
        Terminal {
            process: 1,
            starter: 2,
            session: "s".to_owned(),
            root: PathBuf::from("/w"),
            first: None,
            stands,
            since,
            background: false,
        }
    }

    #[test]
    fn how_an_agent_in_a_terminal_stands_in_words() {
        let now = 100 * DAY * SECOND;
        for (stands, ago, words) in [
            (TerminalStand::Works, Some(72), "works 1:12"),
            (TerminalStand::Works, None, "works"),
            (TerminalStand::Rests, Some(59), "rests"),
            (TerminalStand::Rests, Some(60), "rests 1 min"),
            (TerminalStand::Rests, Some(2 * HOUR), "rests 2 h"),
            (TerminalStand::Rests, None, "rests"),
            (TerminalStand::Runs, Some(60), "runs"),
        ] {
            let since = ago.map(|ago| now - ago * SECOND);
            assert_eq!(terminal(stands, since).words(now).0, words);
        }
    }

    #[test]
    fn the_time_changes_when_its_words_do() {
        let now = 100 * DAY * SECOND;
        for stands in [TerminalStand::Works, TerminalStand::Rests] {
            for ago in [0, 250, 59_999, 60_000, HOUR * SECOND - 1, 5 * HOUR * SECOND] {
                let terminal = terminal(stands, Some(now - ago));
                let left = terminal.changes_in(now).unwrap_or_default();
                let words = |at| terminal.words(at).0;
                assert_eq!(words(now), words(now + left - 1), "{stands:?} {ago}");
                assert_ne!(words(now), words(now + left), "{stands:?} {ago}");
            }
        }
        assert_eq!(terminal(TerminalStand::Runs, Some(0)).changes_in(now), None);
        assert_eq!(terminal(TerminalStand::Rests, None).changes_in(now), None);
    }
}
