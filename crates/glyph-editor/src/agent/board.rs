//! The page with the conversations of all running editors: what each editor
//! told last, the text of it, going to a conversation, reading its question
//! and stopping it. Those open in none come from `elsewhere`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glyph_agent::LimitState;
use glyph_config::KeyCode;
use glyph_core::Rope;
use jiff::ZonedDateTime;
use unicode_width::UnicodeWidthStr;

use super::conversation::{name_of, prose};
use super::elsewhere::{self, Closed, Others, Placed, Terminal};
use super::look::{AgentLine, AgentLook, AgentTone, Marked, Toned};
use super::report::{
    AccountNote, AccountReport, AgentReport, ConversationReport, LimitReport, LimitSpan,
    LimitStand, Standing, WholeQuestion,
};
use super::status_box::{changes_in, limit_tone, padded, until};
use super::usage::{Account, moved_line};
use super::{AgentPart, Conversation, NAME, page};
use crate::command::Context;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::blame::age;
use crate::input::KeyPress;
use crate::mode::Mode;
use crate::prompt::{Prompt, PromptKind};
use crate::request::{AgentRequest, Request};
use crate::view::ViewId;

const PAGE_NAME: &str = "Claude in all projects";
/// Cells at least of how a conversation stands, so that a timer moves
/// nothing.
const STANDS: usize = 18;
/// Chars of a first prompt, of a name, and of what is done or asked.
const PROMPT_CHARS: usize = 40;
const NAME_CHARS: usize = 40;
const TEXT_CHARS: usize = 100;
/// How old limits are shown without the time they were told at, in seconds.
const OLD: u64 = 15 * 60;
const SECOND: u64 = 1_000;
/// Before each line of a question unfolded.
const SET_IN: &str = "      ";
/// What a project without a name is called in a message.
const UNNAMED: &str = "another Glyph";

/// Why nothing was stopped.
const CLOSED: &str = "that conversation is closed";
const ENDED: &str = "what it did has ended already";

/// What a key of the page does.
#[derive(Debug, Clone, Copy)]
enum Act {
    Go,
    Unfold,
    Stop,
}

/// The conversations whose questions are unfolded, by editor and id.
type Unfolded = BTreeSet<(Option<String>, u64)>;

/// What is kept for the page.
#[derive(Debug, Default)]
pub(super) struct Board {
    page: Option<DocumentId>,
    /// The other editors are followed.
    watches: bool,
    /// What each of them told last, by what names the editor.
    others: BTreeMap<String, AgentReport>,
    /// What this editor says.
    own: AgentReport,
    /// The agents running, also those editors started.
    terminals: Vec<Terminal>,
    /// The conversations kept, also those open.
    closed: Vec<Closed>,
    /// The list of them asked for last.
    listing: Option<u64>,
    /// What was open in editors when it was.
    open: BTreeSet<String>,
    unfolded: Unfolded,
    shown: Text,
}

impl Board {
    /// How the lines look; the document has none beyond those shown.
    pub(super) fn looks_in(&self, lines: &Range<usize>) -> Vec<AgentLine> {
        let lines = lines.start..lines.end.min(self.shown.rows.len());
        lines
            .map(|line| AgentLine {
                line,
                look: AgentLook::Call,
                tones: self.shown.marked.marks.tones(line),
                code: Vec::new(),
                first: false,
                failed: false,
            })
            .collect()
    }

    /// The editors with what each said, this one without a name.
    fn reports(&self) -> Vec<(Option<&str>, &AgentReport)> {
        let others = self.others.iter();
        let others = others.map(|(name, report)| (Some(name.as_str()), report));
        std::iter::once((None, &self.own)).chain(others).collect()
    }

    /// What the editor said last, `None` being this one.
    fn report_of(&self, editor: Option<&str>) -> Option<&AgentReport> {
        match editor {
            Some(editor) => self.others.get(editor),
            None => Some(&self.own),
        }
    }

    fn conversation(&self, editor: Option<&str>, id: u64) -> Option<&ConversationReport> {
        let open = &self.report_of(editor)?.conversations;
        open.iter().find(|open| open.id == id)
    }

    /// Folds the questions that are no longer asked.
    fn fold_answered(&mut self) {
        let mut unfolded = std::mem::take(&mut self.unfolded);
        unfolded.retain(|(editor, id)| {
            self.conversation(editor.as_deref(), *id)
                .is_some_and(|open| open.whole.is_some())
        });
        self.unfolded = unfolded;
    }
}

/// What a line is of; `editor` is `None` for this one.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Row {
    /// The project of an editor.
    Project { editor: Option<String> },
    Conversation {
        editor: Option<String>,
        id: u64,
        /// 0 is its row, 1 the one below with what the agent does or asks,
        /// then come the lines of its question.
        line: usize,
    },
    /// A project no editor has open.
    Folder(PathBuf),
    /// An agent no editor started, by its process.
    Terminal { process: i32, background: bool },
    /// A closed conversation, by what the agent knows it by.
    Closed(String),
}

