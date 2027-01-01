//! What goes on in the background: how many tasks there are, and how the
//! calls that started them end.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use glyph_agent::{Event, Task, TaskEnd};

use super::{Call, Progress, SECOND, Stand, after_space};
use crate::agent::look::AgentTone;
use crate::agent::{Conversation, Process, conversation};
use crate::editor::Editor;

/// A task that is alive.
#[derive(Debug)]
struct Live {
    ambient: bool,
    what: String,
    /// When it was first told of.
    since: Instant,
    /// Its place among the others.
    place: usize,
}

/// A task that does work in the background, for the list of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::agent) struct RunningTask {
    pub(in crate::agent) id: String,
    pub(in crate::agent) what: String,
    pub(in crate::agent) since: Instant,
    /// The call that started it.
    pub(in crate::agent) call: Option<String>,
}

impl RunningTask {
    /// When its time in whole seconds changes next.
    pub(in crate::agent) fn next_second(&self, now: Instant) -> Instant {
        let seconds = now.saturating_duration_since(self.since).as_secs();
        self.since + Duration::from_secs(seconds) + SECOND
    }
}

/// The tasks of one process of the agent.
#[derive(Debug, Default)]
pub(super) struct Tasks {
    live: HashMap<String, Live>,
    /// The agent tells the whole list, so starts and ends do not count.
    listed: bool,
    /// Those that were alive and left the list.
    left: HashSet<String>,
    /// The call that started each.
    calls: HashMap<String, String>,
}

/// How a call in the background ended, `None` when nobody said, and how
/// long it took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ended {
    how: Option<TaskEnd>,
    took: Duration,
}

impl Ended {
    /// Whether it may still go on or its end may still be told.
    const fn is_open(self) -> bool {
        matches!(self.how, None | Some(TaskEnd::Paused))
    }
}

impl Call {
    /// Whether it goes on in the background now.
    const fn goes_on(&self) -> bool {
        self.background && self.ended.is_none()
    }

    fn end_in_background(&mut self, how: Option<TaskEnd>, now: Instant) {
        if self.background && self.ended.is_none_or(Ended::is_open) {
            let took = self
                .since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
            let left = self.ended.filter(|ended| ended.how.is_none());
            let took = left.map_or(took, |ended| ended.took);
            self.ended = Some(Ended { how, took });
        }
    }

    /// Notes that its process is gone; true when that changes its row.
    fn process_gone(&mut self) -> bool {
        let open = self
            .ended
            .is_none_or(|ended| ended.how == Some(TaskEnd::Paused));
        match self.stand {
            Stand::Runs => self.cut_off(),
            Stand::Background if open => self.lose(),
            _ => return false,
        }
        true
    }

    /// As `lose`, for one that ran just now.
    pub(super) fn cut_off(&mut self) {
        self.stand = if self.acts() {
            Stand::Unknown
        } else {
            Stand::Stopped
        };
    }

    /// Marks one of an earlier process that started something in the
    /// background as one without a known end.
    pub(super) fn lose_background(&mut self) {
        if self.stand == Stand::Background {
            self.lose();
        }
    }

    /// What its row says of it in the background, each part with its tone.
    pub(super) fn background_tone(&self) -> AgentTone {
        match self.ended.and_then(|ended| ended.how) {
            Some(TaskEnd::Done) => AgentTone::Done,
            Some(TaskEnd::Failed) => AgentTone::Failed,
            Some(TaskEnd::Stopped | TaskEnd::Paused) | None => AgentTone::Muted,
        }
    }

    pub(super) fn in_background(&self) -> Vec<(String, AgentTone)> {
        let muted = |text: &str| (text.to_owned(), AgentTone::Muted);
        let Some(Ended { how, took }) = self.ended else {
            return vec![muted("started in the background")];
        };
        let after = || muted(&format!(" in the background{}", after_space(took)));
        match how {
            Some(TaskEnd::Done) => vec![("done".to_owned(), AgentTone::Done), after()],
            Some(TaskEnd::Failed) => vec![("failed".to_owned(), AgentTone::Failed), after()],
            Some(TaskEnd::Stopped) => vec![muted("stopped")],
            Some(TaskEnd::Paused) => vec![muted("paused in the background")],
            None => vec![muted("ended in the background")],
        }
    }
}

