//! What the agent does now, for how long, and what came of each call: the
//! rows of the conversation and what is kept to show under them. Nothing
//! here reads the clock.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_agent::{Action, Changes, Question, Step, TakenBack, Tool, ToolCall, ToolResult};
use glyph_config::Languages;
use glyph_core::Selection;

use self::tasks::{Ended, Tasks};
pub(super) use self::tasks::{RunningTask, TaskStand, ToldTask, second_after};
use super::changes;
use super::code::Around;
use super::conversation::{self, Key};
use super::look::{AgentBox, AgentLook, AgentTone, Marked};
use super::tasks::ListedTasks;
use super::{Asked, Conversation, Follows, State};
use crate::cursor::cursor_position;
use crate::editor::Editor;
use crate::picker::PickerKind;
use crate::view::ViewId;

mod tasks;

/// Bytes kept of what the calls of a conversation were given and gave
/// back.
const KEPT: usize = 16 << 20;
/// Lines shown without asking of what a command gave back, of one that
/// failed, and the chars of each.
const TAIL: usize = 5;
const FAILED_TAIL: usize = 10;
const TAIL_CHARS: usize = 400;
/// Chars of what a call is for in the status line.
pub(super) const STATUS_CHARS: usize = 40;
const SECOND: Duration = Duration::from_secs(1);
const SAVES: &str = "saves the project's state";

/// How a call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stand {
    /// Waits for the user's answer.
    Asks,
    Runs,
    Done,
    Failed,
    Stopped,
    /// Goes on without the agent waiting for it.
    Background,
    /// Nobody knows how it ended.
    Unknown,
    /// Nothing but what the user answered is known.
    Unsaid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    Allowed,
    Refused(Option<String>),
    /// The question was taken back.
    Unanswered,
}

/// Whether the agent took a call back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Back {
    No,
    /// It ran or may have run, so its row stays.
    Marked,
    /// It changed nothing and has no row.
    Dropped,
}

/// Something a call gave back or did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held<T> {
    /// Nothing yet, or nothing that is told.
    Nothing,
    /// Ready to be shown.
    Kept(T),
    /// It made room for newer ones.
    GivenUp,
}

/// A call, for its row and what is shown under it.
#[derive(Debug)]
struct Call {
    id: String,
    /// `None` once it was given up for newer ones.
    action: Option<Action>,
    /// What it is for, as its row says it, and the lines it changes there.
    label: String,
    counts: String,
    /// What it is for, as the status line says it.
    name: String,
    /// The call of the helper agent it is one of.
    parent: Option<String>,
    /// Why the agent asked for it, and the path that was about.
    reason: Option<String>,
    about: Option<String>,
    verdict: Option<Verdict>,
    stand: Stand,
    back: Back,
    background: bool,
    /// How it ended in the background.
    ended: Option<Ended>,
    since: Option<Instant>,
    took: Duration,
    /// Those the helper agent it started made.
    calls: usize,
    /// Why it failed, for a call other than a command.
    why: String,
    output: Held<String>,
    /// The end of what a command gave back.
    tail: Option<String>,
    changes: Held<Changes>,
    /// How much it changed, unless its label says so.
    changed: Option<String>,
    /// What is shown of the changes without asking.
    few: Marked,
    shown: bool,
}

impl Call {
    fn new(id: String, action: Action, root: &Path, parent: Option<&str>) -> Self {
        let background = matches!(
            action,
            Action::Command {
                background: true,
                ..
            }
        );
        let (label, counts) = conversation::label_parts(&action, root, true);
        Self {
            id,
            label,
            counts,
            name: conversation::label(&action, root, false),
            action: Some(action),
            parent: parent.map(ToOwned::to_owned),
            reason: None,
            about: None,
            verdict: None,
            stand: Stand::Unsaid,
            back: Back::No,
            background,
            ended: None,
            since: None,
            took: Duration::ZERO,
            calls: 0,
            why: String::new(),
            output: Held::Nothing,
            tail: None,
            changes: Held::Nothing,
            changed: None,
            few: Marked::default(),
            shown: false,
        }
    }

    /// Whether it may have changed something.
    fn acts(&self) -> bool {
        !matches!(self.action, Some(Action::Read { .. }))
    }

    /// Marks an earlier call as one without a known end.
    fn lose(&mut self) {
        self.stand = if self.acts() {
            Stand::Unknown
        } else {
            Stand::Unsaid
        };
    }

    /// Whether its label names the one file it changes.
    const fn names_file(&self) -> bool {
        matches!(
            self.action,
            Some(Action::Edit { .. } | Action::Write { .. })
        )
    }

