//! The box over a conversation: how the agent stands, its account, model and
//! mode, and what is left of the limits and of the context.

use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glyph_agent::{FailureKind, LimitState, Login, Span, Window};
use unicode_width::UnicodeWidthStr;

use super::box_text::cut;
use super::conversation::Key;
use super::look::AgentTone;
use super::progress::{self, Over};
use super::report::Standing;
use super::tasks_box::AgentTasksBox;
use super::usage::{self, Known, used};
use super::{AgentPart, Conversation, State, page};
use crate::command::Context;
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::view::{View, ViewId};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// Below it the time until a reset is a timer.
const TIMER: u64 = 30 * MINUTE;
const BAR: usize = 12;
/// Cells before the values, more with a longer name.
const LABEL: usize = 8;
const PERCENT: usize = 4;
/// Cells of `6 days, 23 hours` and of `23h 59m`.
const LONG_TIME: usize = 16;
const SHORT_TIME: usize = 7;
/// Cells of the name of a model with a limit of its own.
const MODEL: usize = 12;
/// Cells beside the text and between the box and the scrollbar.
const AROUND: usize = 4;
/// Cells of a box with everything.
pub(super) const WIDE: usize = LABEL + PERCENT + 1 + BAR + 1 + LONG_TIME;
const WARNS: f64 = 0.75;
const FULL: f64 = 0.9;

/// What the box over a view of a conversation shows.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentStatusBox {
    pub rows: Vec<AgentStatusRow>,
    /// The cells of the longest row there can be.
    pub cells: usize,
    /// Nothing was left out for want of room.
    pub whole: bool,
}

/// A row of it, each text in a tone or in the text color.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentStatusRow {
    pub left: String,
    pub left_tone: Option<AgentTone>,
    /// Ends at the right edge.
    pub right: String,
    pub right_tone: Option<AgentTone>,
    /// A dot in the first cell, which `left` keeps free.
    pub dot: Option<AgentTone>,
    /// A bar over cells `left` keeps free.
    pub bar: Option<AgentStatusBar>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentStatusBar {
    /// Its first cell and how many it takes.
    pub cell: usize,
    pub cells: usize,
    /// How much of it is filled, from 0 to 1.
    pub share: f64,
    pub tone: AgentTone,
}

/// What is kept about the boxes of all conversations.
#[derive(Debug, Default)]
pub(super) struct Boxes {
    /// What the command chose for this run, over the setting.
    on: Option<bool>,
    /// The same for the box with the tasks.
    pub(super) tasks_on: Option<bool>,
    /// The conversations whose box is in view, their limits asked for.
    asked: BTreeSet<u64>,
    /// The boxes as last told to be drawn.
    told: Vec<(ViewId, Option<AgentStatusBox>, Option<AgentTasksBox>)>,
}

impl Boxes {
    /// Has the limits for the boxes in view asked for again.
    pub(super) fn forget(&mut self) {
        self.asked.clear();
    }
}

/// How much of the box there is room for, from all to the least.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Whole,
    /// Without the row of the model.
    Bars,
    /// With short times and no bars.
    Short,
    /// The status and the limit used most.
    Row,
}

/// A row about a limit or the context.
#[derive(Debug)]
struct Gauge {
    label: String,
    share: Option<f64>,
    resets: Option<u64>,
    tone: AgentTone,
    /// The numbers may be old.
    old: bool,
}

impl Gauge {
    fn new(label: String, share: Option<f64>, state: Option<LimitState>, old: bool) -> Self {
        Self {
            label,
            share,
            resets: None,
            tone: limit_tone(share, state, old),
            old,
        }
    }

    fn percent(&self) -> String {
        self.share.map_or_default(page::percent)
    }

    fn row(&self, form: Form, label: usize, now: u64) -> AgentStatusRow {
        let bars = form != Form::Short;
        let room = if bars { BAR + 1 } else { 0 };
        let muted = self.old.then_some(AgentTone::Muted);
        AgentStatusRow {
            left: format!(
                "{}{:room$}{:>PERCENT$}",
                padded(&self.label, label),
                "",
                self.percent()
            ),
            left_tone: muted,
            right: self
                .resets
                .map_or_default(|resets| until(resets.saturating_sub(now), bars)),
            right_tone: Some(AgentTone::Muted),
            dot: None,
            bar: bars.then_some(AgentStatusBar {
                cell: label,
                cells: BAR,
                share: self.share.unwrap_or_default().clamp(0.0, 1.0),
                tone: self.tone,
            }),
        }
    }
}

