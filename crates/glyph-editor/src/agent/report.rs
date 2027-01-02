//! What an editor says of its conversations and accounts, for the page with
//! those of all running editors. Times are points in time, so that nothing
//! is said anew only because time passes.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glyph_agent::{LimitState, Login, Span, Window};
use serde::{Deserialize, Serialize};

use super::conversation::{self, Key, name_of, one_line};
use super::progress::clock;
use super::usage::Known;
use super::{Asks, Conversation, State};
use crate::agent::look::AgentTone;
use crate::editor::Editor;
use crate::path_text;

/// Chars of a first prompt and of what an agent does or asks.
const TEXT_CHARS: usize = 200;
/// Bytes of one whole question, and of those of all conversations together:
/// a report is one line, which the reader takes only up to a length.
const WHOLE_BYTES: usize = 64 << 10;
const ALL_BYTES: usize = 4 * WHOLE_BYTES;
/// How far the clocks may move apart before they are compared anew: the
/// system's was set, or the computer slept.
const DRIFT: Duration = Duration::from_secs(2);

/// What one editor says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentReport {
    /// The name of its project; empty without one.
    pub project: String,
    /// The project's folder as shown, with the host of a remote one.
    pub place: String,
    /// That folder; `None` without one and for one on another computer.
    #[serde(default, with = "path_text::optional")]
    pub root: Option<PathBuf>,
    /// The id of its process, which tells the agents it started.
    #[serde(default)]
    pub process: Option<u32>,
    pub accounts: Vec<AccountReport>,
    pub conversations: Vec<ConversationReport>,
}

/// An account as an editor knows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountReport {
    /// Its config folder, which tells it from others.
    #[serde(with = "path_text::optional")]
    pub folder: Option<PathBuf>,
    pub name: String,
    pub limits: Vec<LimitReport>,
    /// What there is to say in place of limits.
    pub note: Option<AccountNote>,
    /// When the limits were told, in seconds since 1970.
    pub told: Option<i64>,
    /// The last question about them got no answer.
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccountNote {
    PaidByUse,
    SignedOut,
}

/// The limit of one span of time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitReport {
    pub of: LimitSpan,
    /// From 0 to 1.
    pub used: Option<f64>,
    /// In seconds since 1970.
    pub resets: Option<u64>,
    pub state: Option<LimitStand>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LimitSpan {
    FiveHours,
    Week,
    /// A week of one model alone.
    WeekOf(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LimitStand {
    Near,
    Reached,
}

/// One conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationReport {
    /// What its editor knows it by.
    pub id: u64,
    /// What the agent knows it by, once it said so.
    #[serde(default)]
    pub session: Option<String>,
    /// Its first prompt, cut; `None` before there is one.
    pub first: Option<String>,
    /// The config folder of its account.
    #[serde(with = "path_text::optional")]
    pub account: Option<PathBuf>,
    pub model: Option<String>,
    pub mode: String,
    /// How full its context is, from 0 to 1.
    pub context: Option<f64>,
    /// When it was last used, in seconds since 1970.
    pub used: i64,
    pub stands: Standing,
    /// When its turn began, in milliseconds since 1970, later by the time
    /// the user was waited for.
    pub since: Option<u64>,
    /// What waits for the user.
    pub question: Option<String>,
    /// The same as the conversation shows it.
    #[serde(default)]
    pub whole: Option<WholeQuestion>,
    /// Since when it waits, in milliseconds since 1970.
    #[serde(default)]
    pub waits: Option<u64>,
    /// Which turn is under way, counted from 1.
    #[serde(default)]
    pub turn: Option<u64>,
    /// What it does now.
    pub step: Option<String>,
    /// How many tasks work in the background.
    pub tasks: usize,
}

/// A question with all a yes to it allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WholeQuestion {
    pub text: String,
    /// Its end is left out.
    pub cut: bool,
}

impl WholeQuestion {
    /// `text` in at most `bytes`.
    fn of(mut text: String, bytes: usize) -> Self {
        let cut = text.len() > bytes;
        text.truncate(text.floor_char_boundary(bytes));
        Self { text, cut }
    }
}

/// How a conversation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    NeedsUser,
    ReadsEarlier,
    Lost,
    Works,
    Stopping,
    LimitReached,
    Failed,
    Done { seconds: u64 },
    Stopped,
    Ready,
}

impl Standing {
    /// In a word or two, with the time a turn under way took so far.
    pub(super) fn words(self, worked: Option<Duration>) -> (String, AgentTone) {
        let (text, tone) = match self {
            Self::NeedsUser => ("needs you", AgentTone::Asks),
            Self::ReadsEarlier => ("reads the earlier text", AgentTone::Muted),
            Self::Lost => ("cannot be resumed", AgentTone::Failed),
            Self::Works => {
                let time = worked.map_or_default(|time| format!(" {}", clock(time)));
                return (format!("working{time}"), AgentTone::Runs);
            }
            Self::Stopping => ("stopping", AgentTone::Muted),
            Self::LimitReached => ("limit reached", AgentTone::Failed),
            Self::Failed => ("failed", AgentTone::Failed),
            Self::Done { seconds: 0 } => ("done", AgentTone::Done),
            Self::Done { seconds } => {
                let time = clock(Duration::from_secs(seconds));
                return (format!("done in {time}"), AgentTone::Done);
            }
            Self::Stopped => ("stopped", AgentTone::Muted),
            Self::Ready => ("ready", AgentTone::Muted),
        };
        (text.to_owned(), tone)
    }