    /// Notes what it changed in files.
    fn changes_are(&mut self, changes: Changes, around: Around<'_>) {
        let Some(action) = &self.action else {
            return;
        };
        let command = matches!(action, Action::Command { .. });
        if !command && !self.names_file() {
            return;
        }
        if command {
            self.changed = Some(changes::summary(&changes));
        } else if changes.shown
            && let Some(counts) = conversation::changed_counts(action, changes::counts(&changes))
        {
            self.counts = counts;
        }
        self.few = changes::short(&changes, around, !command);
        self.changes = Held::Kept(changes);
    }

    /// Notes how it ended and what it gave back.
    fn ends(&mut self, text: &str, failed: bool) {
        let command = matches!(self.action, Some(Action::Command { .. }));
        self.stand = match (failed, self.background) {
            (true, _) => Stand::Failed,
            (false, true) => Stand::Background,
            (false, false) => Stand::Done,
        };
        self.output = Held::Kept(conversation::output(text));
        if command {
            let lines = if failed { FAILED_TAIL } else { TAIL };
            self.tail = conversation::tail(text, lines, TAIL_CHARS);
        } else if failed {
            self.why = conversation::clipped(text.trim());
        }
    }

    /// The bytes that can be given up.
    fn weight(&self) -> usize {
        let given = match &self.action {
            Some(Action::Edit { old, new, .. }) => old.len() + new.len(),
            Some(Action::Write { text, .. }) => text.len(),
            Some(Action::Other { input, .. }) => input.len(),
            Some(Action::Read { .. } | Action::Command { .. }) | None => 0,
        };
        let output = match &self.output {
            Held::Kept(output) => output.len(),
            Held::Nothing | Held::GivenUp => 0,
        };
        let changes = match &self.changes {
            Held::Kept(changes) => changes::weight(changes),
            Held::Nothing | Held::GivenUp => 0,
        };
        given + output + changes
    }

    fn give_up(&mut self) {
        if matches!(self.output, Held::Kept(_)) {
            self.output = Held::GivenUp;
        }
        if matches!(self.changes, Held::Kept(_)) {
            self.changes = Held::GivenUp;
        }
        if !matches!(self.action, Some(Action::Command { .. })) {
            self.action = None;
        }
    }

    /// Its row, and under it what is shown of it.
    fn row(&self, around: Around<'_>) -> Marked {
        let muted = |text: &str| (text.to_owned(), AgentTone::Muted);
        let mut parts: Vec<Vec<(String, AgentTone)>> = Vec::new();
        if self.calls > 0 {
            parts.push(vec![muted(&calls(self.calls))]);
        }
        match &self.verdict {
            None => {}
            Some(Verdict::Allowed) => parts.push(vec![muted("allowed")]),
            Some(Verdict::Refused(None)) => parts.push(vec![muted("refused")]),
            Some(Verdict::Refused(Some(why))) => {
                let why = conversation::one_line(why);
                parts.push(vec![muted(&format!("refused: {why}"))]);
            }
            Some(Verdict::Unanswered) => parts.push(vec![muted("not answered")]),
        }
        let took = muted(&after_space(self.took));
        let state = |word: &str, tone| (word.to_owned(), tone);
        match self.stand {
            Stand::Asks => parts.push(vec![state("asks", AgentTone::Asks)]),
            Stand::Runs => parts.push(vec![state("running", AgentTone::Runs)]),
            Stand::Done => parts.push(vec![state("done", AgentTone::Done), took]),
            Stand::Failed => {
                let mut failed = vec![state("failed", AgentTone::Failed), took];
                if !self.why.is_empty() {
                    failed.push((format!(": {}", self.why), AgentTone::Failed));
                }
                parts.push(failed);
            }
            Stand::Stopped => parts.push(vec![muted("stopped")]),
            Stand::Background => parts.push(self.in_background()),
            Stand::Unknown => parts.push(vec![muted("may have run")]),
            Stand::Unsaid => {}
        }
        parts.extend(self.changed.as_deref().map(|changed| vec![muted(changed)]));
        if self.back == Back::Marked {
            parts.push(vec![muted("taken back")]);
        }
        if self.output == Held::GivenUp {
            parts.push(vec![muted("output no longer kept")]);
        }
        let under = if self.shown {
            self.details(around)
        } else if self.parent.is_some() {
            Marked::default()
        } else {
            self.in_short()
        };
        let set = if self.parent.is_some() { "  " } else { "" };
        let mut row = Marked::default();
        let named = [
            (set, None),
            ("-", Some(self.tone())),
            (" ", None),
            (self.label.as_str(), None),
            (self.counts.as_str(), Some(AgentTone::Muted)),
        ];
        let rest = parts.iter().flat_map(|part| {
            let part = part.iter().map(|(text, tone)| (text.as_str(), Some(*tone)));
            std::iter::once((" · ", Some(AgentTone::Muted))).chain(part)
        });
        row.add_toned(named.into_iter().chain(rest));
        row.add_all(&under, &format!("{set}    "));
        if row.lines > 1 {
            row.boxed(0, AgentBox::Call);
        }
        row.marks.failed = self.tone() == AgentTone::Failed;
        row
    }