impl Progress {
    /// Notes what the agent told about its tasks; the calls whose rows
    /// change by it.
    fn tasks(&mut self, event: &Event, now: Instant) -> Vec<String> {
        match event {
            Event::Background { task, call } => self.task_goes_on(task, call.as_deref(), now),
            Event::Tasks(tasks) => self.tasks_are(tasks, now),
            Event::TaskEnded { task, call, how } => {
                self.task_ended(task, call.as_deref(), *how, now)
            }
            _ => Vec::new(),
        }
    }

    fn task_goes_on(&mut self, task: &Task, call: Option<&str>, now: Instant) -> Vec<String> {
        if !self.tasks.listed {
            let place = self.tasks.live.values().map(|live| live.place + 1).max();
            let known = self.tasks.live.get(&task.id);
            let live = Live {
                ambient: task.ambient,
                what: task.what.clone(),
                since: known.map_or(now, |known| known.since),
                place: known.map_or(place.unwrap_or(0), |known| known.place),
            };
            self.tasks.live.insert(task.id.clone(), live);
        }
        let Some(id) = call else {
            return Vec::new();
        };
        self.tasks.calls.insert(task.id.clone(), id.to_owned());
        let left = self.tasks.left.contains(&task.id);
        let Some(call) = self.get_mut(id) else {
            return Vec::new();
        };
        call.background = true;
        if call.stand == Stand::Done {
            call.stand = Stand::Background;
        }
        if call.ended.take().is_some_and(|ended| !ended.is_open()) {
            call.since = Some(now);
        }
        if left {
            call.end_in_background(None, now);
        }
        vec![id.to_owned()]
    }

    fn tasks_are(&mut self, tasks: &[Task], now: Instant) -> Vec<String> {
        self.tasks.listed = true;
        let before = std::mem::take(&mut self.tasks.live);
        for (place, task) in tasks.iter().enumerate() {
            let live = Live {
                ambient: task.ambient,
                what: task.what.clone(),
                since: before.get(&task.id).map_or(now, |known| known.since),
                place,
            };
            self.tasks.live.insert(task.id.clone(), live);
        }
        let mut changed = Vec::new();
        for task in tasks {
            self.tasks.left.remove(&task.id);
            if before.contains_key(&task.id) {
                continue;
            }
            let Some(id) = self.tasks.calls.get(&task.id).cloned() else {
                continue;
            };
            if let Some(call) = self.get_mut(&id)
                && call.ended.take_if(|ended| ended.is_open()).is_some()
            {
                changed.push(id);
            }
        }
        for task in before.into_keys() {
            if self.tasks.live.contains_key(&task) {
                continue;
            }
            if let Some(id) = self.tasks.calls.get(&task).cloned()
                && let Some(call) = self.get_mut(&id)
                && call.goes_on()
            {
                call.end_in_background(None, now);
                changed.extend(self.cut_helper(&id));
                changed.push(id);
            }
            self.tasks.left.insert(task);
        }
        changed
    }

    fn task_ended(
        &mut self,
        task: &str,
        call: Option<&str>,
        how: Option<TaskEnd>,
        now: Instant,
    ) -> Vec<String> {
        if !self.tasks.listed {
            self.tasks.live.remove(task);
        }
        let known = self.tasks.calls.get(task).map(String::as_str);
        let Some(id) = known.or(call).map(ToOwned::to_owned) else {
            return Vec::new();
        };
        let Some(call) = self.get_mut(&id) else {
            return Vec::new();
        };
        call.end_in_background(how, now);
        let mut changed = if how == Some(TaskEnd::Paused) {
            Vec::new()
        } else {
            self.cut_helper(&id)
        };
        changed.push(id);
        changed
    }