    pub(super) const fn works(self) -> bool {
        matches!(self, Self::Works | Self::Stopping)
    }
}

impl LimitReport {
    fn of(window: &Window) -> Option<Self> {
        let of = match &window.span {
            Span::FiveHours => LimitSpan::FiveHours,
            Span::Week => LimitSpan::Week,
            Span::WeekOf(model) => LimitSpan::WeekOf(one_line(model)),
            Span::Other(_) => return None,
        };
        Some(Self {
            of,
            used: window.used.filter(|used| used.is_finite()),
            resets: window.resets,
            state: match window.state {
                Some(LimitState::Warning) => Some(LimitStand::Near),
                Some(LimitState::Reached) => Some(LimitStand::Reached),
                Some(LimitState::Allowed) | None => None,
            },
        })
    }
}

/// One moment by both clocks. Kept, it tells the same point in time of the
/// system's clock for the same moment each time.
#[derive(Debug, Clone, Copy)]
pub(super) struct Anchor {
    at: Instant,
    since_epoch: Duration,
}

impl Anchor {
    /// `kept` unless the clocks moved apart since.
    fn hold(kept: Option<Self>, now: Instant) -> Self {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        kept.filter(|kept| kept.time_of(now).abs_diff(since_epoch) <= DRIFT)
            .unwrap_or(Self {
                at: now,
                since_epoch,
            })
    }

    fn time_of(self, moment: Instant) -> Duration {
        let later = moment.saturating_duration_since(self.at);
        let earlier = self.at.saturating_duration_since(moment);
        (self.since_epoch + later).saturating_sub(earlier)
    }

    fn millis_of(self, moment: Instant) -> u64 {
        u64::try_from(self.time_of(moment).as_millis()).unwrap_or(u64::MAX)
    }
}

fn account(folder: Option<PathBuf>, name: String, known: Option<&Known>) -> AccountReport {
    let note = known
        .filter(|known| known.planless)
        .and_then(|known| match known.login {
            Some(Login::Paid) => Some(AccountNote::PaidByUse),
            Some(Login::None) => Some(AccountNote::SignedOut),
            _ => None,
        });
    AccountReport {
        folder,
        name,
        limits: known.map_or_default(|known| {
            let windows = known.windows.iter();
            windows.filter_map(LimitReport::of).collect()
        }),
        note,
        told: known.and_then(|known| known.at),
        failed: known.is_some_and(|known| known.failed.is_some()),
    }
}

impl Conversation {
    /// What waits for the user, on one line.
    fn question_in_short(&self) -> Option<String> {
        if self.state == State::Untrusted {
            return Some("whether to start in this folder".to_owned());
        }
        let asked = self.questions.front()?;
        let text = match &asked.kind {
            Asks::Leave => self.progress.wanted(&asked.call),
            Asks::Plan => Some("accept its plan".to_owned()),
            Asks::Choice(choosing) => choosing.text().map(one_line),
        };
        let text = text.unwrap_or_else(|| asked.deed.clone());
        Some(name_of(&text, TEXT_CHARS))
    }

    /// What waits for the user, as the conversation shows it, with the plan
    /// it is about; `trust` asks whether to start in a folder.
    fn question_in_full(&self, trust: impl FnOnce(&Path) -> String) -> Option<String> {
        if self.state == State::Untrusted {
            return Some(trust(&self.root));
        }
        let asked = self.questions.front()?;
        let key = Key::Question(asked.id.clone());
        let text = self.transcript.content(&key)?;
        Some(match (&asked.kind, self.plans.text()) {
            (Asks::Plan, Some(plan)) => format!("{text}\n\n{plan}"),
            _ => text.to_owned(),
        })
    }

    fn report(&self, account: Option<PathBuf>, anchor: Anchor) -> ConversationReport {
        let stands = self.standing();
        let works = stands == Standing::Works;
        ConversationReport {
            id: self.id,
            session: self.session.clone(),
            first: self
                .first
                .as_deref()
                .map(|first| name_of(first, TEXT_CHARS)),
            account,
            model: self.model.clone(),
            mode: self.mode_shown(),
            context: self
                .context
                .as_ref()
                .and_then(|context| context.share)
                .filter(|share| share.is_finite()),
            used: self.used,
            stands,
            since: self
                .progress
                .turn_since()
                .filter(|_| works)
                .map(|since| anchor.millis_of(since)),
            question: self.question_in_short(),
            whole: None,
            waits: self
                .waits_since()
                .filter(|_| self.waits_for_user())
                .map(|since| anchor.millis_of(since)),
            turn: self.turn_to_stop(),
            step: self
                .turn_step(None)
                .filter(|_| works)
                .map(|doing| doing.without_time(TEXT_CHARS)),
            tasks: self.progress.working_tasks(),
        }
    }
}