    /// The tone of the mark before its row.
    fn tone(&self) -> AgentTone {
        match self.stand {
            Stand::Asks => AgentTone::Asks,
            Stand::Runs => AgentTone::Runs,
            Stand::Done => AgentTone::Done,
            Stand::Failed => AgentTone::Failed,
            Stand::Background => self.background_tone(),
            Stand::Stopped | Stand::Unknown | Stand::Unsaid => AgentTone::Muted,
        }
    }

    fn output_look(&self) -> AgentLook {
        AgentLook::Output {
            failed: self.stand == Stand::Failed,
        }
    }

    /// What is shown of it without asking: what ran, what changed and how
    /// the output ends.
    fn in_short(&self) -> Marked {
        let mut out = Marked::default();
        if !matches!(self.stand, Stand::Asks | Stand::Unsaid)
            && let Some(command) = self.action.as_ref().and_then(conversation::ran)
        {
            out.marks.tones.push((out.lines, 0..1, AgentTone::Muted));
            out.add_as(&command, AgentLook::Command);
            out.boxed(0, AgentBox::Command);
        }
        out.add_all(&self.few, "");
        // One that went on in the background gave back only that it does.
        if let Some(tail) = &self.tail
            && (!self.background || self.stand == Stand::Failed)
        {
            let first = out.lines;
            out.add_as(tail, self.output_look());
            out.boxed(first, AgentBox::Output);
        }
        out
    }

    /// All it was given, what it changed and what it gave back.
    fn details(&self, around: Around<'_>) -> Marked {
        let changes = match &self.changes {
            Held::Kept(changes) if changes.shown || !self.names_file() => {
                Some(changes::whole(changes, around, self.names_file()))
            }
            _ => None,
        };
        let mut out = if let Some(action) = &self.action {
            let (reason, about) = (self.reason.as_deref(), self.about.as_deref());
            conversation::given(action, around, reason, about, changes.as_ref())
        } else {
            let mut out = Marked::default();
            out.add("What it was given is no longer kept.");
            out
        };
        if self.changes == Held::GivenUp {
            out.add("Changes: no longer kept");
        }
        let given_back = match &self.output {
            Held::Kept(output) if output.is_empty() => "Output: none".to_owned(),
            Held::Kept(output) => {
                format!("Output:\n{}", conversation::prefixed(output, "  "))
            }
            Held::GivenUp => "Output: no longer kept".to_owned(),
            Held::Nothing if self.stand == Stand::Runs => "Output: comes when it ends".to_owned(),
            Held::Nothing => return out,
        };
        let first = out.lines;
        out.add_as(&given_back, self.output_look());
        if matches!(&self.output, Held::Kept(output) if !output.is_empty()) {
            out.boxed(first, AgentBox::Output);
        }
        out
    }
}

#[derive(Debug)]
struct Turn {
    since: Instant,
    /// How long the user was waited for, and since when they are.
    waited: Duration,
    waits: Option<Instant>,
    /// Its first call among all.
    first: usize,
}

/// How a turn ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Over {
    Done,
    Stopped,
    Failed,
    /// The agent itself ended.
    Gone,
}

/// What the agent does, and its calls, the oldest first.
#[derive(Debug, Default)]
pub(super) struct Progress {
    calls: Vec<Call>,
    index: HashMap<String, usize>,
    turn: Option<Turn>,
    /// The turns begun so far.
    turns: u64,
    /// What it does while no call runs.
    step: Option<Step>,
    since: Option<Instant>,
    kept: usize,
    /// How the last turn ended and how long it took.
    last: Option<(Over, Duration)>,
    tasks: Tasks,
}

impl Progress {
    /// A turn begins, unless one is under way.
    pub(super) fn begin(&mut self, now: Instant) {
        if self.turn.is_none() {
            self.turns += 1;
            self.turn = Some(Turn {
                since: now,
                waited: Duration::ZERO,
                waits: None,
                first: self.calls.len(),
            });
            self.waits_for_model(now);
        }
    }

    fn waits_for_model(&mut self, now: Instant) {
        self.step = Some(Step::Waits);
        self.since = Some(now);
    }

