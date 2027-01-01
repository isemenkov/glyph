//! What is known of the limits of each account and of what conversations
//! took: the part of the status line, the warning, and the page. The agent
//! gives the numbers; one that runs is asked, else the binary starts one
//! that is only asked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glyph_agent::{Causes, Event, Extra, LimitState, Limits, Login, PlanUse, Span, Usage, Window};
use glyph_config::KeyCode;
use glyph_core::diff::{self, LineHunk};
use glyph_core::{Rope, Selection};

use super::page::{self, Section, Shown};
use super::plan::line_changes;
use super::{AgentEnd, AgentPart, Conversation, NAME, Process, conversation, list};
use crate::command::Context;
use crate::document::{DocumentId, ReadOnly};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::mode::Mode;
use crate::request::{AgentRequest, Request};
use crate::rows::Top;
use crate::view::ViewId;

const PAGE_NAME: &str = "Claude usage";
/// What the ids of the two requests for usage end with.
const LIMITS: &str = "limits";
const CAUSES: &str = "causes";
/// How long numbers are new enough for going back to the page, or to a
/// conversation with a box that shows them.
const FRESH: Duration = Duration::from_mins(1);
/// Chars of the first prompt in the title of its part.
const TITLE_CHARS: usize = 60;

/// The folder of an account; `None` when not even the one the agent takes
/// by itself is known.
pub(super) type Account = Option<PathBuf>;

#[derive(Debug, Default)]
pub(super) struct Usages {
    known: BTreeMap<Account, Known>,
    page: Option<DocumentId>,
    /// When the numbers on the page were asked for last.
    asked: Option<Instant>,
}

/// What is known of an account.
#[derive(Debug, Default)]
pub(super) struct Known {
    pub(super) plan: Option<String>,
    /// It has no plan with limits.
    pub(super) planless: bool,
    pub(super) windows: Vec<Window>,
    pub(super) extra: Option<Extra>,
    pub(super) login: Option<Login>,
    /// When the windows were told, in seconds since 1970.
    pub(super) at: Option<i64>,
    /// Why the last answer about the limits did not come.
    pub(super) failed: Option<String>,
    pub(super) causes: Option<Causes>,
    /// Who was asked for the limits and has not answered yet.
    waits: Option<Asked>,
    /// When the limits were asked for last.
    asked: Option<Instant>,
    /// The agent that is only asked, until it ended.
    probe: Option<Probe>,
    /// The windows warned about, until they reset.
    warned: BTreeMap<Span, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Probe {
    ask: u64,
    /// It is asked what used the limits too.
    causes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Conversation(u64),
    Probe,
}

impl Known {
    pub(super) const fn waits(&self) -> bool {
        self.waits.is_some()
    }

    pub(super) fn reads_causes(&self) -> bool {
        self.probe.is_some_and(|probe| probe.causes)
    }

    /// Takes an answer for what it says of the account.
    pub(super) fn take(&mut self, usage: PlanUse) {
        self.failed = None;
        match usage {
            PlanUse::Plan(limits) => {
                self.plan = limits.name;
                self.planless = false;
                self.windows = limits.windows;
                self.extra = limits.extra;
                self.at = Some(list::seconds());
            }
            PlanUse::None => {
                self.plan = None;
                self.planless = true;
                self.windows.clear();
                self.extra = None;
                self.at = Some(list::seconds());
            }
            PlanUse::Unknown => self.failed = Some(format!("{NAME} Code did not say")),
        }
    }

    /// Takes the windows told during a turn, others stay.
    fn note(&mut self, limits: &Limits) {
        for window in limits.windows.iter().filter(|told| told.used.is_some()) {
            match self.windows.iter_mut().find(|old| old.span == window.span) {
                Some(old) => *old = window.clone(),
                None => self.windows.push(window.clone()),
            }
            self.planless = false;
            self.at = Some(list::seconds());
        }
    }