/// The tone of a limit by its share used and how it stands.
pub(super) fn limit_tone(share: Option<f64>, state: Option<LimitState>, old: bool) -> AgentTone {
    match (share, state) {
        _ if old => AgentTone::Muted,
        (_, Some(LimitState::Reached)) => AgentTone::Failed,
        (Some(share), _) if share >= FULL => AgentTone::Failed,
        (_, Some(LimitState::Warning)) => AgentTone::Asks,
        (Some(share), _) if share >= WARNS => AgentTone::Asks,
        _ => AgentTone::Runs,
    }
}

pub(super) fn padded(text: &str, cells: usize) -> String {
    format!("{text}{:1$}", "", cells.saturating_sub(text.width()))
}

/// Whether a box of `cells` leaves enough of the view's width free.
pub(super) const fn is_narrow_enough(cells: usize, view: &View) -> bool {
    4 * (cells + AROUND) <= 3 * view.width
}

fn counted(count: u64, one: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {one}{s}")
}

/// The time `left` in seconds until a reset, in words or `short`.
pub(super) fn until(left: u64, words: bool) -> String {
    let (days, hours, minutes) = (left / DAY, left % DAY / HOUR, left % HOUR / MINUTE);
    let (most, rest) = match left {
        0 => return "reset".to_owned(),
        1..TIMER => return progress::clock(Duration::from_secs(left)),
        TIMER..HOUR if words => return format!("{minutes} min"),
        TIMER..HOUR => return format!("{minutes}m"),
        HOUR..DAY if words => (
            counted(hours, "hour"),
            (minutes > 0).then(|| format!("{minutes} min")),
        ),
        HOUR..DAY => (
            format!("{hours}h"),
            (minutes > 0).then(|| format!("{minutes}m")),
        ),
        _ if words => (
            counted(days, "day"),
            (hours > 0).then(|| counted(hours, "hour")),
        ),
        _ => (format!("{days}d"), (hours > 0).then(|| format!("{hours}h"))),
    };
    let between = if words { ", " } else { " " };
    rest.map_or_else(|| most.clone(), |rest| format!("{most}{between}{rest}"))
}

/// The seconds until `until` says something else; `None` past the reset.
pub(super) fn changes_in(left: u64) -> Option<u64> {
    match left {
        0 => None,
        1..TIMER => Some(1),
        TIMER..DAY => Some(left % MINUTE + 1),
        _ => Some(left % HOUR + 1),
    }
}

/// Whether the limit for `name` alone is one of the model `id`.
fn is_of_model(name: &str, id: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let (wanted, model) = (words(name), words(id));
    !wanted.is_empty() && wanted.iter().all(|word| model.contains(word))
}

impl Conversation {
    pub(super) fn standing(&self) -> Standing {
        if self.waits_for_user() {
            return Standing::NeedsUser;
        }
        if self.resumes.is_some() {
            return Standing::ReadsEarlier;
        }
        if self.lost {
            return Standing::Lost;
        }
        match (self.state, self.progress.last()) {
            (State::Working, _) => Standing::Works,
            (State::Stopping, _) => Standing::Stopping,
            (State::Failed, _) if self.failure == Some(FailureKind::Limit) => {
                Standing::LimitReached
            }
            (State::Failed, _) | (_, Some((Over::Failed | Over::Gone, _))) => Standing::Failed,
            (_, Some((Over::Done, took))) => Standing::Done {
                seconds: took.as_secs(),
            },
            (_, Some((Over::Stopped, _))) => Standing::Stopped,
            (_, None) => Standing::Ready,
        }
    }

    /// The limits that hold for it, then its context.
    fn gauges(&self, known: Option<&Known>, now: u64) -> Vec<Gauge> {
        let old = known.is_some_and(|known| known.failed.is_some());
        let label = |span: &Span| match (span, &self.model) {
            (Span::FiveHours, _) => Some("5h".to_owned()),
            (Span::Week, _) => Some("week".to_owned()),
            (Span::WeekOf(name), Some(model)) if is_of_model(name, model) => {
                let name = super::conversation::one_line(name);
                Some(format!("week {}", cut(&name, MODEL)))
            }
            (Span::WeekOf(_) | Span::Other(_), _) => None,
        };
        let windows = known.map_or(&[][..], |known| &known.windows);
        let mut windows: Vec<(&Window, String)> = windows
            .iter()
            .filter(|window| window.used.is_some() || window.resets.is_some())
            .filter_map(|window| Some((window, label(&window.span)?)))
            .collect();
        windows.sort_by(|a, b| a.0.span.cmp(&b.0.span));
        let context = self.context.as_ref().and_then(|context| context.share);
        let context =
            context.map(|share| Gauge::new("context".to_owned(), Some(share), None, false));
        windows
            .into_iter()
            .map(|(window, label)| {
                let share = used(window, now);
                let state = window.state.filter(|_| share.is_some());
                Gauge {
                    resets: window.resets,
                    ..Gauge::new(label, share, state, old)
                }
            })
            .chain(context)
            .collect()
    }