    pub(super) fn step(&mut self, step: Step, now: Instant) {
        if self.turn.is_none() {
            return;
        }
        match (&mut self.step, step) {
            (Some(Step::Thinks(so_far)), Step::Thinks(tokens)) => *so_far = tokens.or(*so_far),
            (Some(before), step) if *before == step => {}
            (_, step) => {
                self.step = Some(step);
                self.since = Some(now);
            }
        }
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Call> {
        self.calls.get_mut(*self.index.get(id)?)
    }

    fn add(&mut self, call: Call) {
        self.kept += call.weight();
        self.index.insert(call.id.clone(), self.calls.len());
        self.calls.push(call);
    }

    /// Notes a call that begins to run, unless its question came first.
    pub(super) fn call(&mut self, call: &ToolCall, root: &Path, now: Instant) {
        if let Some(helper) = call.parent.as_deref().and_then(|id| self.get_mut(id)) {
            helper.calls += 1;
        }
        if self.index.contains_key(&call.id) {
            return;
        }
        self.add(Call {
            stand: Stand::Runs,
            since: Some(now),
            ..Call::new(
                call.id.clone(),
                call.action.clone(),
                root,
                call.parent.as_deref(),
            )
        });
    }

    /// The call waits for an answer to `question`, which has the last word
    /// on what it does.
    pub(super) fn ask(&mut self, question: &Question, about: Option<&str>, root: &Path) {
        let id = &question.call;
        let new = Call::new(id.clone(), question.action.clone(), root, None);
        let Some(&n) = self.index.get(id) else {
            self.add(Call {
                stand: Stand::Asks,
                reason: question.reason.clone(),
                about: about.map(ToOwned::to_owned),
                ..new
            });
            return;
        };
        let call = &mut self.calls[n];
        let before = call.weight();
        *call = Call {
            parent: call.parent.take(),
            calls: call.calls,
            shown: call.shown,
            back: call.back,
            stand: Stand::Asks,
            reason: question.reason.clone(),
            about: about.map(ToOwned::to_owned),
            ..new
        };
        self.kept = self.kept - before + call.weight();
    }

    /// Whether the user is waited for. That time counts for nothing, and
    /// the agent goes on with the model after it.
    pub(super) fn user_is_waited_for(&mut self, waits: bool, now: Instant) {
        let Some(turn) = &mut self.turn else {
            return;
        };
        if waits {
            turn.waits.get_or_insert(now);
        } else if let Some(since) = turn.waits.take() {
            turn.waited += now.saturating_duration_since(since);
            self.waits_for_model(now);
        }
    }

    pub(super) fn allow(&mut self, id: &str, now: Instant) {
        if let Some(call) = self.get_mut(id) {
            call.verdict = Some(Verdict::Allowed);
            call.stand = Stand::Runs;
            call.since = Some(now);
        }
    }

    pub(super) fn refuse(&mut self, id: &str, why: Option<&str>) {
        if let Some(call) = self.get_mut(id) {
            call.verdict = Some(Verdict::Refused(why.map(ToOwned::to_owned)));
            call.stand = Stand::Unsaid;
        }
    }

    pub(super) fn withdraw(&mut self, id: &str) {
        if let Some(call) = self.get_mut(id) {
            call.verdict = Some(Verdict::Unanswered);
            if call.stand == Stand::Asks {
                call.stand = Stand::Unsaid;
            }
        }
    }

    /// The agent says that the call runs: one whose question was taken
    /// back does so without an answer.
    pub(super) fn runs(&mut self, id: &str, took: Duration, now: Instant) {
        if let Some(call) = self.get_mut(id)
            && call.stand == Stand::Unsaid
            && call.verdict == Some(Verdict::Unanswered)
        {
            call.stand = Stand::Runs;
            call.since = now.checked_sub(took);
        }
    }

    /// Notes what came of a call; `stopping` when the user stops the turn.
    pub(super) fn result(
        &mut self,
        result: ToolResult,
        around: Around<'_>,
        stopping: bool,
        now: Instant,
    ) {
        let (text, failed) = (result.text.as_str(), result.failed);
        let Some(&n) = self.index.get(&result.call) else {
            return;
        };
        let aside = self.is_aside(&self.calls[n]);
        let call = &mut self.calls[n];
        if matches!(call.verdict, Some(Verdict::Refused(_))) {
            return;
        }
        let before = call.weight();
        if call.stand == Stand::Runs
            && let Some(since) = call.since
        {
            call.took = now.saturating_duration_since(since);
        }
        if failed && call.stand == Stand::Unsaid && call.verdict == Some(Verdict::Unanswered) {
            return;
        }
        if let Some(changes) = result.changes {
            call.changes_are(changes, around);
        }
        if failed && stopping && !aside {
            call.stand = Stand::Stopped;
            call.output = Held::Kept(conversation::output(text));
        } else {
            call.ends(text, failed);
        }
        self.kept = self.kept - before + call.weight();
        if !aside && self.turn.is_some() && self.running().next().is_none() {
            self.waits_for_model(now);
        }
    }

    /// Notes a call of an earlier process, without a known end until its
    /// result comes.
    pub(super) fn earlier_call(&mut self, call: ToolCall, root: &Path) {
        let mut call = Call::new(call.id, call.action, root, None);
        call.lose();
        self.add(call);
    }

    /// Notes what came of such a call.
    pub(super) fn earlier_result(&mut self, result: ToolResult, around: Around<'_>) {
        let Some(&n) = self.index.get(&result.call) else {
            return;
        };
        let call = &mut self.calls[n];
        let before = call.weight();
        if let Some(changes) = result.changes {
            call.changes_are(changes, around);
        }
        call.ends(&result.text, result.failed);
        call.lose_background();
        self.kept = self.kept - before + call.weight();
    }

    /// The agent took the call back. Its row stays unless it surely
    /// changed nothing; true when it goes.
    fn take_back(&mut self, id: &str, now: Instant) -> bool {
        let Some(call) = self.get_mut(id) else {
            return false;
        };
        let ran = call.stand == Stand::Runs;
        let refused = matches!(call.verdict, Some(Verdict::Refused(_)));
        let drops = refused || ran && !call.acts();
        call.back = if drops { Back::Dropped } else { Back::Marked };
        if ran {
            call.lose();
            if self.turn.is_some() && self.running().next().is_none() {
                self.waits_for_model(now);
            }
        }
        drops
    }

    /// Gives up what is kept of the oldest calls until the rest fits; the
    /// calls whose rows change by it. Those shown stay.
    pub(super) fn make_room(&mut self) -> Vec<String> {
        let mut changed = Vec::new();
        for call in &mut self.calls {
            if self.kept <= KEPT {
                break;
            }
            let weight = call.weight();
            if weight == 0 || call.shown {
                continue;
            }
            call.give_up();
            self.kept -= weight;
            changed.push(call.id.clone());
        }
        changed
    }

    /// Those of the turn under way, without those of helper agents in the
    /// background.
    fn running(&self) -> impl Iterator<Item = &Call> {
        let first = self.turn.as_ref().map_or(self.calls.len(), |t| t.first);
        self.calls[first..]
            .iter()
            .filter(|call| call.stand == Stand::Runs && !self.is_aside(call))
    }

    /// Ends the turn: after it only helper agents in the background run
    /// calls. What a line says about the turn, and the calls whose rows
    /// change.
    pub(super) fn end(&mut self, over: Over, now: Instant) -> (Option<String>, Vec<String>) {
        let Some(turn) = self.turn.take() else {
            return (None, Vec::new());
        };
        (self.step, self.since) = (None, None);
        let mut changed = Vec::new();
        let calls_made = self.calls[turn.first..]
            .iter()
            .filter(|call| call.parent.is_none() && call.back != Back::Dropped)
            .count();
        for n in turn.first..self.calls.len() {
            if self.calls[n].stand != Stand::Runs || self.is_aside(&self.calls[n]) {
                continue;
            }
            let call = &mut self.calls[n];
            if over == Over::Stopped {
                call.stand = Stand::Stopped;
            } else {
                call.cut_off();
            }
            changed.push(call.id.clone());
        }
        let waits = turn
            .waits
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        let took = now
            .saturating_duration_since(turn.since)
            .saturating_sub(turn.waited + waits);
        self.last = Some((over, took));
        (summary(over, took, calls_made), changed)
    }

    pub(super) const fn last(&self) -> Option<(Over, Duration)> {
        self.last
    }

    /// Which turn is under way, counted from 1.
    pub(super) fn turn(&self) -> Option<u64> {
        self.turn.as_ref().map(|_| self.turns)
    }

    /// When the turn would have begun without waiting for the user; `None`
    /// without a turn and while the user is waited for.
    pub(super) fn turn_since(&self) -> Option<Instant> {
        let turn = self.turn.as_ref().filter(|turn| turn.waits.is_none())?;
        Some(turn.since + turn.waited)
    }

    pub(super) fn turn_time(&self, now: Instant) -> Option<Duration> {
        self.turn_since()
            .map(|since| now.saturating_duration_since(since))
    }

    /// When `turn_time` in whole seconds changes next.
    pub(super) fn turn_second(&self, now: Instant) -> Option<Instant> {
        let since = self.turn_since()?;
        let seconds = now.saturating_duration_since(since).as_secs();
        Some(since + Duration::from_secs(seconds) + SECOND)
    }

    /// How the last turn ended, in a few words.
    pub(super) fn ended(&self) -> Option<String> {
        let (over, took) = self.last?;
        let (word, before) = match over {
            Over::Done => ("done", "in"),
            Over::Stopped => ("stopped", "after"),
            Over::Failed | Over::Gone => ("failed", "after"),
        };
        let time = (took >= SECOND).then(|| format!(" {before} {}", clock(took)));
        Some(format!("{word}{}", time.unwrap_or_default()))
    }

    /// What it does now and for how long.
    fn doing(&self, now: Option<Instant>) -> Doing {
        let mut running = self.running();
        let first = running.next();
        let others = running.count();
        let words = match (first, &self.step) {
            (Some(call), _) => call.name.clone(),
            (None, Some(step)) => words(step),
            (None, None) => "working".to_owned(),
        };
        let time = match (self.shown_since(), now) {
            (Some(since), Some(now)) => now.saturating_duration_since(since),
            _ => Duration::ZERO,
        };
        let mut rest = after_space(time);
        if others > 0 {
            let _ = write!(rest, " +{others}");
        }
        if let (None, Some(Step::Thinks(Some(tokens)))) = (first, &self.step) {
            let _ = write!(rest, " · {tokens} tokens");
        }
        Doing {
            words,
            rest,
            time,
            others,
        }
    }

    fn shown_since(&self) -> Option<Instant> {
        self.running().next().map_or(self.since, |call| call.since)
    }

    /// When the time `status` says changes next.
    fn next_second(&self, now: Instant) -> Option<Instant> {
        let since = self.shown_since()?;
        let seconds = now.saturating_duration_since(since).as_secs();
        Some(since + Duration::from_secs(seconds) + SECOND)
    }

    /// What the call `id` would do if it is allowed.
    pub(super) fn wanted(&self, id: &str) -> Option<String> {
        let call = self.calls.get(*self.index.get(id)?)?;
        Some(match &call.action {
            Some(Action::Command { command, .. }) => {
                let command = conversation::clipped(command);
                format!("run {}", conversation::code(&command))
            }
            _ => format!("{}{}", call.label, call.counts),
        })
    }

    pub(super) fn row(&self, id: &str, around: Around<'_>) -> Option<Marked> {
        let call = self.calls.get(*self.index.get(id)?)?;
        (call.back != Back::Dropped).then(|| call.row(around))
    }

    /// Shows what is kept of the call under its row, or hides it; false
    /// without such a call.
    fn toggle(&mut self, id: &str) -> bool {
        let Some(call) = self.get_mut(id) else {
            return false;
        };
        call.shown = !call.shown;
        true
    }
}

fn words(step: &Step) -> String {
    match step {
        Step::Waits => "waiting for the model".to_owned(),
        Step::Thinks(_) => "thinking".to_owned(),
        Step::Writes => "writing".to_owned(),
        Step::Compacts => "shortening the conversation".to_owned(),
        Step::Prepares(tool) => match tool {
            Tool::Read => "preparing to read a file".to_owned(),
            Tool::Edit => "preparing to change a file".to_owned(),
            Tool::Write => "preparing to write a file".to_owned(),
            Tool::Command => "preparing a command".to_owned(),
            Tool::Plan => "preparing a plan".to_owned(),
            Tool::Choice => "preparing a question".to_owned(),
            Tool::Helper => "preparing a task for a helper".to_owned(),
            Tool::Other(name) => format!("preparing to use {}", conversation::one_line(name)),
        },
    }
}

fn calls(count: usize) -> String {
    match count {
        1 => "1 call".to_owned(),
        count => format!("{count} calls"),
    }
}

pub(super) fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The time after a space; nothing under a second.
fn after_space(time: Duration) -> String {
    if time < SECOND {
        String::new()
    } else {
        format!(" {}", clock(time))
    }
}

/// The line at the end of a turn; `None` when there is nothing to say.
fn summary(over: Over, took: Duration, made: usize) -> Option<String> {
    let (word, before) = match over {
        Over::Done => ("Done", "in"),
        Over::Stopped => ("Stopped", "after"),
        Over::Failed => ("Failed", "after"),
        Over::Gone => return None,
    };
    let time = (took >= SECOND).then(|| format!(" {before} {}", clock(took)));
    if time.is_none() && made == 0 {
        return (over == Over::Stopped).then(|| "Stopped.".to_owned());
    }
    let mut line = format!("{word}{}", time.unwrap_or_default());
    if made > 0 {
        line.push_str(" · ");
        line.push_str(&calls(made));
    }
    Some(line)
}

/// What the agent does at a moment.
#[derive(Debug)]
pub(super) struct Doing {
    words: String,
    /// What follows the words: the time from a second on, how many other
    /// calls run and the tokens of the thinking.
    pub(super) rest: String,
    pub(super) time: Duration,
    /// How many other calls run.
    others: usize,
}

impl Doing {
    fn only(words: &str) -> Self {
        Self {
            words: words.to_owned(),
            rest: String::new(),
            time: Duration::ZERO,
            others: 0,
        }
    }