impl Editor {
    /// What this editor says of its conversations at `now`; the same again
    /// until one of them changes.
    pub fn agent_report(&mut self, now: Instant) -> AgentReport {
        let anchor = Anchor::hold(self.agents.anchor, now);
        self.agents.anchor = Some(anchor);
        let root = self.project_root();
        let place = if root.as_os_str().is_empty() {
            String::new()
        } else {
            let host = self.remote().map(|remote| format!("{}:", remote.host));
            format!("{}{}", host.unwrap_or_default(), self.root_label(root))
        };
        let here = self.remote().is_none() && !root.as_os_str().is_empty();
        let root = here.then(|| root.to_path_buf());
        let accounts = self.accounts_known().into_iter().map(|(folder, known)| {
            let name = self.account_name(folder.as_deref()).unwrap_or_default();
            account(folder, name, known)
        });
        let mut left = ALL_BYTES;
        let conversations = self.agents.all().map(|open| {
            let whole = open.question_in_full(|root| self.trust_text(root));
            let whole = whole.map(|text| WholeQuestion::of(text, left.min(WHOLE_BYTES)));
            left -= whole.as_ref().map_or(0, |whole| whole.text.len());
            ConversationReport {
                whole,
                ..open.report(self.usage_account(open.account.as_deref()), anchor)
            }
        });
        AgentReport {
            project: conversation::one_line(&self.project_name().unwrap_or_else(|| place.clone())),
            accounts: accounts.collect(),
            conversations: conversations.collect(),
            place: conversation::one_line(&place),
            root,
            process: Some(std::process::id()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_the_same_point_in_time_each_time() {
        let start = Instant::now();
        let first = Anchor::hold(None, start);
        let again = Anchor::hold(Some(first), Instant::now());
        let moment = start + Duration::from_millis(1234);
        assert_eq!(first.millis_of(moment), again.millis_of(moment));
        assert_eq!(first.millis_of(moment) - first.millis_of(start), 1234);
    }

    #[test]
    fn clocks_that_moved_apart_are_compared_anew() {
        let now = Instant::now();
        let first = Anchor::hold(None, now);
        let set = Anchor {
            since_epoch: first.since_epoch.saturating_sub(Duration::from_hours(1)),
            ..first
        };
        let again = Anchor::hold(Some(set), now);
        assert!(again.time_of(now) >= first.time_of(now));
    }

    #[test]
    fn a_report_is_the_same_after_json() {
        let report = AgentReport {
            project: "glyph".to_owned(),
            place: "~/glyph".to_owned(),
            root: Some(PathBuf::from("/h/glyph")),
            process: Some(7),
            accounts: vec![AccountReport {
                folder: Some(PathBuf::from("/h/ä")),
                name: "work".to_owned(),
                limits: vec![LimitReport {
                    of: LimitSpan::WeekOf("Opus".to_owned()),
                    used: Some(0.3),
                    resets: Some(9),
                    state: Some(LimitStand::Near),
                }],
                note: Some(AccountNote::PaidByUse),
                told: Some(5),
                failed: true,
            }],
            conversations: vec![ConversationReport {
                id: 3,
                session: Some("s".to_owned()),
                first: Some("a \"quoted\" prompt".to_owned()),
                account: None,
                model: None,
                mode: "auto".to_owned(),
                context: None,
                used: 7,
                stands: Standing::Done { seconds: 61 },
                since: None,
                question: None,
                whole: Some(WholeQuestion {
                    text: "a\n\"b\"".to_owned(),
                    cut: true,
                }),
                waits: Some(8),
                turn: Some(2),
                step: None,
                tasks: 1,
            }],
        };
        let text = serde_json::to_string(&report).unwrap_or_else(|err| panic!("{err}"));
        assert!(!text.contains('\n'));
        let read: AgentReport = serde_json::from_str(&text).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(read, report);
    }

    #[test]
    fn a_question_is_cut_between_chars() {
        let of = |text: &str, bytes| WholeQuestion::of(text.to_owned(), bytes);
        let question = |text: &str, cut| WholeQuestion {
            text: text.to_owned(),
            cut,
        };
        assert_eq!(of("aä", 3), question("aä", false));
        assert_eq!(of("aä", 2), question("a", true));
        assert_eq!(of("aä", 0), question("", true));
    }

    #[test]
    fn a_report_without_what_came_later_is_read() {
        let text = r#"{"project":"p","place":"~/p","accounts":[],"conversations":[]}"#;
        let read: AgentReport = serde_json::from_str(text).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!((read.root, read.process), (None, None));
    }

    #[test]
    fn how_a_conversation_stands_in_words() {
        let words = |stands: Standing, time| stands.words(time).0;
        let minute = Some(Duration::from_secs(72));
        assert_eq!(words(Standing::Works, minute), "working 1:12");
        assert_eq!(words(Standing::Works, None), "working");
        assert_eq!(words(Standing::Done { seconds: 160 }, None), "done in 2:40");
        assert_eq!(words(Standing::Done { seconds: 0 }, None), "done");
        assert_eq!(words(Standing::Ready, minute), "ready");
    }
}