    /// The chars of what waits for the user; all of them for the question
    /// whether to trust the folder.
    fn questions_at(&self, chars: usize) -> Vec<std::ops::Range<usize>> {
        if self.state == State::Untrusted {
            return std::iter::once(0..chars).collect();
        }
        self.questions
            .iter()
            .filter_map(|asked| self.transcript.place(&Key::Question(asked.id.clone())))
            .collect()
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn toggle(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    let on = !editor.agent_status_on();
    editor.agents.boxes.on = Some(on);
    editor.set_message(if on {
        "agent status shown"
    } else {
        "agent status hidden"
    });
    Ok(())
}

impl Editor {
    /// Whether conversations have a box with the status of the agent: as set,
    /// until `toggle_agent_status` says otherwise for this run.
    #[must_use]
    pub fn agent_status_on(&self) -> bool {
        self.agents
            .boxes
            .on
            .unwrap_or_else(|| self.settings.agent_status())
    }

    pub const fn set_agent_status(&mut self, on: bool) {
        self.settings.set_agent_status(on);
    }

    /// The box over the top right corner of the view: half a row below its
    /// top, its rows with a quarter of a row above and below them. `None`
    /// for a view of something else, without room, and while it would cover
    /// a question that waits.
    #[must_use]
    pub fn agent_status_box(&self, view: ViewId) -> Option<AgentStatusBox> {
        let (open, view) = self.boxed(view)?;
        let (form, shown) = self.box_in(open, view)?;
        debug_assert_eq!(form == Form::Whole, shown.whole);
        Some(shown)
    }

    /// The conversation the view shows, if it is to have a box.
    fn boxed(&self, view: ViewId) -> Option<(&Conversation, &View)> {
        self.agent_status_on().then(|| self.conversation_in(view))?
    }

    /// The conversation the view shows.
    pub(super) fn conversation_in(&self, view: ViewId) -> Option<(&Conversation, &View)> {
        let view = self.views.get(&view)?;
        let part = self.documents.get(&view.document)?.agent;
        if part != Some(AgentPart::Conversation) {
            return None;
        }
        let open = self
            .agents
            .all()
            .find(|open| open.document == view.document)?;
        Some((open, view))
    }

    /// The status box of the view, if it has one.
    pub(super) fn status_box_over(&self, view: ViewId) -> Option<AgentStatusBox> {
        let (open, view) = self.boxed(view)?;
        Some(self.box_in(open, view)?.1)
    }

    fn box_in(&self, open: &Conversation, view: &View) -> Option<(Form, AgentStatusBox)> {
        let now = usage::now();
        let (form, shown) = [Form::Whole, Form::Bars, Form::Short, Form::Row]
            .into_iter()
            .map(|form| (form, self.box_as(open, form, now, false)))
            .find(|(_, shown)| {
                is_narrow_enough(shown.cells, view) && 2 * (shown.rows.len() + 1) <= view.height
            })?;
        if self.covers_question(open, view, shown.rows.len()) {
            return None;
        }
        let counts = form == Form::Whole
            && open.progress.working_tasks() > 0
            && self.tasks_box_in(open, view, Some(&shown)).is_none();
        if counts {
            return Some((form, self.box_as(open, form, now, true)));
        }
        Some((form, shown))
    }

    /// Whether a box of `rows` rows reaches over one of a question. With its
    /// edges it is one row higher; gaps between the rows of the view only
    /// move them down, away from it.
    pub(super) fn covers_question(&self, open: &Conversation, view: &View, rows: usize) -> bool {
        let Some(layout) = self.layout_of(view) else {
            return false;
        };
        let top = layout.clamp(view.top);
        let last = layout.forward(top, rows);
        open.questions_at(layout.text().len_chars())
            .into_iter()
            .any(|at| {
                let end = at.end.saturating_sub(1).max(at.start);
                layout.row_of_pos(at.start) <= last && layout.row_of_pos(end) >= top
            })
    }

    /// The box in this form, with how many tasks there are in the background
    /// if it `counts` them.
    fn box_as(&self, open: &Conversation, form: Form, now: u64, counts: bool) -> AgentStatusBox {
        let known = self.known_of(open);
        let gauges = open.gauges(known, now);
        let worked = self.agents.clock;
        let worked = worked.and_then(|now| open.progress.turn_time(now));
        let (stands, tone) = open.standing().words(worked);
        let mut first = AgentStatusRow {
            left: format!("  {stands}"),
            left_tone: Some(tone),
            dot: Some(tone),
            ..AgentStatusRow::default()
        };
        if form == Form::Row {
            let most = gauges
                .iter()
                .filter(|gauge| gauge.label != "context")
                .filter_map(|gauge| Some((gauge, gauge.share?)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            let mut cells = first.left.width();
            if let Some((gauge, _)) = most {
                first.right = format!("{} {}", gauge.label, gauge.percent());
                first.right_tone = (gauge.tone != AgentTone::Runs).then_some(gauge.tone);
                cells += 2 + first.right.width();
            }
            return AgentStatusBox {
                rows: vec![first],
                cells,
                whole: false,
            };
        }
        let labels = gauges.iter().map(|gauge| gauge.label.width() + 1);
        let label = labels.max().unwrap_or_default().max(LABEL);
        let cells = label
            + PERCENT
            + 1
            + if form == Form::Short {
                SHORT_TIME
            } else {
                BAR + 1 + LONG_TIME
            };
        first.left = cut(&first.left, cells);
        let room = cells.saturating_sub(first.left.width() + 2);
        if form != Form::Short
            && room > 0
            && let Some(account) = self.account_shown(open.account.as_deref())
        {
            first.right = cut(&account, room);
        }
        let mut rows = vec![first];
        if form == Form::Whole {
            let tasks = counts.then(|| format!("{} in background", open.progress.working_tasks()));
            let parts: Vec<String> = open
                .model
                .as_deref()
                .map(page::model_name)
                .into_iter()
                .chain([open.mode_shown()])
                .chain(tasks)
                .collect();
            rows.push(AgentStatusRow {
                left: cut(&parts.join(" · "), cells),
                ..AgentStatusRow::default()
            });
        }
        let unlimited = known.filter(|known| known.planless);
        let says = match unlimited.and_then(|known| known.login) {
            Some(Login::Paid) => Some(("paid by use", AgentTone::Muted)),
            Some(Login::None) => Some(("not signed in", AgentTone::Asks)),
            _ => None,
        };
        rows.extend(says.map(|(text, tone)| AgentStatusRow {
            left: text.to_owned(),
            left_tone: Some(tone),
            ..AgentStatusRow::default()
        }));
        rows.extend(gauges.iter().map(|gauge| gauge.row(form, label, now)));
        AgentStatusBox {
            rows,
            cells,
            whole: form == Form::Whole,
        }
    }

    /// Whether the active window shows the conversation `document` with a
    /// whole box.
    pub(super) fn whole_box_is_shown(&self, document: DocumentId) -> bool {
        self.agent_status_on()
            && self.window.layout.leaves().into_iter().any(|view| {
                self.shows(view, document)
                    && self.agent_status_box(view).is_some_and(|shown| shown.whole)
            })
    }

    pub(super) fn has_status_boxes(&self) -> bool {
        self.views.keys().any(|&view| self.boxed(view).is_some())
    }

    /// The conversations whose box came into view since the last call; one
    /// whose folder is not trusted yet does once it is.
    pub(super) fn new_status_boxes(&mut self) -> Vec<u64> {
        let shown: BTreeSet<u64> = self
            .views
            .keys()
            .filter_map(|&view| self.boxed(view))
            .filter(|(open, _)| open.state != State::Untrusted)
            .map(|(open, _)| open.id)
            .collect();
        let before = std::mem::replace(&mut self.agents.boxes.asked, shown);
        let asked = self.agents.boxes.asked.iter();
        asked.filter(|id| !before.contains(id)).copied().collect()
    }

    /// Whether a box says something else than at the last call.
    pub(super) fn agent_boxes_changed(&mut self) -> bool {
        let shown: Vec<_> = self
            .views
            .keys()
            .map(|&view| {
                let status = self.agent_status_box(view);
                (view, status, self.agent_tasks_box(view))
            })
            .filter(|(_, status, tasks)| status.is_some() || tasks.is_some())
            .collect();
        let changed = shown != self.agents.boxes.told;
        self.agents.boxes.told = shown;
        changed
    }

    /// When a time in a box changes next.
    pub(super) fn status_boxes_second(&self, now: Instant) -> Option<Instant> {
        let clock = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let wall = clock.as_secs();
        // Resets come at whole seconds of the system's clock.
        let part = Duration::from_nanos(clock.subsec_nanos().into());
        self.views
            .keys()
            .filter_map(|&view| {
                let (open, view) = self.boxed(view)?;
                let (form, _) = self.box_in(open, view)?;
                let works = open.state == State::Working && !open.waits_for_user();
                let turn = works.then(|| open.progress.turn_second(now)).flatten();
                let resets = open.gauges(self.known_of(open), wall);
                let resets = resets
                    .iter()
                    .filter_map(|gauge| {
                        let left = gauge.resets?.saturating_sub(wall);
                        if form == Form::Row {
                            (left > 0).then_some(left)
                        } else {
                            changes_in(left)
                        }
                    })
                    .min()
                    .map(|seconds| now + Duration::from_secs(seconds).saturating_sub(part));
                turn.into_iter().chain(resets).min()
            })
            .min()
    }

    /// A press on the box: goes to the page with usage and limits.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn click_agent_status(&mut self, view: ViewId, now: Instant) -> Result<bool, EditorError> {
        if !self.click_status(view)? {
            return Ok(false);
        }
        self.show_usage(now);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_until_a_reset_in_words_and_short() {
        for (left, words, short) in [
            (6 * DAY + 23 * HOUR, "6 days, 23 hours", "6d 23h"),
            (2 * DAY, "2 days", "2d"),
            (DAY + HOUR, "1 day, 1 hour", "1d 1h"),
            (DAY + HOUR - 1, "1 day", "1d"),
            (DAY, "1 day", "1d"),
            (DAY - 1, "23 hours, 59 min", "23h 59m"),
            (2 * HOUR + 10 * MINUTE, "2 hours, 10 min", "2h 10m"),
            (HOUR + MINUTE, "1 hour, 1 min", "1h 1m"),
            (HOUR, "1 hour", "1h"),
            (HOUR - 1, "59 min", "59m"),
            (TIMER, "30 min", "30m"),
            (TIMER - 1, "29:59", "29:59"),
            (24 * MINUTE + 10, "24:10", "24:10"),
            (1, "0:01", "0:01"),
            (0, "reset", "reset"),
        ] {
            assert_eq!(until(left, true), words, "{left}");
            assert_eq!(until(left, false), short, "{left}");
            assert!(until(left, true).width() <= LONG_TIME);
            assert!(until(left, false).width() <= SHORT_TIME);
        }
    }

    #[test]
    fn a_time_says_the_same_until_it_changes() {
        for left in [
            1,
            59,
            TIMER - 1,
            TIMER,
            TIMER + 59,
            HOUR,
            HOUR + 61,
            DAY - 1,
            DAY,
            DAY + 1,
            DAY + HOUR - 1,
            3 * DAY + 5 * HOUR + 17,
        ] {
            let after = changes_in(left).unwrap_or_default();
            for passed in 1..after {
                assert_eq!(until(left - passed, true), until(left, true), "{left}");
            }
            assert_ne!(until(left - after, true), until(left, true), "{left}");
        }
        assert_eq!(changes_in(0), None);
    }

    #[test]
    fn a_limit_is_of_the_model_it_names() {
        for (name, id, is) in [
            ("Opus", "claude-opus-5-6", true),
            ("Opus 5.6", "claude-opus-5-6", true),
            ("Sonnet", "claude-opus-5-6", false),
            ("Opus 4", "claude-opus-5-6", false),
            ("", "claude-opus-5-6", false),
        ] {
            assert_eq!(is_of_model(name, id), is, "{name}");
        }
    }

    #[test]
    fn a_bar_warns_from_three_quarters_on() {
        let tone = |share, state, old| Gauge::new(String::new(), Some(share), state, old).tone;
        assert_eq!(tone(0.74, None, false), AgentTone::Runs);
        assert_eq!(tone(0.75, None, false), AgentTone::Asks);
        assert_eq!(tone(0.9, None, false), AgentTone::Failed);
        assert_eq!(tone(0.2, Some(LimitState::Warning), false), AgentTone::Asks);
        assert_eq!(
            tone(0.95, Some(LimitState::Warning), false),
            AgentTone::Failed
        );
        assert_eq!(tone(0.95, None, true), AgentTone::Muted);
    }
}