    /// The words in one line of at most `chars` and a `…`.
    pub(super) fn words(&self, chars: usize) -> String {
        conversation::name_of(&self.words, chars)
    }

    /// The words and how many other calls run.
    pub(super) fn without_time(&self, chars: usize) -> String {
        let words = self.words(chars);
        match self.others {
            0 => words,
            others => format!("{words} +{others}"),
        }
    }
}

impl Conversation {
    pub(super) fn around<'a>(&'a self, languages: &'a Languages) -> Around<'a> {
        Around {
            root: &self.root,
            languages,
        }
    }

    /// What it works on, the words cut to `chars`.
    pub(super) fn step(&self, chars: usize, now: Option<Instant>) -> String {
        if self.waits.is_some() {
            return SAVES.to_owned();
        }
        let doing = self.progress.doing(now);
        doing.words(chars) + &doing.rest
    }

    /// What its turn does now; `None` without one and while the user is
    /// waited for.
    pub(super) fn turn_step(&self, now: Option<Instant>) -> Option<Doing> {
        if !self.questions.is_empty() || self.plans.waits.is_some() {
            return None;
        }
        match self.state {
            State::Working if self.waits.is_some() => Some(Doing::only(SAVES)),
            State::Working => Some(self.progress.doing(now)),
            State::Stopping => Some(Doing::only("stopping")),
            State::Untrusted | State::Ready | State::Failed => None,
        }
    }

