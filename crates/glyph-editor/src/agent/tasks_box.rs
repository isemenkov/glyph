//! The box with what the agent runs in the background: what each task is,
//! how long it runs, what a helper agent does, and how those that ended did.

use std::time::Instant;

use glyph_agent::TaskEnd;
use unicode_width::UnicodeWidthStr;

use super::Conversation;
use super::box_text::cut;
use super::look::AgentTone;
use super::progress::{TaskStand, ToldTask, clock, second_after};
use super::status_box::{AgentStatusBox, AgentStatusRow, WIDE, is_narrow_enough};
use crate::command::Context;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::view::{View, ViewId};

/// The fewest cells it takes.
const LEAST: usize = 20;
/// The fewest cells of a purpose beside the calls of a helper agent.
const PURPOSE: usize = 8;

/// What the box with the tasks over a view of a conversation shows.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentTasksBox {
    pub rows: Vec<AgentStatusRow>,
    pub cells: usize,
    /// The number of the task each row is about, for
    /// `Editor::click_agent_tasks`.
    pub tasks: Vec<Option<u64>>,
}

impl AgentTasksBox {
    fn new(cells: usize, head: String) -> Self {
        let head = AgentStatusRow {
            left: head,
            ..AgentStatusRow::default()
        };
        Self {
            rows: vec![head],
            cells,
            tasks: vec![None],
        }
    }

    fn add(&mut self, task: Option<u64>, row: AgentStatusRow) {
        self.rows.push(row);
        self.tasks.push(task);
    }

    fn add_muted(&mut self, task: Option<u64>, text: &str) {
        let row = AgentStatusRow {
            left: format!("  {}", cut(text, self.cells.saturating_sub(2))),
            left_tone: Some(AgentTone::Muted),
            ..AgentStatusRow::default()
        };
        self.add(task, row);
    }

    /// A row for the task, and one for what it does if `steps`.
    fn add_task(&mut self, task: &ToldTask, steps: bool, now: Instant) {
        let (tone, right, right_tone) = match &task.stand {
            TaskStand::Runs { since, .. } => (
                AgentTone::Runs,
                clock(now.saturating_duration_since(*since)),
                AgentTone::Muted,
            ),
            TaskStand::Over { how, took } => {
                let (word, tone) = ending(*how);
                let right = format!("{word}  {}", clock(*took));
                let failed = tone == AgentTone::Failed;
                let right_tone = if failed { tone } else { AgentTone::Muted };
                (tone, right, right_tone)
            }
        };
        let room = self.cells.saturating_sub(right.width() + 4);
        let calls = task.calls.as_ref().map(|calls| format!(" · {calls}"));
        let calls = calls.filter(|calls| calls.width() + PURPOSE <= room);
        let calls = calls.unwrap_or_default();
        let what = cut(&task.what, room - calls.width());
        let row = AgentStatusRow {
            left: format!("  {what}{calls}"),
            left_tone: None,
            right,
            right_tone: Some(right_tone),
            dot: Some(tone),
            bar: None,
        };
        self.add(Some(task.number), row);
        if let Some(step) = task.step().filter(|_| steps) {
            self.add_muted(Some(task.number), step);
        }
    }
}

impl ToldTask {
    const fn runs(&self) -> bool {
        matches!(self.stand, TaskStand::Runs { .. })
    }

    fn step(&self) -> Option<&str> {
        match &self.stand {
            TaskStand::Runs { step, .. } => step.as_deref(),
            TaskStand::Over { .. } => None,
        }
    }
}

const fn ending(how: Option<TaskEnd>) -> (&'static str, AgentTone) {
    match how {
        Some(TaskEnd::Done) => ("done", AgentTone::Done),
        Some(TaskEnd::Failed) => ("failed", AgentTone::Failed),
        Some(TaskEnd::Stopped) => ("stopped", AgentTone::Muted),
        Some(TaskEnd::Paused) => ("paused", AgentTone::Muted),
        None => ("ended", AgentTone::Muted),
    }
}

/// How many run and how many ended in each way, in `cells`.
fn head(tasks: &[ToldTask], cells: usize) -> String {
    let running = tasks.iter().filter(|task| task.runs()).count();
    let ends = [
        Some(TaskEnd::Done),
        Some(TaskEnd::Failed),
        Some(TaskEnd::Stopped),
        Some(TaskEnd::Paused),
        None,
    ];
    let over = ends.map(|end| {
        let of_it =
            |task: &&ToldTask| matches!(task.stand, TaskStand::Over { how, .. } if how == end);
        (tasks.iter().filter(of_it).count(), ending(end).0)
    });
    let words = |runs: &'static str| {
        let parts = std::iter::once((running, runs)).chain(over);
        let parts = parts.filter(|(count, _)| *count > 0);
        let parts: Vec<String> = parts
            .map(|(count, word)| format!("{count} {word}"))
            .collect();
        parts.join(" · ")
    };
    let long = words("in background");
    if long.width() <= cells {
        long
    } else {
        cut(&words("running"), cells)
    }
}