    /// The windows that came near their limit since the last warning.
    fn warnings(&mut self, limits: &Limits, now: u64) -> Vec<Window> {
        limits
            .windows
            .iter()
            .filter(|window| window.state == Some(LimitState::Warning))
            .filter(|window| {
                let told = self.warned.get(&window.span);
                let new = told.is_none_or(|resets| *resets <= now);
                if new {
                    let resets = window.resets.unwrap_or(u64::MAX);
                    self.warned.insert(window.span.clone(), resets);
                }
                new
            })
            .cloned()
            .collect()
    }
}

/// The share used of the window, unless it is not known or the window
/// started anew since.
pub(super) fn used(window: &Window, now: u64) -> Option<f64> {
    window
        .used
        .filter(|_| window.resets.is_none_or(|resets| resets > now))
}

fn limit_name(span: &Span) -> String {
    match span {
        Span::FiveHours => "five-hour limit".to_owned(),
        Span::Week => "weekly limit".to_owned(),
        Span::WeekOf(model) => format!("weekly limit of {}", conversation::one_line(model)),
        Span::Other(_) => "usage limit".to_owned(),
    }
}

/// The time now, in seconds since 1970.
pub(super) fn now() -> u64 {
    u64::try_from(list::seconds()).unwrap_or_default()
}

/// The line of `line` once the `hunks` changed the text: a changed one keeps
/// its place among those that replaced it.
pub(super) fn moved_line(hunks: &[LineHunk], line: usize) -> usize {
    let mut moved = line;
    for hunk in hunks {
        if line < hunk.base.start {
            break;
        }
        if line < hunk.base.end {
            let last = hunk.current.len().saturating_sub(1);
            return hunk.current.start + (line - hunk.base.start).min(last);
        }
        moved = hunk.current.end + (line - hunk.base.end);
    }
    moved
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn show(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().show_usage(now);
    Ok(())
}

impl Editor {
    /// The account as what is known is kept by.
    pub(super) fn usage_account(&self, folder: Option<&Path>) -> Account {
        folder
            .or(self.agents.accounts.own.as_deref())
            .map(Path::to_path_buf)
    }

    /// The accounts something is known of and those of the conversations.
    pub(super) fn accounts_known(&self) -> BTreeMap<Account, Option<&Known>> {
        let used = self.agents.all().map(|open| {
            let account = self.usage_account(open.account.as_deref());
            (account, None)
        });
        let known = self.agents.usages.known.iter();
        used.chain(known.map(|(account, known)| (account.clone(), Some(known))))
            .collect()
    }

    /// What is known of the account of a conversation.
    pub(super) fn known_of(&self, open: &Conversation) -> Option<&Known> {
        let account = self.usage_account(open.account.as_deref());
        self.agents.usages.known.get(&account)
    }

    /// What the status line of the prompt says of the limits and the
    /// context, the part to leave out first at the end.
    pub(super) fn usage_status(&self, open: &Conversation) -> Vec<String> {
        let now = now();
        let known = self.known_of(open);
        let windows = known.map_or(&[][..], |known| &known.windows);
        let part = |span: &Span, name: &str| {
            let window = windows.iter().find(|window| window.span == *span)?;
            Some(format!("{name} {}", page::percent(used(window, now)?)))
        };
        let context = open.context.as_ref().and_then(|context| context.share);
        [
            part(&Span::FiveHours, "5h"),
            part(&Span::Week, "week"),
            context.map(|share| format!("context {}", page::percent(share))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The limits as told during a turn of the current conversation; says
    /// once of each window that it is nearly used up.
    pub(super) fn note_limits(&mut self, limits: &Limits) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let account = self.usage_account(open.account.as_deref());
        let name = self
            .account_shown(open.account.as_deref())
            .map_or_default(|name| format!(" of {name}"));
        let known = self.agents.usages.known.entry(account).or_default();
        known.note(limits);
        let warnings: Vec<String> = known
            .warnings(limits, now())
            .iter()
            .map(|window| {
                let limit = limit_name(&window.span);
                let near = match window.used {
                    Some(used) => format!("{} of the {limit}{name} is used", page::percent(used)),
                    None => format!("the {limit}{name} is near"),
                };
                let resets = window.resets.and_then(page::local).map_or_default(|at| {
                    format!(", it resets {}", page::clock(&at, &page::today()))
                });
                format!("{near}{resets}")
            })
            .collect();
        if !warnings.is_empty() {
            self.set_message(warnings.join("; "));
        }
    }

    /// An answer of the agent of the current conversation.
    pub(super) fn agent_usage(&mut self, usage: Result<Usage, String>) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let id = open.id;
        let folder = open.account.clone();
        if let Ok(Usage {
            taken: Some(taken), ..
        }) = &usage
        {
            open.taken = Some(taken.clone());
        }
        let account = self.usage_account(folder.as_deref());
        let known = self.agents.usages.known.entry(account).or_default();
        if known.waits == Some(Asked::Conversation(id)) {
            known.waits = None;
        }
        match usage {
            Ok(usage) => known.take(usage.plan),
            Err(why) => known.failed = Some(conversation::one_line(&why)),
        }
        if known.planless && known.login.is_none() {
            self.ask_agent(id, glyph_agent::login(LIMITS));
        }
    }

    /// What the agent of the current conversation signs in with.
    pub(super) fn agent_login(&mut self, login: Option<Login>) {
        if let Some(open) = &self.agents.open {
            let account = self.usage_account(open.account.as_deref());
            self.agents.usages.known.entry(account).or_default().login = login;
        }
    }

    /// The turn of the current conversation is over: its numbers changed.
    /// The price and the tokens come with those of the limits.
    pub(super) fn ask_usage_after_turn(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let (id, folder) = (open.id, open.account.clone());
        self.ask_agent(id, glyph_agent::context(&id.to_string()));
        if self.usage_is_in_view() {
            self.agents.usages.asked = self.agents.clock;
        }
        self.ask_limits_of(id, folder.as_deref());
    }

    /// Asks for the limits of the conversations whose box came into view,
    /// unless they are new enough or an answer is due.
    pub(super) fn ask_for_status_boxes(&mut self) {
        for id in self.new_status_boxes() {
            let Some(open) = self.conversation(id) else {
                continue;
            };
            let account = self.usage_account(open.account.as_deref());
            let now = self.agents.clock.unwrap_or_else(Instant::now);
            let known = self.agents.usages.known.get(&account);
            let known = known.is_some_and(|known| {
                let fresh = |asked| now.saturating_duration_since(asked) < FRESH;
                known.waits() || known.probe.is_some() || known.asked.is_some_and(fresh)
            });
            if known {
                continue;
            }
            match self.asked_for(&account) {
                Some((id, folder)) => self.ask_limits_of(id, folder.as_deref()),
                None => self.start_probe(account, true, false),
            }
        }
    }

    fn ask_limits_of(&mut self, conversation: u64, folder: Option<&Path>) {
        let account = self.usage_account(folder);
        let now = self.agents.clock.unwrap_or_else(Instant::now);
        let known = self.agents.usages.known.entry(account).or_default();
        known.waits = Some(Asked::Conversation(conversation));
        known.asked = Some(now);
        self.ask_agent(conversation, glyph_agent::usage(LIMITS, false));
    }

    /// Asks the agent something that starts no turn.
    pub(super) fn ask_agent(&mut self, conversation: u64, message: Vec<u8>) {
        self.requests.push(Request::Agent(AgentRequest::Ask {
            conversation,
            message,
        }));
    }

    /// The agent of the current conversation is gone and answers nothing
    /// more.
    pub(super) fn usage_agent_gone(&mut self) {
        let asked = Some(Asked::Conversation(self.agents.current()));
        for known in self.agents.usages.known.values_mut() {
            if known.waits == asked {
                known.waits = None;
                known.failed = Some(format!("{NAME} ended"));
            }
        }
    }

    /// Goes to the page, opened unless it is.
    pub(super) fn show_usage(&mut self, now: Instant) {
        self.follow_agent_focus();
        let old = self.agents.usages.page;
        let document = old.unwrap_or_else(|| self.open_usage_page());
        self.go_to_page(document);
        let fresh = self
            .agents
            .usages
            .asked
            .is_some_and(|asked| now.saturating_duration_since(asked) < FRESH);
        if old.is_none() || !fresh {
            self.refresh_usage(now);
        }
        self.sync_usage_page();
    }

    /// Shows a page of no conversation where it is in view, else in place of
    /// the focused view or of the conversation above the prompt.
    pub(super) fn go_to_page(&mut self, document: DocumentId) {
        let focused = self.window.focused;
        if let Some(view) = self.view_here(document) {
            self.focus(view).ok();
        } else if let Some(pair) = self.window.layout.pair_of(focused) {
            self.focus(pair.upper).ok();
        }
        self.set_mode(Mode::Normal);
        self.show_document(document).ok();
    }

    fn open_usage_page(&mut self) -> DocumentId {
        let text = Rope::from_str(&self.usage_text());
        let document = self.open_document(text, None);
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.read_only = Some(ReadOnly::Generated);
            doc.generated = Some(PAGE_NAME.to_owned());
            doc.agent = Some(AgentPart::Usage);
        }
        self.pick_language(document);
        self.agents.usages.page = Some(document);
        document
    }

    /// `r` on the page asks again; `None` for other keys and documents.
    pub(super) fn usage_key(
        &mut self,
        press: &KeyPress,
        document: DocumentId,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        let again = std::iter::once(press.key)
            .chain(press.fallback)
            .any(|key| key.code == KeyCode::Char('r') && key.mods.is_empty());
        if self.agents.usages.page != Some(document) || self.window.mode != Mode::Normal || !again {
            return None;
        }
        self.refresh_usage(now);
        Some(Ok(()))
    }

    /// The accounts on the page: those named, else the one the agent takes
    /// by itself, and those of the conversations open.
    fn usage_accounts(&self) -> Vec<Account> {
        let mut accounts: Vec<Account> = self
            .agents
            .accounts
            .folders()
            .into_iter()
            .map(Some)
            .collect();
        if accounts.is_empty() {
            accounts.push(self.usage_account(None));
        }
        for open in self.agents.all() {
            let account = self.usage_account(open.account.as_deref());
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
        accounts
    }

    /// The conversation whose agent runs with the account, the current one
    /// if it does.
    fn asked_for(&self, account: &Account) -> Option<(u64, Account)> {
        self.agents
            .all()
            .filter(|open| open.process != Process::None)
            .find(|open| self.usage_account(open.account.as_deref()) == *account)
            .map(|open| (open.id, open.account.clone()))
    }

    /// Asks for all numbers on the page.
    fn refresh_usage(&mut self, now: Instant) {
        self.agents.usages.asked = Some(now);
        let current = self
            .agents
            .open
            .as_ref()
            .filter(|open| open.process != Process::None)
            .map(|open| open.id);
        if let Some(id) = current {
            self.ask_agent(id, glyph_agent::context(&id.to_string()));
        }
        for account in self.usage_accounts() {
            let runs = self.asked_for(&account);
            if let Some((id, folder)) = &runs {
                self.ask_limits_of(*id, folder.as_deref());
            }
            let known = self.agents.usages.known.entry(account.clone()).or_default();
            match known.probe {
                Some(probe) if probe.causes => continue,
                Some(Probe { ask, .. }) => {
                    known.probe = None;
                    self.requests
                        .push(Request::Agent(AgentRequest::EndUsage { ask }));
                }
                None => {}
            }
            self.start_probe(account, runs.is_none(), true);
        }
    }

    /// Starts an agent that is only asked: for the login, and if wanted for
    /// the limits and for what used them.
    fn start_probe(&mut self, account: Account, limits: bool, causes: bool) {
        let ask = self.agents.next_ask();
        let now = self.agents.clock.unwrap_or_else(Instant::now);
        let known = self.agents.usages.known.entry(account.clone()).or_default();
        known.probe = Some(Probe { ask, causes });
        let mut first = vec![glyph_agent::login(LIMITS)];
        if limits {
            known.waits = Some(Asked::Probe);
            known.asked = Some(now);
            first.push(glyph_agent::usage(LIMITS, false));
        }
        let accounts = &self.agents.accounts;
        let own = accounts.own == account;
        let named = accounts
            .folders()
            .iter()
            .any(|of| Some(of) == account.as_ref());
        self.requests.push(Request::Agent(AgentRequest::AskUsage {
            ask,
            account: account.filter(|_| named || !own),
            first,
            last: causes.then(|| glyph_agent::usage(CAUSES, true)),
        }));
    }

    fn probed(&mut self, ask: u64) -> Option<&mut Known> {
        let known = &mut self.agents.usages.known;
        known
            .values_mut()
            .find(|known| known.probe.is_some_and(|probe| probe.ask == ask))
    }

    /// What the agent said that `AgentRequest::AskUsage` started.
    pub fn agent_usage_events(&mut self, ask: u64, events: Vec<Event>) {
        let Some(known) = self.probed(ask) else {
            return;
        };
        for event in events {
            match event {
                Event::Login { login, .. } => known.login = login.ok(),
                Event::Usage { id, usage } => {
                    let limits = id == LIMITS;
                    if limits {
                        known.waits = None;
                    }
                    match usage {
                        Ok(usage) => {
                            if !limits {
                                known.causes = usage.causes;
                            }
                            if limits || usage.plan != PlanUse::Unknown {
                                known.take(usage.plan);
                            }
                        }
                        Err(why) if limits => known.failed = Some(conversation::one_line(&why)),
                        Err(_) => known.causes = None,
                    }
                }
                _ => {}
            }
        }
    }

    /// That agent ended; `end` says why unless it answered everything.
    pub fn agent_usage_over(&mut self, ask: u64, end: Option<AgentEnd>) {
        let Some(known) = self.probed(ask) else {
            return;
        };
        let causes = known.reads_causes();
        known.probe = None;
        let Some(end) = end else {
            return;
        };
        if causes {
            known.causes = None;
        }
        if known
            .waits
            .take_if(|waits| *waits == Asked::Probe)
            .is_some()
        {
            known.failed = Some(match end {
                AgentEnd::Missing => {
                    "claude was not found: install Claude Code, or put its folder in PATH"
                        .to_owned()
                }
                AgentEnd::NotStarted(why) => {
                    format!("claude did not start: {}", conversation::one_line(&why))
                }
                AgentEnd::Ended { reason, stderr } => {
                    let last = stderr.last().map_or_default(|line| format!(", {line}"));
                    conversation::one_line(&format!("{reason}{last}"))
                }
            });
        }
    }

    fn usage_is_in_view(&self) -> bool {
        let page = self.agents.usages.page;
        page.is_some_and(|page| self.views.values().any(|view| view.document == page))
    }

    /// Brings the page up to what is known while it is in view.
    pub(super) fn sync_usage_page(&mut self) {
        let Some(page) = self.agents.usages.page.filter(|_| self.usage_is_in_view()) else {
            return;
        };
        let text = self.usage_text();
        self.write_page(page, &text, moved_line);
    }

    fn usage_text(&self) -> String {
        let accounts = self.usage_accounts();
        let several = accounts.len() > 1;
        let empty = Known::default();
        let sections: Vec<Section<'_>> = accounts
            .iter()
            .map(|account| Section {
                name: several
                    .then(|| self.account_name(account.as_deref()))
                    .flatten(),
                sign_in: self.sign_in_command(account.as_deref()),
                known: self.agents.usages.known.get(account).unwrap_or(&empty),
            })
            .collect();
        let shown = self
            .agents
            .open
            .as_ref()
            .filter(|open| open.first.is_some())
            .map(|open| {
                let account = self.usage_account(open.account.as_deref());
                let known = self.agents.usages.known.get(&account);
                Shown {
                    title: conversation::name_of(
                        open.first.as_deref().unwrap_or_default(),
                        TITLE_CHARS,
                    ),
                    taken: open.taken.as_ref(),
                    context: open.context.as_ref(),
                    by_plan: known.is_some_and(|known| {
                        known.plan.is_some() && known.extra.as_ref().is_none_or(|extra| !extra.on)
                    }),
                }
            });
        page::text(&sections, shown.as_ref(), &page::today())
    }

    /// Puts `text` on the page; each view stays on the lines it shows, its
    /// cursor on the line `follow` gives for the one it was on. Whether the
    /// text is another one.
    pub(super) fn write_page(
        &mut self,
        document: DocumentId,
        text: &str,
        follow: impl Fn(&[LineHunk], usize) -> usize,
    ) -> bool {
        let Some(doc) = self.documents.get_mut(&document) else {
            return false;
        };
        let (old, new) = (doc.rope.clone(), Rope::from_str(text));
        if old == new {
            return false;
        }
        let hunks = diff::lines(&old, &new);
        let Some(changes) = line_changes(&old, &new) else {
            debug_assert!(false, "a change outside the page");
            return false;
        };
        doc.change_generated(&changes);
        self.map_spots(document, &changes);
        let shown: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| id)
            .collect();
        for id in shown {
            let Some(view) = self.views.get_mut(&id) else {
                continue;
            };
            let range = view.selection.primary();
            view.selection = if view.selection.len() == 1 && range.to() - range.from() <= 1 {
                let at = range.from().min(old.len_chars());
                let line = old.char_to_line(at);
                let column = at - old.line_to_char(line);
                let moved = follow(&hunks, line).min(new.len_lines() - 1);
                let last = new.line(moved).len_chars().saturating_sub(1);
                Selection::point(new.line_to_char(moved) + column.min(last))
            } else {
                view.selection.map(&changes)
            };
            let top = moved_line(&hunks, view.top.line).min(new.len_lines() - 1);
            if top != view.top.line {
                view.top = Top::line(top);
            }
            view.expansions = None;
            if let Some(window) = self.window_of_view(id) {
                self.in_window(window, |editor| editor.settle_view(id));
            }
        }
        true
    }

    /// The page is closed: what was only asked for it ends, and answers do
    /// not bring it back. A box in view that waited for them asks again.
    pub(super) fn usage_page_closed(&mut self, document: DocumentId) {
        let usages = &mut self.agents.usages;
        if usages.page.take_if(|page| *page == document).is_none() {
            return;
        }
        usages.asked = None;
        for known in usages.known.values_mut() {
            let Some(Probe { ask, .. }) = known.probe.take_if(|probe| probe.causes) else {
                continue;
            };
            self.requests
                .push(Request::Agent(AgentRequest::EndUsage { ask }));
            let waited = known.waits.take_if(|waits| *waits == Asked::Probe);
            if waited.is_some() {
                known.asked = None;
                self.agents.boxes.forget();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_place_through_changes() {
        let old = Rope::from_str("a\nb\nc\nd\ne\n");
        let new = Rope::from_str("x\na\nB\nC\nd\n");
        let hunks = diff::lines(&old, &new);
        let moved: Vec<usize> = (0..5).map(|line| moved_line(&hunks, line)).collect();
        assert_eq!(moved[..4], [1, 2, 3, 4]);
        assert!(moved[4] <= 5);
    }

    #[test]
    fn a_window_is_warned_about_once_until_it_resets() {
        let limits = |state, resets| Limits {
            state,
            windows: vec![Window {
                span: Span::Week,
                used: Some(0.8),
                resets: Some(resets),
                state: Some(state),
            }],
            extra: false,
        };
        let mut known = Known::default();
        let mut count = |state, resets, now| known.warnings(&limits(state, resets), now).len();
        assert_eq!(count(LimitState::Allowed, 100, 1), 0);
        assert_eq!(count(LimitState::Warning, 100, 2), 1);
        assert_eq!(count(LimitState::Allowed, 100, 3), 0);
        assert_eq!(count(LimitState::Warning, 101, 4), 0);
        assert_eq!(count(LimitState::Warning, 200, 100), 1);
        assert_eq!(count(LimitState::Warning, 200, 101), 0);
    }
}