    /// Whether its status tells a time that goes on.
    fn is_timed(&self) -> bool {
        self.state == State::Working && self.waits.is_none() && self.questions.is_empty()
    }
}

impl Editor {
    /// Writes the row of the call again where it stands.
    pub(super) fn write_call(&mut self, id: &str) {
        let languages = Arc::clone(&self.languages);
        self.with_transcript(|open| {
            let key = Key::Call(id.to_owned());
            let row = open.progress.row(id, open.around(&languages))?;
            open.transcript.mark(&key, row.marks);
            open.transcript.replace(&key, &row.text)
        });
    }

    /// As `write_call`, a call without a row getting one at the end.
    pub(super) fn place_call(&mut self, id: &str) {
        let languages = Arc::clone(&self.languages);
        self.with_transcript(|open| {
            let key = Key::Call(id.to_owned());
            let row = open.progress.row(id, open.around(&languages))?;
            let change = if open.transcript.holds(&key) {
                open.transcript.replace(&key, &row.text)
            } else {
                Some(open.transcript.push(key.clone(), true, row.text))
            };
            open.transcript.mark(&key, row.marks);
            change
        });
    }

    /// Takes out the texts and the calls that no longer count. Calls that
    /// may have changed something stay, marked: that is not undone.
    pub(super) fn agent_takes_back(&mut self, back: &TakenBack, now: Instant) {
        for &block in &back.texts {
            self.with_transcript(|open| open.transcript.remove(&Key::Text(block)));
        }
        for call in &back.calls {
            let Some(open) = &mut self.agents.open else {
                return;
            };
            if open.progress.take_back(call, now) {
                let key = Key::Call(call.clone());
                self.with_transcript(|open| open.transcript.remove(&key));
            } else {
                self.write_call(call);
            }
        }
    }