impl Row {
    /// Whether both are of one conversation or project.
    fn is_with(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Conversation { editor, id, .. },
                Self::Conversation {
                    editor: of,
                    id: other,
                    ..
                },
            ) => editor == of && id == other,
            _ => self == other,
        }
    }
}

/// The text of the page and what each line of it is.
#[derive(Debug, Default)]
struct Text {
    marked: Marked,
    rows: Vec<Option<Row>>,
}

impl Text {
    fn add<'a>(&mut self, row: Option<Row>, parts: impl IntoIterator<Item = Toned<'a>>) {
        self.marked.add_toned(parts);
        self.rows.push(row);
    }

    fn blank(&mut self) {
        self.add(None, []);
    }

    fn line_of(&self, row: &Row) -> Option<usize> {
        let of = |found: &Option<Row>| found.as_ref().is_some_and(|found| found.is_with(row));
        let exact = self
            .rows
            .iter()
            .position(|found| found.as_ref() == Some(row));
        exact.or_else(|| self.rows.iter().position(of))
    }

    /// Where the line `line` of this text is in `new`: that of the same
    /// conversation, else of the nearest one still there. `None` for a line
    /// of no conversation or project.
    fn follow(&self, new: &Self, line: usize) -> Option<usize> {
        self.rows.get(line)?.as_ref()?;
        let at = |line: usize| new.line_of(self.rows.get(line)?.as_ref()?);
        at(line).or_else(|| {
            (1..self.rows.len())
                .find_map(|away| at(line + away).or_else(|| at(line.checked_sub(away)?)))
        })
    }
}

/// The time the page is written at.
struct Now {
    /// In milliseconds since 1970.
    millis: u64,
    local: ZonedDateTime,
}

impl Now {
    fn read() -> Self {
        Self {
            millis: millis(),
            local: page::today(),
        }
    }

    const fn seconds(&self) -> u64 {
        self.millis / SECOND
    }
}

fn millis() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    u64::try_from(time.unwrap_or_default().as_millis()).unwrap_or(u64::MAX)
}

/// The accounts conversations use, each as the editor told last knows it.
fn accounts<'a>(
    reports: &[(Option<&str>, &'a AgentReport)],
) -> BTreeMap<Account, &'a AccountReport> {
    let used: BTreeSet<&Account> = reports
        .iter()
        .flat_map(|(_, report)| &report.conversations)
        .map(|open| &open.account)
        .collect();
    let mut accounts: BTreeMap<Account, &AccountReport> = BTreeMap::new();
    for account in reports.iter().flat_map(|(_, report)| &report.accounts) {
        if !used.contains(&account.folder) {
            continue;
        }
        let rank = |account: &AccountReport| (account.told, !account.failed);
        let best = accounts.entry(account.folder.clone()).or_insert(account);
        if rank(account) > rank(best) {
            *best = account;
        }
    }
    accounts
}

/// The share used, unless the limit started anew since.
fn used(limit: &LimitReport, now: u64) -> Option<f64> {
    limit
        .used
        .filter(|_| limit.resets.is_none_or(|resets| resets > now))
}

/// A limit in two parts, the share used with its tone and the reset.
fn limit_parts(limit: &LimitReport, old: bool, now: u64) -> (String, Option<AgentTone>, String) {
    let label = match &limit.of {
        LimitSpan::FiveHours => "5h".to_owned(),
        LimitSpan::Week => "week".to_owned(),
        LimitSpan::WeekOf(model) => format!("week {}", name_of(model, NAME_CHARS)),
    };
    let left = limit.resets.map(|resets| resets.saturating_sub(now));
    let Some(share) = used(limit, now) else {
        let reset = if left == Some(0) { " reset" } else { "" };
        return (
            format!("{label}{reset}"),
            Some(AgentTone::Muted),
            String::new(),
        );
    };
    let state = limit.state.map(|state| match state {
        LimitStand::Near => LimitState::Warning,
        LimitStand::Reached => LimitState::Reached,
    });
    let tone = limit_tone(Some(share), state, old);
    let resets = left.map_or_default(|left| format!("  resets in {}", until(left, true)));
    (
        format!("{label} {}", page::percent(share)),
        (tone != AgentTone::Runs).then_some(tone),
        resets,
    )
}

/// Whether the limits were told long ago.
fn is_old(account: &AccountReport, now: u64) -> bool {
    let told = account.told.and_then(|told| u64::try_from(told).ok());
    told.is_some_and(|told| now.saturating_sub(told) >= OLD)
}