    /// Ends the calls still running of a helper agent that is gone, but for
    /// what goes on without it.
    fn cut_helper(&mut self, helper: &str) -> Vec<String> {
        let mut gone = HashSet::from([helper.to_owned()]);
        let mut changed = Vec::new();
        for call in &mut self.calls {
            let of_it = call.parent.as_ref().is_some_and(|of| gone.contains(of));
            if !of_it || call.goes_on() {
                continue;
            }
            gone.insert(call.id.clone());
            if call.stand == Stand::Runs {
                call.cut_off();
                changed.push(call.id.clone());
            }
        }
        changed
    }

    /// Whether the call is one of a helper agent in the background, which
    /// is no part of the turn.
    pub(super) fn is_aside(&self, call: &Call) -> bool {
        let mut parent = call.parent.as_ref();
        let mut before = self.calls.len();
        // A helper agent's call stands before those it makes.
        while let Some(&n) = parent.and_then(|id| self.index.get(id))
            && n < before
        {
            let helper = &self.calls[n];
            if helper.goes_on() {
                return true;
            }
            before = n;
            parent = helper.parent.as_ref();
        }
        false
    }

    /// Whether the call with this id is one of a helper agent in the
    /// background.
    pub(in crate::agent) fn asks_aside(&self, id: &str) -> bool {
        let call = self.index.get(id).and_then(|&n| self.calls.get(n));
        call.is_some_and(|call| self.is_aside(call))
    }

    /// Whether anything at all goes on in the background.
    pub(in crate::agent) fn has_tasks(&self) -> bool {
        !self.tasks.live.is_empty()
    }

    /// Those that do work, the oldest first.
    pub(in crate::agent) fn running_tasks(&self) -> Vec<RunningTask> {
        let live = self.tasks.live.iter().filter(|(_, live)| !live.ambient);
        let mut live: Vec<(&String, &Live)> = live.collect();
        live.sort_unstable_by_key(|(_, live)| live.place);
        live.into_iter()
            .map(|(id, live)| {
                let call = self.tasks.calls.get(id);
                let known = call.and_then(|call| self.calls.get(*self.index.get(call)?));
                let what = match (known, live.what.trim()) {
                    (Some(call), _) => call.name.clone(),
                    (None, "") => "a task".to_owned(),
                    (None, what) => conversation::clipped(what),
                };
                RunningTask {
                    id: id.clone(),
                    what,
                    since: known.and_then(|call| call.since).unwrap_or(live.since),
                    call: call.cloned(),
                }
            })
            .collect()
    }

    pub(in crate::agent) fn working_tasks(&self) -> usize {
        let live = self.tasks.live.values();
        live.filter(|live| !live.ambient).count()
    }

    /// `state`, and after it how many tasks do work in the background.
    pub(in crate::agent) fn with_tasks(&self, state: String) -> String {
        match self.working_tasks() {
            0 => state,
            count => format!("{state} · {count} in background"),
        }
    }

    /// The process is gone and with it all it ran; the calls whose rows
    /// change by it.
    fn process_gone(&mut self) -> Vec<String> {
        self.tasks = Tasks::default();
        let gone = self.calls.iter_mut().filter_map(|call| {
            let changed = call.process_gone();
            changed.then(|| call.id.clone())
        });
        gone.collect()
    }
}

impl Conversation {
    /// The questions of the turn; those of helper agents in the background
    /// wait on after it.
    pub(in crate::agent) fn questions_of_turn(&self) -> Vec<String> {
        let asked = self.questions.iter();
        asked
            .filter(|asked| !self.progress.asks_aside(&asked.call))
            .map(|asked| asked.id.clone())
            .collect()
    }
}

impl Editor {
    /// Notes what the agent told about its tasks in the background.
    pub(in crate::agent) fn agent_tasks(&mut self, event: &Event, now: Instant) {
        let changed = self
            .agents
            .open
            .as_mut()
            .map_or_default(|open| open.progress.tasks(event, now));
        for call in changed {
            self.write_call(&call);
        }
    }

    /// The process of the current conversation is gone, or about to be.
    pub(in crate::agent) fn agent_process_gone(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.process = Process::None;
        for call in open.progress.process_gone() {
            self.write_call(&call);
        }
    }
}