    /// Whether the turn waits for the user, by the questions there are.
    pub(super) fn count_agent_wait(&mut self) {
        if let (Some(open), Some(now)) = (&mut self.agents.open, self.agents.clock) {
            let waits = !open.questions_of_turn().is_empty();
            open.progress.user_is_waited_for(waits, now);
        }
    }

    /// Puts the question, which is no longer asked, into the row of its
    /// call. One with a comment on it stays, with `said` below it.
    pub(super) fn fold_question(&mut self, asked: &Asked, said: &str) {
        let key = Key::Question(asked.id.clone());
        let Some(open) = &self.agents.open else {
            return;
        };
        let document = open.document;
        let Some(place) = open.transcript.place(&key) else {
            return;
        };
        if self.agents.comments.stand_on(document, &place) {
            self.with_transcript(|open| open.transcript.extend(&key, said));
            self.place_call(&asked.call);
            return;
        }
        let Some(doc) = self.documents.get(&document) else {
            return;
        };
        let inside: Vec<ViewId> = self
            .views
            .iter()
            .filter(|&(&id, view)| view.document == document && !self.goes_along(id))
            .filter(|(_, view)| {
                let head = cursor_position(doc.rope.slice(..), view.selection.primary());
                (place.start..=place.end).contains(&head)
            })
            .map(|(&id, _)| id)
            .collect();
        let call = Key::Call(asked.call.clone());
        let languages = Arc::clone(&self.languages);
        self.with_transcript(|open| {
            if open.transcript.holds(&call) {
                open.transcript.remove(&key)
            } else {
                let row = open.progress.row(&asked.call, open.around(&languages))?;
                let change = open.transcript.turn(&key, call.clone(), true, row.text);
                open.transcript.mark(&call, row.marks);
                change
            }
        });
        self.write_call(&asked.call);
        let row = self
            .agents
            .open
            .as_ref()
            .and_then(|open| open.transcript.place(&call));
        let Some(row) = row else {
            return;
        };
        for id in inside {
            self.put_cursor(id, Selection::point(row.start));
        }
    }