fn write_accounts(text: &mut Text, accounts: &BTreeMap<Account, &AccountReport>, now: &Now) {
    let shown = |account: &AccountReport, of: &LimitSpan| {
        let limit = account.limits.iter().find(|limit| limit.of == *of)?;
        let old = account.failed || is_old(account, now.seconds());
        (limit.used.is_some() || limit.resets.is_some())
            .then(|| limit_parts(limit, old, now.seconds()))
    };
    let limits = accounts.values().flat_map(|account| &account.limits);
    let spans: BTreeSet<&LimitSpan> = limits.map(|limit| &limit.of).collect();
    let columns: Vec<(&LimitSpan, usize)> = spans
        .into_iter()
        .filter_map(|of| {
            let cells = accounts.values().filter_map(|account| {
                let (share, _, resets) = shown(account, of)?;
                Some(share.width() + resets.width())
            });
            Some((of, cells.max()?))
        })
        .collect();
    let names = accounts
        .values()
        .map(|account| name_of(&account.name, NAME_CHARS).width());
    let name_cells = names.max().unwrap_or_default();
    for account in accounts.values() {
        let mut parts = vec![(
            padded(&name_of(&account.name, NAME_CHARS), name_cells),
            None,
        )];
        let mut told = false;
        let mut gap = 3;
        for (of, cells) in &columns {
            let Some((share, tone, resets)) = shown(account, of) else {
                gap += cells + 3;
                continue;
            };
            told = true;
            let rest = cells.saturating_sub(share.width() + resets.width());
            parts.push((" ".repeat(gap), None));
            parts.push((share, tone));
            parts.push((resets, Some(AgentTone::Muted)));
            gap = rest + 3;
        }
        let note = match account.note {
            Some(AccountNote::PaidByUse) => Some(("paid by use", AgentTone::Muted)),
            Some(AccountNote::SignedOut) => Some(("not signed in", AgentTone::Asks)),
            None if !told => Some(("limits not known yet", AgentTone::Muted)),
            None => None,
        };
        if let Some((note, tone)) = note {
            parts.push(("   ".to_owned(), None));
            parts.push((note.to_owned(), Some(tone)));
        }
        let at = account.told.and_then(|told| u64::try_from(told).ok());
        if told
            && (account.failed || is_old(account, now.seconds()))
            && let Some(at) = at.and_then(page::local)
        {
            let at = page::clock(&at, &now.local);
            parts.push((format!("   as of {at}"), Some(AgentTone::Muted)));
        }
        text.add(
            None,
            parts.iter().map(|(part, tone)| (part.as_str(), *tone)),
        );
    }
}

/// Cells of the columns of all conversations.
struct Columns {
    stands: usize,
    prompt: usize,
}

fn stands(open: &ConversationReport, now: &Now) -> (String, AgentTone) {
    let worked = open
        .since
        .map(|since| Duration::from_millis(now.millis.saturating_sub(since)));
    open.stands.words(worked)
}

fn prompt(open: &ConversationReport) -> String {
    let first = open.first.as_deref();
    name_of(first.unwrap_or("new conversation"), PROMPT_CHARS)
}

/// The name of its project in a message.
fn project_of(report: &AgentReport) -> String {
    let name = name_of(&report.project, NAME_CHARS);
    if name.is_empty() {
        UNNAMED.to_owned()
    } else {
        name
    }
}

fn needs_user(open: &ConversationReport) -> bool {
    open.stands == Standing::NeedsUser
}

fn write_conversation(
    text: &mut Text,
    editor: Option<&str>,
    open: &ConversationReport,
    account: Option<&str>,
    columns: &Columns,
    now: &Now,
    unfolded: bool,
) {
    let row = |line| {
        Some(Row::Conversation {
            editor: editor.map(str::to_owned),
            id: open.id,
            line,
        })
    };
    let (stands, tone) = stands(open, now);
    let context = open.context;
    let details: Vec<String> = account
        .map(|name| name_of(name, NAME_CHARS))
        .into_iter()
        .chain(open.model.as_deref().map(page::model_name))
        .chain([name_of(&open.mode, NAME_CHARS)])
        .chain(context.map(|share| format!("context {}", page::percent(share))))
        .filter(|part| !part.is_empty())
        .collect();
    let (stands, prompt) = (
        padded(&stands, columns.stands + 2),
        padded(&prompt(open), columns.prompt + 3),
    );
    text.add(
        row(0),
        [
            ("  ", None),
            ("●", Some(tone)),
            (" ", None),
            (&stands, Some(tone)),
            (&prompt, None),
            (&details.join(" · "), Some(AgentTone::Muted)),
        ],
    );
    let doing = match (&open.question, &open.step) {
        (Some(question), _) => {
            let question = name_of(question, TEXT_CHARS);
            Some((format!("asks: {question}"), AgentTone::Asks))
        }
        (None, Some(step)) => Some((name_of(step, TEXT_CHARS), AgentTone::Muted)),
        (None, None) => None,
    };
    let tasks = (open.tasks > 0).then(|| format!("{} in background", open.tasks));
    if doing.is_none() && tasks.is_none() {
        return;
    }
    let between = if doing.is_some() && tasks.is_some() {
        " · "
    } else {
        ""
    };
    let (doing, tone) = doing.unwrap_or((String::new(), AgentTone::Muted));
    let tasks = format!("{between}{}", tasks.unwrap_or_default());
    text.add(
        row(1),
        [
            (SET_IN, None),
            (&doing, Some(tone)),
            (&tasks, Some(AgentTone::Muted)),
        ],
    );
    if let Some(whole) = open.whole.as_ref().filter(|_| unfolded) {
        write_question(text, whole, row);
    }
}

