//! The page with the conversations of all running editors: what each editor
//! told last, the text of it, and going to a conversation.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glyph_agent::LimitState;
use glyph_config::KeyCode;
use glyph_core::Rope;
use jiff::ZonedDateTime;
use unicode_width::UnicodeWidthStr;

use super::conversation::name_of;
use super::look::{AgentLine, AgentLook, AgentTone, Marked, Toned};
use super::report::{
    AccountNote, AccountReport, AgentReport, ConversationReport, LimitReport, LimitSpan,
    LimitStand, Standing,
};
use super::status_box::{changes_in, limit_tone, padded, until};
use super::usage::{Account, moved_line};
use super::{AgentPart, page};
use crate::command::Context;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::mode::Mode;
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
}

/// What a line is of; `editor` is `None` for this one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    editor: Option<String>,
    /// `None` for the row of the project.
    conversation: Option<u64>,
    /// It is the one below, with what the agent does or asks.
    below: bool,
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
        let of = |found: &Option<Row>| {
            found.as_ref().is_some_and(|found| {
                found.editor == row.editor && found.conversation == row.conversation
            })
        };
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
) {
    let row = |below| {
        Some(Row {
            editor: editor.map(str::to_owned),
            conversation: Some(open.id),
            below,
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
        row(false),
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
        row(true),
        [
            ("      ", None),
            (&doing, Some(tone)),
            (&tasks, Some(AgentTone::Muted)),
        ],
    );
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

fn head(reports: &[(Option<&str>, &AgentReport)]) -> Vec<(String, AgentTone)> {
    let all = || reports.iter().flat_map(|(_, report)| &report.conversations);
    let work = all().filter(|open| open.stands.works()).count();
    let need = all().filter(|open| needs_user(open)).count();
    let work = (work > 0).then(|| (format!("{work} work"), AgentTone::Runs));
    let need = (need > 0).then(|| {
        let s = if need == 1 { "s" } else { "" };
        (format!("{need} need{s} you"), AgentTone::Asks)
    });
    work.into_iter().chain(need).collect()
}

fn text_of(reports: &[(Option<&str>, &AgentReport)], now: &Now) -> Text {
    let mut text = Text::default();
    let all = || reports.iter().flat_map(|(_, report)| &report.conversations);
    let columns = Columns {
        stands: all()
            .map(|open| stands(open, now).0.width())
            .max()
            .map_or(STANDS, |cells| cells.max(STANDS)),
        prompt: all()
            .map(|open| prompt(open).width())
            .max()
            .unwrap_or_default(),
    };
    let counts = head(reports);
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
    let name = |report: &AgentReport| {
        let name = name_of(&report.project, NAME_CHARS);
        if name.is_empty() {
            "no project".to_owned()
        } else {
            name
        }
    };
    let mut ordered: Vec<_> = reports.to_vec();
    ordered.sort_by_cached_key(|(editor, report)| {
        (
            !report.conversations.iter().any(needs_user),
            name(report).to_lowercase(),
            report.place.clone(),
            editor.map(str::to_owned),
        )
    });
    for (editor, report) in &ordered {
        let project = name(report);
        let same = ordered.iter().filter(|(_, other)| name(other) == project);
        let place = if same.count() > 1 && !report.place.is_empty() {
            format!("  {}", name_of(&report.place, TEXT_CHARS))
        } else {
            String::new()
        };
        let none = if report.conversations.is_empty() {
            "  no conversation"
        } else {
            ""
        };
        text.add(
            Some(Row {
                editor: editor.map(str::to_owned),
                conversation: None,
                below: false,
            }),
            [
                (project.as_str(), Some(AgentTone::Strong)),
                (place.as_str(), Some(AgentTone::Muted)),
                (none, Some(AgentTone::Muted)),
            ],
        );
        for open in in_order(report) {
            let account = accounts.get(&open.account).filter(|_| several);
            let account = account.map(|account| account.name.as_str());
            write_conversation(&mut text, *editor, open, account, &columns, now);
        }
    }
    text
}

/// The milliseconds until a time on the page is another one.
fn next_change(reports: &[(Option<&str>, &AgentReport)], now: u64) -> Option<u64> {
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
    turns.chain(limits).min()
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
        }
        if in_view {
            self.write_board();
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
        let board = &self.agents.board;
        let new = text_of(&board.reports(), &Now::read());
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
        let left = next_change(&self.agents.board.reports(), millis())?;
        Some(now + Duration::from_millis(left))
    }

    /// The page is closed: nobody is followed, what was told is forgotten.
    pub(super) fn board_closed(&mut self, document: DocumentId) {
        let board = &mut self.agents.board;
        if board.page.take_if(|page| *page == document).is_some() {
            board.others.clear();
            board.shown = Text::default();
        }
    }

    /// `ret` on the page goes to the conversation or the project under the
    /// cursor; `None` for other keys and documents.
    pub(super) fn board_key(
        &mut self,
        press: &KeyPress,
        document: DocumentId,
    ) -> Option<Result<(), EditorError>> {
        let goes = std::iter::once(press.key)
            .chain(press.fallback)
            .any(|key| key.code == KeyCode::Enter && key.mods.is_empty());
        if self.agents.board.page != Some(document) || self.window.mode != Mode::Normal || !goes {
            return None;
        }
        let line = self.cursor_line(self.window.focused);
        let row = self.agents.board.shown.rows.get(line).cloned().flatten();
        match row {
            None => self.set_message("no conversation or project is on this line"),
            Some(Row {
                editor: Some(editor),
                conversation,
                ..
            }) => self
                .requests
                .push(Request::Agent(AgentRequest::OpenElsewhere {
                    editor,
                    conversation,
                })),
            Some(Row {
                conversation: Some(id),
                ..
            }) => self.go_to_agent(id),
            Some(_) => self.set_message("you are in this project"),
        }
        Some(Ok(()))
    }

    /// Whether the conversation is open.
    #[must_use]
    pub fn has_agent(&self, conversation: u64) -> bool {
        self.agents.all().any(|open| open.id == conversation)
    }

    /// Shows the conversation with its prompt in the active window.
    pub fn show_agent_here(&mut self, conversation: u64) {
        self.go_to_agent(conversation);
    }
}

#[cfg(test)]
mod tests;