    pub(super) fn put_cursor(&mut self, id: ViewId, selection: Selection) {
        let Some(window) = self.window_of_view(id) else {
            return;
        };
        self.in_window(window, |editor| {
            if let Some(view) = editor.views.get_mut(&id) {
                view.selection = selection;
                view.sticky = None;
                view.sticky_x = None;
                view.expansions = None;
            }
            editor.settle_view(id);
            editor.scroll_to_cursor(id);
        });
    }

    /// Shows under the call's row the cursor is on what the call was given
    /// and gave back, or hides it; false when the cursor is on no such row.
    pub(super) fn toggle_agent_call(&mut self) -> bool {
        let text = self.focused_document().rope.clone();
        let selection = self.focused_view().selection.clone();
        let line = text.char_to_line(cursor_position(text.slice(..), selection.primary()));
        let Some(open) = &self.agents.open else {
            return false;
        };
        let document = open.document;
        let Some((Key::Call(id), place)) = open.transcript.at(text.line_to_char(line)) else {
            return false;
        };
        if text.char_to_line(place.start) != line {
            return false;
        }
        let id = id.clone();
        let under = text.line_to_char(line + 1).min(place.end)..place.end;
        if self.agents.comments.stand_on(document, &under) {
            self.set_message("comments are on these lines, delete them first");
            return true;
        }
        self.sync_steps_before_change();
        let Some(open) = &mut self.agents.open else {
            return false;
        };
        if !open.progress.toggle(&id) {
            return false;
        }
        let row = open.progress.row(&id, open.around(&self.languages));
        let change = row.and_then(|row| {
            let key = Key::Call(id);
            open.transcript.mark(&key, row.marks);
            open.transcript.replace(&key, &row.text)
        });
        let on_row: Vec<(ViewId, Selection)> = self
            .views
            .iter()
            .filter(|(_, view)| view.document == document)
            .filter(|(_, view)| {
                let mut ranges = view.selection.iter();
                ranges.all(|range| range.to() <= text.line_to_char(line + 1).min(text.len_chars()))
            })
            .map(|(&id, view)| (id, view.selection.clone()))
            .collect();
        self.write_conversation(change, Follows::Nobody);
        for (view, selection) in on_row {
            if let Some(view) = self.views.get_mut(&view) {
                view.selection = selection;
            }
            self.settle_view(view);
        }
        true
    }

    /// The conversations whose status tells a time on the screen.
    fn timed_agents(&self) -> Vec<&Conversation> {
        let listed = self.all_windows().any(|window| {
            let picker = window.picker.as_ref();
            picker.is_some_and(|picker| *picker.kind() == PickerKind::Agents)
        });
        self.agents
            .all()
            .filter(|open| open.is_timed())
            .filter(|open| {
                listed
                    || self.views.values().any(|view| open.shows(view.document))
                    || self.talk_of_is_in_view(open.id)
            })
            .collect()
    }

    /// Brings the times shown up to `now`; true when one changed.
    pub(crate) fn tick_agents(&mut self, now: Instant) -> bool {
        let shown = |editor: &Self| -> (Vec<String>, Vec<ListedTasks>) {
            let clock = editor.agents.clock;
            let timed = editor.timed_agents().into_iter();
            let steps = timed.map(|open| open.step(STATUS_CHARS, clock)).collect();
            (steps, editor.tasks_as_shown())
        };
        let before = shown(self);
        let boxes = self.has_status_boxes() || self.has_tasks_boxes();
        let board = self.board_is_in_view();
        if before.0.is_empty() && before.1.is_empty() && !boxes && !board {
            return false;
        }
        self.agents.tell_time(now);
        let box_changed = boxes && self.agent_boxes_changed();
        let board_changed = board && self.write_board();
        let changed = shown(self) != before;
        if changed {
            self.refresh_agent_list();
            self.refresh_agent_tasks();
            self.sync_talk_rows();
            self.sync_step_rows();
        }
        changed || box_changed || board_changed
    }

    /// When `tick_agents` next has something to do.
    pub(crate) fn agents_second(&self, now: Instant) -> Option<Instant> {
        self.timed_agents()
            .into_iter()
            .filter_map(|open| open.progress.next_second(now))
            .chain(self.tasks_second(now))
            .chain(self.status_boxes_second(now))
            .chain(self.tasks_boxes_second(now))
            .chain(self.board_second(now))
            .min()
    }
}