fn write_question(text: &mut Text, whole: &WholeQuestion, row: impl Fn(usize) -> Option<Row>) {
    let question = prose(whole.text.trim_end());
    let mut next = 2;
    for line in question.split('\n') {
        let set_in = if line.is_empty() { "" } else { SET_IN };
        text.add(row(next), [(set_in, None), (line, None)]);
        next += 1;
    }
    if whole.cut {
        let note = "… too long for this page, ret goes to all of it";
        text.add(row(next), [(SET_IN, None), (note, Some(AgentTone::Asks))]);
    }
}

fn first_prompt(terminal: &Terminal) -> String {
    let first = terminal.first.as_deref();
    name_of(first.unwrap_or("no prompt yet"), PROMPT_CHARS)
}

fn write_terminal(text: &mut Text, terminal: &Terminal, columns: &Columns, now: &Now) {
    let (stands, tone) = terminal.words(now.millis);
    let place = if terminal.background {
        "in the background"
    } else {
        "in a terminal"
    };
    text.add(
        Some(Row::Terminal {
            process: terminal.process,
            background: terminal.background,
        }),
        [
            ("  ", None),
            ("●", Some(tone)),
            (" ", None),
            (&padded(&stands, columns.stands + 2), Some(tone)),
            (&padded(&first_prompt(terminal), columns.prompt + 3), None),
            (place, Some(AgentTone::Muted)),
        ],
    );
}

/// The closed conversations, each with its project.
fn write_closed(text: &mut Text, all: &[Placed<'_, Closed>], now: &Now) {
    if all.is_empty() {
        return;
    }
    text.blank();
    text.add(None, [("Earlier", Some(AgentTone::Strong))]);
    let now = now.seconds().cast_signed();
    let rows: Vec<[String; 4]> = all
        .iter()
        .map(|closed| {
            let found = &closed.of.found;
            let twin = all
                .iter()
                .any(|other| other.project == closed.project && other.of.root != closed.of.root);
            let project = if twin { &closed.place } else { &closed.project };
            let files = match found.edited {
                None | Some(0) => String::new(),
                Some(1) => "1 file".to_owned(),
                Some(count) => format!("{count} files"),
            };
            [
                name_of(project, NAME_CHARS),
                name_of(&found.first, PROMPT_CHARS),
                files,
                age(now, found.used),
            ]
        })
        .collect();
    let cells = |column: usize| {
        let cells = rows.iter().map(|row| row[column].width());
        cells.max().unwrap_or_default()
    };
    let gap = |cells: usize| if cells == 0 { 0 } else { cells + 3 };
    let widths = [cells(0) + 3, cells(1) + 3, gap(cells(2))];
    for (closed, [project, first, files, used]) in all.iter().zip(&rows) {
        let lost = if closed.of.found.resumable {
            ""
        } else {
            " · cannot be resumed"
        };
        text.add(
            Some(Row::Closed(closed.of.found.session.clone())),
            [
                ("  ", None),
                (&padded(project, widths[0]), None),
                (&padded(first, widths[1]), None),
                (&padded(files, widths[2]), Some(AgentTone::Muted)),
                (used, Some(AgentTone::Muted)),
                (lost, Some(AgentTone::Muted)),
            ],
        );
    }
}

/// A project with what runs in it; `editor` is the one that has it open.
struct Section<'a> {
    row: Row,
    name: String,
    place: &'a str,
    editor: Option<(Option<&'a str>, &'a AgentReport)>,
    terminals: Vec<&'a Terminal>,
}

/// The projects of the editors and of the agents of none: those that need the
/// user first, then by name.
fn sections<'a>(
    reports: &[(Option<&'a str>, &'a AgentReport)],
    others: &'a Others<'_>,
) -> Vec<Section<'a>> {
    let mut sections: Vec<Section<'a>> = reports
        .iter()
        .map(|&(editor, report)| {
            let name = name_of(&report.project, NAME_CHARS);
            Section {
                row: Row::Project {
                    editor: editor.map(str::to_owned),
                },
                name: if name.is_empty() {
                    "no project".to_owned()
                } else {
                    name
                },
                place: &report.place,
                editor: Some((editor, report)),
                terminals: Vec::new(),
            }
        })
        .collect();
    for placed in &others.terminals {
        let root = &placed.of.root;
        let at = sections.iter().position(|section| match &section.row {
            Row::Folder(folder) => folder == root,
            _ => section
                .editor
                .is_some_and(|(_, report)| report.root.as_ref() == Some(root)),
        });
        if let Some(at) = at {
            sections[at].terminals.push(placed.of);
        } else {
            sections.push(Section {
                row: Row::Folder(root.clone()),
                name: name_of(&placed.project, NAME_CHARS),
                place: &placed.place,
                editor: None,
                terminals: vec![placed.of],
            });
        }
    }
    sections.sort_by_cached_key(|section| {
        let report = section.editor.map(|(_, report)| report);
        (
            !report.is_some_and(|report| report.conversations.iter().any(needs_user)),
            section.name.to_lowercase(),
            section.place.to_owned(),
            section.editor.and_then(|(editor, _)| editor),
        )
    });
    for section in &mut sections {
        section
            .terminals
            .sort_by_key(|terminal| (!terminal.works(), terminal.process));
    }
    sections
}