/// The box of `cells` in at most `room` rows; the running ones come first
/// in `tasks`. In less room those that ended go first, then what the helper
/// agents do, then the youngest.
fn laid(tasks: &[ToldTask], cells: usize, room: usize, now: Instant) -> Option<AgentTasksBox> {
    if tasks.is_empty() || room == 0 {
        return None;
    }
    let running = tasks.iter().filter(|task| task.runs()).count();
    let steps = tasks.iter().filter(|task| task.step().is_some()).count();
    let (shown, with_steps) = if 1 + tasks.len() + steps <= room {
        (tasks.len(), true)
    } else if 1 + running + steps <= room {
        (running, true)
    } else if running < room {
        (running, false)
    } else {
        (room.checked_sub(2).filter(|&shown| shown > 0)?, false)
    };
    let mut out = AgentTasksBox::new(cells, head(tasks, cells));
    for task in &tasks[..shown] {
        out.add_task(task, with_steps, now);
    }
    if shown < running {
        out.add_muted(None, &format!("+{} more", running - shown));
    }
    Some(out)
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn toggle(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    let on = !editor.agent_tasks_box_on();
    editor.agents.boxes.tasks_on = Some(on);
    editor.set_message(if on {
        "box with the tasks in the background shown"
    } else {
        "box with the tasks in the background hidden"
    });
    Ok(())
}

impl Editor {
    /// Whether conversations have a box with what runs in the background: as
    /// set, until `toggle_agent_tasks_box` says otherwise for this run.
    #[must_use]
    pub fn agent_tasks_box_on(&self) -> bool {
        let chosen = self.agents.boxes.tasks_on;
        chosen.unwrap_or_else(|| self.settings.agent_tasks_box())
    }

    pub const fn set_agent_tasks_box(&mut self, on: bool) {
        self.settings.set_agent_tasks_box(on);
    }

    /// The box half a row under the one of `agent_status_box`, or in its
    /// place when there is none. `None` without tasks or room, and while it
    /// would cover a question that waits.
    #[must_use]
    pub fn agent_tasks_box(&self, view: ViewId) -> Option<AgentTasksBox> {
        let status = self.status_box_over(view);
        let (open, view) = self.conversation_in(view)?;
        self.tasks_box_in(open, view, status.as_ref())
    }

    /// The box under `status`; both take at most half of the height.
    pub(super) fn tasks_box_in(
        &self,
        open: &Conversation,
        view: &View,
        status: Option<&AgentStatusBox>,
    ) -> Option<AgentTasksBox> {
        if !self.agent_tasks_box_on() {
            return None;
        }
        let above = status.map_or(0, |status| status.rows.len() + 1);
        let room = (view.height / 2).checked_sub(above + 1)?;
        let wanted = status.map_or(WIDE, |status| status.cells.max(LEAST));
        let cells = [wanted, LEAST]
            .into_iter()
            .find(|&cells| is_narrow_enough(cells, view))?;
        let shown = laid(&open.progress.told_tasks(), cells, room, self.agents.clock?)?;
        (!self.covers_question(open, view, above + shown.rows.len())).then_some(shown)
    }

    pub(super) fn has_tasks_boxes(&self) -> bool {
        self.agent_tasks_box_on()
            && self.views.keys().any(|&view| {
                let shown = self.conversation_in(view);
                shown.is_some_and(|(open, _)| !open.progress.told_tasks().is_empty())
            })
    }

    /// When the time of a running task in a box changes next.
    pub(super) fn tasks_boxes_second(&self, now: Instant) -> Option<Instant> {
        self.views
            .keys()
            .filter_map(|&view| {
                let shown = self.agent_tasks_box(view)?;
                let (open, _) = self.conversation_in(view)?;
                let told = open.progress.told_tasks().into_iter();
                told.filter(|task| shown.tasks.contains(&Some(task.number)))
                    .filter_map(|task| match task.stand {
                        TaskStand::Runs { since, .. } => Some(second_after(since, now)),
                        TaskStand::Over { .. } => None,
                    })
                    .min()
            })
            .min()
    }

    /// A press on a row of the box: goes to the row of its `task` in the
    /// conversation, or lists those that run.
    ///
    /// # Errors
    ///
    /// `UnknownView`.
    pub fn click_agent_tasks(
        &mut self,
        view: ViewId,
        task: Option<u64>,
    ) -> Result<bool, EditorError> {
        if !self.click_status(view)? {
            return Ok(false);
        }
        let Some(task) = task else {
            self.list_agent_tasks();
            return Ok(true);
        };
        self.follow_agent_focus();
        let open = self.agents.open.as_ref();
        let call = open.and_then(|open| open.progress.call_of_number(task));
        self.show_agent_task(Some(view), call);
        Ok(true)
    }
}