/// Those that need the user first, then those that work, then the one used
/// last.
fn in_order(report: &AgentReport) -> Vec<&ConversationReport> {
    let mut open: Vec<&ConversationReport> = report.conversations.iter().collect();
    open.sort_by_key(|open| {
        let rank = if needs_user(open) {
            0
        } else if open.stands.works() {
            1
        } else {
            2
        };
        (rank, std::cmp::Reverse(open.used), open.id)
    });
    open
}

fn head(
    reports: &[(Option<&str>, &AgentReport)],
    terminals: &[Placed<'_, Terminal>],
) -> Vec<(String, AgentTone)> {
    let all = || reports.iter().flat_map(|(_, report)| &report.conversations);
    let free = terminals.iter().filter(|placed| placed.of.works()).count();
    let work = all().filter(|open| open.stands.works()).count() + free;
    let need = all().filter(|open| needs_user(open)).count();
    let work = (work > 0).then(|| (format!("{work} work"), AgentTone::Runs));
    let need = (need > 0).then(|| {
        let s = if need == 1 { "s" } else { "" };
        (format!("{need} need{s} you"), AgentTone::Asks)
    });
    work.into_iter().chain(need).collect()
}

fn text_of(
    reports: &[(Option<&str>, &AgentReport)],
    others: &Others<'_>,
    unfolded: &Unfolded,
    now: &Now,
) -> Text {
    let mut text = Text::default();
    let all = || reports.iter().flat_map(|(_, report)| &report.conversations);
    let free = || others.terminals.iter().map(|placed| placed.of);
    let columns = Columns {
        stands: all()
            .map(|open| stands(open, now).0.width())
            .chain(free().map(|terminal| terminal.words(now.millis).0.width()))
            .max()
            .map_or(STANDS, |cells| cells.max(STANDS)),
        prompt: all()
            .map(|open| prompt(open).width())
            .chain(free().map(|terminal| first_prompt(terminal).width()))
            .max()
            .unwrap_or_default(),
    };
    let counts = head(reports, &others.terminals);
    let title = padded(PAGE_NAME, 4 + columns.stands + 2 + columns.prompt + 3);
    let mut parts = vec![(PAGE_NAME, Some(AgentTone::Strong))];
    if !counts.is_empty() {
        parts.push((&title[PAGE_NAME.len()..], None));
    }
    for (n, (count, tone)) in counts.iter().enumerate() {
        if n > 0 {
            parts.push((" · ", Some(AgentTone::Muted)));
        }
        parts.push((count, Some(*tone)));
    }
    text.add(None, parts);
    text.blank();
    let accounts = accounts(reports);
    if !accounts.is_empty() {
        write_accounts(&mut text, &accounts, now);
        text.blank();
    }
    let several = accounts.len() > 1;
    let sections = sections(reports, others);
    for section in &sections {
        let same = sections.iter().filter(|other| other.name == section.name);
        let place = if same.count() > 1 && !section.place.is_empty() {
            format!("  {}", name_of(section.place, TEXT_CHARS))
        } else {
            String::new()
        };
        let open = section
            .editor
            .map_or_default(|(_, report)| in_order(report));
        let none = if open.is_empty() && section.terminals.is_empty() {
            "  no conversation"
        } else {
            ""
        };
        text.add(
            Some(section.row.clone()),
            [
                (section.name.as_str(), Some(AgentTone::Strong)),
                (place.as_str(), Some(AgentTone::Muted)),
                (none, Some(AgentTone::Muted)),
            ],
        );
        let editor = section.editor.and_then(|(editor, _)| editor);
        for open in open {
            let account = accounts.get(&open.account).filter(|_| several);
            let account = account.map(|account| account.name.as_str());
            let unfolded = unfolded.contains(&(editor.map(str::to_owned), open.id));
            write_conversation(&mut text, editor, open, account, &columns, now, unfolded);
        }
        for terminal in &section.terminals {
            write_terminal(&mut text, terminal, &columns, now);
        }
    }
    write_closed(&mut text, &others.closed, now);
    text
}

/// The milliseconds until a time on the page is another one.
fn next_change(
    reports: &[(Option<&str>, &AgentReport)],
    others: &Others<'_>,
    now: u64,
) -> Option<u64> {
    let turns = reports
        .iter()
        .flat_map(|(_, report)| &report.conversations)
        .filter_map(|open| open.since)
        .map(|since| match now.checked_sub(since) {
            Some(passed) => SECOND - passed % SECOND,
            None => since - now + SECOND,
        });
    let (seconds, part) = (now / SECOND, now % SECOND);
    let limits = accounts(reports).into_values().flat_map(|account| {
        let told = account.told.and_then(|told| u64::try_from(told).ok());
        let ages = told.and_then(|told| (told + OLD).checked_sub(seconds));
        let resets = account.limits.iter().filter_map(|limit| limit.resets);
        resets
            .filter_map(|resets| changes_in(resets.saturating_sub(seconds)))
            .chain(ages.filter(|left| *left > 0))
            .collect::<Vec<u64>>()
    });
    let limits = limits.map(|seconds| (seconds * SECOND).saturating_sub(part));
    let terminals = others.terminals.iter();
    let terminals = terminals.filter_map(|placed| placed.of.changes_in(now));
    let closed = others.closed.iter().map(|placed| placed.of.changes_in(now));
    turns.chain(limits).chain(terminals).chain(closed).min()
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn show(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().show_board();
    Ok(())
}

impl Editor {
    /// Goes to the page, opened unless it is.
    fn show_board(&mut self) {
        self.follow_agent_focus();
        let document = match self.agents.board.page {
            Some(page) => page,
            None => self.open_board(),
        };
        self.go_to_page(document);
        self.sync_board();
    }

    fn open_board(&mut self) -> DocumentId {
        let document = self.open_document(Rope::new(), None);
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.read_only = Some(ReadOnly::Generated);
            doc.generated = Some(PAGE_NAME.to_owned());
            doc.agent = Some(AgentPart::Board);
        }
        self.agents.board.page = Some(document);
        self.agents.board.shown = Text::default();
        document
    }

    pub(super) fn board_is_in_view(&self) -> bool {
        let page = self.agents.board.page;
        page.is_some_and(|page| self.views.values().any(|view| view.document == page))
    }

    /// Follows the other editors while the page is in view, and keeps it up
    /// with them and with this one.
    pub(super) fn sync_board(&mut self) {
        let in_view = self.board_is_in_view();
        let board = &mut self.agents.board;
        if board.watches != in_view {
            board.watches = in_view;
            let request = if in_view {
                AgentRequest::WatchEditors
            } else {
                AgentRequest::LeaveEditors
            };
            self.requests.push(Request::Agent(request));
            if in_view {
                let accounts = self.agents.accounts.folders();
                let terminals = AgentRequest::WatchTerminals { accounts };
                self.requests.push(Request::Agent(terminals));
                self.agents.board.open.clear();
                self.list_closed();
            }
        }
        if in_view {
            self.write_board();
            self.list_closed_since();
        }
    }

    fn list_closed(&mut self) {
        let ask = self.agents.next_ask();
        self.agents.board.listing = Some(ask);
        let accounts = self.agents.accounts.folders();
        self.requests
            .push(Request::Agent(AgentRequest::ListClosed { ask, accounts }));
    }

    /// Lists the closed conversations again once one that was open is not.
    fn list_closed_since(&mut self) {
        let board = &self.agents.board;
        let open: BTreeSet<String> = elsewhere::sessions(&board.reports())
            .into_iter()
            .map(str::to_owned)
            .collect();
        let closed = !board.open.is_subset(&open);
        self.agents.board.open = open;
        if closed {
            self.list_closed();
        }
    }

    /// The agents running on this computer.
    pub fn agent_terminals(&mut self, terminals: Vec<Terminal>) {
        if self.agents.board.watches {
            self.agents.board.terminals = terminals;
        }
    }

    /// The answer to `AgentRequest::ListClosed`.
    pub fn agent_earlier(&mut self, ask: u64, result: Result<Vec<Closed>, String>) {
        let board = &mut self.agents.board;
        if board.listing.take_if(|listing| *listing == ask).is_none() {
            return;
        }
        match result {
            Ok(closed) => board.closed = closed,
            Err(message) => {
                self.set_message(format!("cannot list the earlier conversations: {message}"));
            }
        }
    }

    /// What the page shows beside the conversations open in editors.
    fn board_others(&self) -> Others<'_> {
        let board = &self.agents.board;
        let (terminals, closed) =
            elsewhere::not_in_editors(&board.reports(), &board.terminals, &board.closed);
        Others {
            terminals: terminals
                .into_iter()
                .map(|terminal| self.placed(&terminal.root, terminal))
                .collect(),
            closed: closed
                .into_iter()
                .map(|closed| self.placed(&closed.root, closed))
                .collect(),
        }
    }

    /// The editors running besides this one; what others said goes.
    pub fn agent_editors(&mut self, running: &BTreeSet<String>) {
        let others = &mut self.agents.board.others;
        others.retain(|editor, _| running.contains(editor));
    }

    /// What the editor says of its conversations; `None` once it is gone.
    pub fn agent_told(&mut self, editor: &str, report: Option<AgentReport>) {
        let board = &mut self.agents.board;
        match report {
            Some(report) if board.watches => {
                board.others.insert(editor.to_owned(), report);
            }
            Some(_) => {}
            None => {
                board.others.remove(editor);
            }
        }
    }

    /// Brings the page up to what is known and to the time; whether it says
    /// something else now.
    pub(super) fn write_board(&mut self) -> bool {
        let Some(document) = self.agents.board.page else {
            return false;
        };
        let now = self.agents.clock.unwrap_or_else(Instant::now);
        self.agents.board.own = self.agent_report(now);
        self.agents.board.fold_answered();
        let board = &self.agents.board;
        let others = self.board_others();
        let new = text_of(&board.reports(), &others, &board.unfolded, &Now::read());
        let text = new.marked.text.clone();
        let old = std::mem::replace(&mut self.agents.board.shown, new);
        let in_sight: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document && self.cursor_line_shown(view))
            .map(|(&id, _)| id)
            .collect();
        let rows = std::mem::take(&mut self.agents.board.shown);
        let changed = self.write_page(document, &text, |hunks, line| {
            if old.rows.is_empty() {
                return 0;
            }
            old.follow(&rows, line)
                .unwrap_or_else(|| moved_line(hunks, line))
        });
        let recolored = rows.marked.marks != old.marked.marks;
        self.agents.board.shown = rows;
        if changed {
            self.keep_in_sight(&in_sight);
        }
        changed || recolored
    }

    /// Scrolls the views whose cursor left them with its line.
    fn keep_in_sight(&mut self, views: &[ViewId]) {
        for &id in views {
            let shown = self.views.get(&id);
            if shown.is_none_or(|view| self.cursor_line_shown(view)) {
                continue;
            }
            if let Some(window) = self.window_of_view(id) {
                self.in_window(window, |editor| editor.scroll_to_cursor(id));
            }
        }
    }

    /// When a time on the page in view changes next.
    pub(super) fn board_second(&self, now: Instant) -> Option<Instant> {
        if !self.board_is_in_view() {
            return None;
        }
        let left = next_change(&self.agents.board.reports(), &self.board_others(), millis())?;
        Some(now + Duration::from_millis(left))
    }

    /// The page is closed: nobody is followed, what was told is forgotten.
    pub(super) fn board_closed(&mut self, document: DocumentId) {
        let board = &mut self.agents.board;
        if board.page.take_if(|page| *page == document).is_some() {
            board.others.clear();
            board.terminals.clear();
            board.closed.clear();
            board.listing = None;
            board.unfolded.clear();
            board.shown = Text::default();
        }
    }

    /// On the page `ret` goes to the conversation or the project under the
    /// cursor, `tab` shows or hides its question, `x` stops what the agent
    /// does; `None` for other keys and documents.
    pub(super) fn board_key(
        &mut self,
        press: &KeyPress,
        document: DocumentId,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        if self.agents.board.page != Some(document) || self.window.mode != Mode::Normal {
            return None;
        }
        let act = std::iter::once(press.key)
            .chain(press.fallback)
            .filter(|key| key.mods.is_empty())
            .find_map(|key| match key.code {
                KeyCode::Enter => Some(Act::Go),
                KeyCode::Tab => Some(Act::Unfold),
                KeyCode::Char('x') => Some(Act::Stop),
                _ => None,
            })?;
        let line = self.cursor_line(self.window.focused);
        let row = self.agents.board.shown.rows.get(line).cloned().flatten();
        match (act, row) {
            (Act::Go, row) => self.go_to_row(row, now),
            (Act::Unfold, Some(Row::Conversation { editor, id, .. })) => {
                self.unfold_question(editor, id);
            }
            (Act::Stop, Some(Row::Conversation { editor, id, .. })) => {
                self.ask_agent_stop(editor, id);
            }
            (Act::Stop, Some(Row::Terminal { .. })) => {
                self.set_message("no Glyph started this agent, stop it where it runs");
            }
            (Act::Unfold | Act::Stop, _) => {
                self.set_message("no conversation open in an editor is on this line");
            }
        }
        Some(Ok(()))
    }

    fn go_to_row(&mut self, row: Option<Row>, now: Instant) {
        match row {
            None => self.set_message("no conversation or project is on this line"),
            Some(Row::Conversation {
                editor: Some(editor),
                id,
                ..
            }) => self.go_elsewhere(editor, Some(id)),
            Some(Row::Project {
                editor: Some(editor),
            }) => self.go_elsewhere(editor, None),
            Some(Row::Conversation { id, .. }) => {
                self.go_to_agent(id);
                self.open_agent_question(now);
            }
            Some(Row::Project { .. }) => self.set_message("you are in this project"),
            Some(Row::Folder(_)) => self.set_message("no Glyph has this project open"),
            Some(Row::Terminal {
                background: true, ..
            }) => self.set_message("this agent runs in the background, a program uses it"),
            Some(Row::Terminal { .. }) => {
                self.set_message("this conversation is open in a terminal");
            }
            Some(Row::Closed(session)) => self.take_up_closed(session),
        }
    }

    fn go_elsewhere(&mut self, editor: String, conversation: Option<u64>) {
        let report = self.agents.board.report_of(Some(&editor));
        let project = report.map_or_else(|| UNNAMED.to_owned(), project_of);
        self.requests
            .push(Request::Agent(AgentRequest::OpenElsewhere {
                editor,
                conversation,
                project,
            }));
    }

    /// Shows the whole question of the conversation below its row, or hides
    /// it again.
    fn unfold_question(&mut self, editor: Option<String>, id: u64) {
        let open = self.agents.board.conversation(editor.as_deref(), id);
        let why = match open {
            Some(open) if open.whole.is_some() => {
                let unfolded = &mut self.agents.board.unfolded;
                let place = (editor, id);
                if !unfolded.remove(&place) {
                    unfolded.insert(place);
                }
                self.write_board();
                return;
            }
            Some(open) if needs_user(open) => {
                "the question can only be read in its editor, ret goes there"
            }
            _ => "this conversation asks nothing",
        };
        self.set_message(why);
    }

    /// Asks whether to stop what the agent does.
    fn ask_agent_stop(&mut self, editor: Option<String>, id: u64) {
        let board = &self.agents.board;
        let (Some(report), Some(open)) = (
            board.report_of(editor.as_deref()),
            board.conversation(editor.as_deref(), id),
        ) else {
            return;
        };
        if open.turn.is_none() {
            let why = if open.stands.works() {
                "its Glyph is of an earlier version, stop it there".to_owned()
            } else {
                format!("{NAME} is not working there")
            };
            self.set_message(why);
            return;
        }
        let of = match &open.first {
            Some(_) => format!("\"{}\"", prompt(open)),
            None => "the new conversation".to_owned(),
        };
        let question = format!("stop {of} in {}? y yes, n no ", project_of(report));
        let kind = PromptKind::AgentStop {
            editor,
            conversation: id,
        };
        self.open_prompt(Prompt::new(kind, question));
    }

    /// Stops the turn under way now when the answer is yes.
    pub(super) fn answer_agent_stop(&mut self, yes: bool, editor: Option<&str>, id: u64) {
        if !yes {
            return;
        }
        let turn = match editor {
            Some(_) => {
                let open = self.agents.board.conversation(editor, id);
                open.map(|open| open.turn)
            }
            None => self.conversation(id).map(Conversation::turn_to_stop),
        };
        let stopped = match (turn, editor) {
            (None, _) => Err(CLOSED),
            (Some(None), _) => Err(ENDED),
            (Some(Some(turn)), Some(editor)) => {
                self.requests
                    .push(Request::Agent(AgentRequest::StopElsewhere {
                        editor: editor.to_owned(),
                        conversation: id,
                        turn,
                    }));
                Ok(())
            }
            (Some(Some(turn)), None) => self.stop_agent_turn(id, turn),
        };
        if let Err(why) = stopped {
            self.set_message(why);
        }
    }

    /// Stops the turn of the conversation, unless another one is under way.
    ///
    /// # Errors
    ///
    /// Why nothing was stopped.
    pub fn stop_agent_turn(&mut self, conversation: u64, turn: u64) -> Result<(), &'static str> {
        let open = self.conversation(conversation).ok_or(CLOSED)?;
        if open.turn_to_stop() != Some(turn) {
            return Err(ENDED);
        }
        self.in_conversation(conversation, Self::stop_agent);
        Ok(())
    }

    /// Goes on with a closed conversation, here when it is of this project.
    fn take_up_closed(&mut self, session: String) {
        let closed = &self.agents.board.closed;
        let closed = closed.iter().find(|closed| closed.found.session == session);
        let Some(root) = closed.map(|closed| closed.root.clone()) else {
            return;
        };
        if self.agents.board.own.root.as_ref() == Some(&root) {
            self.take_up_agent(session);
        } else {
            self.requests
                .push(Request::Agent(AgentRequest::TakeUp { root, session }));
        }
    }

    /// Whether the conversation is open.
    #[must_use]
    pub fn has_agent(&self, conversation: u64) -> bool {
        self.agents.all().any(|open| open.id == conversation)
    }

    /// Shows the conversation with its prompt in the active window, and opens
    /// what it asks.
    pub fn show_agent_here(&mut self, conversation: u64, now: Instant) {
        self.go_to_agent(conversation);
        self.open_agent_question(now);
    }

    /// Goes to the conversation of another editor that has waited longest, of
    /// what the editors asked with `ask` said; `silent` gave no answer.
    pub fn agent_waiting_elsewhere(
        &mut self,
        ask: u64,
        reports: &[(String, AgentReport)],
        silent: usize,
    ) {
        if self.agents.finding.take_if(|of| *of == ask).is_none() {
            return;
        }
        let longest = reports
            .iter()
            .flat_map(|(editor, report)| {
                let open = report.conversations.iter().filter(|open| needs_user(open));
                open.map(move |open| (open.waits.is_none(), open.waits, editor, open.id, report))
            })
            .min_by_key(|&(unknown, since, editor, id, _)| (unknown, since, editor, id));
        if let Some((.., editor, id, report)) = longest {
            self.requests
                .push(Request::Agent(AgentRequest::OpenElsewhere {
                    editor: editor.clone(),
                    conversation: Some(id),
                    project: project_of(report),
                }));
            return;
        }
        self.set_message(match silent {
            0 => "no conversation waits for you".to_owned(),
            1 => "no conversation waits for you, but one Glyph did not answer".to_owned(),
            n => format!("no conversation waits for you, but {n} Glyphs did not answer"),
        });
    }
}

#[cfg(test)]
mod tests;
